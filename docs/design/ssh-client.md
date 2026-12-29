# SSH 全能力设计（配置 / 认证 / 终端 / SFTP / 隧道）

> **一句话**：把 docker-panel 的主机连接从「Docker-over-SSH 的最小参数」升级为覆盖常见 SSH 客户端能力的连接工作区——Docker 管理只是其中一个用途，终端、文件、转发与 Docker 共用同一套 SSH 配置与认证。
>
> **对应源码**：[src/hosts/](../../src/hosts/)、[src/host_switch/](../../src/host_switch/)、[ui/host-dialog.slint](../../ui/host-dialog.slint)｜**相关页面**：[主机添加/管理设计](host-onboarding.md)
> **状态**：连接核心（0.14.0）、终端（0.15.0）、SFTP 首版（0.16.0）、隧道（0.17.0）、SFTP 递归/队列（0.18.0）、终端鼠标滚轮与跳板机逐跳主机密钥确认（0.19.0）、容器 Shell / `docker exec`（0.22.0）已落地｜**范围**：SSH 连接档案、认证、主机密钥、跳板/代理、导入、终端、SFTP、端口转发/隧道

## 1. 结论先行

| # | 结论 |
|---|------|
| 1 | **不自己实现 SSH 协议**：所有 SSH 使用面统一由系统 `ssh` 执行；Docker 传输保留 bollard + 系统 ssh（vendored openssh），终端 / SFTP / 隧道直接 spawn 系统 `ssh`。同一条 SSH 配置语义（`~/.ssh/config`、ProxyJump、算法、证书、agent）对全部用途生效。 |
| 2 | **连接档案是唯一真相源**：新模型存 `user / port / 认证方式 / 私钥 / 证书 / 跳板 / 常见选项 / 高级 ssh_config 片段 / 远端 Docker socket`；应用生成 per-host ssh config 片段，**不改写** `~/.ssh/config`。 |
| 3 | **交互认证走 askpass broker**：密码 / 私钥口令 / keyboard-interactive（含 2FA）由应用内对话框输入，经本机 Unix socket 交给 `ssh` 的 askpass 辅助进程；默认不落盘，密钥环为显式 opt-in。 |
| 4 | **主机密钥显式确认**：首次连接在应用内展示 SHA256 指纹并确认后写入**生效的 known_hosts**；密钥变更阻止连接并展示新旧指纹，只允许显式替换，绝不静默接受。 |
| 5 | **使用面分四期**：连接核心（0.14.0）→ 终端（0.15.0）→ SFTP（0.16.0）→ 端口转发/隧道（0.17.0）；每期独立过门禁、截图验收、发版。 |
| 6 | **移除 0.13.3 的自定义启发式发现**：per-IP 私钥文件名、默认 root、同 host key 复用私钥、known_hosts IP 当主机均撤掉；发现入口收敛为 `~/.ssh/config` 导入 + 手动新建。`known_hosts` 只用于主机密钥校验。 |

## 2. 需求清单（S1）

### 2.1 连接配置与档案

| 功能点 | 说明 |
|--------|------|
| 基本字段 | 名称、Host/别名、HostName、User、Port、IPv6 |
| 配置继承 | 导入 `~/.ssh/config`（展开 Include / Host * / ProxyJump / IdentityFile）并用 `ssh -G` 显示生效值 |
| 覆盖 | 导入后仍可在应用里覆盖任意字段，不改原文件 |
| 高级配置 | 任意 `ssh_config` 指令（额外片段，按行保存）；常用项提供固定字段 |
| 跳板 / 代理 | ProxyJump（单跳/多跳、别名或 `user@host:port`）、ProxyCommand（通过 ssh config 或高级片段） |
| 会话参数 | ConnectTimeout、ServerAliveInterval / CountMax、TCPKeepAlive、Compression、算法偏好、AddressFamily、BindAddress 等（固定常用项 + 高级片段） |
| Docker 专用 | 远端 Docker socket（默认 / rootless / 自定义）、远端 docker CLI 校验 |
| 管理 | 新增 / 编辑 / 重命名 / 复制 / 删除；按生效目标去重提示；SSH-only 主机也可建档案（不要求 Docker 探测成功） |

### 2.2 认证

