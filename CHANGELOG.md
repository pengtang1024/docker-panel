# 更新日志

本文件记录 Docker Panel 的重要变更，格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

> 0.4.3 之前的版本缺少第三方许可文件与 Slint 署名，对应的 GitHub Release 与 tag 已下架；
> 历史变更记录保留在此处，但不再提供下载。


## [0.24.1] - 2026-12-31

### 修复

- **窄屏侧栏图标轨对齐**：修复窗口窄于 880px 时「+（添加主机）」和底部工具图标左偏约 7px 的问题（改为整行居中容器，图标轨内所有图标与导航项落在同一中轴）；图标轨按钮补充右侧 tooltip（`Tip.side = 1`，不遮挡图标）。
- **窄屏内容区顶部适配**：修复窗口 <640px 时页头标题被挤成省略号、刷新 / 拉取按钮被裁切的问题——页头改为两行式（标题与动作一行、搜索独占一行）；修复 400px 时容器筛选条 sort 按钮被裁，<520px 时三段状态 chip 收成单个过滤按钮（浮出 FilterMenu）；修复概览带在窄窗丢失「需关注」统计格——四列始终一行，无 TOP4 时按宽度平分。
- **资源列表窄窗列挤压**：镜像 / 网络 / 卷表格在 400px 时名称列被固定列挤成 0 宽（名称消失）、卷挂载点列溢出；按档位隐列（镜像创建时间 <640px、网络子网 / 卷挂载点 <760px）并让 `TableShell` 名称列宽公式同步扣除隐藏列，骨架屏列结构同步。

### 变更

- **窄屏图标轨精简**：64px 图标轨不再平铺全部导航与工具——只保留主机状态点、4 个资源视图（容器 / 镜像 / 网络 / 卷）与「设置 / 更多」入口；SSH 工作台折叠为单入口，点击向右浮出 Terminal / Files / Tunnels；「更多」浮出主题（带当前模式）/ 检查更新（更新徽标点提升到入口）/ 清理。浮出菜单渲染在窗口级浮层，做窗口边界收敛，点击菜单外任意处或按 Esc 关闭。
- **窄屏视觉精修**：页头动作改为无边框幽灵图标、标题区加连接状态点、搜索框补 Ctrl+K 徽标底色；筛选 / 排序改为 32px 幽灵工具栏按钮（筛选加漏斗图标，非「全部」筛选时以强调色高亮）；概览带补细分隔线，0 值不再使用警示色；图标轨加分组细线与 10px 圆角活动磁贴。
- **页面设计继续优化**：容器筛选 chips 改一体式分段控件（`surface_2` 轨道 + 选中软底滑块）；概览带按可用宽度显隐 TOP4（无 TOP4 时四列统计按宽度平分）；宽侧栏补分组细线；导航 / 主机行 / 分段项 / 搜索框补 140–160ms 状态过渡；概览带取消 2×2 折行，统一为单行四列（小屏只收字号与内边距）。
- **概览带高度收紧**：无 TOP4 时由 66px 降为 50px 紧凑条（标签 / 数值上移贴紧、分隔线居中 28px）；显示 TOP4 时仍保持 66px。
- **数据面板分层**：资源列表区（概览带 / 表头 / 行 / 空态 / 骨架）收进圆角 16px 面板，左右内边距与页头 / 筛选条对齐（12 / 16 / 24px），面板外保留背景层；面板内概览带与表头背景透明、底栏改为背景色；TOP4 行宽收紧（416→380）并把显示阈值改为 980px，1280px 窗口在面板内仍能完整显示 TOP4。
- 拆分：`components-tip.slint` 承接 TipLayer；新增 `sidebar-rail.slint`（窄屏图标轨）、`rail-menu.slint`（浮出菜单）、`rail-menu-state.slint`（浮出菜单状态与锚点 global）。
- 拆分：新增 `page-header-search.slint`（搜索框组件）、`filter-menu.slint`（容器状态筛选浮出菜单）；`SubBar` / `TableShell` / `LedgerBand` / 资源列表与骨架屏按 Layout 档位响应式适配。

## [0.24.0] - 2026-12-30

### 新增

- **界面语言实时切换**：设置弹窗新增「界面语言」选项（跟随系统 / English / 简体中文 / Español / Français / Deutsch / Русский / Português）；切换后 Slint `@tr` 与 Rust `t()` 即时生效，偏好写入 `config.json` 的 `language` 字段，重启保留。语言名以各自原生文字显示，不随当前译文变化。
- `i18n` 改为可切换的运行时查表（`RwLock` + `apply`/`apply_to_ui`），启动时先应用配置偏好再初始化 Slint 翻译。
- 六份 `.po` 新增「Interface language」。

### 修复

- 设置弹窗加宽（440→480px）避免末尾语言按钮「Português」被裁切；概览带统计块加宽（88→120px，标签 60→92px）并为「运行中」改用短译文 `Active`，避免英文 `Needs attention` 与法文长标签被省略，同时保留 CPU TOP4 展示。

### 重构

- `src/i18n.rs` 拆为 `src/i18n/{mod,po}.rs`，`src/config.rs` 测试拆为 `src/config/tests.rs`；全仓 `src/**/*.rs` 与 `ui/**/*.slint` 继续保持正文 ≤300 行。

## [0.23.0] - 2026-12-30

### 新增

- **抽屉日志关键字过滤**：日志工具栏新增过滤输入框（大小写不敏感子串），实时显示「匹配/总数」计数、清空 X，以及无匹配时的「没有匹配的日志」空态。
- **过滤感知复制**：日志过滤激活时「复制日志」只复制当前匹配行；无匹配时提示「没有匹配的日志」，无过滤时行为不变。
- **显示模型与窗口解耦**：过滤激活时按过滤结果 Reset 显示模型、每批新日志重算；清空过滤恢复原 2000 行 Append/Reset 镜像。过滤变化递增 `log_epoch`，丢弃迟到的旧批次；日志窗口、游标、跟随与清空语义不变。
- 新增 `render::filtered_log_rows` 纯函数与单元测试。

### 依赖安全

- 修复 `RUSTSEC-2026-0740`（D-Bus 单消息可耗尽内存或断开连接）：`zbus 6.9.0 → 6.10.0`，随附 `zbus_macros 6.11.0`、`zbus_utils 6.2.1`、`zruntime 0.3.1` 并新增 `zocket 0.3.0`；未新增 `deny.toml` ignore，在线 `cargo deny` advisories/bans/licenses 全绿。

### 重构

- **全仓消除超大文件**：将 14 个历史正文 >300 行文件按职责拆分为目录模块/子文件（`callbacks` / `consumer` / `models` / `ui_state` / `host_switch/form` / `ssh/askpass` / `ssh/terminal/manager` / `hosts/ssh_probe` / `event_watch` / `bootstrap` / `update/version` / `ui_update/tests` / `app.slint` / `host-dialog.slint`），`src/**/*.rs` 与 `ui/**/*.slint` 全部 ≤300 行；公共 API、快捷键、日志过滤与容器 Shell 行为不变。

## [0.22.0] - 2026-12-30

### 新增

- **容器 Shell（docker exec）**：运行中容器的「···」菜单新增「打开 Shell」；本机主机直接 `docker exec -it <容器 id> sh`，SSH 主机复用现有 SSH 档案、known_hosts 与 askpass 在远端执行同样命令。终端复用现有标签、回滚、复制粘贴、字号与快捷键；同一容器重复打开只激活已有标签，自动切到终端页并关闭抽屉。需要目标环境有 `docker` CLI 且容器内有 `sh`。
- 终端会话层支持 `Target::Ssh` / `Target::Container` 两种目标；`manager::open_container` 以 host+container 为键去重，远端容器标签标题为「容器名 · 主机名」。
- 资源「···」菜单高度按实际条目重算（容器 4 项 154px / 2 项 82px；主机菜单 `36×项+10`；分组 154/118），避免新增菜单项和 34px 行高被裁切。

### 修复

- 终端画布在从隐藏视图切出时未按面板尺寸 resize（SshTerminal 初次布局不触发 `changed width/height`，会话停留在默认网格）。改为监听首帧尺寸到达后补发一次视口尺寸；容器 Shell 与 SSH 终端首帧后即铺满面板。

## [0.21.0] - 2026-12-29

### 新增

- **全资源搜索**：搜索框现在覆盖容器 / 镜像 / 网络 / 卷四个资源视图（网络按名称/driver/scope/short_id，卷按名称/driver/挂载点）；占位符随视图切换（「搜索网络…」「搜索卷…」），有查询时显示清空按钮。
- **SSH 工作台快捷键与引导**：`Ctrl+5/6/7` 切换 终端 / 文件 / 隧道；`Ctrl+R` 在文件/隧道页刷新对应视图；本机主机下文件/隧道页显示「需要 SSH 主机」引导与「添加主机」按钮，终端页在无会话时同样引导（已有终端会话仍可查看）。SFTP / 隧道页不再屏蔽全局快捷键；终端视图仍把按键全部交给终端。

## [0.20.1] - 2026-12-28

### 修复

- **终端中文显示被切半**：渲染器原先逐格「先铺背景再画字形」，宽字符（CJK）第二格的背景会覆盖前一格字形的右半，中文呈现为半字乱码。改为整帧两遍渲染（先铺全部背景/下划线，再统一画字形），并新增 CJK 宽字符占两格的回归测试。
- **添加主机候选列表**：候选行加高后滚动内容高仍按 48px 计算；改为 60px，视口 192→240px、弹窗 640→700px，可见行数与滚动范围一致。
- **配色一致性**：抽屉 Tab 选中态（文字/图标/下划线）与清理弹窗选中项改用钴蓝强调色，与侧栏/筛选/按钮一致。
- **终端首列字形**：视口图像右移 2px，避免部分等宽字体（如 W）负左侧 bearing 贴边被裁。

## [0.20.0] - 2026-12-28

### 新增

- **界面与组件系统重设计**：石墨分层表面 + 钴蓝强调色新令牌（`surface_2` / `field_bg` / `accent` / `accent_soft`）；正文 12–14px、控件 32–36px、统一 8/10/16px 圆角与间距。
- **统一侧栏**：品牌与连接状态、主机区、资源导航（容器/镜像/网络/卷，含计数）、SSH 工作台（终端/文件/隧道）、底部工具（主题/设置/更新/清理）；<880px 收成 64px 图标轨。
- **页面头部**：页面标题 + 当前主机上下文 + 搜索（Ctrl+K）+ 多选/刷新/拉取动作；移除顶部重复品牌栏与 7 个拥挤页签。
- **终端**：标签与动作合一工具条（标签 chip / 新建 / 复制粘贴清屏 / 字号 / 关闭），终端视口收进圆角卡片，空态重做。
- **SFTP**：远端路径 / 本地路径 / 文件操作三段工具条，36px 文件行与图标，状态行与传输队列卡片重排。
- **隧道**：两栏布局——规则列表 + 新建/编辑卡片（类型分段、带标签的字段、自动启动、取消/保存）；空态修正为「新建隧道」。
- **弹窗**：主机编辑器加宽、候选行支持换行、页签选中改强调色；设置弹窗底部右对齐；按钮/输入/勾选/开关/菜单/工具栏统一新规格。

### 变更

- 移除 `TopBar`、`HostRail` 与 `SubBar` 视图页签；容器筛选/排序条保留于页面头部下方，只服务容器视图。
- 容器台账行高 30→34px、表头 28→32px、左右内边距 14→24px；1280 宽度下隐藏镜像列（≥1320px 显示）避免容器名截断；CPU TOP 标签加宽不再裁切。
- 镜像/网络/卷表格行高 30→34px、表头 28→32px。
- 新增 5 条六语言文案（`Rules` / `New tunnel` / `Edit tunnel` / `SSH Workspace` / `Open a shell on the selected SSH host`）。

### 文档

- README、架构、AGENTS 模块地图与 SSH 设计文档同步新侧栏 / 页面头部 / 组件与表格规格。

## [0.19.0] - 2026-12-28

### 新增

- **终端鼠标滚轮**：终端视口捕获 Slint `scroll-event`，按像素增量换算回滚行数（1 格约 3 行），与 `Shift+PageUp/PageDown` 共用回滚缓冲；新增 `input::wheel_lines` 与单测。
- **跳板机（ProxyJump）逐跳主机密钥确认**：连接前解析 `ProxyJump`（别名、`user@host:port`、`ssh://`、多跳/嵌套），先确保每个跳板机主机密钥（未知/变更仍走应用内 SHA256 指纹确认）再校验目标；`known_hosts.rs` 拆出 `host_keys.rs` 与新增 `jump.rs`，`hosts` 解析器新增带端口解析入口。

### 变更

- 依赖安全修复：`pulldown-cmark` 0.13.4 → **0.13.6**（修复 `RUSTSEC-2026-0414` / `RUSTSEC-2026-0433`）、`url` 2.5.8 → **2.5.9**（修复 `RUSTSEC-2026-0592`，同步 `form_urlencoded` 1.2.3）；`deny.toml` 删除这三条 ignore。
- 仍保留 3 条上游无修复版本的 `unmaintained` 忽略：`chrono`（Slint 1.19.1）、`pin-utils`（Slint 构建/宏链路）、`ttf-parser`（Slint 字体渲染）。

### 文档

- README / SSH 设计 / 架构更新鼠标滚轮、跳板机逐跳确认与剩余 known_hosts 限制；新增 `Too many ProxyJump hops` 六语言文案。

## [0.18.3] - 2026-12-28

### 变更

- **zbus 6.9 安全升级**：vendor Slint 1.19.1 的 `i-slint-backend-winit` 并改用 `zbus 6.9.0`（`zbus_macros 6.9.0`，新增 `zbus_utils`/`zocket`/`zoter`/`zruntime`）；`xdg_desktop_settings.rs` 适配 `zbus::OwnedVariant` + `TryFrom` 与 `proxy::Builder` 新签名。
- 移除 `deny.toml` 中已失效的 `RUSTSEC-2026-0724`（zbus ≥ 6.9.0 已修复）以及 zbus 5 生态的 `RUSTSEC-2026-0370/0371/0372` 忽略项；`pin-utils` 仍由 Slint 构建/宏链路（`spin_on`）带入，保留 `RUSTSEC-2026-0441` 并更新说明。
- zbus 5 的 async-* / zvariant / zbus_names 等传递依赖随之移除；第三方许可证通知更新。

### 文档

- README 与架构文档新增 `vendor/i-slint-backend-winit`（zbus 6.9 适配）说明；CHANGELOG 记录本版本。

## [0.18.2] - 2026-12-28

### 变更

- 升级 UI 框架到 **Slint / slint-build 1.19.1**（标准 crates.io `i-slint-backend-winit` 1.19.1），同步传递依赖（`parley` 0.12、`taffy` 0.15.1、`resvg`/`usvg` 0.49、`zbus` 5.19.1 等）；`compat-1-18` 特性保留。
- 本次**尚未**引入 zbus 6.9 的 vendored/补丁适配：Slint 1.19.1 仍锁 `zbus ^5.14.0`，`deny.toml` 保留 `RUSTSEC-2026-0724` 上游锁死忽略并更新版本说明；待 Slint 2.0 / zbus 6 升级时重审。

### 文档

- 更新 README、架构、AGENTS/CONTRIBUTING/LICENSING、发布说明中的 Slint 版本到 1.19.1；更新第三方许可证通知。

## [0.18.1] - 2026-12-28

### 变更

- 合并 dependabot Rust 依赖更新：`ab_glyph` 0.2.33、`libc` 0.2.192、`mio` 1.2.6、`owned_ttf_parser` 0.25.3、`tokio` 1.55.0、`unicode-width` 0.2.3；`tokio` 在 Windows 目标改用新增的 `windows-link` 0.101.0；`Cargo.lock` 同步。
- `deny.toml` 登记 `RUSTSEC-2026-0724`（zbus 在未知 header 字段时停止读取 D-Bus 连接，可被本地对端造成拒绝服务；修复仅 zbus >= 6.9.0）。当前 Slint 1.18.1 锁定 `zbus ^5.14.0`，无法单独升级；本应用仅经 Slint/winit 使用会话总线，不暴露系统总线服务，待 Slint 2.0 / zbus 6 升级时重审。

### 文档

- 更新第三方许可证通知中的依赖版本与非 Linux 依赖说明。

## [0.18.0] - 2026-12-28

### 新增

- **SFTP 目录递归上传/下载**：本地路径可填文件或目录，上传目录时递归创建远端目录并传输全部文件；下载选中远端目录时递归创建本地目录并传输；进度按整棵目录树的总字节聚合，取消在分块处生效。下载的本地路径按目录语义处理。
- **SFTP 传输队列**：上传/下载改为入队（`queue::enqueue_*` + worker `Kick`/`process_queue` 串行消费）；新增 `Msg::SftpJobs`、`SftpState.jobs` 与页面底部传输面板，显示任务名、状态、进度，支持逐任务取消与清空已完成；忙碌时仍可继续排队。
- 新增 `Queued` / `Transfers` / `Local path must be a directory` 六语言文案。

### 变更

- `SftpUpdate` 之外新增独立 `SftpJobs` 消息，避免队列快照覆盖文件浏览状态；传输任务携带启用的 HostConfig 与远端目录，避免排队期间切换目录导致目标漂移。
- worker 的 `Upload` / `Download` 命令改为 `Kick`；传输阶段使用每任务 `AtomicBool` 取消标志，移除全局取消标志。

### 修复

- 无新增独立修复；SFTP 首版的单文件/串行限制按计划补齐（并发仍为串行，已在 README 限制表注明）。

### 文档

- 更新 README、[SSH 设计](docs/design/ssh-client.md)、[架构](docs/architecture.md) 与第三方许可证通知的版本说明。

## [0.17.0] - 2026-12-28

### 新增

- **SSH 隧道页**：顶栏第七个「隧道」页签，规则按 SSH 主机保存到 `~/.config/docker-panel/tunnels.json`（0600，schema_version 1）；规则列表显示类型、绑定、目标、运行状态与最近错误。
- **三种转发**：支持 local（`-L`）、remote（`-R`）与 dynamic SOCKS5（`-D`）；表单填写绑定主机/端口、目标主机/端口与自动启动；点击规则行回填表单实现编辑，支持新建/保存/删除/启动/停止。
- **独立 ssh -N 进程**：每条规则独立 `ssh -N -F <generated> -o ExitOnForwardFailure=yes -L/-R/-D ...` 进程，复用 SSH 档案、askpass 与主机密钥确认；退出监控线程回传退出码与 stderr 最后一行；打开主机隧道页时自动启动 `auto_start` 规则。

