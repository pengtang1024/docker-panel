# 架构设计（总纲）

> **一句话**：本文件是 docker-panel 的架构入口——技术栈精确版本、模块地图、依赖方向与文件规范；具体实现细节分散在 5 份主题文档里，本页负责告诉你**该读哪一份**。
>
> **适用范围**：改动代码、review PR、排查「为什么这样设计」之前先读本页。

**对应源码**：`src/main.rs`、`src/consumer/mod.rs`、`ui/app.slint`｜**主题文档**：见 §1

写代码时必须按精确版本的 API 写，禁止凭旧版本记忆。版本特有的 API 限制清单：Slint 见仓库根 `AGENTS.md`，bollard 见 [arch/docker-bollard.md](arch/docker-bollard.md)。

## 1. 主题文档导航

本页是总纲，具体主题各有唯一权威源。**改代码前先确认你要改的部分归哪一份管**：

| 文档 | 权威范围 | 什么时候读 |
|------|----------|------------|
| **本文件**（总纲） | 技术栈精确版本、模块地图与依赖方向、文件规范 | 第一次进仓库、不确定该看哪份 |
| [arch/threading.md](arch/threading.md) | 线程模型、消息流（`Msg` 变体 + 流水线）、Rust 回调绑定铁律、Rust 拆分原则 | 动 consumer / tokio 任务 / `Msg` / 锁 |
| [arch/ui-interaction.md](arch/ui-interaction.md) | Slint UI 模块交互（交互总图 + 4 种交互模式 + 文件清单）、Slint 拆分原则 | 动 `ui/*.slint`、加交互或弹窗 |
| [arch/list-layout.md](arch/list-layout.md) | 统一列表布局：四视图列表形态、台账内联 Compose 树、三个资源列表的表头排序、落点清单、验收标准 | 动台账 / 列宽 / 排序 / 分组带 |
| [arch/docker-bollard.md](arch/docker-bollard.md) | Docker 接入约定（活动主机 / SSH dial-stdio）、bollard 0.22 易踩坑速查（**唯一权威源**） | 调 Docker API、怀疑类型不对 |
| [arch/update-manifest.md](arch/update-manifest.md) | 自动更新的静态清单（`version.json`）与静态 CDN 分发：字段可信度、CI 生成顺序、三级回退链、失败降级、安全边界（**唯一权威源**） | 动更新检查 / 下载 / 校验 |

> [!IMPORTANT]
> 主题文档与总纲冲突时，**主题文档优先**（它是该主题的唯一权威源）；主题文档之间冲突时按 `docs/agents-rules.md` R3「架构优先」裁决，并在该文件记录冲突。

## 2. 技术栈（精确版本）

| 组件 | 精确版本 | Feature / 备注 |
|------|----------|----------------|
| Rust | stable（MSRV **1.99**） | edition 2021；`rust-toolchain.toml` 固定 stable 通道（rustfmt / clippy），`Cargo.toml` 声明 `rust-version = "1.99"`，CI 固定 `1.99.1` |
| Slint | **1.19.1** | `backend-winit` + `renderer-software` + `software-renderer-systemfonts` + `compat-1-18` + `std`；strict 模式已验证编译通过——详见 AGENTS.md「Slint 1.19 已验证的限制」 |
| slint-build | **1.19.1** | build-dependency；`compile_with_config` + `with_bundled_translations("translations")` |
| bollard | **0.22** | Docker Engine API 纯 async 客户端；`ssh` feature 提供 `connect_with_ssh_options`（远端 `docker system dial-stdio`）；`LogOutput` 是 struct 不是 tuple——详见 [arch/docker-bollard.md](arch/docker-bollard.md) |
| tokio | **1.x** | `rt-multi-thread` + `macros` + `time` + `sync` + `rt`（default-features=false）；必须多线程 runtime，不能 `current_thread`；spawn 前必须 `handle().clone()`——详见 AGENTS.md「tokio 1.x 版本关键用法」 |
| futures / futures-util | **0.3** | `futures-util` 提供 `StreamExt`（`.next().await`），需显式引入 |
| sha2 | **0.11** | 自动更新包 SHA-256 校验；HTTP 走系统 `curl`（不引入 TLS crate） |
| 渲染 | — | 纯软件渲染器（`renderer-software`），**无 Vulkan / GL / WGPU 依赖**，deb 包不依赖 `libgl1` |
| 构建优化 | — | `opt-level="z"` + LTO + `codegen-units=1` + `panic="abort"` + strip（release profile） |