| 功能点 | 说明 |
|--------|------|
| 方式 | agent、私钥（单个/多个 IdentityFile）、证书、密码、keyboard-interactive / 2FA、自动（按 ssh 的 PreferredAuthentications 顺序） |
| 私钥口令 | 会话内弹窗输入；支持多把私钥按提示对应 |
| 高级开关 | IdentitiesOnly、AddKeysToAgent、PubkeyAuthentication、PasswordAuthentication、KbdInteractiveAuthentication、PreferredAuthentications、CertificateFile |
| 密钥环 | 可选「记住密码/口令」，显式勾选后进系统密钥环；`hosts.json` 永不存明文 |
| 后台探测 | 非活动主机的周期探测只用已有会话凭据或 agent；不会突然弹输入框；需要交互时状态显示「需要认证」 |

### 2.3 主机密钥与安全

- 生效的 `UserKnownHostsFile` / `GlobalKnownHostsFile` 路径解析（`ssh -G`）。
- 首次连接：`ssh-keyscan` + 指纹确认 → 写入 known_hosts；支持多 key type / 指纹展示（SHA256）。
- 密钥变更：阻止并展示新旧指纹；允许显式「替换旧密钥并继续」；提供删除旧条目。
- 不提供全局「忽略主机密钥」开关；X11 转发不做（项目硬约束禁止 X11）。
- 代理转发默认关闭；额外 ssh 选项由用户自行负责。

### 2.4 使用面

| 功能点 | 说明 |
|--------|------|
| 终端 | 按档案打开交互式 shell；PTY、窗口尺寸同步、UTF-8/宽字符、ANSI/256 色/truecolor、备用屏幕、滚动缓冲、复制粘贴、退出/断开提示、多会话标签 |
| SFTP | 远端文件浏览、当前路径、上传/下载、新建目录、重命名、删除、权限、传输进度与取消、错误提示；本机文件选择器 |
| 端口转发 / 隧道 | 本地转发 `-L`、远程转发 `-R`、动态 SOCKS `-D`；绑定地址/端口、目标地址/端口；启动/停止/状态/错误日志；规则持久化与可选自启 |
| 会话管理 | 每个档案的终端/SFTP/隧道会话独立于活动 Docker 主机；切换主机会话保留，档案删除/应用退出时回收 |

### 2.5 非目标（明确不做）

- X11 转发（硬约束）；Telnet / 串口 / 本地 shell 终端；文件编辑器（只做 SFTP 传输与管理）；SSH 服务端；`sshd_config` 管理；Windows / macOS 平台适配（维持现有平台范围）。

## 3. 现状与影响面

| 场景 | 现状 | 缺口 |
|------|------|------|
| 连接模型 | `SshConfig` 只有 destination / port / identity_file / remote_socket / connect_timeout | user、认证方式、跳板、选项、高级片段全部没有 |
| 认证 | openssh crate 的 master 命令硬编码 `BatchMode=yes` | 密码 / 口令 / keyboard-interactive 全不可用；无提示 UI |
| 主机密钥 | `KnownHosts::Strict`，未知主机只能去终端先 ssh 一次 | 无应用内指纹确认/替换 |
| 使用面 | 仅 Docker API；SSH 只是传输 | 无终端、SFTP、端口转发、隧道 |
| 发现 | ssh config 别名 + 0.13.3 的私钥文件名/known_hosts 启发式 | 自定义猜测与通用 SSH 客户端心智不符，需撤掉 |

影响面：`hosts/`（配置/连通/存储）、新增 `ssh/`（运行器/askpass/known_hosts/终端/SFTP/隧道）、`host_switch/`（表单/探测/切换）、`ui_state`/`models`/`ui_update`/`consumer`（会话与流式消息）、`ui/`（连接编辑弹窗、SSH 工作区、提示弹窗）、`translations/`、`docs/`、依赖与 `deny.toml`。

## 4. 架构设计（S2）

### 4.1 统一运行器：`src/ssh/`