### 变更

- `config.json` 的 `view` 允许 `6`（隧道），校验范围扩为 `0..=6`。
- 新增 20 条隧道六语言文案；主区域、页签、快捷拦截与配置恢复同步支持隧道页。
- 隧道 worker 拆分为 `worker`（规则/状态）与 `process`（进程生命周期），满足单文件正文 ≤300 行。
- 已知取舍：每条规则独立进程、不共享 ControlMaster；密码认证未命中主机缓存时每条规则会询问一次；X11 转发继续禁止；远端绑定是否允许非回环地址取决于远端 sshd 的 `GatewayPorts`。

### 文档

- 更新 README（隧道页、转发限制）、[SSH 设计](docs/design/ssh-client.md)、[架构](docs/architecture.md)、[配置手册](docs/configuration.md)。

## [0.16.0] - 2026-12-28

### 新增

- **SFTP 文件页**：顶栏第六个「文件」页签，系统 `ssh -F <generated> -s <target> sftp` + `russh-sftp 4.0`；复用连接档案、ProxyJump、askpass 与主机密钥确认；远端需启用 sshd 的 sftp 子系统。
- **远端目录浏览**：名称/大小/修改时间/权限表格，路径栏可输入跳转，支持上级、刷新、显示隐藏文件；单击选中、`Open` 进入目录；本机主机显示未连接空态。
- **文件操作**：单文件上传（本地路径 → 当前远端目录）、下载（选中文件 → 本地路径，自动创建目录）、新建文件夹、重命名、两次点击确认删除、chmod（八进制 644/755 等）；后台 worker 串行执行，显示进度条与取消。
- **`Msg::Sftp` / `SftpState`**：新增 SFTP 状态快照与文件行模型，consumer 统一灌入 UI；连接/操作错误显示在状态行；切换 SSH 主机自动重建连接。

### 变更

- `config.json` 的 `view` 允许 `5`（SFTP 文件），校验范围扩为 `0..=5`。
- 新增依赖：`russh-sftp 4.0`（Apache-2.0）、`dashmap`、`serde_bytes`、`jiff` 等；tokio 增加 `process` / `io-util` / `fs` 特性；已同步 `Cargo.lock` 与第三方许可证通知。
- 新增 31 条 SFTP 六语言文案；主区域、视图页签、快捷键拦截（`view >= 4`）与配置恢复同步支持文件页。
- 当前 SFTP 范围：单文件传输、串行执行，不递归目录（本地/远端目录递归与独立传输队列在后续版本补齐）。

### 修复

- SFTP worker 自建 current-thread Tokio runtime 后直接用 `tokio::process::Command` 启动 ssh 会因缺少 reactor 上下文 panic；已用 `rt.enter()` 包住 spawn，真机 E2E 复测通过。

### 文档

- 更新 README（SFTP 文件页与范围/限制）、[SSH 设计](docs/design/ssh-client.md)、[架构](docs/architecture.md)、[配置手册](docs/configuration.md) 与第三方许可证通知。

## [0.15.0] - 2026-12-28

### 新增

- **SSH 终端工作区**：顶栏新增第五个「终端」页签，选中 SSH 主机后通过 `portable-pty` + 系统 `ssh -tt` 打开交互式 shell；复用连接档案的 ssh config、ProxyJump、私钥/证书、askpass 密码/口令/2FA 与主机密钥确认。本机主机显示终端空态。
- **终端仿真**：`vte` 解析 ANSI/VT，支持 UTF-8 与宽字符、16/256 色与真彩色、粗体/斜体/下划线/反显/删除线、光标、滚动区、备用屏、OSC 标题、bracketed paste 与 2000 行回滚；渲染采用 `ab_glyph` + `fontdb` 等宽字形缓存输出 RGBA 帧，输出按约 16ms 合并。
- **多会话标签**：标签条支持新建标签、切换与关闭；切换标签保留各自屏幕内容，切换 Docker 主机保留已开会话并在回到原主机时自动激活已有会话；会话退出/断开后自动关闭标签并显示状态。
- **工具栏与快捷键**：复制当前屏、粘贴、清屏、字号 A−/A+、关闭；`Ctrl+Shift+C/V` 复制/粘贴、`Ctrl+Shift+T` 新标签、`Ctrl+Shift+L` 清屏，`Shift+PageUp/PageDown` 翻阅回滚。
- **终端自适配**：视口尺寸变化实时同步 PTY 列/行；字号变化重建渲染器并同步 PTY；输出不会逐字节刷新 UI。

### 变更

- `config.json` 的 `view` 允许 `4`（SSH 终端）持久化，校验范围由 `0..=3` 扩为 `0..=4`。
- 新增依赖：`portable-pty 0.9`、`vte 0.15`、`ab_glyph 0.2`、`fontdb 0.24`、`unicode-width 0.2`（已写入 Cargo.lock 与许可证通知）。
- 终端视图新增多语言文案（Terminal / SSH terminal / Starting… / Session ended / Terminal closed / New tab / Paste / Clear 等）。

### 修复

- 等宽字体不再只查 `fontdb` 的 `Family::Monospace`（部分系统解析到不存在的 FreeMono 导致终端无法启动），改为按 Noto Sans Mono CJK SC / Noto Sans Mono / JetBrains Mono / DejaVu Sans Mono 等显式回退，并支持 TTC 的 face index。
- 清理六份 `.po` 中历史重复的 `Host key not trusted` 条目，`msgfmt -c` 全部通过。

### 文档

- 更新 README（SSH 终端能力、快捷键、环境要求与限制）、[SSH 设计](docs/design/ssh-client.md)、[架构](docs/architecture.md)、[配置手册](docs/configuration.md)。

## [0.14.0] - 2026-12-27

### 新增

- **SSH 连接编辑弹窗重做**：改为「导入 / 连接 / 认证 / 高级」四页。导入页只列 `~/.ssh/config` 的具体别名并显示解析后的目标与跳板；连接页支持名称、目标、User、Port、ProxyJump；认证页支持多私钥（每行一把）、证书、认证方式（自动 / Agent / 密钥 / 密码 / 键盘交互）；高级页支持远程 Docker socket、连接超时（1–60s）和额外 `ssh_config` 指令。
- **SSH 档案 v2**：`hosts.json` 升至 `schema_version: 2`，新增 `user`、可选 `port`（省略即继承 ssh config）、`identity_files`、`certificate_files`、`proxy_jump`、`extra_options`、`auth`；旧版单 `identity_file` 与 `port: 22` 自动迁移，旧配置仍可读取。
- **应用内交互认证（askpass）**：通过 broker + 辅助进程模式支持密码、私钥口令、keyboard-interactive / 2FA；在应用内弹窗输入，默认只在本次会话内存中保留，连接成功后才提交主机缓存（失败/取消丢弃，输错可重试）；后台探测不弹窗，候选行显示「需要认证」并允许直接「添加并连接」。
- **主机密钥确认与变更替换**：首次连接在应用内展示 SHA256 指纹，确认后写入生效 known_hosts；连接时对已知主机重新核对，密钥变更时展示当前/新指纹并阻止连接，只有用户明确「替换密钥并连接」才用 `ssh-keygen -R` 后追加新密钥。
- **测试连接走完整链路**：不再使用非交互预检，密码 / 口令 / 2FA / 主机密钥确认都可在测试连接时交互；失败仍按 ①-⑤ 诊断链归因（粗略匹配认证、docker CLI、socket 等）。
- **SSH 传输补丁**：vendor `openssh` 允许关闭硬编码 `BatchMode=yes` 并向初始 `ssh` 进程注入 askpass 环境；bollard 透传 `envs` / `batch_mode`；Docker-over-SSH 连接通过 per-host `ssh -F` 片段（0600，`~/.cache/docker-panel/ssh/`）使用档案覆盖项，不改写 `~/.ssh/config`。

### 变更

- **移除 0.13.3 的启发式自动发现**：不再按 `~/.ssh/<IP>_*` 私钥文件名、known_hosts 明文 IP、默认 root、同 host key 复用私钥来猜主机；候选只来自 `~/.ssh/config` 的别名，known_hosts 仅用于主机密钥校验。弹窗标题只统计 `~/.ssh/config` 主机数。
- 删除 `src/hosts/discovery.rs` 及其测试；`ssh_config` 解析器精简为只收集别名。

### 文档

- 新增 [SSH 全能力设计（配置 / 认证 / 终端 / SFTP / 隧道）](docs/design/ssh-client.md)；更新 [主机添加/管理交互设计](docs/design/host-onboarding.md)、[架构](docs/architecture.md)、[配置手册](docs/configuration.md) 与 README；同步六种语言的新增界面文案。

## [0.13.3] - 2026-12-27

### 新增

- **添加主机自动发现 ssh config 之外的主机**：除 `~/.ssh/config` 的具体别名外，还会从 `~/.ssh/<IP>_*` 私钥文件和生效 `UserKnownHostsFile`（未配置时为 `~/.ssh/known_hosts`）里的明文 IPv4 主机（22 端口）发现候选。匹配 `<IP>_*` 的私钥自动用于预检，并在添加时写入 `hosts.json`；同一 host key 的其它地址（例如 ZeroTier 地址）复用该私钥；已被 config 同 `(host, user)` 覆盖或别名本身就是该 IP 的主机不重复列出。这类主机默认按 `root` 探测，点击候选行可改成 `user@IP` 并调整私钥后保存。

## [0.13.2] - 2026-12-26

### 修复

- **添加主机候选行显示解析后的目标**：候选行探测完成后，次行摘要以解析后的 `user@IP:端口` 开头，再接 Docker 版本/容器数或失败原因（就绪 / 失败 / 已添加都保留）；别名仍是标题，多个别名指向同一台机器时也能一眼分辨。

## [0.13.1] - 2026-12-26

### 修复

- **添加主机候选探测全部失败**：SSH 预检把 `docker info --format` 的 `|` 分隔模板未加引号就作为远端命令参数传给 `ssh`，远端 shell 把竖线当管道执行后面的模板片段，每条候选都以退出码 127 失败。现在按远端 shell 规则给格式串加单引号，探测恢复正常，候选行重新显示 Docker 版本与容器数。

## [0.13.0] - 2026-12-23

### 新增

- **添加主机弹窗支持从 `~/.ssh/config` 一键选择**：打开「添加主机」时列出配置里的具体 Host 别名（展开 `Include`，跳过通配 / 否定模式），点一行即回填名称与 SSH 目标；手动填写区默认折叠，ssh config 覆盖不到时才展开。
- **SSH 目标支持直接粘贴**：`ssh user@host -p 2222`、`user@host:2222`、`ssh://user@host:2222` 都会归一成目标 + 端口 + 私钥；名称为空时自动从目标生成。
- **候选主机自动探测**：打开弹窗后按并发 2 自动执行 `ssh -G` 解析与 SSH 预检，每行显示目标、Docker 版本与容器数，或失败阶段（不可达 / 认证 / 主机密钥 / 缺 docker CLI / socket / 权限）。
- **一键「添加并连接」**：添加后先建连，成功才切换到该主机并加载工作区；失败时保留当前主机、弹窗不关，可直接重试。已添加的别名显示为「打开」。
- **主机行「···」管理菜单**：切换到此主机 / 重新检测连接 / 编辑 / 移除（本机不可移除，移除前走确认弹窗）；主机行的编辑入口从孤立齿轮收敛到这个菜单。
- **候选探测缓存与刷新**：60s 内重复打开添加主机弹窗直接复用上次探测结果（`~/.ssh/config` 修改后按 mtime 自动失效），标题行新增刷新按钮可强制重读配置并重新探测。
- **主机连接分步诊断**：测试连接先做系统 ssh 预检，弹窗按 ①SSH可达 ②认证 ③远端 docker CLI ④socket ⑤应用连接 显示卡在哪一步，失败时给出对应归因。

### 变更

- **底栏精简为纯状态栏**：只保留连接状态与 Docker 版本，去掉容器 / 镜像 / 网络 / 卷计数、CPU / 内存 / 磁盘 / 镜像大小合计与右侧重复汇总文本（这些信息在筛选栏、视图 Tab、概览带与各列表里已有）；`UiState` 同步删除只服务底栏的 5 个字段与 consumer 的无条件写入。
- **主机栏细节**：SSH 主机版本未知时副标题回退显示 SSH 目标；行操作「···」只在悬停或活动主机时出现。
- **自定义远端 socket 对主连接生效**：仓库内置 bollard 0.22 的小补丁（`SshOptions::with_remote_command`），rootless / 非默认 socket 会以 `env DOCKER_HOST=unix://… docker system dial-stdio` 建立主连接，不再只影响磁盘采样。

### 修复

- 添加主机时拦截重复目标，避免同一台机器在主机栏出现两行。

## [0.12.3] - 2026-12-21

### 变更

- **依赖升级**：tokio 1.54.1 → 1.54.2（rt 栈 panic 修复：join waker / LocalSet waker / current_thread park 等多个 panic safety 问题）。

## [0.12.2] - 2026-12-20

### 新增

- **清理弹窗 6 参数扩展**：从 4 项升到 6 项，新增「未使用镜像（安全版）」和「同名镜像只保留最新」，默认勾中；Unused Images 不走 Docker `image prune -a`（它只看 Config.Image 名字不看 ImageId digest，会误删 `redis:7-alpine` / ImageId=`sha256:xxx(redis:7.4-alpine)` 这种情况），改为先收所有容器 image_id 再过滤逐个 rmi；Keep Latest 对每个镜像名跑 `tag_cleanup_indices`，保留 latest + 最高 semver 其余逐个删。
- **镜像 / 容器 / 网络 / 列表批量删除**：sub-bar Select 按钮原来只在容器视图可见（`if root.view == 0` 门控），移除后四视图全可见；多选 → 底部红条「确认删除 N 个」→ 统一 ConfirmDialog。
- **CleanItem / ImageRowView 对齐修复**：所有子元素显式 `vertical-stretch:0`，让 HorizontalLayout `cross-axis-alignment:center` 按各自中心对齐，多行 desc 时 checkbox 不再飘在 label 错线。
- **清理弹窗实时计数**：`state.cleanup_counts()` 从 4 元组升到 6 元组，回填未使用镜像数和同名需要瘦身高数。

### 变更

- **依赖升级**：serde 1.0.229 → 1.0.230（被 crates.io yanked），curve25519-dalek 5.0.0 → 5.1.0（AVX-512 标量乘漏洞）。

### 修复

- **cargo-deny 门禁全红**：9 个上游传递依赖 advisories（chrono / ttf-parser / zbus 生态 / wikilinks / url 栈溢出）在 deny.toml [advisories].ignore 登记理由（全是 slint / zbus / winit 大版本锁死，下次主版本升级重审）。
## [0.11.0] - 2026-12-17

### 新增

- **多主机管理（本机 + SSH 远程）**：左侧新增固定宽度主机栏（MACHINES），把「当前在看哪台机器」做成作用域开关——主机行显示状态点（本地 / 已连接 / 连接中 / 失败）、名称、守护进程版本或错误摘要与 `运行中/总数`，本机固定首行且不可删除；窗口窄于 880px 时收成 52px 图标轨。点行即切换作用域，列表 / 抽屉 / 统计 / 事件流全部指向活动主机，切换过程中旧主机的后台结果按代际丢弃，不会串到新主机。行尾齿轮进入编辑，栏底「+ 添加主机」打开新增弹窗（名称 / SSH 目标 / 端口 / 远程 socket / 私钥），弹窗内可直接「测试连接」而无需先保存。
- **主机清单 `hosts.json`**：多主机配置持久化到 `~/.config/docker-panel/hosts.json`（同目录原子写、文件 0600 / 目录 0700），**不含任何口令或密钥内容**，只记录目标、端口与私钥路径；单条非法只丢弃该条，整份损坏回落「只有本机」。不需要设置 `DOCKER_HOST` 或任何环境变量。
- **主机级后台任务**：非活动主机由 30s 一轮的低频 `info` 探测维持状态与计数（并发上限 2），任何一台失败只更新自己的状态；SSH 磁盘占用采样同样走远端 `docker system dial-stdio`，失败时只有磁盘列显示「—」。

### 变更

- **SSH 连接方式从环境变量改为界面配置**：`DOCKER_HOST=ssh://user@host` 由主机栏取代，`DOCKER_HOST` 只保留「改本机 socket 路径」这一窄用途；bollard 升级到 0.22（ssh 传输），严格校验 `known_hosts`、仅支持密钥 / ssh-agent 认证，不做密码输入。deb 包补 `Recommends: openssh-client`。
- **主机能力按职责拆分**：新增 `hosts/{config,registry,connect,store}` 与 `host_switch/{mod,form,probe}`，注册表、建连、持久化与切换编排各自独立；架构 / 配置 / 排障 / 路线图 / SECURITY / CONTRIBUTING / wiki 同步更新。

### 修复

- **崩溃后「点图标没反应」**：`kill -9` / 断电时 `Drop` 没跑到，`/run/user/<uid>/docker-panel-<uid>.sock` 会留下一个没有监听者的死 socket。旧实现在 bind 撞到 `AddrInUse` 时只换下一个候选路径，于是新实例悄悄退到 `/tmp`，第二个实例的 raise 仍发给主路径 → 连的是死 socket（`ECONNREFUSED`），窗口永远提不到前台，而且死 socket 一直留在主路径上。现在改为「先探活、再回收」：只在已持有权威抽象锁后碰文件 socket，删之前必须 `connect` 一次，连得上（真有监听者：另一个 netns / 共享 /tmp 的容器 / 未升级的旧版本）绝不删，只有连不上才当残留回收；正常退出仍由 `Drop` 删除，多开防护语义不变。`--status` 同时探活主路径与回落路径，不会因主路径残留下错判。

## [0.10.1] - 2026-12-15

### 修复

- **自动更新卡在「正在安装更新…」**：发布资产 `checksums.txt.sig` 是裸 64 字节 Ed25519 签名，受管布局安装时却被当作 UTF-8 文本读取，首字节就报 `invalid utf-8 sequence of 1 bytes from index 0`。现在安装端按字节读取，同时接受裸签名与 base64；发布端统一以 base64 文本上传 `checksums.txt.sig`，让仍停留在 0.10.0（只认 base64 文本）的客户端也能升级到本版本。用户副本仍以 base64 落盘，兼容旧启动器验签。

