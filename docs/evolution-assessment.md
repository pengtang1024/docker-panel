# docker-panel 演进与美化空间评估

> **一句话**：汇总代码性能、UI 美化、工程化三路只读评估，按 P0/P1/P2 排定优先级与三批实施顺序，供维护者按图索骥——本页只评估、不落地，证据均为已核实 file:line。

**对应源码**：`src/callbacks.rs`、`src/docker/images.rs`、`ui/theme.slint`、`AGENTS.md` ｜ **相关页面**：[路线图](roadmap.md) · [架构设计](architecture.md)

## 1. 结论与优先级总览

结论：真正值得先动的是**一批零风险的文档口径漂移**和**两处 P0 代码/文档不一致**；UI 空间大但全部需截图验收，不进前两批。

| 级别 | 项 | 一句话动作 | 证据 |
|------|----|-----------|------|
| P0 | 搜索按键持锁同步落盘 | 去掉/防抖按键 persist，退出已兜底 | `src/callbacks.rs:91,95` |
| P0 | 更新周期文档漂移 | 全仓统一 1h + 30min | `src/update/mod.rs:34,36` |
| P0 | Dependabot 口径冲突 | 改写 git-flow 对齐实现 | `docs/git-flow.md:275` |
| P0 | roadmap/AGENTS 版本过期 | 改 v0.9.x、sha2 0.11 | `docs/roadmap.md:19`、`AGENTS.md:89,108` |
| P1 | 镜像引用 O(镜像×容器) | 加 image_id→count HashMap | `src/docker/images.rs:82-90` |
| P1 | 搜索过滤重复小写分配 | q 外提/缓存 key | `src/ui_rows/containers.rs:35` |
| P1 | 表格小字对比度不足 | ink_3 dark 提到 ~#8b8b95 | `ui/theme.slint:21` |
| P1 | 骨架屏形态不符 | 新增按行 TableSkeleton | `ui/skel.slint:20-68` |
| P1 | CI 缺供应链门禁 | 增 advisories/bans + check-version 入 CI | `deny.toml` |
| P1 | 翻译条目数漂移 | 264→274，脚本化校验 | `docs/translations.md:29` |

> [!IMPORTANT]
> 第 3 章标「需截图/录屏佐证」的项按红线 R1 必须用 `agkit shot` 出图验收，不得凭口述落地；等值令牌替换（视觉不变）除外。

## 2. 代码与性能演进空间

| 级别 | 项 | 证据 | 现状 | 建议 | 收益/成本 |
|------|----|------|------|------|-----------|
| P0 | 搜索按键持锁同步落盘 | `src/callbacks.rs:83-101`（`:91` 写 query、`:95` `st.persist()`、持锁 `:87-96`）；`src/config.rs:154-191`；`src/main.rs:204` | 每次按键在持锁状态做 create_dir_all+write+rename 同步 I/O；注释称「只在此处保存」，与实现不符 | 去掉/防抖按键 persist，退出已兜底；同步修正注释 | 高/低 |
| P0 | 更新周期文档漂移 | 实现 `src/update/mod.rs:34`（1h）、`:36`（30min）；仍写 6h/24h 的：`src/main.rs:166`、`src/update/mod.rs:91`、`src/ui_state/update.rs:21`、`src/ui_update/update.rs:26`、`docs/configuration.md:157` | 五处文档/注释与实现不一致 | 统一为 1h + 30min | 中/低 |
| P1 | 镜像引用 O(镜像×容器) | `src/docker/images.rs:82-90`（每镜像 `containers.iter().filter().count()`）、`:78-81`（by_name HashMap 只做一半）；调用点 `src/ui_update.rs:133`、`src/bootstrap.rs:169` | 镜像数×容器数复算引用数 | 加 image_id→count HashMap，改 O(n+m) | 中/低 |
| P1 | 搜索过滤/排序重复小写分配 | `src/ui_rows/containers.rs:35-48`（`:35` q 小写化在闭包内）、`src/detail_fmt/mod.rs:169-175`、`src/ui_rows/images.rs:54`、`netvol.rs:47/81` | 每行重复小写化、重复分配 | 把 q 提到闭包外/缓存 key | 中/低 |
| P1 | PullProgress 无节流 | `src/docker/images.rs:183`、`src/callbacks.rs:271`、`src/ui_update.rs:227`；无界 mpsc `src/ui_state.rs:196` | 进度逐条投递，积压无界 | 仿 UpdateProgress 做 1%/时间窗节流 | 中/低 |
| P1 | 分组合并日志结束 N 次 inspect 探针 | `src/follow_runtime.rs:128,253`、`src/docker/container_detail.rs:42-67` | 组内每条流退出各做一次探针 | 组内 1–2s TTL 共享探针结果；须守「每流独立判定」铁律 | 中/中 |
| P1 | 超长文件违反 R2 | `src/update/install.rs` 正文 340 行（测试起于 `:443`）、`src/single_instance.rs` 644 行、`src/event_watch.rs` 正文约 305 行；`docs/architecture.md:62` 却称「所有 ≤300 行」 | 三个文件正文超限，文档声明失实 | 按职责拆分，并修正文档声明 | 中/高 |
| P1 | threading.md 示例过时 | `docs/arch/threading.md:40`（poll_timeout 实为 3 参数，见 `src/consumer/throttle.rs:43`）、`:52-55`（固定 UI_MIN_INTERVAL，实际三档 `apply_interval`，见 `src/consumer.rs:77`）、`:134-137`（Msg 表与规范#16 不符）、`:196`（follow_logs 实为 11 参数，见 `src/docker/logs.rs:68-81`） | 四处示例与实现签名脱节 | 刷新示例 | 中/低 |
| P2 | apply_ui 无条件 set 底栏/计数 | `src/consumer.rs:242-262`、`:168-188` | 每轮无条件写底栏；`threading.md:369` 证实数据管线非瓶颈 | 仅在值变化时 set；非紧急 | 有限/低 |
| P2 | network_container_count O(n²) 残留 | `src/detail_fmt/mod.rs:150-155`；批量路径已有 network_counts（`:158-166`） | 单条路径仍逐网络遍历 | 复用 network_counts 统一口径 | 低/低 |