## 3. 模块地图与文件交互

三层结构，**依赖严格单向**（上层可依赖下层，下层一律不反依赖）：

| 层 | 位置 | 职责 | 允许依赖 |
|----|------|------|----------|
| **组装层** | `src/main.rs`、`slint_gen.rs`、`callbacks*.rs` | CLI/单实例/i18n → `AppState` → `MainWindow` → 启动后台任务 → `ui.run()` | 以下全部 |
| **编排层** | `consumer/`、`ui_update/`、`ui_apply.rs`、`ui_rows/`、`bootstrap/`、`event_watch/`、`stale.rs`、`host_switch/` | 消息泵与节流、变化区域聚合、行构建、后台采样与事件订阅、主机切换与主机级任务代际 | 状态层 + Docker 层 |
| **状态层** | `ui_state*`、`models*`、`config.rs`、`hosts/`、`render.rs`、`follow_runtime.rs`、`detail_fmt/`、`batch.rs` | `AppState` 与纯数据结构、持久化（含 `hosts.json`）、主机注册表与建连、日志流运行时、详情格式化 | Docker 层 |
| **接入层** | `docker/*`、`update/*` | bollard 调用、裸 HTTP、更新检查与安装——**纯 async / 纯逻辑，不反依赖任何上层** | 无（仅第三方 crate） |
| **声明层** | `ui/*.slint` | Slint 声明：`app.slint` 是唯一组装入口 | 见 §4 |

<details>
<summary><b>逐文件职责（点击展开）</b></summary>