| 模块 | 职责 | 预算（正文行） |
|------|------|----------------|
| `hosts/config.rs`（落地时并入既有模型） | SSH 档案数据模型、校验、默认值与 hosts.json 迁移 | ≤220 |
| `config.rs` | 生成 per-host ssh config 片段（覆盖项在前，后面 Include 系统/用户 config）；`ssh -G` 取生效值；实例化 Host 名称 | ≤220 |
| `launch.rs` | 把档案翻译成 ssh argv/env（Docker 传输、终端、SFTP、隧道共用） | ≤220 |
| `askpass.rs` | askpass 辅助进程模式 + broker 服务端/客户端、会话凭据表 | ≤260 |
| `prompt.rs`（实现新增） | askpass 与主机密钥确认共用的应用内提示调度（单提示互斥、超时、取消） | ≤160 |
| `known_hosts.rs` | 生效 known_hosts 路径、目标主机密钥校验与确认流程（0.19.0 起委托 `jump`） | ≤240 |
| `host_keys.rs`（0.19.0 拆分） | ssh-keygen -F、ssh-keyscan、公钥解析/指纹、known_hosts 追加/替换 | ≤240 |
| `jump.rs`（0.19.0 新增） | ProxyJump 跳板机解析与逐跳主机密钥确认（含嵌套跳板、防环） | ≤160 |
| `pty.rs` | PTY 创建、resize、子进程生命周期 | ≤200 |
| `terminal/` | ANSI 解析、屏幕/滚动缓冲、输入编码、渲染模型 | 拆 ≤300/文件 |
| `sftp/` | SFTP 客户端与传输队列 | 拆 ≤300/文件 |
| `tunnel.rs` | 转发规则模型、ssh `-N` 进程管理、状态 | ≤240 |

**生成配置示例**（每台主机一个临时文件，0600；应用不修改用户配置）：

```sshconfig
Host <profile-target>
  User deploy
  Port 2222
  ProxyJump bastion
  IdentityFile ~/.ssh/id_ed25519
  ServerAliveInterval 30
  <profile 的额外 ssh_config 指令>

Include /etc/ssh/ssh_config
Include ~/.ssh/config
```

- 覆盖项在前 → 用户自己写在 `~/.ssh/config` 的其它选项仍按 OpenSSH 的「先匹配先赢」补齐；
- 没有显式覆盖项的档案生成的片段只有 Include（等价于直接读系统/用户配置）；有覆盖项才写 Host 块；目标本身（别名或 `user@host`）仍作为 `ssh` 的目标传入；
- 所有 `ssh` 调用带 `-F <generated>`，并以 `ssh -G -F <generated> <target>` 作为「生效值」展示来源；
- 密钥/密码绝不写进配置文件；Docker 传输继续由 bollard 的 ssh 连接器执行（vendored openssh）；`SshOptions` 增加 `config_file`（已有）+ `envs`，并在 vendored openssh 中允许关闭硬编码的 `BatchMode=yes`（仅对需要交互认证的档案）。

### 4.2 认证实现

1. 连接发起时，`askpass` broker 在 `$XDG_RUNTIME_DIR/docker-panel/askpass.sock`（0600）监听；每次认证生成随机 token。
2. 子进程环境：`SSH_ASKPASS=<当前可执行文件>`、`SSH_ASKPASS_REQUIRE=force`、`DP_ASKPASS_SOCKET`、`DP_ASKPASS_TOKEN`；可执行文件在 `main` 最前面检测 `DP_ASKPASS_MODE`，进入辅助进程模式。
3. `ssh` 请求口令时，辅助进程把 prompt 发给 broker；broker 按 token 找到档案：
   - 有会话内已缓存凭据且 prompt 匹配 → 直接返回；
   - 用户发起的连接 → 生成应用内密码/口令/OTP 输入框（经 `Msg` 到 UI），返回用户输入；
   - 后台探测无缓存 → 立即失败，UI 状态显示「需要认证」，不弹窗。
4. 密码 / 口令只存在内存（`Zeroizing<String>` 级别），连接关闭或应用退出即清；可选「记住」写入系统密钥环（需显式勾选）。
5. Docker 传输通过 patched openssh 传入上述 env 并关闭 BatchMode；终端/SFTP/隧道由 `launch.rs` 直接带 env spawn。

### 4.3 主机密钥信任