## [0.10.0] - 2026-12-15

### 新增

- **SSH 远程 Docker 连接**：`DOCKER_HOST=ssh://user@host` 可通过免密 SSH 管理远端 Docker（bollard 原生 ssh 传输，无需本机暴露 daemon 端口）；可选 `DOCKER_SSH_KEY` 指定私钥。`/system/df` 的卷/容器磁盘采样在远程模式下走系统 `ssh` + 远端 `curl`。`tcp://` / `http://` 明文远控明确拒绝，不静默回退本机 socket。

### 修复

- **旧用户级桌面入口升级后失效**：从用户级安装迁移到 deb / 启动器布局后，`~/.local/bin/docker-panel` 可能已不存在，桌面入口永久指向空路径且应用自愈无法触发。安装期用 `postinst` 补一个指向系统启动器的稳定软链（已存在的普通文件 / 有效软链一律不动），启动时也做一次自愈；独立二进制副本改为「先建 `.previous` 硬链接再原子 rename」，消除两次 rename 之间安装路径不存在的窗口。

## [0.9.4] - 2026-12-01

### 修复

- **自动更新误报「已安装，重启生效」**：`already_installed` 判定改为仅在 deb 启动器管理的布局（deb 种子 / 用户副本版本目录）成立——独立副本（如 `~/.local/bin/docker-panel`）的重启回到自身，dpkg 里装了什么与重启结果无关；此前该场景被全局 dpkg 状态误判，更新弹窗永远停在「Version X is already installed, restart to apply」并拒绝重装，用户侧表现为「自动更新更新不了」。修复后独立副本正常进入下载与同目录自替换路径，受管布局行为不变。

## [0.9.3] - 2026-11-30

### 新增

- **响应式多形态界面**：新增集中断点 global `ui/layout.slint`（7 档宽度 + 短窗口高度档），顶栏/筛选栏/底栏/台账列/抽屉/弹窗按窗口宽度切换内容形态；窗口最小尺寸降到 400×300，可缩到桌面插件态（顶栏仅 logo+状态点、底栏仅状态+N/N、台账仅点+名称+CPU/内存值）；列显隐由父级统一下发保证表头与行同 x。十档位截图验收通过。

### 变更

- **项目结构清理**：`install.rs` 按职责拆分、测试迁出到独立模块、清理死代码，模块边界更清晰、单文件职责更聚焦。
- **响应式断点语义化**：窗口形态判定集中到 `ui/layout.slint` 的语义化档位，各区只读断点 global，避免散落的硬编码宽度判断。
- **文档口径统一**：模块地图、发版规范与架构文档同步到当前实现口径，减少文档与代码的漂移。

## [0.9.2] - 2026-11-29

### 新增

- **四个表格视图共用的骨架屏**：新增 `TableSkeleton` 组件（表头条 + 10 行横条，按台账 / 镜像 / 网络 / 卷四种列结构切换），列宽取自 `ListCols` / `LedgerCols` 契约并与真实表格对齐；加载态与表格形态连续，不再出现「加载中是卡片、加载完突然变表格」的断层。

### 变更

- **图标路径统一收敛到 `IconPaths` 常量表**：抽取全局图标路径表 `ui/icon-paths.slint`，把散落在空态、导航、列表、弹窗、底栏、顶栏、菜单、分组带等组件中的重复内联 `path` 字面量等值替换；随后把剩余内联图标路径一并收敛，图标定义从此只有一处，后续调整只需改常量表。
- **台账行高收敛到 `LedgerCols.row_h` 令牌**：行高统一由 `LedgerCols` 契约下发，台账行、分组带与表头共用同一组行高常量，避免各处硬编码不一致导致错位。
- **提亮次级文本对比度并统一主题令牌**：深色主题下 `ink_3` / `ink_4` 次级文字提亮、选中行与 hover 拉开两级对比（选中行另有左侧色轨做冗余标识）；新增 `primary_btn_bg` / `primary_btn_ink` / `fs_2xl` 令牌，去掉散落的硬编码颜色。
- **内部与工程流程**：CI 补供应链安全（cargo-deny 许可证门禁）与版本一致性门禁；新增演进与美化空间评估报告；模块地图登记 `icon-paths.slint` 与 `LedgerCols` 行高令牌；统一版本与发版口径、更新周期注释（1h 节流 / 30min 轮询）。

### 修复

- **列表与拉取热路径性能**：镜像引用计数由「每个镜像遍历一次容器列表」（O(镜像×容器)）改为一次遍历建表（O(容器)），语义等价；容器 / 镜像 / 网络 / 卷的搜索关键词在行构建循环外只小写化一次、镜像与网络卷的名称列排序键预计算（Schwartzian transform），消除逐行 / 逐次比较的重复字符串分配；镜像拉取进度按 100ms 节流投递并补齐最终完成态，不再让弹窗状态位高频刷新；搜索词高频变更不再逐按键同步落盘（退出时统一保存）。
- **配置回落与 i18n 复数单测**：配置加载拆出纯函数 `from_value`，缺字段 / 类型不符 / 越界一律字段级回落默认值；补齐 15 字段的保存→加载往返、损坏 JSON 回落、缺文件与七语言复数下标边界单测。

## [0.9.1] - 2026-11-26

### 修复

- **升级 sha2 0.11 / ed25519-dalek 3 / base64 0.23 等 6 项依赖**：应用与验签启动器同步升级并适配新 API；SHA-256 摘要改为逐字节格式化为小写十六进制字符串，兼容新版摘要类型不再支持旧 `{:x}` 格式化的变化。验签与哈希口径保持不变——更新包校验和、清单 Ed25519 签名的行为与升级前完全一致（PR #4）。

## [0.9.0] - 2026-11-26

### 新增

- **界面本地化扩到七语言**：简体中文之外，新增西班牙语、法语、德语、俄语、欧洲葡语五份 gettext 翻译文件（共 5 个 `.po`，随二进制编译期嵌入）；运行时按 `LC_ALL` → `LC_MESSAGES` → `LANG` 检测并归一化 locale，未支持语言与缺失译文统一回落英文源串。
- **Wiki 六页规范源落地**：仓库 `wiki/` 新增 Home / Installation / Usage / FAQ / Changelog / Contributing 六页，采用双站相对链接，作为 GitHub 与 Gitee 两站 Wiki 的唯一编辑源；README 增加对应入口。
- **依赖更新与代码归属配置**：新增 `.github/dependabot.yml`，Cargo 与 GitHub Actions 依赖按周合并更新 PR；新增 `.github/CODEOWNERS` 指定维护者审阅全部改动。

### 变更

- **签名 tag 与发版文档对齐**：`docs/git-flow.md` / `CONTRIBUTING.md` 明确新版本 tag 必须 annotated + SSH 签名（`git tag -s X.Y.Z`，`git tag -v` 验到 Good signature），历史 tag 一律不改写、不重签；`scripts/check-release-guards.sh` 增加对应配置检查。
- **安全策略修正更新签名说明**：`SECURITY.md` 按实际实现改写——`version.json` 与 `checksums.txt` 均有 Ed25519 detached 签名、公钥清单在 `packaging/release-signing.pub`，更新链 SHA-256 双来源交叉核对、私钥不进 CI；删除「更新包没有代码签名」的过时表述。
- **升级 `actions/checkout` 5 → 7**：quality / license / release 三条流水线的 action 版本统一升级（PR #3）。
- **清理本地化文档中的语言禁止与声明描述**：README、`docs/translations.md`、`wiki/` 与源码注释只保留七语言支持与回落规则的事实说明。

### 修复

- **README 补充 Star 引导**：在快速上手后加入 GitHub / Gitee 双站 Star 入口，README 与 Wiki 的七语言说明同步为最终口径。

## [0.8.3] - 2026-11-17

### 修复

- **操作提示不再挤进底部状态栏**：底栏状态位此前是操作的公共出口，`cleanup` 的逐项结果
  直接灌进去——两行长文本把 40px 底栏撑高、挤掉右侧汇总字段。现在底栏**只报稳定状态**
  （按连接状态显示「就绪 / 已断开」），`UiState.status_text` 整条删除，反馈按归属分流：
  失败原因 / 复制确认 / 更新通知走右下角**浮层提示**（`ToastLayer`，绝对定位、不参与布局，
  2.5s 自动消失）；拉取进度与失败留在拉取弹窗的 `pull_status`；清理逐项结果改为清理弹窗的
  **结果视图**（弹窗保持打开、提交按钮在清理期间禁用并显示「清理中…」）；操作**成功不再提示**
  （行状态由 `/events` 刷新即时可见）。`DrainResult` 的载荷相应拆成
  `toast_text` / `pull_status` / `cleanup_result` 三个字段。
- **更新弹窗的说明区只显示 8 行、尾部被裁**：Body 的 `VerticalLayout` 写了 `alignment: start`，
  多余空间全留在末尾，说明区的 `ScrollView` 只拿到 `min-height`（130px ≈ 8 行）→ 长说明尾部
  不可见、下方大片空白、也没有滚动条。去掉 alignment，配合文本自然高度与 `content_height`
  回填，说明区现在按实际空间撑满并可滚动；顺带补上「立即检查」的译文。

## [0.8.2] - 2026-11-17

### 修复

- **多开堵掉三处漏口**：抽象锁名从「锁文件路径的哈希」改为**按用户全局唯一**的
  `docker-panel-lock-<uid>`——此前 `/run/user/<uid>` 不可用时锁目录退到 `temp_dir()`，
  而 `TMPDIR` 逐进程不同，算出的抽象名也就不同，同一用户能反复开；现在名字与任何路径无关。
  文件 socket 不再参与互斥判定（它只做窗口前置 IPC，拿不到也不会放行第二个实例），
  抽象锁绑定失败（非 `AddrInUse`，例如 fd 耗尽）一律 `exit(1)` 而不再「提示后继续」。
  路径派生名保留，用于和 0.8.1 及更早的实例互斥。
- **`auto_restart` 开关此前只被持久化、从不读取**：关掉「安装后自动重启」照样重启。现在
  `install_and_report` 真正按该开关决定是否重启。
- **「已安装，重启生效」提示会残留**：重启之后 `already_installed` 仍为真，弹窗继续挂着一条
  早已生效的提示。现在只有「dpkg 已装版本 ≥ 清单版本**且比当前运行的版本新**」才算待重启。

### 变更

- **自动检查节流 24h → 1h，轮询 6h → 30min**：0.7.18 发布时本机刚检查过 40 分钟，
  被 24h 冷却直接挡到第二天。清单只有 541 字节，1h 一次的代价可以忽略。
- **已下载的更新包直接复用**：缓存里同名文件 SHA-256 与清单一致时跳过下载
  （不再每个新进程都重下 5.5MB）。

## [0.8.1] - 2026-11-17

### 修复

- **自替换后重启会跑回旧版本**：旧 exe 被改名成 `<exe>.previous` 后，`/proc/self/exe` 指向的是那份备份，
  重启直接 exec 它就等于把旧版本重新拉起来（文件是新的、跑的是旧的）。现在重启一律指向正式安装路径。
- **启动自愈**：如果进程确实是从 `.previous` 旧副本跑起来的，启动时自动切到正式路径再退出，
  不用手动重启第二次。

## [0.8.0] - 2026-11-17

### 新增

- **deb 安装也能静默升级：`/usr/bin/docker-panel` 变成验签启动器，运行体挪到用户目录**。此前只有装在 `~/.local/bin` 的用户能免授权升级，deb（`/usr/bin`）用户每次升级都要 `pkexec` 弹一次授权。现在：① deb 里的 `/usr/bin/docker-panel` 是**启动器**（root 所有、非 setuid、无 capabilities），真正的运行体放在 `/usr/lib/docker-panel/seed/`；② 更新落到 `~/.local/opt/docker-panel/versions/<version>/`（运行体 + `version` + `checksums.txt` + `checksums.txt.sig`），再原子替换 `current` 软链；③ 启动器在「用户副本」与「deb 种子」之间挑**版本更高且通过校验**的那份 `execveat` 起来——用户副本必须验签（`checksums.txt` 签名 + 运行体 SHA-256），种子按 dpkg 的 root 属主信任（它的签名要到发布前才生成，打不进 deb）。任何一步不过都回落到种子，不会跑半个新版本。
- **`packaging/release-signing.pub`：公钥清单成为唯一信任锚**（base64 行、支持轮换），应用（`src/signature.rs`）与启动器（`launcher/`）编译期读同一个文件，不再各存一份十六进制常量。

### 安全

- **签名私钥不再进入 CI：流水线只产草稿，签名与发布由维护者离线完成**。0.7.19 把私钥放进
  GitHub Actions secret，等于把「谁能发布更新」交给 CI 供应链——构建机、依赖、Action 任何一环
  被攻破都能签出**能通过客户端校验**的更新包。现在：CI 只构建草稿 Release（8 个构建产物）并
  校验齐全，然后停下（草稿对用户不可见）；维护者在本机跑 `scripts/sign-release.sh <version>`
  离线签名 `version.json` 与 `checksums.txt`、补传两个 `.sig`、才 `draft=false` 发布并同步
  `master` 的清单。CI 被攻破最多改草稿，签不出能过校验的清单。
- **内置公钥改为可轮换列表**（`src/signature.rs` 的 `MANIFEST_PUBLIC_KEYS_HEX`）：验签逐个尝试，
  任一通过即接受，因此换钥不必先发过渡版本；坏条目跳过而不拖垮整条链（单测覆盖）。
- **`checksums.txt` 也签名**（`checksums.txt.sig`）：手工下载 deb 的用户可以不信任 HTTPS，
  用 `openssl pkeyutl -verify` 直接复核校验和清单。

### 新增

- `scripts/sign-release.sh`：离线签名 → 补传 → 发布 → 同步 `master` 清单 → 刷 jsDelivr。
- `scripts/verify-release.sh`：独立复核（签名、哈希、资产数量），只需公钥。
- `scripts/check-release-guards.sh`：新增护栏——`release.yml` 里不得出现私钥或签名动作，
  发布动作只允许出现在签名脚本里。

## [0.7.19] - 2026-11-17

### 新增

- **自动更新改走「用户级自替换 + 签名清单」，装好之后升级不再需要授权**：0.7.18 及之前以 `pkexec dpkg -i` 安装 deb，polkit 默认每次都要求授权，等于「每个小版本弹一次框」。现在：① 可执行文件所在目录可写时（推荐装在 `~/.local/bin`）由 App 自己完成更新——`version.json.sig` Ed25519 验签 → 复核 SHA-256 → 同目录临时文件 `rename` **原子自替换**，旧二进制留一份 `<exe>.previous` 供手工回滚，**全程零 root、零授权**；② 发布流水线用私钥给 `version.json` 签名并随 Release 发布 `version.json.sig`（公钥内置在 `src/signature.rs`，私钥只存在 CI secret `UPDATE_SIGNING_KEY` 与维护者本机，签名前核对「私钥派生公钥 == 内置公钥」，签错钥匙直接发版失败）；③ 系统级 deb 安装（`/usr/bin` 不可写）仍需 `pkexec dpkg -i`，每次升级一次授权——这是写系统目录的权限边界，不做任何绕过。更新缓存按版本单目录、装完删除，**只保留最新版本**。
- **`scripts/sign-manifest.sh`**：本机应急签名工具（与 CI 同一套 openssl 参数），会先核对公钥指纹与 `src/signature.rs` 一致再签，签完立刻回验。

### 性能

- **给 CPU% / 内存加显示死区，空闲重绘大幅下降**：`StatsBatch` 写模型前先过死区——CPU% 变化不足 0.5pp、内存变化不足 `min(用量 2%, 配额 1%)` 就保留旧显示值（`src/ui_rows/containers.rs` 的 `hyst_cpu` / `hyst_mem`，在 `src/ui_update.rs` 应用）。行数据不变 → 差量同步跳过 → 该轮不产生脏区、不产帧，而 Slint 软件渲染器是按行标脏整条重画的。同一二进制交替 A/B（各 60s，`/proc/<pid>/task/<pid>/schedstat` 量 UI 主线程）：**旧 0.206% / 0.197% → 新 0.086% / 0.076%**（≈ −58%）。⚠️ 旧值为 0 时必须直接落值——首版按配额算死区把「13MB 用量 / 8G 配额」的小容器钉在 `0B`，已修并复测。代价是数字比真实值钝半个显示单位（肉眼不可辨），排序键与抽屉共用同一显示值、口径一致。
- **stats 采样仍为 6s 整批投递（评估过更快周期与拆片，实测成本不可接受，已回退）**：把周期压到 2s、以及把一轮采样拆成多片投递（片间留间隔、每片只让 1/N 的行变脏）都实现并实测过，结论写进 `AGENTS.md` #34 与 `docs/arch/threading.md` §5 保留备查——**每次 apply 有约 6ms 固定重绘成本**（软件渲染器按行标脏 + 布局），所以周期减半约使成本翻倍（实测 6s 单批 **0.19%** → 2s 单批 **0.52%**），拆 8 片则接近乘 8（**2.3%**），而拆片**只摊平重绘节奏、不提高单行数据新鲜度**。因此最终保持 6s 单批 + `STATS_STALE_ROUNDS = 3`（6s × 3 = 18s）不变；要更快的数据新鲜度只能牺牲 CPU，属产品取舍。

### 修复

- **已经装好的版本不再反复下载、反复弹授权**：清单版本 ≤ dpkg 记录的已装版本时，只提示「版本 X 已安装，重启后生效」并把顶栏徽标转为待重启，不再进入下载/安装路径（此前每个新进程都可能重新下载 5.5MB 的 deb 并再弹一次授权）。
- **更新清单验签失败即拒绝安装（fail closed）**：清单、签名、deb 三者哈希必须闭环一致；缺签名、签名长度不对、公钥不匹配、清单被改写，一律拒绝并给出原因，不再退回「只校验 checksums.txt」的旧路径。

## [0.7.18] - 2026-11-16

### 修复

