# Docker 接入层：接入约定与 bollard 0.22 坑条

> **一句话**：调用 Docker API 前先看这页——哪些接口走 bollard、哪些必须自己发裸 HTTP，以及 bollard 0.22 已经踩过的类型坑。
>
> **本文件是 Docker 接入约定与 bollard 坑条的唯一权威源**（[AGENTS.md](../../AGENTS.md) 只留指针，不维护副本）。

**对应源码**：`src/docker/`（`mod.rs` / `raw_http.rs` / `logs.rs` / `stats.rs` / `system.rs`）+ `src/hosts/connect.rs`（建连）｜**上位文档**：[architecture.md 总纲](../architecture.md)

## 1. Docker 接入约定

- 连接：**活动主机优先**。`hosts::connect_runtime` 按主机类型建连并写入 `docker::set_active(client, target)`——本机走 `connect_with_unix(路径, 120, API_DEFAULT_VERSION).negotiate_version()`；SSH 走 `connect_with_ssh_options("ssh://目标", 10, API_DEFAULT_VERSION, SshOptions)`（`ssh` feature，内部在远端执行 `docker system dial-stdio`，要求远端有 `docker` CLI，不依赖 sshd 的 `StreamLocalForwarding`；远端 socket 非默认时经本地 bollard 补丁改写成 `env DOCKER_HOST=unix://… docker system dial-stdio`，见 §3）。`docker::connect()` 只返回活动主机客户端的 clone；没有活动主机时才回退旧的 `DOCKER_HOST` 解析（CLI / 测试兼容）。tcp / http 明文远控明确拒绝，不静默回退本机
- SSH 选项：`KnownHosts::Strict`（未知主机密钥直接失败，UI 提示先在终端确认）、`connect_timeout` 与 `channel_acquire_timeout` 取配置值（1–60s，默认 8）；私钥路径可选，`~` 由 `expand_tilde` 展开；端口为 22 时**不拼** `:22`，让 `~/.ssh/config` 的 `Port` 生效
- **API 版本协商**：自定义路径的 `connect_with_unix` / `connect_with_ssh_options` 不会自动协商，必须显式 `.negotiate_version().await`，否则 bollard 的默认 API 版本高于旧守护进程（如 1.45）时所有调用被拒
- 错误统一转中文 `String` 上抛，UI 层展示
- 删除容器 `force=true`；删除镜像 `force=true`，被引用时 Docker 拒绝
- `inspect_container`：`docker::inspect_container(&id).await → ContainerDetail`
- `version`：`docker.version().await` 取 `Version` 字段（如 `"26.1.4"`），作为底栏版本文案的数据源；字段缺失或为空串视为失败，上层显示占位符 `—`，**不伪造版本号**。仅在启动时查询一次（`bootstrap::spawn_initial_load` 内独立任务）
- `follow_logs`：`.follow(true).tail(tail_lines)` 返回 Stream，**整批** `tx.send(Msg::LogBatch(epoch, lines))`（满 1024 行或距首行 60ms 投一批；逐行 send 在洪峰下会形成惊群）；额外接 `watch::Receiver`，换容器时 drop sender 让旧流在 `select!` 中退出；返回 `LogStreamOutcome { end, lines }`（`LogStreamEnd`：Cancelled/Eof/Idle/Error(LogError) + 已推送行数），`LogError` 保留 Docker HTTP 状态码用于判定致命错误；超过 `LOG_IDLE_TIMEOUT`（180s）无新日志判定为 Idle（连接挂死）；重连策略由 `follow_runtime` 负责；任务结束发 `Msg::LogStreamEnded(epoch)`。默认 tail=200，Clear/续流用 0
- 可重试调用统一 `docker::with_timeout`（10s）：列表 / stats / inspect / 卷占用；列表刷新由 `/events` 事件驱动（400ms 双沿合并窗口），`refresh_inflight` in-flight 去重：上一轮未完成时只置脏标记、本轮结束补跑一次，防止慢守护进程下叠加调用
- **裸 HTTP 例外**：`bollard` 的低层入口（`process*` / `build_request`）全是 `pub(crate)`，没有公开的裸请求 API → 守护进程返回、但 bollard **未建模**的接口只能自己发一条 HTTP/1.1（`docker/raw_http.rs`：Unix socket + chunked 解码 + `spawn_blocking`）。SSH 主机没有本地 socket，改走 `ssh -o BatchMode=yes -o StrictHostKeyChecking=yes ... <目标> env DOCKER_HOST=unix://<remote_socket> docker system dial-stdio`，把同一段 HTTP 文本写进子进程 stdin。现役用例：`/system/df?type=volume` 的 `Volumes` 键（卷占用）与 `/system/df?type=container` 的 `Containers` 键（容器可写层占用）——bollard 的 `SystemDataUsageResponse` 只建模了废弃的 `VolumeUsage` 键，而守护进程（API ≥1.25）返回的是 `Volumes` 数组 → 走 bollard 的 `df()` 拿到的是**空表**
- 清理：`cleanup(stopped, dangling, unused_net, unused_vol)` 四个开关与清理弹窗的四个复选框一一对应，可任意组合：`stopped→prune_containers` / `dangling→prune_images(dangling=true)` / `unused_net→prune_networks` / `unused_vol→prune_volumes`（不加 `all` 过滤器，Docker 默认只 prune 匿名卷，与弹窗回填的「匿名卷」计数同口径）