1. 用 `ssh -G -F <config> <target>` 解析 `userknownhostsfile`（可多个）与 `globalknownhostsfile`，取第一个可写用户文件作为写入目标。
2. 连接前用 `ssh-keyscan` 或一次非交互试连获取主机密钥；与 known_hosts 对比：
   - 已信任且匹配 → 正常连接；
   - 未见过 → 应用弹窗展示 `SHA256:...` 指纹（每种密钥类型一行），用户确认后**追加**到 known_hosts；
   - 不匹配 → 阻止连接，展示旧/新指纹；仅在用户显式选择「替换」时用 `ssh-keygen -R` 删除旧条目并追加新条目。
3. 目标主机用 `ssh-keyscan` 在用户连接时取公钥并与 known_hosts 对比（变更时展示当前/新指纹）。0.19.0 起连接前解析 ProxyJump，先逐跳确认跳板机（含嵌套跳板、别名或 `user@host:port`）的主机密钥再校验目标；若目标仅经跳板可达且密钥未知，`ssh-keyscan` 无法直连目标，仍需先写入目标 known_hosts（README 已列为限制）。
4. 连接时固定 `StrictHostKeyChecking=yes`（或 openssh 的 Strict），不提供忽略选项。

### 4.4 导入与生效值

- 「添加 SSH 连接」弹窗分两个入口：**从 `~/.ssh/config` 导入**（枚举具体别名，`ssh -G` 展示 user@hostname:port / ProxyJump / IdentityFile；导入后可直接编辑覆盖）和 **手动新建**。
- 别名导入默认采用 alias 模式（跟随用户 config 变化）；一旦编辑/保存为覆盖项，保存为独立档案；「刷新生效值」按钮重新 `ssh -G`。
- 0.13.3 的自动发现代码（私钥文件名 / known_hosts IP / 默认 root / host-key 复用）删除；相关测试迁移为 ssh config 导入测试。
- 旧 `hosts.json`：`schema_version` 升到 2，旧条目映射为 alias 模式（destination 为别名）或手动档案；保留 host id/label/active_id。

### 4.5 终端（0.15.0）

- 运行：`launch.rs` spawn 系统 `ssh`（`-tt`、`-F <generated>`、askpass env），套 PTY；窗口 resize → `TIOCSWINSZ`；关闭 → 杀进程组。
- 核心：ANSI/VT 解析（OSC/C1 至少覆盖常见序列）、UTF-8、宽字符、颜色（16/256/truecolor）、粗体/下划线/反显、光标、备用屏幕、滚动缓冲（有上限）、bracketed paste、鼠标关闭；`vte` 解析器可用则复用，否则自带状态机。
- 渲染：先做 spike 对比两个方案并压测软件渲染器（目标 30fps、空闲 0% CPU）：
  - A. 每行 styled runs 交给 Slint 原生 Text（字体清晰、无新依赖；需验证等宽 run 对齐）；
  - B. 字形图集光栅化到 RGBA → Slint Image（格子精确、颜色随意；需字体与拷贝成本）。
  以压测结果定实现，另一方案留作回退；终端组件独立于 Docker 视图。
- UI：主机工作区新增「终端」入口；多会话标签/关闭；工具栏（新建、复制、粘贴、清屏、字体大小）；输入法/组合键透传；断线提示与重连。
- 不做本地 shell（需要时以后复用终端组件）。

**0.15.0 / 0.19.0 实现落点**：PTY 用 `portable-pty`，解析用 `vte`，屏幕/ANSI 状态机在 `src/ssh/terminal/{screen,ansi,sgr,input}.rs`，渲染在 `render.rs`（方案 B：`ab_glyph` + `fontdb` 等宽字形缓存 → RGBA 帧 → Slint Image；已加显式字体族回退与 TTC face index）。`manager.rs` 管理多标签注册表/活动会话/标签切换，`session.rs` 每会话一线程。工具栏含新建标签、复制当前屏、粘贴（bracketed paste）、清屏、字号 A−/A+；`Shift+PageUp/PageDown` 走 2000 行回滚，0.19.0 起支持鼠标滚轮（`input::wheel_lines` 换算行数 → `Command::Scroll`）；断开后移除标签并回到空态可重新打开。本地 shell 不做；0.22.0 起支持运行中容器的 `docker exec` Shell（本机直接 docker exec；SSH 主机经既有 SSH 档案与 askpass 在远端执行；要求目标环境有 docker CLI、容器内有 sh）。