```text
docker-panel/
├── Cargo.toml                依赖：slint 1.19.1 / bollard 0.22（ssh）/ tokio / futures / serde / sha2 / portable-pty / vte / ab_glyph / fontdb / unicode-width / russh-sftp；workspace 成员 `launcher`；`[patch.crates-io]` 指向 vendor/bollard（remote_command/envs/batch_mode）、vendor/openssh（envs/batch_mode）与 vendor/i-slint-backend-winit（zbus 6 适配，锁 6.10.0）
├── rust-toolchain.toml       stable 通道 + rustfmt / clippy（本地统一；CI 另钉 1.99.1）
├── build.rs                  slint_build::compile_with_config + with_bundled_translations("translations")
│
├── src/                       Rust 层（R2 口径实测：全仓 src/**/*.rs 与 ui/**/*.slint 正文均 ≤300；历史超长文件已拆为目录模块/子文件）
│   ├── main.rs                组装入口：i18n → AppState → MainWindow → consumer/bootstrap 启动 → ui.run() → 优雅退出
│   ├── slint_gen.rs           include_modules!() 集中入口
│   ├── i18n/                  locale 检测 + 运行时语言切换（mod / po）+ Rust 侧 t()/trf()/trfp()
│   ├── config.rs              AppConfig 持久化（directories + 手写 JSON 原子写）
│   │
│   ├── consumer/              consumer 线程：动态 recv_timeout(≤100ms) + 分批 drain（≤2048）+ 120ms UI 节流（列表刷新由 event_watch 事件驱动）
│   ├── event_watch/           Docker `/events` 订阅：噪声黑名单过滤 + 400ms 双沿合并 + 断流退避重连（列表即时性来源，空闲零请求）
│   ├── bootstrap/             6s stats 采样 interval（整轮一次投递） + 30s 磁盘占用采样（容器可写层 + 卷占用，`/system/df`） + 首屏四列表加载 + inspect 首容器 + 守护进程版本查询（独立任务）+ 主题监听（均在活动主机切换后启动）
│   ├── host_switch/           主机切换编排：mod（switch_to / 启动 / 删除 / host_generation）、form（四页连接编辑器保存、完整连接测试与 add_ui 提示开关）、picker（添加主机候选只来自 ssh config 别名 / 并发 2 探测 / NeedsAuth 可交互添加 / 添加并连接且成功才激活）、target（SSH 目标串归一：粘贴 ssh 命令 / ssh:// / :port）、probe（非活动主机 30s 低频探测，并发上限 2；用户触发时 allow_ui=true）
│   ├── hosts/                 主机注册表：mod（对外 API）+ config（HostKind / SshConfig v2：user/port/多私钥/证书/ProxyJump/extra_options/AuthMode + 校验与 hosts.json schema 2 迁移）+ registry（HostStatus / HostRuntime / HostRegistry）+ connect（本地 unix 与 SSH dial-stdio + probe，接入 askpass 环境、known_hosts 预检与提交/丢弃凭据）+ ssh_config（`~/.ssh/config` 只读解析：Include 展开 + 具体 Host 别名枚举）+ ssh_probe（`ssh -G` 生效值解析含 known_hosts 路径 + SSH 预检 / 远端 docker info + 失败归因）+ store（`hosts.json` 原子读写）
│   ├── ssh/                   连接核心 + 终端 + SFTP + 隧道：config.rs（per-host ssh config 片段生成 + Include 系统/用户配置）、askpass.rs（broker/helper、会话凭据、commit/discard）、prompt.rs（askpass 与主机密钥确认共用应用内提示）、known_hosts.rs（ssh -G 路径、首次信任 / 变更替换）、host_keys.rs（ssh-keygen -F、ssh-keyscan 指纹、known_hosts 追加）、jump.rs（ProxyJump 逐跳解析与跳板机密钥确认）、terminal/（mod 入口 + manager 多标签注册表/open_container + session 单会话线程/PTY（Target::Ssh / Target::Container：本机 docker exec 或 SSH 远端命令）+ screen/ansi/sgr/input 屏幕与键盘 + render ab_glyph/fontdb 等宽 RGBA 帧）、sftp/（manager 全局入口 + worker 线程/current-thread runtime + ops 命令处理 + queue 共享传输队列 + client 连接 + transfer 分块/目录递归传输 + util 路径）、tunnel/（rules 持久化 + manager 通道 + worker 规则/状态 + process 进程启动/退出监控）
│   ├── stale.rs               采样过期判定：连续多轮无样本 → 边沿触发状态位（stats 3 轮 ≈18s / df 2 轮 ≈60s）
│   │
│   ├── models/                纯数据结构：Msg / ContainerInfo / ImageInfo / ContainerDetail / NetworkInfo / VolumeInfo / ImageDetail / ResourceSort
│   ├── models/update.rs       自动更新类型：UpdateInfo / InstallPlan / UnsupportedReason（models 层）
│   ├── batch.rs               BatchState 多选状态（purge_dead）
│   │
│   ├── ui_state/              AppState（Arc<Mutex<>> 可共享状态）+ 刷新去重/超时 + 日志流状态字段 + cleanup_counts + persist
│   ├── ui_state/log_sync.rs   日志窗口裁剪 + UI 行模型同步账（LogSyncPlan / trim_logs / log_sync_plan / commit_log_sync）
│   ├── ui_state/config_io.rs  AppState ↔ config.json 读写（字段搬运，越界值回落默认；从 ui_state 拆出）
│   ├── follow_runtime.rs      日志流运行时：建流（单流 / 分组合并多流共享取消信号）/退避重连/探针判定/保活降级/结局分类（从 ui_state 拆出）
│   ├── log_status.rs          日志流状态提示文案唯一定义处（4 条 i18n key：重连中 / 已恢复 / 已停止 / 洪峰抽样）
│   ├── render.rs              CachedModel 差量同步（sync_model：数据 PartialEq 相同则跳过 set_vec）+ 日志行模型 Append/Reset
│   ├── detail_fmt/            详情格式化：mod（公共 head/kv/format_bytes/network_counts）+ container / image / netvol
│   ├── ui_rows/               行构建：mod（hit_any 搜索命中）+ containers（容器台账行）/ ledger（概览带 + 台账入口）/ compose_tree（台账内联树行 + tests.rs）/ group_totals（分组资源汇总）/ images / netvol（网络/卷，含排序）/ sort（三个资源列表共用的「过滤→排序→映射」骨架）/ hosts（主机栏行）
│   ├── ui_update.rs           DrainResult + 有上限 drain_messages + Msg → 变化区域聚合（日志洪峰防护）
│   ├── ui_update/drain.rs     DrainResult：UiFlag 位掩码 + 声明宏生成 has_ui_changes / logs_only / merge
│   ├── ui_update/update.rs    自动更新消息 → AppState / DrainResult（从 ui_update 拆出）
│   ├── ui_apply.rs            apply_drawer / refresh_lists_now（搜索排序即时重建）+ clear_log_panel / clear_log_status / toast
│   │
│   ├── callbacks/             回调绑定中枢 + restore_config（含启动焦点引导 boot_tick）
│   ├── callbacks_container.rs 容器启停/重启/删除/logs/inspect（AppActions global）
│   ├── callbacks_drawer.rs    抽屉 Tab 切换（切到日志 Tab 触发 ensure_follow）
│   ├── callbacks_image.rs     镜像删除 / 选中（AppActions global）
│   ├── callbacks_netvol.rs    网络/卷选中与删除（AppActions global）
│   ├── callbacks_compose.rs   台账内联树回调（分组展开 / 收起 + 组操作：启动/停止/重启/删除/合并日志；compose_collapsed 的唯一写入方）
│   ├── callbacks_sort.rs      三个资源列表的表头排序回调（各自独立状态 + 持久化）
│   ├── callbacks_update.rs    自动更新回调：检查 / 安装 / 打开下载页 / 重启 / 三个配置开关
│   ├── callbacks_hosts.rs     主机栏与主机弹窗回调：切换 / 新增 / 编辑 / 删除 / 测试连接 / 保存（表单读写 `HostsState`）
│   │
│   ├── update/
│   │   ├── mod.rs             任务编排 + 启动调度（1h 节流）+ Msg 投递 + UI 视图快照
│   │   ├── discover.rs        更新发现三级回退：清单两级 → API 兜底（fetcher 可注入 + 单测）
│   │   ├── manifest.rs        清单解析 / 资产 URL 派生 / 与 checksums.txt 一致性断言（纯逻辑 + 单测）
│   │   ├── github.rs          GitHub Releases API（第 3 级兜底；系统 curl + JSON 解析，阻塞）
│   │   ├── version.rs         版本比较 / 资产选择 / checksums 解析（纯逻辑 + 单测）
│   │   ├── install.rs         环境探测 / 安装方式判定 / 验签 / 原子安装与自替换（deb 的 pkexec 仅兜底）
│   │   ├── install/managed.rs  启动器布局：versions/<v>/ + current 软链（零 root 安装）
│   │   └── install/download.rs 缓存目录 / curl 下载 / SHA-256 校验
│   │
│   └── docker/
│       ├── mod.rs             connect() + with_timeout（单次调用 10s 上限）+ pub use 重导出
│       ├── containers.rs      list / start / stop / restart / remove
│       ├── images.rs          list / pull（含进度闭包）/ remove
│       ├── logs.rs            follow_logs（Stream → 行批 tx.send，含空闲超时 + 复用定时器）
│       ├── log_batch.rs       行批投递：前缀拼接 / 正常段（每批解析最后一行推游标）/ 回放段投递
│       ├── log_ts.rs          时间戳游标：RFC3339Nano 解析 / 剥前缀 / 纳秒过滤 / 回放缓冲（纯逻辑）
│       ├── log_types.rs       日志流结束原因 / 错误分类 / 退避常量（纯类型，单测不依赖 Docker）
│       ├── stats.rs           fetch_stats + compute_cpu_delta（双采样 CPU%）
│       ├── netvol.rs          list_networks + list_volumes + volume_sizes（裸 HTTP 读 Volumes 键）
│       ├── raw_http.rs        裸 HTTP 请求（Unix socket + chunked 解码；bollard 未建模的接口）
│       ├── image_details.rs   inspect_image → ImageDetail
│       ├── container_detail.rs inspect_container + probe_container（存活性探针）
│       └── system.rs          cleanup prune + version（`/version` 守护进程版本，取不到由上层显示 `—`）
│
├── launcher/                  deb 内的 /usr/bin/docker-panel 验签启动器（独立 workspace 成员）
│   ├── src/main.rs            候选（用户副本 / deb 种子）+ 版本排序 + --print-target
│   ├── src/verify.rs          用户副本验签（checksums.txt + .sig + 运行体 sha256）/ 种子按 root 属主信任
│   ├── src/exec.rs            execveat(O_PATH fd)：校验与执行同一 inode
│   └── src/version.rs         版本解析与比较
│
├── translations/
│   └── zh_CN/LC_MESSAGES/docker-panel.po   gettext 翻译（编译期嵌入）
│
└── ui/                        Slint 层（正文均 ≤ 300 行）
    ├── app.slint              MainWindow：根级 global-shortcuts FocusScope（快捷键）+ 布局组装 + M3 色板接线
    ├── overlays.slint         窗口级浮层：排序菜单 / 卡片与分组菜单 / 弹窗 / 全局 TipLayer（声明在内容之后 → 最上层）
    ├── app-actions.slint      AppActions global：UI → Rust 的唯一回调入口
    ├── theme.slint            浅/深双套色板（石墨分层 + 钴蓝强调，surface/field/accent 等令牌）+ theme_mode 三态（is_dark 为 out）
    ├── material-theme.slint   M3 色板映射：Theme.* → MaterialScheme（49 角色全覆盖）
    ├── models.slint           ContainerRow / ImageRow / NetworkRow / VolumeRow / DetailPair / LogRow / LedgerSummary struct
    ├── hosts-state.slint      HostsState global：主机行数组 / 活动主机 / active_is_local / 切换中 + 新增编辑弹窗表单字段
    ├── sidebar.slint          宽屏侧栏（236px）：品牌/连接 + 主机区 + 资源/SSH 工作台导航 + 底部工具入口
    ├── sidebar-rail.slint     窄屏图标轨（64px）：主机状态点 + 资源导航 + 设置/更多；SSH 与工具收进浮出菜单
    ├── sidebar-parts.slint    侧栏条目：NavItem / HostItem（compact 模式右侧 tooltip）
    ├── rail-menu.slint        窄屏图标轨浮出菜单（SSH 工作台 / 更多）+ 窗口级浮层宿主
    ├── rail-menu-state.slint  RailMenu global：浮出菜单开关与锚点（图标轨 → 浮层）
    ├── host-dialog.slint      主机新增 / 编辑弹窗：导入 / 连接 / 认证 / 高级四页 + 测试连接与保存
    ├── page-header.slint      页面头部：标题/当前主机上下文 + 搜索 + 多选/刷新/拉取动作；<640px 两行式
    ├── page-header-search.slint 搜索框组件（放大镜/占位/清空/Ctrl+K 徽标），宽/窄页头共用
    ├── ssh-guard.slint        本机主机下 SSH 工作台引导页（终端/文件/隧道；添加主机入口）
    ├── sub-bar.slint          容器筛选/排序条：状态分段 chips + 排序；窄条收成过滤按钮（仅容器视图）
    ├── filter-menu.slint      容器状态筛选浮出菜单：全部 / 运行中 / 已停止 + 计数
    ├── list-area.slint        资源列表区：容器视图走台账，镜像/网络/卷走表格列表（含空状态 + 背景点击层）
    ├── main-area.slint        页面容器：PageHeader + 容器筛选/批量条 + ListArea / SshTerminal / SftpView / TunnelView
    ├── ssh-terminal.slint     SSH 终端工作区：标签/动作合一工具条 + 圆角终端卡片 + 空态 + 焦点 + 帧显示
    ├── terminal-state.slint   TerminalState global：终端帧/标签模型/活动会话/状态/焦点请求
    ├── sftp-view.slint        SFTP 文件页：远端/本地路径工具条 + 文件操作条 + 状态/进度 + 36px 文件表格 + 底部传输队列卡片
    ├── sftp-state.slint       SftpState global：连接/忙碌/路径/状态/进度/本地路径/选择/隐藏文件/文件行模型/传输任务模型
    ├── tunnel-view.slint      SSH 隧道页：两栏 = 规则列表（类型/绑定/目标/状态/启停）+ 规则编辑卡片（类型/绑定/目标/自动启动）
    ├── tunnel-state.slint     TunnelState global：规则列表 + 表单字段 + 状态
    ├── ledger.slint           容器台账区：列宽统一计算 + 表头（可点击排序）+ @material ListView 虚拟化行
    ├── ledger-row.slint       台账行 delegate（34px）：状态轨 / 勾选框 / 微条 / 行内操作
    ├── ledger-tree-row.slint  台账内联树分组带 delegate（项目带/服务带：箭头 + 色点 + 计数 + 组内资源汇总 + 组操作按钮，通栏）
    ├── ledger-band.slint      台账概览带：4 个计数 + CPU 占用 TOP4
    ├── ledger-cols.slint      台账列宽契约 global（表头与行共用同一组列宽）+ row_h 台账行高令牌
    ├── icon-paths.slint       Lucide SVG path commands 全局常量表（IconPaths，无环 DAG 叶子节点）
    ├── layout.slint           响应式断点 global（7 档宽度 + short 高度档 + gap/pad-x）
    ├── image-list.slint       镜像表格列表（inherits TableShell）：repo:tag · 大小 · 创建时间 + 行内 play/more
    ├── network-list.slint     网络表格列表（inherits TableShell）：名称 · driver · 子网
    ├── volume-list.slint      卷表格列表（inherits TableShell）：名称 · 大小 · 挂载点
    ├── components-list.slint  列表共用基件：ListCols 列宽契约 + ListHeadCell 表头单元格 + TableShell 表格外壳
    ├── skel.slint             骨架屏占位
    ├── foot-bar.slint         底栏：连接状态 + Docker 版本
    ├── batch-bar.slint        批量操作浮动栏
    ├── drawer-layer.slint     抽屉覆盖层：点击外部关闭捕获层 + 左缘投影渐变 + Drawer（绝对定位，不占布局宽度）
    ├── drawer.slint           右侧抽屉：详情/日志/环境 三 Tab（四种资源共用，滚动容器用 @material ScrollView+ListView）
    ├── drawer-detail-row.slint 详情/环境行（kv / 代码盒 / 挂载 chip）
    ├── drawer-log-row.slint   日志行 delegate（虚拟化 ListView 的一行 = 一条日志）
    ├── dialogs.slint          PullDialog + CleanupDialog 弹窗（继承 DialogShell）
    ├── update-dialog.slint    自动更新弹窗：版本对比 / 更新说明 / 进度 / 开关 / 安装与重启
    ├── settings-dialog.slint  设置弹窗：外观三选 + 自动更新三个开关（check/install/restart）
    ├── update-state.slint     自动更新 UI 状态 global（Sidebar / UpdateDialog / Rust 共享）
    ├── ui-state.slint         显示态 global（Sidebar / PageHeader / FootBar / MainArea / ListArea 与 Rust 共享）
    ├── menu-layers.slint      浮动菜单层：排序菜单 + 行「···」菜单（须在列表区之后渲染，否则被列表 clip 裁掉）
    └── components-*.slint     原子组件库按职能拆分：interact / nav / form / chip / align / state / empty / feedback / dialog
```