## 2. bollard 0.22 易踩坑速查

| 项目 | 实际类型 | 备注 |
|------|----------|------|
| `connect_with_unix` / `connect_with_ssh_options` 的 API 版本 | 不自动协商 | 必须 `.negotiate_version().await`；否则新版客户端拒绝旧守护进程（实测 1.57 vs 1.45 直接全失败） |
| SSH 建连 | `Docker::connect_with_ssh_options(url, timeout, api_version, SshOptions)` | `SshOptions` 不实现 `Clone` 之外的链式复用也无需共享；`with_keypair_path` 收 `String` |
| SSH 目标 URL | `ssh://host` / `ssh://host:port` | 端口 22 时不要拼 `:22`，否则 `~/.ssh/config` 的 `Port` 被覆盖 |
| `docker system dial-stdio` + 裸 HTTP | 子进程 stdin 必须保持打开直到读完 stdout | 提前关闭 stdin 会被守护进程当成 `context canceled`，返回 `500 {"message":"context canceled"}` |
| `LogOutput` | `LogOutput::StdOut { message: Bytes }` | struct 变体，**不是** tuple |
| `ContainerStateStatusEnum` | 没有 Default | 用 `.as_ref().map(\|e\| e.to_string()).unwrap_or_default()` |
| `NetworkSettings.ports` | `Option<HashMap<String, Option<Vec<PortBinding>>>>` | 双层 Option |
| `PortBinding.host_port` | `Option<String>` | 不是 u16 |
| `LogsOptionsBuilder.tail` | 收 `&str` | 不是 `String` |
| `StatsOptionsBuilder` 路径 | `bollard::query_parameters::StatsOptionsBuilder` | **不是** `bollard::stats::*` |
| `list_networks` | 不用泛型参数 | `Some(ListNetworksOptionsBuilder::default().build())` |
| `list_volumes` | 需要 type annotation | `list_volumes(None::<ListVolumesOptions>)` |
| `prune_volumes` | 参数是 `Option<impl Into<PruneVolumesOptions>>`（泛型） | `None` 无法推断类型；用 `PruneVolumesOptionsBuilder::new().build()` 得到具体值再传 `Some(options)`。**注意** builder 不实现 `Into`，不能直接传 builder 本身 |
| `Network` struct 字段 | 没有 `containers` 映射 | driver/scope/name/id 都是 `Option<String>` |
| `ContainerStatsResponse.networks` | `Option<HashMap<String, ContainerNetworkStats>>` | `rx_bytes/tx_bytes` 是 **u64**（不是 Option） |
| `ContainerStatsResponse.precpu_stats` | `Option<ContainerCpuStats>` | 非流式 stats（`stream=false`）时守护进程会**先采一帧 pre、等约 1s 再采当前帧**，两帧一并返回 → **首次采样就能算出 CPU%**，不必等下一个采样周期（本项目 `ContainerStatsSnapshot::precpu()` 用它兜底） |
| `docker.stats()` | 返回 Stream（不是 future） | `.next().await` 取第一帧 |
| `StatsOptions.one_shot` | `stream=false` **不带** `one_shot` 时守护进程要等约 1–2s 双采样才返回（实测 23 个并发容器整轮 2.03s） | 周期采样一律 `one_shot(true)`：立刻返回单帧、整轮 2.6–3ms；CPU% 用本地 `stats_prev` 做「上一次采样」窗口差值（6s 周期下仍是同口径，仍精确）。**只有首次采样**（`spawn_initial_load`）保留双采样，好让首帧就有 `precpu_stats` 兜底 |
| `docker.df()` | `SystemDataUsageResponse` 只建模了废弃的 `VolumeUsage` 键 | 守护进程（API ≥1.25）返回的是 `Volumes` 数组 → 走 bollard 解析出来的卷占用**恒空**；改走 `docker::raw_http::get("/system/df?type=volume")` 自己读 `Volumes` |
| `docker.list_images()` | 只返回镜像，**不带**「被几个容器引用」 | 需要引用数就自己算；但**别在 `list_images` 内部再 `list_containers`**——刷新与首屏本来就并发拉了一遍 `/containers/json`，重复那次等于每轮多一次请求（实测 30ms，把整轮从 88ms 拖到 118ms）。现在拆成 `list_images_raw()`（只取镜像）+ `attach_container_refs(images, &containers)`（按 `image_id` 命中、`sha256:` 前缀可选，匹配不到再按 `name:tag` 兜底），由调用方把同一轮的容器列表传进来 |
| 共享客户端上的请求顺序 | bollard `Docker` 是 `Arc<Transport>`，HTTP/1.1 keep-alive **同一连接上的请求是串行的** | 谁先发谁先拿连接。首屏别把慢请求先发出去：`/images/json` 90–150ms、`/containers/json` 约 34ms，镜像先发会把容器行拖到 ~275ms（实测）；正确顺序是先拉容器并立刻上屏，再拉镜像/网络/卷 |
| 依赖 | `futures-util = "0.3"` | 提供 `StreamExt` 调 `.next().await` / `join_all` |