- **单实例锁改为「抽象 socket + 文件 socket」两道锁，锁文件被外部删除也不再允许多开**：此前互斥完全建立在「锁文件还在」之上——`rm -f` 掉 `/run/user/1000/docker-panel-pt.sock` 后任何新进程都能 bind 成功，2026-11-16 本机因此同时跑出 **8 个**窗口（性能基准脚本每轮删锁文件再起新实例）。现在权威锁是**抽象命名空间 socket**（`@docker-panel-<16hex>`，名字取自锁路径的 FNV-1a 哈希）：不落盘、外部删不掉、进程退出由内核回收；文件 socket 只保留前置请求（raise）与可见性，路径改为按 uid 派生 `/run/user/<uid>/docker-panel-<uid>.sock`（**不再读 `XDG_RUNTIME_DIR`**——桌面与终端启动时该变量可能不同或缺失，两套路径互不冲突同样会多开）。新增 `--status`（退出码 0=在跑 / 1=没跑），与 `--version` / `--help` 一样在拿锁之前处理。
- **事件合并窗口改为双沿（leading + trailing），窗口尾部的事件不再被吞**：原来 400ms 窗口内的后续事件直接 `continue` 丢弃，`start` 之后 400ms 内到达的 `stop` 会被吞掉，列表会一直停在 running 直到下一个事件为止。现在窗口内的事件由 `Debouncer` 记账，事件循环用 `select!` 同时等「新事件」与「窗口到期」，到期补刷一次；首事件仍然立即刷新（动作反馈不变慢）。代价上界是每个突发窗口多一轮刷新（实测一轮约 70ms 墙钟、应用侧 CPU 0–10ms，空闲仍零请求）。
- **发版流水线的「发布」步骤按 release id 定位草稿，而不是按 tag 查**：`GET /releases/tags/{tag}` 对**草稿**返回 404（草稿发布前不按 tag 索引），0.7.17 的发版因此在「发布 Release（draft → published）并自检」这一步失败，草稿与 8 个资产都建好了却没能自动发布，只能手工 `PATCH draft=false`。现在草稿步骤带 `id: release`，资产校验与发布都用 `steps.release.outputs.id`（`/releases/{id}/assets`），发布成功后才改用 `releases/tags/{tag}` 回读断言 `draft=false`。

### 变更

- **UI 节流窗口按批分档**：不含日志的批 8ms 上屏（列表 / 抽屉 / 状态栏），日志混批 120ms，纯日志 250ms。此前统一 120ms，镜像 / 网络 / 卷经常要等满一个窗口才出现（实测「数据已到 → 上屏」在 0.2 / 106 / 120ms 之间跳变），现在降到 1ms 内；日志洪峰防护不变。
- **启动即发首屏请求**：`bootstrap::spawn_initial_load` 从 `MainWindow::new()` 之后移到 `AppState::new()` 之后，让 Docker 冷连接（首个请求 73–99ms）与窗口创建（25–34ms）重叠——它只需要 `tx` 与 tokio handle，消息先进 mpsc 队列由稍后启动的 consumer 线程消费，UI 写入时机不变。首个非空容器行模型的写入从 153–164ms（中位 154ms）降到 30–41ms（中位 33ms）。
- 事件驱动的列表刷新按事件类型收窄：容器启停只拉 `/containers/json`（实测 18.0ms，此前四路并发 77.7ms），镜像的「被引用容器数」改用新容器列表在应用侧本地重算（`Msg::Containers` / `Msg::Images` 处理时回填），网络与卷只在自身事件或全量刷新时拉取；刷新去重的脏标记从 bool 改为 `Kinds` 位掩码，部分刷新与补跑可以共存（`src/ui_state/refresh.rs`）
- **版本号同步口径在全部文档里统一为「四处（含 Cargo.lock）」**：此前 `CONTRIBUTING.md` 的文档同步表、`docs/agents-rules.md` 的 R9 与 packaging 行、`docs/git-flow.md` 的流程注释与「四个位置」表（缺 `Cargo.lock` 行）、`docs/arch/update-manifest.md` §8 仍写「三处/三同步」，与已经核对第四处的 `scripts/check-version.sh` 自相矛盾——漏改 `Cargo.lock` 会让 CI 的 `--locked` 直接失败（0.7.16 就是这么炸的）。

- **修正 12 组文档与实现不一致（含 3 处指向不存在的 API / 路径）**：`AGENTS.md` 把 `slint_build::compile` 写成真实调用的 `compile_with_config` + `with_bundled_translations`、把已不存在的 `detail-log-panel.slint` 改为 `drawer.slint`、M3 色板角色数 `53 → 49`（`material_schemes.slint` 的 `MaterialScheme` 实测 49 个字段）、`update-dialog` 不再声称有开关（三个开关只在设置弹窗）；`docs/arch/threading.md` 的消息表把 `PullDone` / `ActionDone` 改回「不刷新、交给 `/events`」（只有 `CleanupDone` 保留 `refresh_now` 兜底）、`LogStreamEnded` 补「全部流都退出」条件、日志状态提示三态改四态（补「洪峰抽样」）；`docs/agents-rules.md` 三处把不存在的 `ui/components.slint` 改为 `ui/components-*.slint`；`docs/arch/ui-interaction.md` 的 Slint 清单补 `settings-dialog` / `settings-state` 两项（39 → 41）并按实测更新 11 处行数；`docs/architecture.md` 与 README 的「两个开关」口径统一为三个；规则地图 R9 与 `scripts/check-version.sh` 头部注释由「三处同步」改为「四处同步（含 Cargo.lock）」。

## [0.7.17] - 2026-11-16

### 变更

- **日志热路径与首屏冷启动纳入可复现基线**：`src/docker/log_batch.rs` 新增 `bench_log_pipeline`（`--ignored`，正常段 71ns/行、回放段 23ns/行、抽样 0.2ns/行），`docs/arch/threading.md` §5 基线表补该行并记录「首屏 77ms 冷启动属架构边界」的两个被否掉的预热实验（`/_ping` 预热、提前构造客户端）。
- **台账「磁盘」列改为「镜像 + 可写层 + 挂载卷」口径**：此前只显示可写层（`size_rw`），引擎类容器一排 `8K / 4K / 5K`——数字没错但语义是「几乎不占空间」，而真实占用在镜像与卷里（本机 `common-mysql` 可写层 1.87MB、挂载卷 36.4GB）。现在新增 `ContainerInfo.disk_used` = 镜像（按 `image_id` 查 `images[].size`）+ 可写层（30s `/system/df` 的 `SizeRw`）+ 挂载的具名卷，台账显示 / 排序 / 分组带汇总 / 抽屉详情统一用它；底栏合计改为**去重口径**（镜像按 id + 可写层求和 + 卷按卷名），避免共享镜像被重复累加。表头 tooltip 与 `zh_CN` 译文同步说明口径，`docs/arch/list-layout.md` 新增「容器磁盘列」一节记录推导与边界（匿名卷 / bind mount 不计、共享卷按挂载各计一遍）。
- **首屏容器行提前约 42ms（不再等镜像一起返回）**：首屏原来用 `futures::join!` 等四类列表全到齐才一起推送，而 `/images/json`（61 镜像，90–150ms）比 `/containers/json`（约 34ms）慢得多 → 容器行被拖到 181–209ms 才上屏。改为「先拉容器 → 立刻推给 UI → 再并发拉镜像/网络/卷」，容器行 153–172ms（中位 159ms，**−42ms / −21%**），镜像行约 273–292ms。顺带记下一条硬事实：bollard 共享客户端的 keep-alive 连接上请求是串行的，**首屏不要先发慢请求**（把镜像先发出去反而把容器行拖到约 275ms）。
- **镜像列表不再重复拉一次容器列表（每轮刷新少一次请求，首屏快约 15ms）**：`list_images` 为了算「镜像被几个容器引用」，内部又调了一遍 `list_containers(true)`，而刷新与首屏本来就并发拉过 `/containers/json`——实测 `/containers/json` 34ms、`/images/json` 92ms，重复那次把四列表并发整轮从 92ms 级拖到 126ms 级。现拆成 `list_images_raw()` + `attach_container_refs(images, &containers)`，调用方复用同一轮的容器列表；同二进制交替 A/B 5 组，四列表整轮 160.4→145.6ms（中位数，−9%），进程到首屏第一帧 187–208ms→174–196ms。补 3 个单测覆盖 `sha256:` 前缀归一、`name:tag` 兜底与「无引用保持 0」。
- **stats 采样改用 `one_shot`，每轮从 2.03s 降到 2.6–3ms**：非流式 `docker stats` 不带 `one_shot` 时，守护进程要先采一帧 `precpu`、等约 1–2s 再采当前帧才返回——23 个容器并发整轮实测 2.03s，每 6s 白等 2s，数据新鲜度也被拖到 8s。周期采样改为 `one_shot(true)` 后立刻返回单帧，CPU% 改由本地 `stats_prev` 做 6s 窗口差值（精度不变，实测列值 3.5% / 0.4% / 0.1% 均正常）；**只有首屏那一轮**保留双采样，让首帧仍有 `precpu_stats` 兜底。新增 `scripts/bench-idle.py` 与 `docs/arch/threading.md` §5「空闲基线怎么测」，记录本次基线（空闲 CPU 0.20–0.33%、RSS 90s 后稳定 54MB、线程 33–35）。
- **界面预览三张截图按新口径重拍并脱敏**：磁盘列数字变化后旧图（`8K / 4K`）与实现不符，`ledger` / `drawer` / `cleanup` 重新按 `agkit shot` 配方拍摄（1280×720，仅裁标题栏），并把容器名、镜像名、分组名、容器 ID、PID、创建/启动时间、端口与网络名替换为中性示例值（同色底覆盖 + 同字号重绘，非黑条/马赛克）。`images` 图不含磁盘列，未重拍。
- **发布流水线改为「建 draft → 上传资产 → 校验齐全 → 发布」**：仓库开启了 immutable releases，已发布的 Release 拒绝任何补传（`422 Cannot upload assets to an immutable release`），原来的 `draft: false` + `files:` 一步到位写法在下一次发版时必然失败，且失败时 Release 已对外可见、无法补救。现在先以 draft 建好并上传 8 个资产，逐个核对齐全后才 `draft=false`，最后回读 `draft` / `immutable` 状态留痕。
- **新增 `scripts/sync-gitee-release.py`**：Gitee 没有 CI，每次发版都要手工补齐 tag 与 Release；脚本按 GitHub Release 的 name / body / 资产清单幂等同步（本地缓存优先、缺失回 GitHub 直链取），上传后回读核对资产名。两平台是并列的正式发布渠道，不是主从。
- **新增 `scripts/check-release-guards.sh`**：一条命令核对护栏是否还在——工作流的 draft → 发布顺序、发布资产清单、发版文档的双平台与不可变处置、GitHub 侧 immutable 开关与两个 ruleset（配 `GH_TOKEN` 时）。发版前跑一次，避免护栏被悄悄改掉。
- **`docs/git-flow.md` 新增「发布之后：双平台补齐与核对」与「发布产物不可变：出了错怎么办」**：写清手工同步命令、两平台资产核对方法，以及「发了错的版本只能发 patch 版本、禁止删已发布 Release 重发」的原因（删掉会让该 tag 名永久不可重建，只能等 GitHub Support 清除镜像记录）。
- **0.7.15 补齐到 Gitee 正式发布**：tag 与 Release（8 个资产，与 GitHub 逐字节一致，`checksums.txt` 校验通过）此前只在 GitHub 侧，两平台口径不一致；现已同步。同步脚本为 `.tmp-wiki/sync_release_one.py`（单版本、幂等、上传后回读核对资产名）。
- **历史版本（0.4.3 – 0.7.14）的下载入口临时指向 Gitee**：GitHub 侧这些 Release 与 tag 受 immutable releases 的 tag 记录限制暂不可重建（详见 `docs/troubleshooting.md` 的下载排障一节），恢复前 README 与 Wiki Install 明确指到 Gitee，避免用户点进 404。

## [0.7.15] - 2026-11-16

### 新增

- **发布流水线自动 purge jsDelivr 清单缓存**：`@master/version.json` 的分支端点带 `s-maxage=43200`（12h 边沿缓存），上一步提交清单后最长 12h 才能被备源读到。Release 流水线在「提交更新清单到 master」之后紧跟一步调用 jsDelivr 官方 purge 接口（免 token、免 secret），回读 CDN 确认已是本版；该步骤 `continue-on-error` + 内部只 `::warning`，**刷新失败不阻断发版**，退回 12h 陈旧。只刷清单：资产直链在 `github.com/.../releases/download/...`，不经过 jsDelivr，无可刷对象。

### 修复

- **更新安装后的自动重启不再让应用消失**：此前先拉起新进程、再 `quit_event_loop()`，而此时旧进程仍持有单实例锁 → 新进程打印 `already running, not starting a second window` 后退出，旧进程随后也退出，两个都没了、必须手动再开一次（0.7.12–0.7.14 均存在）。现在改为「置重启请求 → 退出事件循环 → `main` 释放 `InstanceGuard`（同步 unlink socket）→ 由独立短命 launcher 延时 `exec` 新二进制」，顺序由代码结构保证；launcher 只 sleep 一次就 `exec`、不重试，锁被其它实例长期持有时新进程立刻退出，不会堆积进程。手动「重启应用」按钮改走同一路径，一并修复。

### 变更