### 4.6 SFTP（0.16.0）

- 通道：`ssh -s <target> sftp`（同 generated config / askpass），优先评估 `russh-sftp` 协议层能否直接吃任意 AsyncRead/AsyncWrite；不可行则实现 SFTP v3 最小子集（REALPATH/OPENDIR/READDIR/OPEN/READ/WRITE/CLOSE/MKDIR/RENAME/REMOVE/STAT）。依赖需过 `cargo-deny`。
- 功能：远端目录列表（名称/大小/时间/权限/符号链接）、路径面包屑与上一级、刷新、隐藏文件切换；上传/下载（含目录递归）与进度/取消/错误；新建目录、重命名、删除（确认）、chmod；传输队列（并行上限与串行可配）。
- 本机文件选择：优先接入桌面 portal（`rfd` 或 ashpd；需评估依赖与许可）；不可用则允许输入本地路径。
- UI：主机工作区「文件」页（单栏远端列表 + 上传/下载按钮；本地路径与远端路径清晰区分）；大文件流式传输，不在内存整读。

**0.16.0 / 0.18.0 实现落点**：`src/ssh/sftp/{client,manager,worker,ops,queue,transfer,util}.rs`：worker 线程用 current-thread Tokio runtime 串行处理命令，系统 `ssh -F <generated> -s <target> sftp` 的 stdin/stdout 经 `tokio::io::join` 交给 `russh-sftp 4.0`。文件页 `ui/sftp-view.slint` + `SftpState` 支持：远端路径栏、上级/刷新/隐藏文件、上传下载、新建文件夹、重命名、两次点击确认删除、chmod；0.18.0 起上传支持文件/目录递归、下载支持文件/目录递归，并通过 `queue.rs` + `Msg::SftpJobs` + 底部队列面板显示/取消多个排队任务（`Kick` → `process_queue` 串行消费）。**当前范围**：队列串行（无并行上限配置），取消在下一个分块处生效；`rt.enter()` 解决 tokio::process spawn 在 worker 线程缺少 reactor 上下文的问题。

### 4.7 端口转发 / 隧道（0.17.0）

- 数据模型：`TunnelRule { id, profile_id, kind: local|remote|dynamic, bind_host, bind_port, target_host, target_port, auto_start }`，存 `tunnels.json`（或 hosts.json 的独立段；优先独立文件，0600）。
- 运行：`ssh -N -F <generated> -o ExitOnForwardFailure=yes` + `-L/-R/-D`；单独连接或共享 master；进程退出 → 状态与 stderr 摘要；应用退出/档案删除 → 回收；端口占用/绑定失败给出明确错误。
- UI：主机工作区「隧道」页：规则列表（类型、本地绑定、目标、状态、启停）、新增/编辑弹窗、错误详情；支持 local/remote/dynamic 三种；不做 X11。
- 限制：每规则独立进程；同一档案多条规则共享认证（ControlMaster 或各自 askpass），密码场景避免每条规则都弹窗（会话凭据缓存）。

**0.17.0 实现落点**：`src/ssh/tunnel/{rules,manager,worker,process}.rs` + `ui/tunnel-{state,view}.slint`：规则存 `~/.config/docker-panel/tunnels.json`（0600，schema_version 1）；worker 线程管理 `ssh -N -F <generated> -o ExitOnForwardFailure=yes` 子进程，local/remote/dynamic 分别拼 `-L/-R/-D`，绑定主机留空默认 127.0.0.1；打开主机隧道页时自动启动 `auto_start` 规则；每条规则独立进程 + 退出监控线程（try_wait 轮询、stderr 末行进状态）；表单支持新建/编辑（点击规则行回填）/删除/启动/停止。已知取舍：暂不共享 ControlMaster，密码认证未命中缓存时每条规则会询问一次；X11 转发继续禁止。

### 4.8 UI 与信息架构