</details>

### 3.1 依赖方向（严格单向，无循环）

```text
main.rs
  ├── consumer/mod.rs → ui_state + ui_update + ui_rows + detail_fmt + render + ui_apply + slint_gen
  ├── bootstrap/mod.rs → docker::{fetch_stats, inspect_container, list_*, version, with_timeout}
  ├── ui_state/mod.rs → models/ + docker::{inspect_container, list_*, with_timeout} + follow_runtime
  │                   └ ui_state/log_sync.rs（子模块：日志窗口裁剪 + 行模型同步账）
  ├── follow_runtime.rs → docker::{follow_logs, probe_container, retry_delay, LogError, LogStreamEnd, ContainerReach} + log_status + models::Msg
  ├── ui_update.rs   → ui_state + models::Msg + docker::compute_cpu_delta
  ├── ui_apply.rs    → slint_gen (MainWindow) + detail_fmt::DrawerData + render + ui_state::SharedState
  ├── callbacks/mod.rs → slint_gen + ui_state::SharedState + docker + config
  ├── callbacks_container.rs / callbacks_image.rs / callbacks_hosts.rs → 同 callbacks/mod.rs
  ├── host_switch/   → hosts（注册表 / connect_runtime / probe）+ docker::{set_active, ActiveTarget} + bootstrap / event_watch 的代际参数
  ├── hosts/         → docker::{ActiveTarget, local_socket_path} + bollard（unix / ssh 建连）；不反依赖 ui_*
  ├── callbacks_update.rs → update（spawn_check / spawn_install）+ ui_apply（toast / 浮层提示）
  ├── update/        → discover（三级回退 + `version.json.sig` 验签）+ manifest（清单纯逻辑 + `checksums.txt.sig`）+ signature（内置公钥清单）+ github（curl）+ version（纯逻辑）+ install（阻塞 IO）+ models::Msg + i18n
  └── docker/        → 纯 async 层，不反依赖任何上层模块

ui/*.slint           app.slint 是唯一组装入口，import 其余子文件；
                     子文件依赖是**无环 DAG**：theme.slint 是叶子（所有文件都 import 它），icon-paths.slint 同为零依赖叶子，
                     composition 依赖只向下（list-area→ledger/image-list/network-list/volume-list/skel、
                     ledger→ledger-row/ledger-tree-row/ledger-band/ledger-cols、
                     image-list/network-list/volume-list→components-list/models/components、
                     drawer→drawer-*-row、dialogs→components-dialog、material-theme→theme、
                     main-area→list-area/sub-bar/batch-bar、
                     app→host-rail/host-dialog/hosts-state），
                     不存在互相 import / 循环
```

两条硬规则：

- **Slint 子文件之间不互相 import**（只 import `theme` / `models` / `components*` 这类叶子）；跨文件动作一律经 `AppActions` global 或 delegate 上的 callback 属性注入。
- **`docker/` 与 `update/` 是叶子方向**：只被上层调用，自己绝不 `use crate::ui_*`。

## 4. 文件规范

所有源码文件正文（去除头部 / 注释 / 空行）**≤ 300 行**（规则 R2）。

| 主题 | 拆分原则 | 权威源 |
|------|----------|--------|
| Slint | `app.slint` 只做组装层，子文件不互相 import | [arch/ui-interaction.md](arch/ui-interaction.md) §2 |
| Rust | consumer 独占 Receiver，分批 drain + 120ms 节流两阶段泵；所有 spawn 走 `state.rt`（锁内 clone handle → drop → spawn）；所有 Docker 结果走 `tx.send(Msg)`，不直接碰 Slint Model | [arch/threading.md](arch/threading.md) §4 |

---

| ◀ 上一页 | 文档地图 | 下一页 ▶ |
|----------|----------|----------|
| [文档风格与排版规范](style-guide.md) | [README 文档导航](../README.md#文档地图) | [线程模型](arch/threading.md) |