> [!WARNING]
> 两个已核实的勿踩：① 搜索小写化**不要**走 `docs/arch/threading.md:371` 已实测否掉的 `chars().flat_map(to_lowercase)` 方案；② 探针共享仅缓存结果，不得改成跨流共享 running 标志。

## 3. UI 美化空间

全部条目均需按 R1 出图验收；「佐证」列标注所需方式。

| 级别 | 项 | 证据 | 现状 | 建议 | 收益/成本 | 佐证 |
|------|----|------|------|------|-----------|------|
| P1 | 表格小字对比度不足 | `ui/theme.slint:21`（ink_3 dark #71717a，on bg 4.04:1 / on card 3.67:1 / on line_2 3.40:1，低于 WCAG AA 4.5:1）；用点 `ui/ledger-row.slint:169,178`、`ui/image-list.slint:80`、`ui/network-list.slint:61,69`、`ui/volume-list.slint:60` | 表格辅助文字偏暗 | ink_3 dark 提到 ~#8b8b95 | 中/低 | 需截图 |
| P1 | 骨架屏形态不符 | `ui/skel.slint:20-68`（3×3 卡片网格）、`ui/list-area.slint:92`（四表格视图共用） | 加载完从卡片网格跳变到密表 | 新增按行渲染的 TableSkeleton | 中/中 | 需截图（临时状态注入 loading） |
| P1 | hover/选中态难辨 | `ui/theme.slint:34-35`（row_hover #232327 vs row_sel #27272a，对比 1.05:1）；用点 `ui/ledger-row.slint:56-57` | 两态几乎不可分 | 拉开两级，或让 hover 走 state layer | 中/低 | 需截图 |
| P2 | 菜单图标语义错配 | `ui/menu-layers.slint:145`（Logs）、`:151`（Details）均用 "more"；`ui/ledger-row.slint:204` 日志按钮用 "file-text" | 图标与动作不符 | Logs 改 "file-text"、Details 补 info path | 低/低 | 需截图 |
| P2 | 硬编码字号未走令牌 | `ui/top-bar.slint:55`（15px）、`:63/78`（11px）等约 15 处；令牌见 `ui/theme.slint:58-63`（fs_xs10…fs_xl18）；孤岛 15px 品牌名、19px（`ui/ledger-band.slint:33`） | 字号散落、令牌未覆盖 | 等值替换走令牌；新增字号需评估 | 低/低 | 等值免截图，改号需截图 |
| P2 | primary 按钮硬编码 | `ui/components-interact.slint:65-66`（#1f1f23/#fafafa，恰为 Theme.line_2/ink 的 dark 值），全项目仅此两处硬编码颜色 | 未走语义令牌 | 提到 theme.slint 做令牌 | 低/低 | 免截图（视觉不变） |
| P2 | ink_4 过淡 | `ui/theme.slint:22`（#3f3f46 on bg 1.87:1）；用点 `ui/components-empty.slint:21`、`ui/components-form.slint:46` | 空态图标/placeholder 过淡 | 改 ~#6b6b75 或复用 ink_3 | 低/低 | 需截图 |
| P2 | 行高/圆角硬编码 | `ui/components-list.slint:15`（row_h=30px）；`ui/image-list.slint:31`、`network-list.slint:20`、`volume-list.slint:20` 各自硬编码 30px；圆角 `ui/components-interact.slint:220,343,349`；令牌 `ui/theme.slint:66-70`（r_xs4/r_sm6/r_md8/r14） | 与令牌重复 | 等值替换走令牌 | 低/低 | 等值免截图 |
| P2 | 按钮无 pressed 态 | `ui/components-state.slint:19-23`（仅 disabled/hover）、`ui/components-interact.slint:150`（注释称支持 pressed 但未实现） | 交互反馈缺按下态 | 补 pressed 态 | 低/低 | 需录屏/MCP |
| P2 | 骨架无 shimmer | `ui/theme.slint:44`（skel_hi 定义但全仓零使用）、`ui/skel.slint:1-7`（注释需 Rust timer 驱动但未实现） | 骨架为静态块 | 改用 Slint animate 呼吸 | 低/低 | 需动效佐证 |
| P2 | Toast 无进出动画 | `ui/components-feedback.slint:12-31`（无 animate）；对比 TipLayer 120ms（`ui/components-interact.slint:17-18`） | 提示突现突消 | 补 120ms 淡入淡出 | 低/低 | 需录屏 |
| P2 | 阴影令牌全被注释 | `ui/theme.slint:95-96`（shadow 定义但使用点全注释，系软件渲染器 artifact 约束，非疏漏） | 层级仅靠边框 | 用更亮边框/顶部高光补层级 | 低/低 | 需截图 |
| P2 | IconBtn.outline 死参数 | `ui/components-interact.slint:49`（outline 死参数；`sub-bar.slint:172` 传 true，但 border-width `:59`/border-color `:60` 从不读它）；注意 `:155` 的另一 outline 属 TextButton、被正确使用（`:163-164`），勿混 | 参数无效 | 删除或接上 border；并入 P2 清理 | 低/低 | 免截图 |