- 添加/编辑主机弹窗重新设计为 SSH 连接编辑器：**基本**（名称、目标/别名、User、Port、跳板）、**认证**（方式、私钥、证书、口令提示选项）、**高级**（超时/保活/压缩/额外 ssh_config 片段、远端 Docker socket）；有效值预览（user@host:port / proxy）；「从 ssh config 导入」作为入口而非唯一路径。
- 主机工作区（当前活动主机）在 Docker 四个资源视图之外增加：**终端 / 文件 / 隧道**。SSH-only 档案可选择是否显示 Docker 视图；Docker 连接失败不阻止终端/文件/隧道。
- 全局弹窗：主机密钥确认、密码/口令/OTP 输入、断开/错误提示；提示风格沿用现有 DialogShell / Toast，不新增页面层级。
- 会话标签与状态存放 UI 侧显示态/AppState；切换 Docker 主机不清空已开终端，但工作区只显示当前档案的会话（允许在终端标签里切换档案会话，按报告文档再定）。
- i18n：全部新增文案入六种语言 `.po`；不硬编码中文。

### 4.9 线程与消息流

| 事项 | 设计 |
|------|------|
| 终端输出 | 独立 reader task/thread 读 PTY；ANSI 解析在会话线程；UI 最多 30Hz 批量刷新，参考现有日志节流思路，禁止逐字节 invoke |
| 终端输入 | UI 回调 → mpsc → PTY stdin（小包立即 flush）；resize 走同一通道 |
| SFTP | tokio task 执行操作/传输，`Msg::Sftp*` 投递列表、进度、完成/错误；大文件分块异步读写 |
| 隧道 | 进程管理 task 监听退出；`Msg::TunnelStatus`；错误 stderr 摘要 |
| askpass | broker 在 tokio runtime；请求到 UI 通过 `Msg::SshPrompt`；应答回 oneshot/channel；UI 不持锁等待 |
| 锁纪律 | 会话句柄/缓冲只做 clone/取字段；I/O、解析、spawn 全部锁外；沿用 consumer 两阶段规则 |
| 生命周期 | 会话按 profile id 管理；应用退出统一 kill 进程组/关闭 PTY/取消任务；主机删除前关闭其会话 |

### 4.10 安全与存储

- 密码/口令/OTP 不写 `hosts.json`、不写日志、不进 argv；只在内存与 broker 的 Unix socket 中传递；socket 位于 `$XDG_RUNTIME_DIR`、0600、随机 token。
- 私钥路径、证书路径、known_hosts 写入都需要校验；外部输入进入 argv 而非 shell（远端命令沿用现有 `shell_quote` 与白名单）。
- 额外 ssh_config 片段由用户自填，应用只做换行与基本校验；不执行 shell。
- 可选密钥环（后续/本期末）：GNOME Keyring 通过 secret service 或 `secret-tool`；未勾选则不持久化。
- 主机密钥严格校验；不提供忽略开关；`~/.ssh` 只读，应用仅按用户确认写入 known_hosts（或用户已有路径）和自身运行时目录。
- X11 转发禁止；Agent 转发默认关闭。

### 4.11 复用评估（R4）与结构预算（R5）

| 能力 | 复用资产 | 新写 |
|------|----------|------|
| 主机档案/持久化 | `hosts/store.rs`、`config.rs`、`registry.rs` | v2 字段与迁移、认证字段 |
| ssh config 解析/生效值 | `hosts/ssh_config.rs`、`hosts/ssh_probe.rs`（`ssh -G` 解析可抽取复用） | 覆盖片段生成、Include 语义 |
| Docker SSH 传输 | `hosts/connect.rs` + vendored bollard/openssh | env/BatchMode 补丁、askpass 接入 |
| 连接测试/失败归因 | `hosts/ssh_probe.rs`、`host_switch/form.rs` 五步链 | 主机密钥阶段并入 |
| 主机 UI/弹窗 | `ui/host-dialog.slint`、`components-*`、`host_rail.slint` | 编辑器重构、提示弹窗、工作区三视图 |
| 消息/节流 | `consumer`、`ui_update`、`render` | 终端/SFTP/隧道 Msg 与模型 |
| 现有发现 | `discovery.rs`（仅保留 ssh config 导入所需的别名/端点解析） | 移除启发式代码 |

复用率预估：连接与 UI 骨架、消息管线、导入解析 ≥ 70%；终端/SFTP/隧道是新能力，新增代码量集中在 `src/ssh/` 与三个 UI 模块；低于 80% 的部分触发 §4 二次校验（架构优先、避免复制现成日志/列表组件，优先复用 `StyledText`/原生控件或现有虚拟化模式）。