- **补齐面向外部使用者的文档层**：此前仓库里只有「给维护者/AI 看」的实现文档（AGENTS.md、docs/arch/*、Wiki Architecture），缺对外那一层。本版新增 `CONTRIBUTING.md`、`SECURITY.md`、`SUPPORT.md`、`docs/configuration.md`（config.json 15 个字段全表 + 环境变量 + CLI + 快捷键 + 更新调度）、`docs/troubleshooting.md`（按症状排查 + 14 条真实报错文案对照表）、`docs/translations.md`（264 条 msgid 与新增语言步骤），以及 `.github/ISSUE_TEMPLATE/{bug_report,feature_request}.yml` 与 `PULL_REQUEST_TEMPLATE.md`。README 文档导航按读者分层重排，`docs/agents-rules.md` §6 触发表同步扩为「配置字段 / CLI 与快捷键 / 用户可见文案 / 翻译 / 新增文档」五类事件。
- **修正文档与实现不一致的三处**：`src/log_status.rs` 实际定义 **4 条**日志状态文案（重连中 / 已恢复 / 已停止 / 洪峰抽样），README、`docs/architecture.md`、`docs/arch/threading.md` 均写「3 条」，四态表还漏了「洪峰抽样」行；`src/config.rs` 文件头注释写「7 个固定字段」，实际 `AppConfig` 为 **15 个**；`THIRD-PARTY-NOTICES.md` 的复核落款停在 0.6.0，已改为随 `Cargo.lock` 复核。
- **文档补「第一次贡献」端到端流程，并把自动重启机制同步到新实现**：`CONTRIBUTING.md` 新增从 fork、切分支、过四项门禁到发起 PR 的完整命令序列，附新手最常卡住的五处（PR 目标选 `develop`、不要从 `master` 切分支、提交信息格式、文档同步义务、分支落后如何处理）与 Gitee 侧的差异说明。`docs/configuration.md` 与 `docs/arch/threading.md` 原先把自动重启写成「3s 后启动新二进制并退出」，与修复后的实现不符（`5c63c0e` 起）——现在改为「3s 倒计时仅退出事件循环，再由 `main` 退出流程先 `release_then` 释放单实例锁、后经 launcher 延时 2s `exec`」，并补上为什么顺序不能反；同时修正 `src/ui_update/update.rs:93` 这处因该修复而失效的行号引用。
- **新增路线图，文档导航全线接入**：`docs/roadmap.md` 只写三类内容——当前阶段（已交付能力）、候选方向（批量操作 / Compose 导入导出 / 定时清理 / 远程连接等，**明确标注未排期、不构成承诺**）、明确不做（非 Wayland 后端适配、Electron 外壳、GPU 渲染、定时兜底轮询、守护进程管理、遥测）。README 文档地图、AGENTS 文档导航、`docs/agents-rules.md` §6.2 文档清单与 §6.1 触发表（新增「功能增删 / 方向调整」事件）、两站 Wiki 的主仓文档表与侧栏全部接入；`scripts/check-docs.py` 的受控清单由 18 份扩到 19 份。
- **界面预览截图按当前版本重拍**：四张图（容器台账 / 镜像列表 / 右侧抽屉 / 清理弹窗）原为 2026-10-25 所拍，此后 `ui/` 有 20 个提交（磁盘列阈值、列表外壳统一、采样过期可见化、更新弹窗精简等）已与界面不符。本轮统一由 `agkit shot --app docker-panel` 按 xdg app_id 定位窗口截取（1280x720，深色主题，零弹窗），仅裁去窗口标题栏。图上真实业务标识（容器名、镜像名、分组名、容器 ID、PID、创建/启动时间、挂载路径）已替换为中性示例值（`demo-*`），手法是「同色底覆盖 + 同字号同色重绘」——不是黑条或马赛克，列宽与版面完全保持；README 截图说明与 AGENTS.md R1 配方（新增脱敏步骤）同步写清这一点。
- **全站文档版面重排，并新增可执行的排版规范**：新增 `docs/style-guide.md`（页头三件套、编号章节、五种提示块口径、表格优先、折叠口径、页脚导航、两站语法白名单）与 `scripts/check-docs.py`（18 份受控文档 + Wiki 页面的版面 lint：栅栏配对、折叠配对、页内锚点、相对链接、禁用写法、占位符、R2 正文行数、章节编号连续）。README、四份社区文档、四份用户向文档、五份实现向文档与两站 Wiki 六页全部按规范重排：长清单与结构树改折叠、并列信息改表格、关键约束用提示块前置、每节结论先行、页脚补三栏导航。技术事实（命令、路径、行号、报错原文、常量、版本号）逐条回查源码与 HEAD，未作改动。

## [0.7.14] - 2026-11-15

### 新增

- **jsDelivr 第二级备源真正可用**：`release.yml` 在「发布 GitHub Release」成功之后新增一步，把本次生成的 `version.json` 提交到 `master`。该步骤只在 Release 与全部资产上传完成后才运行，因此提交到 `master` 的清单一定指向已存在的 Release；只 `git add -- version.json` 一个文件，提交信息带 `[skip ci]`，每次基于最新 `master` 覆盖式重建（push 被并发提交拒绝时最多重试 3 次），清单内容始终以本次发布产物为准。此前 `@master/version.json` 恒 404、第二级回退形同虚设。`master` 因此每次发版会比 `develop` 多一条 CI 提交，下一次 `release finish` 随 tag 回灌自动收敛，版本三同步与 `check-version.sh` 不受影响。

### 变更

- **文档与注释统一为「事件驱动刷新」口径**：列表刷新早已改为 Docker `/events` 驱动（400ms 合并窗口 + 断流退避重连），但架构文档、规则层与源码注释里仍残留多处「3s 刷新 / 3s 心跳」的旧描述。本版把这些表述统一改为「事件触发的刷新」，避免后续维护者按过时文档推断出并不存在的定时轮询；同时把 `event_watch` 的动作过滤在两份文档里统一写成「噪声黑名单」（与实现一致，此前一处仍写白名单）。
- **README 平台范围收敛为 Linux**：徽章与「环境要求」明确当前唯一验证与支持的平台是 Linux——源码理论上可交叉编译到 macOS / Windows，但两平台未验证，且自动更新与 deb 安装本身就只做 Linux。文档导航同时补上 Gitee Wiki 入口，截图来源说明改为 `agkit shot --app docker-panel`（与项目验收口径一致）。
- **Wiki 同步规范扩为双平台同步发布**：`docs/agents-rules.md` 的 Wiki 更新流程从「GitHub Wiki 单站点」改为「GitHub Wiki + Gitee Wiki 两个平台并列发布，任何变更同批推送」，并记录 Gitee Wiki 的惰性创建方式、链接语法约束（用标准 Markdown 相对链接，禁用 Gollum 的 `[[Page|Label]]`）与图片地址约束（用 jsDelivr GH CDN，不用国内常不可达的 `raw.githubusercontent.com`）。

## [0.7.13] - 2026-11-15

### 新增

- **更新发现改为「静态清单 + 三级回退」**：检查顺序为 `releases/latest/download/version.json` → jsDelivr `@master/version.json` → `api.github.com/.../releases/latest`，任一级可解析即停，静默换级。清单只当「不可信的版本号广播」——资产 URL 由版本号派生（`releases/download/{version}/{name}`），下载完整性仍只认 Release 的 `checksums.txt`；清单里的 `name` / `size` / `sha256` 只做一致性断言，与 `checksums.txt` 不一致即拒绝安装。清单命中且确实有新版本时，额外 best-effort 拉一次 API 补更新说明（失败不影响安装）。版本号未变时仍然只发一次请求。CI 在 `release.yml` 生成并随资产上传 `version.json`（在 `checksums.txt` 之后，sha256 从 `checksums.txt` 抽取）。单测覆盖：合法 / 缺字段 / schema 不匹配 / `version_code` 不符 / sha256 不一致 / 版本回退 / tag 无 `v` 前缀历史兼容 / 三级回退顺序 / 拒绝安装。

### 修复

- **打开详情抽屉后磁盘列整列消失**：容器台账的响应式列阈值要求列表宽 ≥1000px 才显示磁盘列，而 1280 默认窗口开抽屉后列表只剩 880px（1280 − 抽屉 400）→ 磁盘列被隐掉，既看不到数值也点不到表头排序。阈值下调到 860px（端口列仍为 1150px）：880px 下名称 / 镜像两列各 190px，表头、容器行与分组带共用同一判定，列起点保持一致。边界副作用：窗口宽 860–999px 且抽屉关闭时磁盘列也会显示，名称 / 镜像各窄 36px。

## [0.7.12] - 2026-11-14

### 新增

- **数据过期可见化**：stats（6s）与 `/system/df`（30s）连续多轮拿不到样本时，顶栏连接状态旁显示琥珀色小圆点与「实时数据可能已过期」/「磁盘数据可能已过期」/「实时与磁盘数据可能已过期」提示（i18n 三态文案），恢复后自动消失。阈值经过刻意选择（stats 连续 3 轮 ≈18s、磁盘连续 2 轮 ≈60s），单次失败不会闪烁，也不用弹窗打断操作；只在「正常 → 过期」「过期 → 正常」跃迁时上报，不重复触发 UI 应用。

### 变更

- **`DrainResult` 改为位掩码 + 声明宏单一声明源**：`src/ui_update/drain.rs` 的声明宏同时生成 `UiFlag`（每字段一位）、`DrainResult`、`has_ui_changes` / `logs_only` / `merge` 与 4 条一致性测试（每个标志位都被两份判定覆盖、位不重复、Option 载荷计入 UI 变化、merge 保留标志与载荷）。新增 UI 标志只需在宏里加一行，三份手写清单从此不可能漏改；读取方改用 `is_set(UiFlag::X)`，编译器会挡住拼错的标志名。
- 第二条实例的提示文案补充「窗口前置是尽力而为，Wayland compositor 可能忽略」，避免被误解为一定会置顶；README、AGENTS.md 与 `src/single_instance.rs` 文件头同步记录能力边界（本项目只面向 Wayland，客户端没有激活自己的权限，是否置顶由 compositor 决定）及未来彻底方案（GApplication + `DBusActivatable`）。
- 新增单测 `raise_request_reaches_listener`，锁住「第二条实例的 raise 请求确实送达主实例」这一契约（请求是否生效仍由 compositor / WM 决定）。

### 修复

- **dockerd 后起 / 中途重启后列表不会自愈**：`event_watch` 此前只在「曾收到过事件且流结束」时补一次全量刷新，若进程启动时 dockerd 还没起来（或连续失败后才恢复），列表会一直空着等用户手动刷新。现在建流前先用 `ping` 判定连接，`ConnState` 记录连通状态，只在「断开 → 连通」跃迁时刷新（首次连接成功、断流后重连成功、连续失败后成功三条路径各一次）；连续失败期间不重复刷新。新增 3 条单测锁住三条路径。
- **网络 / 卷列表失败不再静默**：此前只有容器与镜像失败会写 `docker_ok = false`，网络 / 卷请求失败时顶栏仍显示「已连接」，用户看到的却是空列表。现在两条路径与容器一致地写 `docker_ok`，成功再翻真。

## [0.7.11] - 2026-11-13

### 新增

- **单实例保障**：同一用户只允许一个 GUI 实例。互斥对象是 `$XDG_RUNTIME_DIR/docker-panel-<user>.sock`（`XDG_RUNTIME_DIR` 缺失/为空时回退 `/tmp`，仍带用户名后缀避免多用户互撞）；第二条实例提示 `already running` 后以非 0 退出，不再初始化 Slint、不连 Docker，并通过同一 socket 通知已有实例尝试前置窗口（`show` + 取消最小化 + 重绘；Wayland 下客户端没有激活自己的权限，**是否置顶由 compositor 决定**，X11 下通常有效）。进程异常退出（SIGKILL / `panic=abort`）留下的陈旧 socket 在下次启动时 `connect` 失败即判定残留、自动清理重绑，无需人工删锁。`--version` / `-V` / `--help` 在拿锁之前处理，实例运行时照常可用；锁路径异常（如运行目录不可写）不阻断启动，仅提示后继续。

## [0.7.10] - 2026-11-13

### 新增

- **命令行参数 `--version` / `--help`**：`docker-panel --version`（短别名 `-V`）打印 `docker-panel <版本>` 后直接退出，不初始化 Slint、不连接 Docker、不设置 xdg app_id；`--help` 打印用法与可用参数。参数解析是纯函数（`src/cli.rs`，含单测），首个已知参数决定动作；不带参数或带未知参数时行为与此前完全一致（正常启动 GUI，不报错退出，避免破坏桌面入口）。

## [0.7.9] - 2026-11-13

### 变更

- **日志面板 UI 刷新节流放宽到 250ms**：只有日志行变化的批次用 250ms 窗口（跟随滞后上限 ~250ms），列表 / 抽屉 / 状态栏 / 弹窗等任何其它 UI 变化仍走 120ms，操作反馈不变慢。
- **日志行固定 20px 行高**：`drawer-log-row.slint` 去掉自动换行、超长单行截断，行高与虚拟化 ListView 的固定步长一致（滚动 300px = 15 行）；「复制日志」仍复制完整原文。
- **日志洪峰按积压抽样显示**：新增通道级积压计账（生产者 `+n` / consumer 应用后 `-n`），积压超过 `LOG_BACKLOG_HIGH` 时按比例抽样投递 UI（步长随积压反馈放大，上限 1/64），工具条提示「日志洪峰：已按比例抽样显示，省略 N 行」并每 2s 刷新一次。抽样只影响面板显示，不影响时间戳游标与「只追加」行模型语义（实测本机 7.6 万 / 127 万行/s 下积压均未触及阈值，该阀仅作安全阀，不作为 CPU 优化点）。

### 修复

- **首屏不再被磁盘采样白占一个 UI 应用窗口**：`/system/df` 的两条采样（`Msg::VolumeSizes` / `Msg::ContainerSizes`）此前无条件置 `containers_changed`，首屏时容器列表尚未到达、行模型还是空的，这次「空应用」仍会重置 120ms 节流窗起点，让随后到达的列表只能等下一个窗口——表现为首行上屏时刻双峰（踩在窗口关闭前约 160ms，踩过则多等一整窗约 283ms）。改为仅在该类行已存在时才置变化标记，采样数据照常写入并在列表到达时重建回填；已有列表时行为完全不变。实测首行容器上屏 **124 镜像 287 → 181ms、56 镜像 283 → 166ms**，修复后首行与列表数据同帧上屏。

### 重构

- `consumer.rs` 的节流窗口判定拆到 `consumer/throttle.rs`（常规 120ms / 纯日志 250ms + 轮询超时计算），日志消息处理拆到 `ui_update/log.rs`，均按 R2 行数预算拆分，行为不变。

## [0.7.8] - 2026-11-12

### 变更

- **构建工具链固定**：新增 `rust-toolchain.toml`（stable 通道 + `rustfmt` / `clippy`），`Cargo.toml` 声明 `rust-version = "1.99"`；CI 的 quality / release 流水线改用 `dtolnay/rust-toolchain@master` 固定 `1.99.1`，quality 流水线新增 `CARGO_INCREMENTAL=0` 并移除 `cargo check --all-targets` 步骤（保留 fmt / clippy / test）。
- **底栏显示真实 Docker 版本**：底栏 Docker 版本此前写死为 `v26.1`；现在启动时用独立任务查询 `/version`（不阻塞首屏列表），底栏显示守护进程实际版本；查询失败或字段缺失时显示占位符 `—`，不伪造版本号。
- **测试构造与真实配置解耦**：用例改用内置默认配置构造 `AppState`（新增 `#[cfg(test)] AppState::new_test()`），不再读取本机 `~/.config/docker-panel/config.json`——此前本机 `"filter": "running"` 会把用例构造的 stopped 容器筛掉，导致 8 个台账树用例失败；运行时 `AppState::new()` 仍照旧按配置文件加载。

### 修复

- **日志断流窗口内的行不再丢失**：此前日志流异常中断（`Eof` / `Error` / `Idle`）后一律以 `tail=0` 从当前时刻重连，断流期间容器写入的日志永久缺失（最长可黑洞约 181s）。现在 `json-file` 驱动的跟随流一律带 `timestamps`（正常段每行只切首个空格剥前缀、每批只解析最后一行以推进游标），断裂后的重连带 `since` 秒级游标续读：Docker 按秒级 `since` 重放，客户端用纳秒级游标（`docker/log_ts.rs` 解析 RFC3339Nano）过滤重叠段，断流窗口内的行会补回且**不重复**；首次建流与 `Clear` 永不带 `since`，行首时间戳在入库前剥掉，日志面板与「复制日志」内容与修复前逐字一致。单次回放只保留最新 2000 行（与日志窗口上限对齐），仅 `json-file` 日志驱动启用（其它驱动 / 探测失败退回旧行为），并带时钟回拨安全阀（连续两次重连全被游标过滤时丢弃游标退回 `tail=0`）。

## [0.7.7] - 2026-10-30

### 修复

- **列表最后几行的「···」菜单被窗口裁掉、末项点不到**：卡片 / 分组菜单的锚点固定在「行底上方 4px、向下弹」，列表滚到底部时菜单底部溢出窗口——实测最后一行锚点 `y=716` + 菜单高 `110` = `826` > 窗口高 `760`，「日志 / 删除」两项整块落在窗口外，既看不见也点不到。`overlays.slint` 增加几何收敛（`card_menu_x` / `card_menu_y` / `card_menu_h`）：**下方空间不足时整块翻到锚点行上方**（菜单底贴行底，而不是滑到窗口边上盖住触发按钮），窗口极矮时再 clamp 到 `Theme.s1` 兜底；水平方向同样收敛在窗口内。下方空间充足时位置与修复前一致（实测中间行菜单仍弹在行下方 `y=416`）；修复后最后一行菜单 `y=610`（底 `720` ≤ `760`），MCP `move_pointer` 到末项「删除」可见 danger hover 高亮 = 输入区可达。

## [0.7.6] - 2026-10-29

### 修复

- **全站 hover 着色层统一到 M3 state layer（`Theme.ink`）**：`StateLayer` 只叠 opacity 0.08，而多处把**背景色**误当着色层用，导致 hover 几乎不可见——
  - `IconBtn`（顶栏 / 批量栏 / 行内按钮）原用 `Theme.bg`（dark `#0c0c0e` 比 card `#18181b` 更暗），且另有一套整块 `background` 切换（card→bg 变暗）与 state layer 方向相反、相互抵消；实测修复前 Δ=(-13,-13,-14) 变暗、修复后 **Δ=(+17,+17,+16) 提亮**，与菜单项同向。删去那套冗余切换与 `hover_bg` 死属性。
  - **筛选 Chip（全部 / 运行中 / 已停止）**、**ViewTab（容器 / 镜像 / 网络 / 卷）**、**TabItem / ListItem**、**Chip（端口胶囊）** 原用 `Theme.row_hover`（dark `#232327` 与背景 `line_2` `#1f1f23` 几乎同色），实测 Δ=(-1,-1,0) **完全没有 hover 反馈**；改后筛选 Chip **Δ=(+16,+16,+16)**、ViewTab **Δ=(+9,+9,+8)**。
  - danger 项（菜单「删除」）仍用 `Theme.err` 泛红，普通项用 `Theme.ink` 提亮，两类语义清晰区分；`Switch` 因 track 层覆盖在 StateLayer 之上、hover 已由 `track_bg` 提供，无需改动。

## [0.7.5] - 2026-10-29

### 修复

- **菜单「停止 / 日志」项 hover 无高亮**：`MenuItem` 非 danger 分支把 `Theme.bg` 当着色层，但 dark 下 `#0c0c0e` 比 card `#18181b` 更暗——`StateLayer` 只叠 opacity 0.08，8% 叠加只 Δ≈-2 且方向反了（M3 dark 主题 hover 应提亮）。改用 `Theme.ink`（`StateLayer` 的默认值、正确的 M3 做法）：dark 下亮色 → 提亮可见（实测 Δ≈+17），light 下暗色 → 压暗可见，双主题都成立；danger 项仍用 `Theme.err` 泛红，两类语义清晰区分。
- **打开菜单后容器行高亮消失**：行背景只看 `row_hover`（整行热区 + 三个按钮的 hover），而菜单是窗口级浮层——鼠标移到菜单上后行的所有 hover 立即失效，`row_hover` 翻假 → 行高亮消失，用户失去「我在操作哪一行」的视觉锚点。背景改为 `row_hover || menu_open`，菜单展开期间该行保持高亮（实测菜单开着 + hover 各项时行背景恒为 (35,35,39)）。

## [0.7.4] - 2026-10-29

### 修复

- **菜单「删除」项 hover 无高亮**：`MenuItem` 的 danger 分支把 `Theme.err_bg` 当**着色层**用，但 `err_bg` 是设计成整块背景的暗红（`TextButton` 拿它做 `bg_base` 才对）——`StateLayer` 只叠 opacity 0.08，8% 叠在 card 上几乎无变化（实测 Δ≈+2/255），删除项 hover 完全看不见。danger 项改用 `Theme.err`（着色用亮红）做着色层，8% 叠加得明显红调（实测 Δ≈+17/+6/+5），双主题都可见且语义正确。

## [0.7.3] - 2026-10-29

### 修复

- **compose 下单容器「删除」失效（点了没反应）**：台账容器行「··· → 删除」实际调用的是 `volume_remove(容器id)`——`app.slint` 的 `card_remove` 只路由了镜像 / 网络，容器（`kind=0`）掉进 `else` 分支被当成**卷**去删，容器本体从未被移除，表现为「停止了也删不掉」。补上 `kind==0 → container_remove` 分支，单容器删除恢复 `force(true)` 语义（停止 / 运行中均可删）。分组带「删除全部」与多选批量删除走的是另一条正确链路，不受影响。
- **台账行 hover 高亮闪烁、乱跑**：行背景只绑 `touch.has-hover`，而三个操作按钮浮层声明在行热区之上——鼠标移到按钮上会把 hover 从行热区「抢走」，行高亮掉回普通色，按钮显形条件随之翻假又翻真、快速来回抖动；且 `act_show` 漏了日志按钮的 hover，停在中间按钮上时整排按钮会消失。新增覆盖整行（含按钮区）的稳定 `row_hover`，背景与按钮显形统一取它。

## [0.7.2] - 2026-10-28

### 新增

- **镜像总占用可视化**：底栏新增「镜像大小」项（全部镜像 size 之和，实测约 6.4G 量级），与容器「磁盘」列（可写层、独占口径）互补——此前全 UI 没有任何地方能回答「镜像占了多少磁盘」。
- **磁盘列口径 tooltip**：台账「磁盘」表头悬停显示口径说明（可写层独占、共享镜像层不计入），堵住「容器磁盘怎么这么小」的误读——该数值与 `docker ps -s` 的 SizeRw 逐字节一致，是刻意选择的不重复计数口径。

## [0.7.1] - 2026-10-28

### 性能

- **共享 Docker 客户端（连接池复用）**：此前每次 API 调用都 `connect_with_local_defaults()` 新建 hyper 客户端 + 独立连接池——每 3s 刷新建 4 个、每 6s stats 每个运行中容器再建 1 个（11 容器 ≈ 每分钟 110 个），用完即弃、零复用。`Docker` 实为 `Arc<Transport>`，改为 `OnceLock` 进程级单例 + 廉价 clone，所有调用共享同一批 Unix socket 连接；列表 / stats / inspect 高频路径全部受益，`docker/mod.rs` 的旧注释反模式一并修正。
- **`stats_prev` 快照表随容器删除回收**：此前只增不减，长期运行的宿主机上反复起停容器会无界泄漏内存；`Msg::Containers` 应用列表时按本轮存活集合 `retain` 清理。
- **StatsBatch 应用 O(批量×容器数) → O(批量+容器数)**：每 6s 一轮 stats 逐条 `iter().find()` 定位容器行；先建一次 id→下标映射再整轮应用，几百容器时每轮省一个数量级的线性扫描。

## [0.7.0] - 2026-10-28

### 新增

- **设置页**：顶栏新增齿轮入口，弹窗集中管理「外观」（跟随系统 / 浅色 / 深色三选）与「自动更新」三个开关（启动时检查 / 自动下载并安装 / **安装后自动重启**），全部持久化到 `config.json`；更新弹窗内的两个开关保留（与设置页同源）。
- **安装后自动重启**（默认开）：应用内更新安装成功后不再停留在旧进程等用户手点——3 秒提示倒计时后自动启动替换后的新版本并退出事件循环；想手动重启的可在设置里关掉。

## [0.6.4] - 2026-10-28

### 修复

- **更新说明首字符被裁半截**（如「已是最新版本」的「已」只剩右半）：Material ScrollView 的 Flickable 不强制约束子元素宽度，弹窗里的裸 `Text` 写 `width: parent.width` 被忽略、按文本自然宽度布局；自然宽超过视口（含 8px 滚动条槽）时，Flickable 对水平不滚动的内容做居中（负偏移），首字符左半被视口裁掉。改为显式绑定 `sv.visible_width`，与抽屉 / 列表场景（delegate 宽度被强制约束）不同，这是唯一一处裸 Text 直接做 Flickable 子元素的用法。

## [0.6.3] - 2026-10-28

### 修复

- **更新说明的排版**：Release 正文是 Markdown 并内嵌 HTML 徽标，此前直接当纯文本展示，`##`、`**`、反引号、`<a><img>` 全部裸露。新增 `update::markdown` 在写入 `UpdateInfo` 前统一转换：标题转小节、列表转圆点、加粗/行内代码/引用标记剥离、`[文本](链接)` 只留文本、图片与分隔线整行删除、changelog 版本头剥方括号、连续空行折叠。

## [0.6.2] - 2026-10-28

### 修复

- **「立即重启」失败**：dpkg 用同路径 rename 替换二进制后，运行中的进程读 `/proc/self/exe` 会得到 `路径 (deleted)`（旧 inode 已从目录消失），直接 spawn 必然失败——剥掉后缀后从同路径启动替换后的新版本；裸二进制自替换后的重启同理受益。
- **主按钮 hover 文字撞色**：`TextButton` 的 filled 变体 hover 时文字被涂成与背景同色（深墨对深墨），视觉上文字消失；hover 时改为保持浅色文字。
- **更新说明里长链接的排版**：release notes 是纯文本 `word-wrap` 渲染，`Full Changelog: https://…` 这类无空白长串会把整行撑出容器被裁切；每 32 个字符插入一个零宽空格作为断行点，长链接可以在任意位置折行。

## [0.6.1] - 2026-10-28

### 修复

- deb 桌面入口 `Exec` 改为绝对路径 `/usr/bin/docker-panel`：GNOME Shell 对已有条目 `Exec` 变更的缓存刷新并不可靠，绝对路径在缓存未刷新等异常场景下仍能定位可执行文件，避免点菜单弹「未在 $PATH 路径中找到」。

## [0.6.0] - 2026-10-28

### 新增

- **应用内自动更新**：启动 10s 后检查 GitHub Releases（24h 节流，可在更新弹窗关闭），发现新版本时顶栏更新图标显示徽标；弹窗展示版本对比与更新说明，支持一键下载、SHA-256 校验、安装并提示重启。deb 安装（`dpkg-query` 命中 `docker-panel`）走 `pkexec dpkg -i`；裸二进制安装走同目录临时文件 + `rename` 原子替换，不直接写运行中的文件。开发构建 / 非 Linux / 无匹配资产 / 目录不可写时只展示原因并引导到下载页，不做半途安装。新增「启动时检查更新」「自动下载并安装更新」两个持久化开关（默认均开启）。

### 工程

- **更新检查不引入 TLS 依赖**：HTTP 走系统 `curl`（Linux / macOS / Windows 10+ 自带），只新增 `sha2` 做校验和；`deny.toml` 白名单无需为数据许可开口子。发布流水线的 `checksums.txt` 同时覆盖 deb 与裸二进制，裸二进制在 `target/release` 目录内计算，保证条目名与实际资产名一致。
- **更新任务线程纪律**：网络、`pkexec`、文件 IO 全部放在 `tokio::spawn_blocking`；进度按 1% 节流投递 `Msg`，consumer 统一灌 UI；检查/安装共用互斥标志，重复点击不会产生并发任务。

## [0.5.0] - 2026-10-27

### 新增

- **Compose 分组带支持组级操作按钮**：分组带 hover 后显示与容器行同构的 3 个按钮（主操作 / 日志 / 更多），动作统一作用于组内全部容器 —— 主按钮按「是否全部运行中」在**启动全组 / 重启全组**间切换（只动需要动的成员）；「更多」菜单提供**停止全部 / 重启全部 / 合并日志 / 删除全部**。未 hover 时该位置仍显示成员数，不打断原有的扫读节奏。
- **分组合并日志**：点击分组带的日志按钮，组内每个**运行中**容器各建一条日志流，合并显示在同一面板，行首带 `[容器名]` 来源前缀；抽屉进入「只展示日志」模式（隐藏详情 / 环境 Tab，避免切到上一个容器的残留内容）。多流共享同一取消信号与 `stream_epoch`，任一条流结束不代表整组结束；某个成员停掉只结束它自己那一路。
- **组操作口径 = 当前筛选后的容器**（与台账可见行同源），搜索 / 状态筛选之外的容器不会被误伤；新增单测覆盖项目键 / 服务键的成员解析与分组带运行状态字段（`group_running` / `is_running`）。

## [0.4.4] - 2026-10-26

### 工程

- **下架不合规旧版本**：删除 0.1.0–0.4.2 的 GitHub Release 与 git tag，旧发行物不再提供下载；`CHANGELOG` 保留历史记录并移除失效外链。

## [0.4.3] - 2026-10-26

### 工程

- **许可证合规：明确 MIT 只覆盖自有代码**：Slint 1.18.1 按 `LicenseRef-Slint-Royalty-free-2.0` 使用（三选一中的非 copyleft 分支），并在 README 与 GitHub Release 页面补 “Made with Slint” 署名；新增 `LICENSING.md`（许可选择记录）、`THIRD-PARTY-NOTICES.md`（组件分组与许可索引）、`licenses/`（7 份许可全文）与 `packaging/debian/copyright`（DEP-5）。deb 现在安装 `/usr/share/doc/docker-panel/{copyright,LICENSE,LICENSING.md,THIRD-PARTY-NOTICES.md,licenses/}`，Release 附件同步附带 `LICENSE` / `LICENSING.md` / `THIRD-PARTY-NOTICES.md` / `licenses.tar.gz`；`Cargo.toml` 补 `license = "MIT"`。
- **删除未使用的 `vendor/` Slint 源码副本**：`[patch.crates-io]` 早在 516709f 已移除，两个目录（61 个文件）不再参与构建，却会让公开仓库在 MIT 名下分发 Slint 源码；删除后构建仍使用 crates.io 原版 crate。
- **许可证门禁**：新增 `deny.toml` 与 `.github/workflows/license.yml`，push / PR 跑 `cargo-deny check licenses`；allow-list 只放行 MIT / Apache-2.0 / BSD / ISC / Zlib / Unicode 等宽松许可与 `LicenseRef-Slint-Royalty-free-2.0`，GPL / AGPL / LGPL / SSPL / BUSL / Commons Clause 一律失败。

## 0.4.2 - 2026-10-22

### 修复

- **台账微条让分组带与容器行「数字差一倍、条却一样长」**：微条此前按「视图内最大值归一」——分组带用「各分组总和的最大值」、容器行用「最大的单容器」，两者是**不同量纲**（个体 vs 聚合）却画在同一列、同一根 52px 轨道上。结果：分组带的汇总数字是组内最大成员的 2 倍（实测 live-games 组 3.8% vs 成员 live-nats 1.9%），条却都是满格 52px，完全看不出差别；而且只有一个 compose 分组时它自己就是「最大的分组」→ 分组带**恒为满格**，条形零信息量，成员条还被压掉一半分辨率。现改为与 `docker stats` 的两个百分比同义的**绝对占比**：CPU = 相对单核的百分比 / 100（1.0 = 占满一核），内存 = `mem_usage / mem_limit`（1.0 = 占满配额）——与容器旁的数字同源；**分组带的条 = 组内成员条之和** → 父子关系自洽，全列同量纲可比（实测分组带 CPU 条 5px / 内存 9px，成员条 1px，父子关系一眼可辨）。极小占比给 1px 可见下限（`MIN_BAR_RATIO`），补偿只在**成员层**做、分组带累加补偿后的成员条 → 「组条 = 成员条之和」严格成立。概览带的 CPU TOP4 同步改用该基准（240px 轨道下绝对占比本就可见，不加补偿，保留排名区分度）。

### 工程

- **微条基准从「视图内最大值归一」改为绝对占比**：随旧刻度一并删除 `group_totals::max_base`（各分组总和的最大值）与 `group_totals::ratio`（值 / 基准）；新增 `containers::bar_ratio`（docker 口径 + 最小可见补偿）与 `containers::mem_ratio`（usage / limit）作为唯一入口，`GroupTotals` 改为直接累加**补偿后**的成员条比例，概览带 `build_ledger_summary` 不再需要传入 `max_cpu`。相关单测重写为 `bars_use_docker_scale`（容器行 / 分组带的绝对占比与父子可加性）与 `tiny_ratios_keep_a_visible_floor_and_stay_additive`（可见下限 + 父子可加性）。

## 0.4.1 - 2026-10-21

### 修复

- **启动后 CPU / 内存要等近一分钟才有值**：CPU% 靠相邻两帧差值计算，而首帧采样时本地还没有前一帧 → `compute_cpu_delta` 只能返回 0.0%，于是「6s 采样周期 + 等下一个周期凑齐差值」= 启动后 12s 内 CPU 列全是 0.0%、概览带的 CPU TOP4 是一片空白、内存 / 网络列要空到 6s 才出现。现改用 Docker 同帧返回的 `precpu_stats`（非流式 stats 请求时守护进程会先采一帧 pre、等约 1s 再采当前帧，两帧一并返回）**兜底首帧差值** → 进程刚起就有真实 CPU%；同时采样循环**不再跳过首轮**，且首屏拿到容器列表后**立刻补采一轮** → 启动约 1s 内 CPU / 内存 / 网络全部就位。
- **底部状态栏的 CPU / 内存 / 磁盘汇总恒为 0**：`ui/app.slint` 的 `cpu_total` / `mem_total` / `disk_total` 三个属性早已绑定到 `FootBar`，但 Rust 侧**从未写过这三个属性** → 状态栏右下角长期显示 "0% CPU / 0MB 内存 / 0MB 磁盘"（与台账行里明明有值的数字自相矛盾）。现由 `consumer::apply_ui` 独占写入，口径 = 全部容器（与「N/N 容器」同源）：CPU / 内存只累加运行中容器，磁盘累加全部容器 —— 与分组带汇总同口径。
- **点「磁盘」表头排序毫无反应**：台账「磁盘」列显示的是 `size_rw`（可写层占用），排序却用了 `block_read + block_write` —— 这两个字段**从未被任何代码赋值，恒为 0** → 所有容器的排序键相等，稳定排序保持原序 → 点表头既不换顺序也不换箭头含义（而「磁盘」恰好还是默认排序字段）。现把排序键改为与显示值同源的 `size_rw`，并删掉恒 0 的死字段 `block_read` / `block_write`。

## 0.4.0 - 2026-10-21

### 新增

- **统一列表布局（无左侧栏）**：四个视图（容器 / 镜像 / 网络 / 卷）**全部是列表**，左侧栏整体撤掉、卡片网格整体作废。容器视图是**密集台账**——概览带（总数 / 运行中 / 已停止 / 需关注 + CPU 占用 TOP4）→ 表头 → 30px 虚拟化台账行；镜像 / 网络 / 卷是各自的**表格列表**（精简列 + 表头可点排序）：镜像 = `repo:tag` · 大小 · 创建时间，网络 = 名称 · driver · 子网，卷 = 名称 · 大小 · 挂载点。三个列表的排序**各自独立**（切视图回来保留）并持久化到 `config.json`，排序方向在表头用 ↑/↓ 标出（左对齐列的箭头跟在标签后，右对齐列的箭头用覆盖层放在列左端，都不破坏列起点对齐）。筛选栏的状态 chips / 排序菜单 / 多选按钮改为**只在容器视图出现**——其余三视图各有自己的表头排序，这些控件对它们无意义。列起点固定的承诺扩展到全部四个列表：表头与每一行逐列同 x 同宽（MCP `get_element_tree` 逐列比对验收）。
- **台账内联 Compose 树**：compose 层级不再由独立导航栏承载，改在**台账内部**用分组带表达——项目带 → 服务带 → 容器行（1~2 级，**只有多容器服务才出现服务带**，一服务一容器的常见项目下树只有 1 级）。分组带**通栏**（不参与列宽计算），带上有项目色点 + 容器数 + 展开箭头，点箭头或点分组名 = 展开 / 收起。分组是**分组不是筛选器**：排序字段只决定**组内**顺序，组间按组名稳定排，不再有「只看某项目」的范围状态。没有 Compose 归属的容器**直接在顶层**（depth=0，与分组名同缩进），不另设「独立容器」分组带。分组名落在 `44px + depth*18`，与**同层**容器行的名称列起点逐像素对齐——层级只靠缩进表达。展开状态存「**收起**的分组键」集合（`project:<名>` / `svc:<项目>/<服务>`，不在集合里 = 展开 → 新分组默认展开）并持久化，重启恢复。
- **台账微条的刻度**：行与分组是**两种量纲**（个体 / 聚合），共用一个刻度必然失真——分组的和 ≥ 组内任一成员（恒等式）→ 分组总和恒为本列最大值 → 分组带恒为满格（不携带信息），成员的条被压掉一半分辨率（最大的容器只剩 56%）。现改为**两套刻度**：行按「视图内最大的单容器」归一（满格 = 最大的容器），分组带按「各分组总和的最大值」归一（满格 = 最大的分组）。同一量纲内沿一列扫即可比大小；跨量纲（分组总和 vs 单容器）比大小看**数字**。
- **分组带显示资源汇总（成员之和）**：项目带 / 服务带不只显示名字与成员数，还显示该组的 **CPU / 内存 / 磁盘总和**，落在台账的 CPU / 内存 / 磁盘列上（与容器行**同 x**，逐列比对实测 `445 / 583 / 647`）。口径与容器行一致：CPU / 内存只累加**运行中**成员（停止的容器没有实时占用，行上显示「—」），磁盘累加**全部**成员（可写层占用是累计值，停止后依然成立）。汇总描述的是「这个组占了多少」→ **与组是否展开无关，收起时数字照旧**。微条也画，但**用分组自己的刻度**（各分组总和的最大值）——行与分组是两种量纲，共用一个刻度必然失真（见下条「台账微条的刻度」）。
- **计数口径统一为「可见容器集合」**：概览带与筛选 chips 都取实际渲染成行的那些容器，折叠一个分组后两个数字同步变小（实测 9 → 3），不会出现「台账 3 行而芯片写着全部 9」。
- **「需关注」判定**：容器处于死亡 / 暂停 / 重启中 / 正在移除状态，或已退出且退出码 ≠ 0（如 `Exited (137)`）时，行首显示琥珀色状态轨，概览带「需关注」计数同步 +1。判定只用 `list_containers` 已有的字段解析，不额外发 inspect 请求。

### 修复

- **卷列表的「大小」列恒为「—」、按大小排序无意义**：bollard 0.21 的 `SystemDataUsageResponse` 只建模了**废弃**的 `VolumeUsage` 键，而守护进程（API ≥1.25）的 `/system/df?type=volume` 返回的是 `Volumes` 数组 → `docker.df()` 解析出来的卷占用**恒空**。bollard 的低层入口（`process*` / `build_request`）都是 `pub(crate)`、没有公开的裸请求 API，现新增 `src/docker/raw_http.rs`：Unix socket + HTTP/1.1 + chunked 解码（阻塞 IO 放 `spawn_blocking`），自己读 `/system/df?type=volume` 的 `Volumes` 键。卷大小恢复显示（实测 3.1 KB / 902.2 MB / 1.1 GB 等），按大小排序同时恢复正常；`Size = -1`（非 local 驱动）仍按「不可用」跳过。
- **清理弹窗的「未使用的网络」实际删的是未使用镜像，「未使用的卷」完全没效果**：清理弹窗按原型口径有四个复选框（已停止的容器 / 悬空镜像 / 未使用的网络 / 未使用的卷），但 Rust 侧的 `docker::cleanup` 还是早期三开关版本的签名 `cleanup(stopped, dangling, unused)`，其中 `unused` 走的是 `prune_images(dangling=false)`（= `docker image prune -a`，会连带删掉**带 Tag** 的未使用镜像）。UI 重构成四复选框后，网络开关被错接到这个「未使用镜像」分支上，卷开关则被直接丢弃——**勾「未使用的网络」会删掉所有未被引用的镜像，勾「未使用的卷」则什么都不会发生**。现把 `cleanup` 改为 `cleanup(stopped, dangling, unused_net, unused_vol)` 四个开关，与弹窗一一对应：未使用网络走 `prune_networks`、未使用卷走 `prune_volumes`（不加 `all` 过滤器，与弹窗回填的「匿名卷」计数同口径，Docker 默认只 prune 匿名卷）；「所有未使用镜像」不再从弹窗暴露（原型口径里本就没有这一项）。新增 4 条 i18n 文案（未使用网络 / 未使用卷的清理结果与失败提示）。
- **按 CPU / 内存 / 磁盘排序时箭头方向与实际顺序相反**：`sort_containers` 这三个分支的比较器基线写成了降序，`sort_desc=true`（UI 上显示 ↓ 箭头）反而从小到大排，与「名称」列的方向语义完全相反。已把三处基线统一为自然升序，`sort_desc` 只负责反向——现在 ↓ = 大的在前，↑ = 小的在前，与箭头含义一致。台账把排序提到表头一级功能后，这个矛盾会直接暴露在主交互路径上。镜像 / 网络 / 卷三个列表的排序比较器同样按「自然升序基线 + desc 反向」写。
- **抽屉滚动条与列表滚动条不跟随应用主题**：抽屉详情 / 日志面板用的是内置 Material 3 组件库（`@material`）的 ScrollView / ListView，其色板由 `MaterialPalette` 提供；列表滚动条来自 std-widgets(fluent)。此前项目从未给 `Palette.color-scheme` 赋值，两者全部走 OS 主题——用户在应用里选「浅色」而系统是深色时，抽屉滚动条仍按深色渲染（浅底上的深色滑块几乎不可见），列表滚动条同理。现新增 `ui/material-theme.slint`，把项目设计令牌映射成完整的 `MaterialScheme`（53 个角色全覆盖）接入 `MaterialPalette.schemes`，并把 `Palette.color-scheme` 接到应用主题（auto / light / dark），两处滚动条及后续 M3 组件全部跟随应用主题。

### 工程

- **列表化改造触及 `ui/app.slint` / `src/ui_state.rs` 的 300 行上限**：`ui/app.slint` 拆掉侧栏时代遗留的空 `body-row` 包裹层、把 M3 色板应用抽成 `apply_palette()` 回调（去掉两份重复的 `changed` 块），正文回到 294 行；`src/ui_state.rs` 拆出 `src/ui_state/config_io.rs` 后正文 282 行。`ui/app.slint` 里新建的 `ui/main-area.slint` 承担主列表工作区（SubBar + BatchBar + ListArea），排序菜单浮层仍在 app.slint 保证渲染在最上层。
- **新增/删除的文件**（按职责拆分）：新增 `src/docker/raw_http.rs`（裸 HTTP 请求：Unix socket + chunked 解码，绕开 bollard 未建模的 `Volumes` 键）；新增 `src/ui_rows/group_totals.rs`（分组资源汇总：`GroupTotals` 累加组内成员的 CPU / 内存 / 磁盘 + 文本格式化；从 `compose_tree.rs` 拆出以守住 300 行上限，`compose_tree.rs` 正文 297 行）；新增 `ui/list-area.slint`（四个视图的列表宿主 + 空态 + 背景点击层）、`ui/image-list.slint` / `ui/network-list.slint` / `ui/volume-list.slint`（三个表格列表）、`ui/components-list.slint`（`ListCols` 列宽契约 + `ListHeadCell` 表头单元格）、`ui/ledger-tree-row.slint`（项目带 / 服务带 delegate）、`src/callbacks_sort.rs`（三个资源列表的排序回调）；删除 `ui/cards.slint` / `ui/card-image.slint` / `ui/card-netvol.slint` / `ui/compose-tree.slint`（卡片网格与侧栏树作废）、`src/compose_scope.rs`（`ComposeScope` 范围筛选整体作废，只留 `compose_collapsed`）。`src/ui_rows/compose_tree.rs` 改写为台账树行构建（`KIND_CONTAINER` / `KIND_PROJECT` / `KIND_SERVICE` + 分组键生成），其单测拆到 `src/ui_rows/compose_tree/tests.rs`（正文 159 行，与 `follow_runtime/tests.rs` 同一写法）以守住 300 行上限，`src/ui_rows/images.rs` / `netvol.rs` 补排序。
- **AGENTS.md 组件库描述与实际实现不符**：文档写「用了 Modal（inherits Modal），项目自己的 DialogShell 在 Modal 上盖了自定义 card」，但 `ui/components-dialog.slint` 实际是手搓的 `inherits Rectangle`，从未 import Material Modal。已按实际实现改写，并把 Material Modal 的坑表换成项目 DialogShell 的真实约束（TouchArea 的 100% 对 Rectangle 父级不可靠、slot 覆盖层级、`@children` 唯一性等），另补「M3 接项目主题」一节：全局属性赋值语句不合法、必须经本组件属性中转、赋值不会打断 `<=>` 绑定（依据 `i-slint-core-1.18.1` 源码）、M3 滑块自动隐藏时的像素验收姿势。同步更新 README / architecture.md / docs/arch/ui-interaction.md 的模块地图与文件行数。

## 0.3.4 - 2026-10-20

### 修复

- **排序状态与上下箭头偶发对不上**：排序状态有两个写入方——UI 回调改了 `AppState` 却没写 Slint 属性，只有 consumer 的 3s 心跳才回写，且回写的是锁内快照的旧值。用户改完排序后心跳写回的仍是旧方向，箭头最长滞后 3s，甚至与实际排序方向相反。现改为回调在 UI 线程同步写 `sort_field` / `sort_desc`（与筛选 / 视图同一套路），consumer 只刷数据不回写用户操作过的状态；另加 `AppState::rows_epoch`，consumer 应用行模型前比对 epoch，锁内建行、锁外应用期间排序条件被改时丢弃这批旧行。
- **点排序方向箭头没反应（只会打开菜单）**：排序按钮的外层 `TouchArea` 声明在 `HorizontalLayout` 之后，Slint 按声明顺序命中，外层热区盖住了布局内箭头自己的 `TouchArea`，`set_sort_dir()` 永远收不到点击。已把按钮热区移到布局之前（与 `Chip` / `ViewTab` 的 `StateArea` 写法一致），方向箭头恢复可点：点箭头直接翻转升/降序，点按钮其余部分仍然展开排序菜单。

## 0.3.3 - 2026-10-20

### 修复

- **历史 Release 页面的更新日志没能回填**：回填步骤用 `git tag --list` 列历史版本，但 `actions/checkout` 默认 shallow clone，仓库里只有触发流水线的那个 tag，取不到任何历史 tag，回填循环空转。改用 `gh release list`（API）列 release，与 clone 深度无关；immutable release 改不了则跳过并告警，不影响本次发布。

## 0.3.2 - 2026-10-20

### 修复

- **GitHub Release 页面没有更新日志**：工作流只用 `generate_release_notes`，而本仓库没有 PR，GitHub 自动生成的正文只有一行 `**Full Changelog**: <compare 链接>`，发出去的版本在发布页面上看不到任何更新日志。现在新增 `scripts/release-notes.sh` 从 `CHANGELOG.md` 抽出对应 `## [X.Y.Z]` 段落，由工作流以 `body_path` 传给发布步骤（`generate_release_notes` 保留，compare 链接追加在后面）；抽不到段落时流水线直接失败，避免发出没有更新日志的版本。另加「回填历史 Release 更新日志」步骤，把流水线修好之前发的 0.3.0 / 0.3.1 页面正文补齐（immutable release 改不了则跳过，不影响本次发布）。
- **发版流程漏掉版本更新日志这一步**：`docs/git-flow.md` 的发版流程写着「两处必须一致」却列了三项，hotfix 流程更是完全没有版本同步与 CHANGELOG 步骤。现已补齐三处同步的可执行动作、hotfix 的完整 6 步、门禁步骤与两次推送（tag 必须单独推），并新增 `scripts/check-version.sh` 核对 Cargo.toml / deb control / CHANGELOG 段落 / 底部链接 / 最新 tag 五项。

## 0.3.1 - 2026-10-20

### 修复

- **面板坞（Dock）显示「未识别程序」、图标变成通用占位图**：Slint 1.18 的 winit backend 只有在 `WindowInner::xdg_app_id()` 有值时才调用 `with_name(app_id, "")`，本项目从未设置过 → Wayland toplevel 完全没有 app_id（`WAYLAND_DEBUG` trace 里查不到 `xdg_toplevel.set_app_id`），GNOME Shell 无法把窗口匹配到 `docker-panel.desktop`。现在于 `MainWindow::new()` 之后、`ui.run()` 之前在 Wayland 下显式调用 `slint::set_xdg_app_id("docker-panel")`；X11 保持不设（winit 用 argv[0] 回退生成 `WM_CLASS`，显式设置会让 class 段变空）。

## 0.3.0 - 2026-10-20

### 新增

- **UI 全面重构（slint-ui-overhaul spec）**：主题系统（浅/深/auto 三态 + 22 语义色令牌）、顶栏+筛选栏+卡片网格+底栏+右侧抽屉布局、四种卡片组件、自定义 Tooltip、抽屉三 Tab（详情/日志/环境）、拉取/清理对话框。
- **本地化 i18n（gettext .po 按 locale 选择）**：`translations/zh_CN/LC_MESSAGES/docker-panel.po` 编译期嵌入二进制，`slint::select_bundled_translation` 按系统 locale（zh* → zh_CN）选择，未命中回落英文源串。修复 select 调用时机（必须在第一个组件创建之后，否则 `NoTranslationsBundled`）。
- **配置持久化**：`src/config.rs` 持久化 theme/view/filter/sort/search/log_follow 到用户配置目录 JSON（directories 定位 + 原子写），启动恢复、变更即存、退出落盘。
- **全局快捷键**：Ctrl+K 聚焦搜索、Ctrl+R 刷新、Ctrl+1~4 切换容器/镜像/网络/卷视图、Esc 关闭抽屉/弹窗。实现于 app.slint 根级 FocusScope（capture-key-pressed），启动时延时焦点引导保证快捷键零点击可用；Esc 关闭弹层后主动归还焦点。
- **网络/卷视图搜索过滤**：搜索词同时过滤网络（名称/driver/scope/ID）与卷（名称/driver/挂载点），搜索/筛选/排序回调即时重建列表（网络/卷不在 3s 定时刷新内）。

### 变更

- **日志流自愈**：`follow_logs` 返回 `LogStreamOutcome`，Docker 侧错误按 1s→2s→4s→8s→10s 退避自动重连（可取消；**连续失败预算 8 次耗尽后转 30s 低频保活，永不放弃跟随**）；运行中容器遇到 EOF 同样自愈重连，容器已停止/被删除则结束流并提示「日志流已停止」；超过 180s 无任何日志判定连接挂死并走**保活**分支（静默重连、不计失败预算、不打扰用户）；容器被删除（HTTP 404）等致命错误直接结束流，避免僵尸任务。**容器是否还活着一律由存活性探针 `probe_container` 判定**（`Running`/`Stopped`/`Gone`/`Unreachable`），不再用跨流共享的 running 标志。每条流持有独立存活标志，`ensure_follow` 依据「id 相同且流仍存活」判定幂等，消除 `LogStreamEnded` 未 drain 窗口内切 Tab 不建流的问题。日志流状态走独立通道（带 epoch 过滤），显示在日志面板工具栏，不占用底部状态栏；三态文案唯一定义在 `src/log_status.rs`：「日志流中断，正在重连…」/「日志流已恢复连接」/「日志流已停止」。
- **日志面板改为虚拟化行模型（卡顿根治）**：旧实现把整段日志塞进一个 `TextInput`，每来一行日志都要让软件渲染器重排 + 重绘全部缓冲行（实测 500 行时吃掉一个 CPU 核）。新实现是**虚拟化 `ListView`**（逐行 `LogLineRow` delegate，只实例化视口内的行），且行模型是日志窗口的**镜像**——用「全局行流位置」对齐，能追加就追加（`LogSyncPlan::Append`，只 `extend`，可见行不重排），窗口裁剪过前段才整体重建一次（`LogSyncPlan::Reset`）。日志窗口上限从 500 行提到 **2000 行**（分块裁剪，保留 1000 行），「复制日志」与面板所见一致。
- **日志投递改行批（`Msg::LogBatch`）**：`follow_logs` 不再逐行 `tx.send`（洪峰下每行唤醒一次 consumer 形成惊群，实测 CPU 240%+），改为攒批投递（满 1024 行或距首行 60ms 发一条），空闲超时改用**常驻 `Sleep`**（每行只重置截止时间，不再逐行新建 `timeout`），每行只做一次 UTF-8 校验 + 一次堆分配。`Msg::LogLine(u64, String)` → `Msg::LogBatch(u64, Vec<String>)`。
- **stats 采样改整轮打包（`Msg::StatsBatch`）**：6s 采样不再逐容器单发（卡片数值在 1~2 秒内分批阶梯跳动，感知为闪烁），整轮打包成一条消息，所有卡片同帧更新。`Msg::Stats` → `Msg::StatsBatch(Vec<(String, ContainerStatsSnapshot)>)`。
- **变化区域按列表独立标记**：`DrainResult` 的 `lists_changed` 拆成 `containers_changed / images_changed / networks_changed / volumes_changed`，一条 stats 只重建容器行，不再连带重建镜像/网络/卷（这些行没变还要逐行比对）。`apply_msg` 改为按值消费 `Msg`，日志批整批**移动**进缓冲（逐行 clone 在洪峰下直接打满 CPU）。
- **模块拆分（单文件 ≤300 行）**：main.rs → [src/consumer.rs]（Msg 泵 + 3s 刷新 interval）+ [src/bootstrap.rs]（6s stats 采样 + 首屏加载）；ui_state.rs → [src/detail_fmt/]（mod + container / image / netvol）+ [src/follow_runtime.rs]（日志流运行时）+ [src/ui_state/log_sync.rs]（日志窗口裁剪 + 行模型同步账）；卡片拆为 [ui/cards.slint] 网格容器 + card-container / card-image / card-netvol；行构建 → [src/ui_rows/]（mod + containers / images / netvol）；日志流拆为 [src/docker/logs.rs]（读流）+ [src/docker/log_types.rs]（结束原因/错误分类/退避常量）+ [src/docker/container_detail.rs]（inspect + 存活性探针）；新增 [src/render.rs]（CachedModel 差量同步）、[src/log_status.rs]（状态提示文案唯一定义处）、[src/callbacks_drawer.rs]、[src/callbacks_netvol.rs]、[ui/menu-layers.slint]（浮动菜单层）、[ui/drawer-log-row.slint]（日志行 delegate）。

### 修复

- **Release 流水线构建失败**：GitHub runner 未预装 fontconfig/freetype 开发包，`yeslogic-fontconfig-sys` 的 build script 找不到 `fontconfig.pc` 而 panic（0.2.2、0.3.0 两次发版的流水线都停在 `cargo build`）。工作流 apt 列表补 `libfontconfig1-dev`（连带 `libfreetype-dev` → `zlib1g-dev`/`libbz2-dev`/`libpng-dev`/`libbrotli-dev`），并在 `docs/git-flow.md` 记录该依赖与本地复现方法。
- **日志流自愈的静默缺口**：① 空闲超时（连接挂死）与真实错误共用失败预算，8 次后直接放弃跟随——改为 Idle 走独立保活分支，不计预算、永不放弃，预算耗尽转 30s 低频保活；② 容器被删除等致命错误零 UI 提示——非取消的结束一律提示「日志流已停止」；③ 「已恢复连接」只依赖首行日志且提示标志单向锁存——改为三个触发点（重连后首行日志 / Idle 结局 / 探针由不可达跃迁为可达）；④ 切换容器后旧流的状态提示残留在新容器面板——新增 `clear_log_panel` / `clear_log_status` 两个清除落点，`ensure_follow` 返回「是否新建流」驱动清除。
- **日志洪峰/高频 Msg 导致 UI 卡死**：consumer 改为单批最多 2048 条的有界 drain + 120ms UI 节流；日志洪峰只**追加**日志行模型，不再每收一条日志就重建容器/镜像/网络/卷/抽屉。锁持有时间与 UI invoke 次数均变为有界，点击/搜索不再被饿死。
- **日志行模型随缓冲整表错位**：旧环形缓冲每来一行就挤掉最旧一行，整表索引每行错位一次，Slint 的 ListView 每次都把可见行标记为脏并重新排版——这是卡顿主因。改为分块裁剪（攒够 1000 行才整体搬移一次）+ 追加式行模型，稳态下可见行完全不重排。
- **状态栏结果永不恢复**：复制日志 / 清空日志 / 复制字段值直接写状态栏后一直停在结果上（看起来像卡住）。新增 `ui_apply::status_toast`，2s 后自动恢复「就绪」；期间若被其它消息改过则不覆盖（避免旧定时器盖掉新结果）。
- **Tooltip 气泡与按钮脱节**：`Tip.btn_h` 写死 32px 且从不随悬停元素更新，翻转（下方空间不足时向下弹）时气泡与按钮之间出现空隙。改为由悬停元素写入真实高度（`IconBtn.size` / `Dot.dot_size`），气泡箭头重新贴住按钮下沿。
- **Docker 无响应导致数据“冻住”**：列表 / stats / inspect / 卷占用调用统一 10s 超时；3s 刷新增加 in-flight 去重，避免慢守护进程下任务无限叠加耗尽 tokio 工作线程。
- **关窗后进程不退出**：主题监听的 dconf 阻塞读移到独立 reader 线程，监控线程用 200ms `recv_timeout` 检查 shutdown；轮询回退路径同样 200ms 醒来，`theme-monitor` join 不再永久阻塞。
- **抽屉日志交互**：关闭滚动容器的左右拖拽平移；日志按 `char-wrap` 折行消除提前换行留白；自动跟随在内容高度变化时贴底，关闭跟随后视口保持不动；切容器时同步清空旧日志行并取消旧日志流，避免不同容器日志串台；工具条 Clear 以 `tail=0` 重启当前跟随流，清空前的排队日志不会回填。
- **旧日志回填/串台**：日志行携带 stream epoch，consumer 只接受当前流；clear/切容器后队列里的旧行直接丢弃。`apply_ui` 构建的日志行增量也带 buffer epoch 校验，避免已投递的 UI invoke 把旧行写回。日志流自然结束发送 `LogStreamEnded(epoch)`，仅当前流清空 `follow_id`。
- **日志续流重复**：流自然结束后缓冲仍在，`ensure_follow` 改用 `tail=0` 续流，避免切回日志 Tab 时重放最近 200 行；`history_done` 在收到首条日志，或在有缓冲/活动流时 Clear 后置位，空历史/首流失败仍可 `tail=200` 重试；空缓冲且无活动流时 Clear 不置位，避免跳过之后的启动日志。`LogStreamEnded` 同时释放 cancel sender。
- **consumer 更新延迟**：有待更新消息时按 120ms 节流窗口剩余时间等待，最坏 UI 应用延迟由约 200ms 收敛到约 120ms；无变化的批次（例如只有被丢弃的旧日志）不再触发 apply/invoke。
- **抽屉环境挂载布局**：挂载项按 chip 行渲染，端口/网络/挂载盒宽度与复制按钮对齐，修复右侧裁切。
- **抽屉详情代码盒键值布局**：环境 Tab 的 `KEY=value` 行原两段 Text 无 stretch 划分，键名被摊宽、长值溢出容器；改为键名自然宽、值吃满剩余宽度并自动换行。
- **抽屉日志 Tab 不拉流**：切到「日志」Tab 未建立 follow 日志流（仅切 Tab 不请求）。新增 `AppState::ensure_follow`（按 id 幂等建流，避免重复 follow），容器选中与 Tab 切换两条路径统一调用。
- **卡片「···」菜单点外部不关闭**：新增卡片区背景点击层（`CardsArea` 根 `TouchArea`）并让卡片 select 前置 `CardMenu.close()`，点击其它卡片或空白处均收起菜单。
- **拉取弹窗缺原型要素**：补齐副标题、`Image`/`Progress` 字段标签、输入框 placeholder（`nginx:latest`）、常显进度条与状态文本（`等待拉取…`）。
- **清理弹窗缺原型要素**：补齐副标题、四行资源图标（▢/▣/◇/▤）、各类型数量回填、深色勾选态复选框、头/脚分隔线。
- **排序菜单锚点偏移**：改为左对齐锚定排序按钮（`menu_x = 按钮 absolute-position.x`）、宽 120px。
- **图标字形 tofu**：日志工具栏/顶栏/卡片菜单的 `⏸`/`⧉`/`🗑` 等字形系统字体缺失（仅 Noto Color Emoji/Math 覆盖 → 显示豆腐块），换为系统可渲染字形（`‖`/`❐`/`⌫`）。
- **网络详情容器数英文回退**：Rust 侧 `trf("{0} containers")` 命中 po 的复数条目（键为 `msgid\0msgid_plural`）失败而回落英文；新增 `i18n::trfp`（复数翻译，对齐 Slint `@tr("sing" | "plural" % n)`），网络详情容器数现为「N 个容器」。
- **Esc 关闭弹层后焦点悬空**：条件渲染移除弹窗后其内部焦点丢失导致快捷键失效，Esc 分支末尾 `global-shortcuts.focus()` 归还焦点。
- **顶栏/底栏/Chip/Stat 垂直对齐**：Slint 1.18 HorizontalLayout 默认 `cross-axis-alignment: stretch` 只让 Text 撑满居中，有固定尺寸的 Rectangle/Dot/Path/IconBtn 贴顶。给 TopBar/FootBar 根、OvItem、Chip 基类、Stat 内部、容器卡片 `.c-res` 等 HorizontalLayout 统一加 `cross-axis-alignment: center`；同时去掉 VCenterText 的 `vertical-stretch: 1`（center 模式下无效）。
- **卡片底部内容被切割**：四张卡片的 VerticalLayout 设了 `height: parent.height - 16px` 固定约束 + `clip: true`。cross-axis:center 后子元素按 preferred-height 计算，最挤情况（ports 行 + compose 标签）恰满 73px 零余量被切。修复：① card_h 从 89px 增到 140px；② 四张卡片 VerticalLayout 全部去掉固定 height 改 preferred-height 自适应。装饰元素（状态条/分隔线）保留 `parent.height - Npx` 正确用法。
- **drawer.slint 编译阻断**：TextInput 非法属性 `min-height(100%)` → `height(100%)`（Slint 只允许 width/height/preferred-* 百分比）；Flickable/logbox/Rectangle 缺失 3 个闭合大括号；文件末尾多余 1 个闭合大括号。

### 移除

- 旧三栏布局（Sidebar + 内嵌 DetailPanel）由新布局与右侧 Drawer 取代。

## 0.2.3 - 2026-10-17

### 新增

- **右键上下文菜单**：容器行 / 镜像行右键弹出 ContextMenuArea，容器菜单含"查看详情/日志/启停/重启/删除"5 项，镜像菜单含"查看详情/删除"2 项。行尾按钮保留作为快捷操作。
- **表头点击排序**：容器列表可按服务名称 / 运行状态 / CPU% / 内存 4 列排序。点击当前排序列切换升/降序，点击不同列切换排序列。排序状态保持在 AppState 里，刷新不丢失。按状态/CPU/内存排序时自动关闭 Compose 分组视图。

### 修复

- **Slint padding 警告**：detail-panel / image-detail-panel / log-panel 中 Text 元素的 padding-top/bottom 改用 VerticalBox 包裹，release build 零警告。

## 0.2.2 - 2026-10-16

### 新增

- **镜像详情面板**：点击镜像行 → `inspect_image` → 右侧面板切到第 3 Tab（镜像），显示 RepoTag / 创建时间 / 作者 / 大小 / 平台 / Entrypoint / Cmd / 工作目录 / 暴露端口 / Volumes / Labels / Env 共 14 字段。
- **网络 Tab 真实容器计数**：从容器列表反推每个网络的连接容器数，零额外 API 调用，网络行右侧实时显示。

## 0.2.1 - 2026-10-16

### 新增

- **Stats 资源监控**：容器列表新增 **CPU% / 内存使用 / 网络流量** 三列。双采样算法（`compute_cpu_delta`）用 tokio 6s interval 并发 join_all 拉所有 running 容器 stats，首次采样前 6s 显示 0%。
- **网络 Tab + 卷 Tab**：主界面 Tab 栏从 2 个扩展到 **4 个**（容器/镜像/网络/卷），主骨架抽离为 `ui/list-area.slint`（TabBar + ListArea）。
- **Compose 分组**：容器行按 `compose_project` 排序 + 分组标题行渲染（📁 Compose Project: xxx），ListView delegate 内 `is_group_start` 属性触发分组行。
- **日志流面板**：右侧第二 Tab（LogPanel）用 bollard `follow_logs` Stream → `tx.send(Msg::LogLine)`，AppState.logs 环形缓冲 cap=500。
- **Labels section**：详情面板最后一节，`ContainerDetail.labels` 格式化为多行 `key=value` 字符串显示。
- **操作完成立即刷新**：ActionDone / PullDone / CleanupDone 消息到达后 consumer 线程在锁内直接 `s.refresh()`，不等 3s Timer 周期，容器启停/拉镜像/清理后列表秒级刷新。
- **优雅退出**：consumer 线程 `recv_timeout(200ms)` + `AtomicBool shutdown`，`ui.run()` 返回后设 flag → join consumer → state drop → Runtime drop 自动 shutdown。窗口关闭不再依赖 OS 回收。
- **Slint MCP debug_info**：build.rs 加 `with_debug_info(true)`，`SLINT_EMIT_DEBUG_INFO=1` 环境变量支持 Slint inspector。

### 架构调整

- **Slint Timer → tokio interval**：软件渲染器 + MCP 模式下 Slint Timer 不触发（连 debug eprintln 都没有），改为 `rt_h.spawn(async { tokio::time::interval(...); loop { tick().await; } })`。定时刷新 3s + Stats 6s 都走 tokio interval。
- **Stats 必须 spawn 在 runtime 里**：`state.rt.handle().clone()` 先从 Mutex 里 clone handle + tx + running ids，drop lock 后 spawn。Stats 写入 `state.stats_prev: HashMap<String, ContainerStatsSnapshot>` 双采样缓冲。
- **跨文件 global 不可见**：Slint 1.14 的 AppActions global 必须在 app.slint 里定义，其他 .slint 文件通过 component callback property 注入（`ListArea.container_click(id) => { AppActions.container_select(id); }`）。
- **drain_messages 统一处理 Stats**：每条 Msg::Stats 先写回 containers（累积更新），再一次性 match 更新列表/Detail/Logs——去掉之前的 `handle_one` 10 参数函数。

### 工程重构

- **app.slint 354 → 129 行**：TabBar + ListArea 抽离到 `ui/list-area.slint`（137 行），DetailPanel + LogPanel + 自绘 Tab 抽离到 `ui/detail-log-panel.slint`（89 行）。
- **ui_state.rs 314 → 253 行**：去掉参数爆炸的 `handle_one` 函数。
- **新增 7 个文件**：
  - `src/docker/stats.rs`（88 行）：fetch_stats + compute_cpu_delta
  - `src/docker/netvol.rs`（53 行）：list_networks + list_volumes（bollard 0.21 API 坑条）
  - `src/ui_rows.rs`（132 行）：4 种 Slint 行构建 + Compose 分组排序
  - `ui/list-area.slint`：4 Tab + 4 个条件渲染列表区（callback 注入）
  - `ui/network-views.slint`：NetworkRowDelegate + VolumeRowDelegate
  - `ui/detail-log-panel.slint`：右侧详情/日志面板（条件渲染 + 自绘 Tab 头）
  - `ui/actions.slint`：AppActions global 定义（独立文件供跨文件可见性测试备用）

### bollard 0.21 坑条修复

- `StatsOptionsBuilder` 路径：`bollard::query_parameters::StatsOptionsBuilder`（不是 `bollard::stats::*`）
- `list_networks`：不用 `<String>` 泛型，用 `Some(ListNetworksOptionsBuilder::default().build())`
- `list_volumes`：`list_volumes(None::<ListVolumesOptions>)` 需要 type annotation
- `ContainerStatsResponse.networks`：`Option<HashMap<String, ContainerNetworkStats>>`，`rx_bytes/tx_bytes` 是 **u64**（不是 `Option<u64>`）
- `docker.stats()` 返回 Stream：`.next().await` 取第一帧

## 0.2.0 - 2026-10-16

### 完全重写

- **UI 框架**：从 egui/eframe → **Slint 1.14** 原生 GUI。
- **渲染器**：wgpu/Vulkan → **纯软件渲染器**（`renderer-software` + `systemfonts`），零 GPU 依赖。
- **二进制体积**：40M+ → **12M**（`opt-level="z"` + LTO + strip + `panic="abort"`）。
- **资源占用**：idle RSS **33MB**，idle CPU **≈ 0%**（事件驱动，consumer 线程 `rx.recv()` 阻塞，替代旧 200ms 轮询）。

### 功能收敛（极简 Docker Desktop Base）

保留核心容器/镜像管理，移除 v0.1.x 的 Compose 分组、日志窗口、资源监控折线图、行内排序、多选批量、右键菜单等非"桌面管理基础版"功能。

### 新增

- **Pull 弹窗**：输入镜像名 → Docker API 实时进度 → 完成自动关闭。
- **Cleanup 弹窗**：3 复选框（stopped/dangling/unused）→ 执行 prune → 结果汇报。
- **Docker 连接状态角标**。
- **Slint MCP server**（`--features slint/mcp` + `SLINT_MCP_PORT=8080`）：直接从 Slint software renderer 拿 framebuffer 做截图，绕过 Wayland/GNOME 安全链。

### 工程

- 架构：**主线程** `ui.run()` + `slint::Timer::Repeated(3s)` → 定时触发 refresh；**consumer 线程** `rx.recv()` 阻塞 → 收到消息 → `invoke_from_event_loop` 用 `Weak<MainWindow>` 升级后更新 Slint Model；**tokio multi_thread** 执行 bollard API。
- **模块**：`src/main.rs`（入口）+ `src/callbacks.rs`（UI 回调绑定）+ `src/ui_state.rs`（AppState + drain_messages）+ `src/models.rs` + `src/slint_gen.rs`（include_modules! 集中入口）+ `src/docker/*`（bollard 封装）+ `ui/*.slint`（Slint 标记分 **5 文件**：app 组装层 + models 数据桥 + delegates 行视图 + panes 横向 strip + dialogs 弹窗）+ `build.rs`。
- **文件 ≤ 300 行**：所有 `.rs` 和 `.slint` 文件正文均 ≤ 300 行。原 app.slint 387 行 → 先拆 3 文件（app/delegates/dialogs）→ 再拆 5 文件（加 models/panes），最终 app.slint 只剩 ~148 行骨架（纯 import 组装 + AppActions global + MainWindow 壳）；Slint 文件全部放 `ui/` 目录；delegates.slint 通过 callback 属性注入代替 AppActions global 直依赖，避免跨文件 global 可见性 + Rust glob import 问题。
- **Packaging**：`Depends` 移除 `libgl1`（软件渲染不需要）。

### 移除

- vendor/egui-0.36.2 目录（整个 egui crate 及 eframe、wgpu 传递依赖）。
- src/app/、src/widgets/、src/utils/ 三个旧模块。
- assets/MaterialIcons-Regular.ttf（Slint software-renderer-systemfonts 用系统字体）。
- 200ms 后台轮询循环。

[0.8.1]: https://github.com/pengtang1024/docker-panel/compare/0.8.0...0.8.1
[0.8.0]: https://github.com/pengtang1024/docker-panel/compare/0.7.19...0.8.0
[0.9.3]: https://github.com/pengtang1024/docker-panel/compare/0.9.2...0.9.3
[0.10.1]: https://github.com/pengtang1024/docker-panel/releases/tag/0.10.1
[Unreleased]: https://github.com/pengtang1024/docker-panel/compare/0.13.3...develop
[0.24.1]: https://github.com/pengtang1024/docker-panel/compare/0.24.0...0.24.1
[0.24.0]: https://github.com/pengtang1024/docker-panel/compare/0.23.0...0.24.0
[0.23.0]: https://github.com/pengtang1024/docker-panel/compare/0.22.0...0.23.0
[0.22.0]: https://github.com/pengtang1024/docker-panel/compare/0.21.0...0.22.0
[0.21.0]: https://github.com/pengtang1024/docker-panel/compare/0.20.1...0.21.0
[0.20.1]: https://github.com/pengtang1024/docker-panel/compare/0.20.0...0.20.1
[0.20.0]: https://github.com/pengtang1024/docker-panel/compare/0.19.0...0.20.0
[0.19.0]: https://github.com/pengtang1024/docker-panel/compare/0.18.3...0.19.0
[0.18.3]: https://github.com/pengtang1024/docker-panel/compare/0.18.2...0.18.3
[0.18.2]: https://github.com/pengtang1024/docker-panel/compare/0.18.1...0.18.2
[0.18.1]: https://github.com/pengtang1024/docker-panel/compare/0.18.0...0.18.1
[0.18.0]: https://github.com/pengtang1024/docker-panel/compare/0.17.0...0.18.0
[0.17.0]: https://github.com/pengtang1024/docker-panel/compare/0.16.0...0.17.0
[0.16.0]: https://github.com/pengtang1024/docker-panel/compare/0.15.0...0.16.0
[0.15.0]: https://github.com/pengtang1024/docker-panel/compare/0.14.0...0.15.0
[0.14.0]: https://github.com/pengtang1024/docker-panel/compare/0.13.3...0.14.0
[0.13.3]: https://github.com/pengtang1024/docker-panel/compare/0.13.2...0.13.3
[0.13.2]: https://github.com/pengtang1024/docker-panel/compare/0.13.1...0.13.2
[0.13.1]: https://github.com/pengtang1024/docker-panel/compare/0.13.0...0.13.1
[0.13.0]: https://github.com/pengtang1024/docker-panel/compare/0.12.3...0.13.0
[0.12.3]: https://github.com/pengtang1024/docker-panel/compare/0.12.2...0.12.3
[0.12.2]: https://github.com/pengtang1024/docker-panel/compare/v0.12.1...v0.12.2
[0.12.1]: https://github.com/pengtang1024/docker-panel/compare/0.12.0...v0.12.1
[0.12.0]: https://github.com/pengtang1024/docker-panel/compare/0.11.0...0.12.0
[0.11.0]: https://github.com/pengtang1024/docker-panel/releases/tag/0.11.0
[0.10.0]: https://github.com/pengtang1024/docker-panel/releases/tag/0.10.0
[0.9.4]: https://github.com/pengtang1024/docker-panel/releases/tag/0.9.4
[0.9.2]: https://github.com/pengtang1024/docker-panel/compare/0.9.1...0.9.2
[0.9.1]: https://github.com/pengtang1024/docker-panel/releases/tag/0.9.1
[0.9.0]: https://github.com/pengtang1024/docker-panel/releases/tag/0.9.0
[0.8.3]: https://github.com/pengtang1024/docker-panel/compare/0.8.2...0.8.3
[0.8.2]: https://github.com/pengtang1024/docker-panel/compare/0.8.1...0.8.2
[0.7.19]: https://github.com/pengtang1024/docker-panel/compare/0.7.18...0.7.19
[0.7.18]: https://github.com/pengtang1024/docker-panel/compare/0.7.17...0.7.18
[0.7.17]: https://github.com/pengtang1024/docker-panel/compare/0.7.15...0.7.17
[0.7.15]: https://github.com/pengtang1024/docker-panel/compare/0.7.14...0.7.15
[0.7.14]: https://github.com/pengtang1024/docker-panel/compare/0.7.13...0.7.14
[0.7.13]: https://github.com/pengtang1024/docker-panel/compare/0.7.12...0.7.13
[0.7.12]: https://github.com/pengtang1024/docker-panel/compare/0.7.11...0.7.12
[0.7.11]: https://github.com/pengtang1024/docker-panel/compare/0.7.10...0.7.11
[0.7.10]: https://github.com/pengtang1024/docker-panel/compare/0.7.9...0.7.10
[0.7.9]: https://github.com/pengtang1024/docker-panel/compare/0.7.8...0.7.9
[0.7.8]: https://github.com/pengtang1024/docker-panel/compare/0.7.7...0.7.8
[0.7.7]: https://github.com/pengtang1024/docker-panel/compare/0.7.6...0.7.7
[0.7.6]: https://github.com/pengtang1024/docker-panel/compare/0.7.5...0.7.6
[0.7.5]: https://github.com/pengtang1024/docker-panel/compare/0.7.4...0.7.5
[0.7.4]: https://github.com/pengtang1024/docker-panel/compare/0.7.3...0.7.4
[0.7.3]: https://github.com/pengtang1024/docker-panel/compare/0.7.2...0.7.3
[0.7.2]: https://github.com/pengtang1024/docker-panel/compare/0.7.1...0.7.2
[0.7.1]: https://github.com/pengtang1024/docker-panel/compare/0.7.0...0.7.1
[0.7.0]: https://github.com/pengtang1024/docker-panel/compare/0.6.4...0.7.0
[0.6.4]: https://github.com/pengtang1024/docker-panel/compare/0.6.3...0.6.4
[0.6.3]: https://github.com/pengtang1024/docker-panel/compare/0.6.2...0.6.3
[0.6.2]: https://github.com/pengtang1024/docker-panel/compare/0.6.1...0.6.2
[0.6.1]: https://github.com/pengtang1024/docker-panel/compare/0.6.0...0.6.1
[0.6.0]: https://github.com/pengtang1024/docker-panel/compare/0.5.0...0.6.0
[0.5.0]: https://github.com/pengtang1024/docker-panel/compare/0.4.4...0.5.0
[0.4.4]: https://github.com/pengtang1024/docker-panel/compare/0.4.3...0.4.4
[0.4.3]: https://github.com/pengtang1024/docker-panel/releases/tag/0.4.3