> 升级 bollard 版本时重新核对本表；新增坑条只写在本文件（触发 agents-rules.md §6.1 文档同步）。

## 3. 本地 bollard 补丁（`vendor/bollard/`）

bollard 0.22 的 SSH 传输把远端命令硬编码成 `docker system dial-stdio`，`SshOptions` 没有 socket / 命令入口 → rootless Docker 或自定义 socket 只能影响磁盘采样，主连接照样连默认路径。仓库因此保留一份 0.22.0 源码（`Cargo.toml` 的 `[patch.crates-io]` 指向它），只加一处能力：

- `SshOptions::with_remote_command(Vec<String>)`：覆盖默认远端命令；`src/hosts/connect.rs` 在 `remote_socket != /var/run/docker.sock` 时传 `env DOCKER_HOST=unix://… docker system dial-stdio`（socket 值经 `shell_quote` 单引号转义，远端 shell 不会二次解释）。
- 补丁点只有两处：`vendor/bollard/src/docker.rs`（字段 + builder）与 `vendor/bollard/src/ssh.rs`（命令构造）。升级 bollard 时重新复制新版源码并重打这两处；上游支持后删除 `vendor/bollard` 与 `[patch.crates-io]`。
- `vendor/` 是第三方源码，不适用本仓库的 300 行 / 命名规范；不参与 clippy 门禁。

---

| ◀ 上一页 | 文档地图 | 下一页 ▶ |
|----------|----------|----------|
| [架构总纲](../architecture.md) | [README 文档导航](../../README.md#文档地图) | [更新清单与 CDN 分发](update-manifest.md) |