## 4. 工程化与文档一致性

| 级别 | 项 | 证据 | 现状 | 建议 | 收益/成本 |
|------|----|------|------|------|-----------|
| P0 | Dependabot 口径冲突 | `docs/git-flow.md:275`（「不启用 Dependabot 自动开 PR」）vs `.github/dependabot.yml:1-29`（存在）+ `CHANGELOG.md:21`（0.9.0 声称新增） | 文档与仓库/变更日志直接冲突 | 改写对齐 | 高/低 |
| P0 | roadmap 版本过期 | `docs/roadmap.md:19`（「v0.7.x 稳定性维护」）、`AGENTS.md:89`（「当前版本 v0.7.19」）vs `Cargo.toml:7`=0.9.1、`CHANGELOG.md:9`=[0.9.1] | 两处版本落后 | 改 v0.9.x | 高/低 |
| P0 | AGENTS 版本表过期 | `AGENTS.md:108`（sha2=0.10）vs `Cargo.toml:37`=0.11（`CHANGELOG.md:13` 0.9.1 已升级） | 违反「精确版本」硬门禁 | 改 0.11 | 高/低 |
| P1 | 更新轮询 6h/30min 矛盾 | 与第 2 章 P0 同源：`docs/configuration.md:157`（6h）vs `src/update/mod.rs:36`（30min） | 文档与代码不一致 | 随第 2 章统一 | 中/低 |
| P1 | 翻译条目数漂移 | `docs/translations.md:29,134`、`docs/agents-rules.md:134`、`README.md:392` 写 264；lead 实测每个 .po 非空 msgid 均 274（含头部空 msgid 为 275） | 四处数字偏低 | 统一 274，最好脚本化校验 | 中/低 |
| P1 | 版本同步口径偏低 | `scripts/check-version.sh:18-78` 实核六处（含 launcher/Cargo.toml 与 Cargo.lock 两处 launcher）；`docs/git-flow.md:139-148`、`AGENTS.md:299` 只说四处 | 文档口径少于脚本 | 改口径或补说明 | 中/低 |
| P1 | CI 缺供应链门禁 | `deny.toml` 仅 `[licenses]`；`license.yml:20-22` 只跑 `cargo-deny check licenses`，无 advisories/bans/audit；`quality.yml:47-56` 仅 fmt/clippy/test；`.github/workflows` 无 `check-version.sh` 引用 | 供应链与版本门禁未入 CI | 增 `[advisories]`/`[bans]`，check-version 接入 quality | 中/中 |
| P1 | 配置/i18n 无直接单测 | `src/config.rs`、`src/i18n.rs` 无 `#[cfg(test)]`；全仓 204 个 #[test]（src 187 + launcher 17，分布于 40 文件），总量不弱，缺口集中在这两个纯函数模块 | 用户可感知模块无单测 | 优先补 config 字段级回落、locale 检测/复数规则测试 | 中/中 |
| P2 | CI 注释过期 | `.github/workflows/quality.yml:7`（「本地实测 62 passed」），实际 204 个测试 | 写死数字已失真 | 不写死数字 | 低/低 |
| P2 | 无独立 tests/ 集成测试目录 | 全部内联单测（`launcher/tests/exec_smoke.rs` 是例外） | 缺端到端覆盖 | 中长期补「消息泵/更新链」端到端测试 | 低/中 |
| P2 | 依赖陈旧度 | slint 1.18.1→1.19.1（跨 minor，AGENTS.md 大量版本锁定，需重跑核对 + UI 截图验收，单独立项）；sha2 0.11.1→0.11.2（patch 低风险） | 两依赖可升 | slint 单独立项；sha2 可直接 patch | 视情况/高 |