## 5. 分期交付与验收

| 阶段 | 版本 | 范围 | 验收要点 |
|------|------|------|----------|
| 一期 | 0.14.0 | 连接档案 v2（User/Port/认证/跳板/额外选项/开通 ssh config 导入）、askpass broker、主机密钥确认、ProxyCommand/ProxyJump、vendored openssh 补丁、移除启发式发现、Docker 传输保持可用 | 密码 / 私钥+口令 / agent / 2FA 主机可连；首次密钥弹窗确认；错误密钥阻止；ssh config 导入/覆盖正确；旧 hosts.json 迁移；Docker 四视图回归；截图 + 门禁 |
| 二期 | 0.15.0 | 终端工作区（PTY、ANSI、渲染、多标签、输入/粘贴、resize、断开提示、设置） | `vim`/`htop`/`tmux` 行为可接受；软件渲染器压测达标；断线/退出/关闭清理；截图 |
| 三期 | 0.16.0 | SFTP 文件页与传输队列 | 浏览/上传/下载/重命名/删除/权限/取消/错误；大文件流式；本机文件选择；测试与截图 |
| 四期 | 0.17.0 | 端口转发/隧道管理 | local/remote/dynamic 启动/停止/状态/错误；端口冲突；重启恢复；截图 |
| 收尾 | 后续 patch | 密钥环、终端偏好、细节打磨、文档/README 同步 | 全量门禁 + 截图 + 发版 |

每期收尾流程沿用仓库既定流程（fmt/clippy/test → CHANGELOG → 版本六处 → release → 离线签名 → 双平台 → 本机升级重启；不逐次询问）。

## 6. 风险与缓解

| 风险 | 缓解 |
|------|------|
| vendored openssh 去除 BatchMode 后与 ControlMaster 的交互（密码/OTP） | 一期先做最小补丁 + 用临时本地 sshd 容器做密码、口令、2FA 实测；若 askpass 在 master 后台进程中不可靠，退回「系统 ssh + 本地 socket 桥」方案（仅 Docker 传输） |
| 终端渲染性能（软件渲染器） | 二期先做渲染 spike 并压测；A/B 方案择一，保留回退；输出批量节流 |
| SFTP 协议/依赖许可 | 先用 `russh-sftp` 协议层可行性验证；不行则最小协议子集；新增依赖须过 cargo-deny |
| 后台探测弹出认证框 | 仅用户发起的连接允许交互；后台无凭据时只标「需要认证」 |
| 多主机/多会话资源占用 | 每主机 ControlMaster 复用；标签可关闭；退出/删除统一回收 |
| 大范围 UI 重构 | 按阶段交付，每阶段截图验收；先完成连接核心，再做使用面 |
| 额外 ssh_config 指令的误配 | 固定常用字段 + 高级片段双轨；生效值预览与 `ssh -G` 诊断；显式用户责任 |

## 7. 主要文件与文档同步

- 新增：`src/ssh/{profile,config,launch,askpass,known_hosts,pty,tunnel}.rs`、`src/ssh/terminal/*`、`src/ssh/sftp/*`、`ui/ssh-*.slint`、终端/SFTP 测试与本设计文档。
- 修改：[docs/architecture.md](../architecture.md)、[docs/design/host-onboarding.md](host-onboarding.md)、[docs/configuration.md](../configuration.md)、`README.md`、`CHANGELOG.md`、`translations/*.po`、`AGENTS.md` 模块地图（阶段落地时同步）。
- 删除/收缩：[`src/hosts/discovery.rs`](../../src/hosts/discovery.rs) 的启发式发现（保留 ssh config 解析）；对应迁移测试与 0.13.3 行为在 CHANGELOG 中说明。

## 8. 待确认（评审后进入 S3）

- 终端 / SFTP 的 UI 归属：作为当前主机工作区的新页签（本稿默认），还是独立侧栏/窗口。
- 「记住密码/口令」是否首期就接 GNOME Keyring，还是先只做会话内输入。
- 是否允许 SSH-only 档案（不连 Docker）作为正式主路径（本稿默认允许）。