## 5. 已核实「不是问题」的方向（避免重复投入）

| 方向 | 结论与证据 |
|------|-----------|
| 无谓重绘/定时心跳 | `docs/arch/threading.md:403-420` 隔离实验证明数据管线非瓶颈；死区 `hyst_cpu`/`hyst_mem` 已是有效旋钮 |
| 日志热路径 | 71ns/行（`threading.md:373`），洪峰抽样在本机不触发，勿当 CPU 优化点 |
| stats 6s 单批 | 实测后的产品决策（`threading.md:367-371`），勿改 2s 或拆片 |
| 共享 Docker 客户端 | OnceLock 单例已实现（`src/docker/mod.rs:74-90`） |
| 锁与两阶段纪律 | Receiver 独占不进 Mutex、两阶段铁律、锁内不 invoke 均符合文档 |
| roadmap 候选方向 | 六个方向经 grep 核实均未实现，文档如实、无虚报 |
| base64 lock「不一致」 | 误报：lock 里 0.22.1 是 bollard 0.21.1 的传递依赖，项目与 launcher 均正确解析到 0.23.1，一致性正常 |

发布与许可合规整体扎实（DEP-5 清单、Slint 署名、immutable release 处置、双平台同步），改进集中在把一致性校验前移到自动化。

## 6. 建议的实施顺序

| 批次 | 范围 | 内容 | 验收方式 |
|------|------|------|----------|
| 一：低成本文档/注释修复 | 纯文字，零代码风险，约 20 处 | Dependabot 口径、roadmap/AGENTS 版本、sha2 版本表、配置 6h→30min、翻译 264→274、版本同步口径、CI 注释、threading.md 示例 | 全文核对 + 脚本校验数字 |
| 二：代码优化 | 需 cargo test 验证 | 搜索按键去 persist、镜像引用 HashMap、q 小写化外提、PullProgress 节流、config/i18n 补测；CI 供应链门禁与 check-version 前移 | `cargo test` + 门禁全绿 |
| 三：UI 打磨 | 需截图验收，按 AGENTS.md R1 | ink_3 提亮、hover/选中态拉开、骨架屏表格化、菜单图标修正；再做 pressed/shimmer/toast 动画等质感打磨 | `agkit shot` 逐项出图 |

> [!TIP]
> 超长文件拆分（`install.rs`/`single_instance.rs`/`event_watch.rs`）与 slint 1.19 升级各自单独立项，需完整门禁 + 截图重验，不并入上述三批。

---

| ◀ 上一页 | 文档地图 | 下一页 ▶ |
|----------|----------|----------|
| [路线图](roadmap.md) | [README 文档导航](../README.md#文档地图) | [架构设计](architecture.md) |
