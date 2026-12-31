<div align="center">

# Docker Panel

**极简 Docker Engine 桌面管理面板**

Rust 单二进制 · Slint 原生 GUI · 纯软件渲染

<sub>零 GPU 依赖 · 零 Electron / Node 运行时 · 单个可执行文件即可运行</sub>

[![Release](https://img.shields.io/github/v/release/pengtang1024/docker-panel?label=Release)](https://github.com/pengtang1024/docker-panel/releases/latest)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Linux-lightgrey)](#3-环境要求)
[![Docker](https://img.shields.io/badge/docker-engine-2496ED?logo=docker&logoColor=white)](#3-环境要求)
<a href="https://slint.dev"><img src="https://cdn.jsdelivr.net/gh/slint-ui/slint@master/logo/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" height="22"></a>

</div>

> **一句话**：给「只想看看容器状态、启停一下、翻翻日志」的人用的 Docker 面板——启动即用，不装 Electron 运行时，不要求 GPU 驱动，单文件二进制约 5 MB。

> [!TIP]
> **30 秒上手**：从 [Releases](https://github.com/pengtang1024/docker-panel/releases) 下载 `.deb` → `sudo dpkg -i docker-panel_<版本>_amd64.deb` → 应用菜单打开 **Docker Panel**。点了没反应多半是没给 Docker socket 权限：`sudo usermod -aG docker $USER`（重新登录生效）。

如果 Docker Panel 对你有用，欢迎点个 Star ⭐（[GitHub](https://github.com/pengtang1024/docker-panel) · [Gitee](https://gitee.com/pengtang1024/docker-panel)）。

## 目录

| # | 章节 | 你会在这里找到 |
|:--:|------|----------------|
| 1 | [界面预览](#1-界面预览) | 四个资源视图、终端工作区与抽屉的实拍截图 |
| 2 | [功能特性](#2-功能特性) | 台账布局、Compose 树、抽屉、操作、快捷键、主题、自动更新 |
| 3 | [环境要求](#3-环境要求) | 平台范围、Docker 连接方式、运行时依赖 |
| 4 | [安装与构建](#4-安装与构建) | deb 安装、源码构建、本地验证命令 |
| 5 | [使用说明](#5-使用说明) | 从启动到日常操作的 9 个步骤 |
| 6 | [已知限制](#6-已知限制) | **动手前请先看**：单实例、日志补回、更新签名等边界 |
| 7 | [架构概览](#7-架构概览) | 三线程模型与关键设计取舍 |
| 8 | [项目结构](#8-项目结构) | 逐目录逐文件的职责注释 |
| 9 | [主要依赖](#9-主要依赖精确版本) | 精确版本与版本特有的 API 约束 |
| 10 | [许可证](#10-许可证) | 自有 MIT 与第三方许可分布 |

## 1. 界面预览

| 容器台账（内联 Compose 树） | 镜像表格列表 |
|:---:|:---:|
| ![容器台账](assets/screenshots/ledger.png) | ![镜像列表](assets/screenshots/images.png) |
| **右侧抽屉（详情 / 日志 / 环境）** | **清理弹窗** |
| ![右侧抽屉](assets/screenshots/drawer.png) | ![清理弹窗](assets/screenshots/cleanup.png) |

<sub>截图来自 Linux + Wayland + 深色主题，由 `agkit shot --app docker-panel` 按 xdg app_id 定位窗口截取（见 [AGENTS.md](AGENTS.md) R1），仅裁去窗口标题栏。**容器名、镜像名、分组名、容器 ID、PID、创建/启动时间与挂载路径已替换为中性示例值**（`demo-*`），版面、列宽与数值未作改动。</sub>

## 2. 功能特性

### 2.1 统一列表布局 + 侧栏导航

四个资源视图（容器 / 镜像 / 网络 / 卷）**全部是列表**；SSH 终端 / 文件 / 隧道在左侧「SSH 工作台」导航。左侧固定宽度**侧栏**统一承载：品牌与连接状态、多主机切换（当前在看哪台机器）、资源与工作台导航（含计数）、底部工具入口；窗口窄于 880px 时收成 64px 图标轨——只保留主机状态点、4 个资源视图与「设置 / 更多」入口，SSH 工作台折叠为一个入口并向右浮出子菜单，「更多」里放主题 / 检查更新 / 清理，图标轨内所有按钮单轴居中、悬停显示右侧 tooltip。内容区顶部为页面头部（标题 + 当前主机 + 搜索/多选/刷新/拉取等动作）；窗口窄于 640px 时页头改为两行（标题与动作一行、搜索独占一行），窗口窄于 520px 时容器筛选条把三段状态 chip 收成单个过滤按钮并浮出菜单；≥520px 用一体式分段筛选 + 幽灵排序按钮；列表区收进一张圆角数据面板（左右与页头对齐），概览带始终一行四列，无 TOP4 时四列按宽度平分；镜像 / 网络 / 卷表格在窄窗依次隐去创建时间（<640px）与子网 / 挂载点（<760px），把宽度让给名称列。搜索覆盖容器 / 镜像 / 网络 / 卷，占位符随视图切换。

| 视图 | 布局 | 列 |
|------|------|-----|
| **容器** | 密集台账：页头 → 概览带 → 筛选/排序 → 表头 → 34px 虚拟化行 | 状态点 · 容器名 · CPU（微条 + %）· 内存（微条 + 容量）· 磁盘 · 镜像（≥1320px）· 端口（≥1100px）· 行内操作 |
| **镜像** | 表格列表（精简列 + 表头可排序） | `repo:tag` · 大小 · 创建时间（<640px 隐） |
| **网络** | 同上 | 名称 · driver · 子网（<760px 隐） |
| **卷** | 同上 | 名称 · 大小 · 挂载点（<760px 隐） |

界面按窗口宽度切换内容形态，最小可缩到 400×300 的桌面插件态（侧栏 / 页头 / 底栏 / 筛选栏 / 台账 / 抽屉 / 弹窗各自分档）。

台账的几条硬规则：

- 列起点严格固定：表头与每一行**逐列同 x 同宽**；窄窗自动隐去磁盘 / 端口列
- CPU / 内存微条采用 **docker stats 口径**（CPU = 相对单核百分比 ÷ 100，内存 = 用量 ÷ 上限），同列同量纲可比
- 表头可点击排序（容器名 / CPU / 内存 / 磁盘），排序菜单另支持按状态排序；排序方向用 ↑/↓ 标出
- 「需关注」= 死亡 / 暂停 / 重启中 / 正在移除 / 异常退出（退出码 ≠ 0），行首琥珀色状态轨标记
- 三个资源列表的排序**各自独立**（切视图回来保留）并持久化
- 侧栏导航或快捷键切换视图（Ctrl+1~7，终端视图内按键全部交给终端）；状态 chips / 排序菜单 / 多选按钮**只在容器视图出现**

### 2.2 台账内联 Compose 树

- 台账内部按 Compose 层级分组：**项目带 → 服务带 → 容器行**（1~2 级，只有多容器服务才出现服务带）
- 点箭头或点分组名 = 展开 / 收起。分组是**分组不是筛选器**：排序字段只决定**组内**顺序，组间按组名稳定排
- 没有 Compose 归属的容器**直接在顶层**（不另设「独立容器」组）
- 计数口径 = **可见容器集合**（实际渲染成行的那些容器）：概览带与筛选 chips 同源，折叠分组后计数同步变小
- 分组带通栏（不参与列宽计算），分组名与**同层**容器行的名称列起点严格对齐，层级只靠缩进表达
- 分组带显示该组的**资源汇总（成员之和）**：CPU / 内存 / 磁盘落在与容器行**同 x** 的三列上（CPU / 内存只算运行中成员，磁盘算全部成员；收起时数字照旧）
- 分组带与容器行一样有 **3 个操作按钮**（主操作 / 日志 / 更多），动作**统一作用于组内全部成员**：
  主按钮 = 全组启动（有成员没跑）/ 全组重启（全部在跑）；日志 = 组内运行中容器的**合并日志**
  （行首带 `[容器名]` 来源前缀，抽屉切到「只展示日志」模式）；更多 = 停止全部 / 重启全部 / 合并日志 / 删除全部
- 收起状态持久化到配置文件，启动自动恢复；新分组默认展开

### 2.3 右侧抽屉（详情 / 日志 / 环境）

- 点击容器台账行 → inspect 详情（概览 / 资源 / 时间 / 网络 / 配置五组）+ 实时日志流（虚拟化列表，滚动窗口 2000 行；工具栏支持关键字过滤、匹配计数/清空、无匹配空态；复制日志遵循当前过滤）+ 环境变量 Tab（环境变量 / 端口映射 / 网络 / 挂载）
- 点击镜像 / 网络 / 卷行 → 对应资源详情（单页，无 Tab）

### 2.4 操作

| 位置 | 能做什么 |
|------|----------|
| 台账行内按钮 | 启停（▶/⏹）· 重启（⟳）· 日志（📜）· 更多（··· → 停止 / 打开 Shell（运行中） / 日志 / 删除） |
| 分组带按钮 | 按**组**操作：一键启停或重启整组 · 查看整组合并日志 · 删除整组 |
| 容器多选 | 批量启动 / 停止 / 重启 / 删除 / 取消选择；Shift+点击行快速勾选 |
| 页面头部 / 侧栏工具 | 拉取镜像（镜像页头部，实时进度弹窗）· 清理未使用资源（侧栏底部，已停止的容器 / 悬空镜像 / 未使用的网络 / 未使用的卷，可任意组合） |

> [!NOTE]
> 操作完成后列表由 Docker `/events` 事件统一刷新（400ms 合并窗口：首事件立刻刷，窗口内后续事件到期补刷一次），操作消息**不再自带刷新**——所以连续启停多个容器只会看到两次列表重排，而不是每个容器各一次。

### 2.5 全局快捷键

| 快捷键 | 动作 |
|--------|------|
| `Ctrl+K` / `/` | 聚焦搜索框（容器 / 镜像 / 网络 / 卷） |
| `Ctrl+R` | 刷新当前视图（文件 / 隧道页刷新各自视图） |
| `Ctrl+1` ~ `Ctrl+7` | 切换 容器 / 镜像 / 网络 / 卷 / 终端 / 文件 / 隧道（终端视图内按键交给终端） |
| `Esc` | 关闭抽屉 / 弹窗 / 退出多选 |

### 2.6 主题与本地化

- 浅色 / 深色 / 跟随系统 三态主题，完整的浅 / 深双套色板（语义色 + 状态 / 微条 / 日志等辅助色）
- 内置 Material 3 组件库（`@material` 的 ScrollView / ListView）的色板由项目令牌映射而来，跟随**应用**主题而非系统主题
- 界面文案支持 **7 种语言**：简体中文 / 英语 / 西班牙语 / 法语 / 德语 / 俄语 / 葡萄牙语；默认跟随系统 locale 自动选择，也可在设置页手动切换并持久化，缺失译文回落英语；切换后 `@tr` 与 Rust 文案即时生效

### 2.7 配置持久化

主题 / 界面语言 / 视图 / 筛选 / 排序 / 搜索词 / 日志跟随 / 台账内联树的收起分组 / 三个资源列表各自的排序，全部持久化到用户配置目录并在启动时恢复。字段含义与手动修改方式见 [配置手册](docs/configuration.md)。

### 2.8 自动更新

- 启动 10s 后检查 GitHub Releases（1h 节流，可在设置页关闭）；侧栏底部「盒子」图标发现新版本时显示徽标点
- 更新弹窗展示当前 / 最新版本与 Release 更新说明（Markdown / HTML 已清洗为纯文本），支持一键下载、SHA-256 校验、安装
- 默认全自动：检测到新版本后自动下载安装，安装成功自动重启（可在设置页逐项关闭）
- **静默自替换（推荐方式）**：可执行文件所在目录可写时（例如装在 `~/.local/bin`），更新由 App 自己完成——`version.json.sig` 验签 → 复核 SHA-256 → 同目录临时文件 `rename` 原子替换，旧二进制留一份 `<exe>.previous` 供手工回滚。**全程不需要 root，也就不需要任何授权**；自动重启后即新版本
- 系统级 deb 安装（`/usr/bin` 不可写）安装的是**验签启动器**：运行体留在 dpkg 管的 `/usr/lib/docker-panel/seed/`，升级落到用户目录并由启动器选择——同样**不需要 root、不需要授权**；只有「目标目录不可写且又不是启动器布局」这种罕见情况才退回 `pkexec dpkg -i`
- 开发构建 / 非 Linux / 无匹配资产 / 安装目录不可写时只展示原因并引导到下载页，**不执行半途安装**
- 「启动时检查更新」「自动下载并安装更新」「安装后自动重启」三个开关持久化到 `config.json`，默认开启

### 2.9 设置页与连接状态

- 侧栏底部齿轮图标打开设置弹窗：外观（跟随系统 / 浅色 / 深色）+ 界面语言（跟随系统 / 7 语言，实时生效）+ 自动更新三个开关
- 侧栏品牌区连接状态：● 已连接 / ○ 未连接
- 底栏：连接状态 + Docker 版本

### 2.10 多主机（本机 + SSH 远程）

- 左侧栏的主机区列出所有已配置主机：状态点（本地 / 已连接 / 连接中 / 失败）+ 名称 + 版本或错误摘要 + `运行中/总数` 计数；本机固定在第一行且不可删除
- 点主机行 = 切换作用域：列表 / 抽屉 / 统计 / 事件流全部指向该主机；切换过程中旧主机的后台结果按代际丢弃，不会串到新主机
- 点主机行尾「···」= 主机菜单：切换到此主机 / 重新检测连接 / 编辑 / 移除（本机不可移除，移除走确认弹窗）；主机区底部「添加主机」= 新增主机弹窗：先列出 `~/.ssh/config` 的具体别名并并发探测（每行显示解析目标、Docker 版本 / 容器数或失败阶段），点「添加并连接」成功后才切到该主机
- SSH 连接编辑弹窗分「导入 / 连接 / 认证 / 高级」四页：支持 User、Port、ProxyJump、多私钥、证书、认证方式、连接超时、额外 ssh_config 指令与远程 Docker socket；SSH 目标支持粘贴完整 ssh 命令。密码 / 私钥口令 / 2FA 验证码由应用内弹窗在连接时询问（不落盘，仅本次会话内存），目标主机与 ProxyJump 跳板机的未知/变更主机密钥都在应用内显示 SHA256 指纹并确认后才继续
- 主机配置持久化到 `~/.config/docker-panel/hosts.json`（不含任何口令）；**不需要**设置 `DOCKER_HOST` 或任何环境变量
- 非活动主机由后台低频 `info` 探测维持状态与计数（30s 一轮、并发上限 2），失败的探测只影响该主机自己的状态

> [!IMPORTANT]
> SSH 主机的前置条件：本机有 `openssh-client`；目标主机上装了 `docker` CLI（bollard 走 `docker system dial-stdio`）。认证支持 ssh-agent、私钥（含口令提示）、密码、keyboard-interactive / 2FA 与 ssh config 继承；目标主机与 ProxyJump 跳板机的首次连接或密钥变更都会在应用内显示 SHA256 指纹，只有用户确认后才写入 `known_hosts`。

### 2.11 SSH 终端

- 在左侧「SSH 工作台」选中「终端」打开交互式 shell；本机主机不支持终端（无会话时显示 SSH 主机引导，已有会话仍可查看）。终端复用当前连接档案的 `ssh_config`、ProxyJump、密钥/证书与 askpass 认证，主机密钥仍走应用内确认
- 多会话标签：标签条显示 `主机` / `主机 #2`，可「新标签页」/「关闭」，切换标签保留各自画面；切换 Docker 主机不会关闭已开终端，回到原主机时自动激活已有会话
- 终端仿真：PTY + 系统 `ssh -tt`，`TERM=xterm-256color`；支持 UTF-8/宽字符、ANSI 16/256 色与真彩色、粗体/斜体/下划线/反显/删除线、备用屏、光标、OSC 标题、滚动区与 2000 行回滚；渲染走等宽字体缓存（Noto Sans Mono CJK / JetBrains Mono / DejaVu Sans Mono 等自动回退）
- 工具栏：复制当前屏、粘贴（支持 bracketed paste）、清屏、字号 A−/A+、关闭；快捷键 `Ctrl+Shift+C/V`、`Ctrl+Shift+T`（新标签）、`Ctrl+Shift+L`（清屏），`Shift+PageUp/PageDown` 或鼠标滚轮回滚
- 会话退出/断开时自动关闭该标签并显示状态，空态可重新「打开终端」

### 2.12 SFTP 文件管理

- 在左侧「SSH 工作台」选中「文件」：远端目录浏览（名称 / 大小 / 修改时间 / 权限），路径栏可手动输入跳转，「上级 / 刷新 / 显示隐藏文件」；单击选中文件/目录，「打开」进入选中的目录
- 工具栏提供本地路径输入 + 上传（文件或目录，目录递归创建远端目录）、下载（选中文件或目录到本地目录，自动创建；目录递归）、新建文件夹、重命名、删除（需再次点击确认）、修改权限（八进制 644 / 755 等）
- **传输队列**：上传/下载可连续入队，页面底部显示队列面板（任务名、状态、进度、逐任务取消、清空已完成）；worker 串行执行，取消在下一个分块处生效；本地路径用于下载时按目录处理
- 远端路径与本地路径分离显示；连接由系统 `ssh -s <target> sftp` 承载，复用 SSH 档案、askpass 与主机密钥确认，远端需启用 sshd 的 sftp 子系统
- 连接/操作错误显示在状态行；切换 SSH 主机会重建 SFTP 连接；本机主机不支持文件页

### 2.13 SSH 端口转发 / 隧道

- 在左侧「SSH 工作台」选中「隧道」：规则按主机保存到 `~/.config/docker-panel/tunnels.json`（0600）；列表显示类型、绑定、目标、运行状态与最近错误
- 支持 `local`（`-L`）、`remote`（`-R`）与 `dynamic` SOCKS5（`-D`）三种转发；表单填写绑定主机/端口与目标主机/端口，勾选「自动启动」后打开该主机隧道页自动拉起
- 每条规则独立 `ssh -N -F <generated> -o ExitOnForwardFailure=yes` 进程；复用 SSH 档案、askpass 与主机密钥确认；页面支持新建/编辑（点规则行填入表单）/删除/启动/停止，退出码与最后一行 stderr 显示在规则状态
- 绑定主机留空时默认 `127.0.0.1`；远程转发是否允许非回环绑定取决于远端 sshd 的 `GatewayPorts`；不做 X11 转发

### 2.14 容器 Shell（docker exec）

- 运行中容器的「···」菜单 →「打开 Shell」：自动切到终端页并打开容器内的 `sh`（本机直接 `docker exec -it <id> sh`；SSH 主机复用现有 SSH 档案、known_hosts、askpass 在远端执行同一命令）
- 复用终端标签/2000 行回滚/复制粘贴/字号/快捷键；同一容器重复打开只激活已有标签；远端容器标签标题为「容器名 · 主机名」；已有 SSH 终端标签与会话保留
- 需要目标环境有 `docker` CLI（远端主机同 Docker 管理的要求；本机也需 PATH 中有 docker）且容器内存在 `sh`；distroless 等无 shell 镜像无法打开
- 打开容器 Shell 会关闭抽屉并把当前视图切到终端页（视图状态持久化）

## 3. 环境要求

| 项目 | 要求 |
|------|------|
| **操作系统** | **Linux**（当前唯一验证与支持的平台）。源码为 Rust + Slint 纯软件渲染，理论上可交叉编译到 macOS / Windows，但未验证；自动更新与 deb 安装仅支持 Linux |
| **Docker** | 本机已安装并运行 Docker，默认通过 unix socket `/var/run/docker.sock` 连接（`DOCKER_HOST=unix://...` 可改本机 socket 路径）。远端 Docker 在应用的**侧栏主机区**里添加 SSH 主机即可（本机主机下文件/隧道页显示 SSH 主机引导）（需本机 `openssh-client` + 远端 `docker` CLI；认证见 §2.10），配置持久化、不依赖环境变量。tcp / http 明文远控刻意不支持 |
| **运行时依赖** | 自动更新检查需要系统 `curl`；SSH 终端渲染需要系统安装等宽字体（Noto Sans Mono CJK / JetBrains Mono / DejaVu Sans Mono 等，按序回退）；静默自替换不需要任何特权；只有系统级 deb 安装才需要 `pkexec` + polkit |
| **构建** | Rust stable（edition 2021；MSRV **1.99**，仓库内 `rust-toolchain.toml` 固定 stable 通道） |
| **图形** | 纯软件渲染，**不需要** GPU / Vulkan / OpenGL，deb 包不依赖 `libgl1`；Linux 桌面会话下运行（Wayland 下会设置 xdg app_id 以便面板坞识别） |

## 4. 安装与构建

### 4.1 Debian / Ubuntu（deb 包）

从 [Releases](https://github.com/pengtang1024/docker-panel/releases) 下载 `docker-panel_<版本>_amd64.deb`（0.8.0 及以后；`/usr/bin/docker-panel` 是验签启动器）：

```bash
sudo dpkg -i docker-panel_<版本>_amd64.deb
```

安装后在应用菜单中找到 **Docker Panel**。若点了没反应，多半是当前用户没有 Docker socket 权限：

```bash
sudo usermod -aG docker $USER
```

**推荐用户级安装**（更新免授权）：把二进制放到自己的目录，之后的每次升级都由 App 静默自替换——

```bash
install -Dm 0755 docker-panel ~/.local/bin/docker-panel
install -Dm 0644 packaging/docker-panel.desktop ~/.local/share/applications/docker-panel.desktop
sed -i "s|^Exec=.*|Exec=$HOME/.local/bin/docker-panel|" ~/.local/share/applications/docker-panel.desktop
```

桌面启动器优先读 `~/.local/share/applications`，所以面板坞会启动这一份。侧栏底部「盒子」图标 → 检查更新 → 立即更新：清单与 `checksums.txt` 都用 Ed25519 签名（公钥在 `packaging/release-signing.pub`），验签与 SHA-256 都通过才会写入磁盘。系统级 deb 安装的 `/usr/bin/docker-panel` 是**验签启动器**：运行体在 `/usr/lib/docker-panel/seed/`，更新落到 `~/.local/opt/docker-panel/versions/`，启动器挑版本更高且验签通过的那份 exec——**deb 用户同样不用授权**。

> [!TIP]
> 下载页每个 Release 都附带 `checksums.txt`，安装前可以先校验：`sha256sum -c checksums.txt --ignore-missing`。

> [!NOTE]
> **历史版本（0.4.3 – 0.7.14）暂时从 [Gitee Releases](https://gitee.com/pengtang1024/docker-panel/releases) 下载。** 两个平台的资产名与 `checksums.txt` 完全一致；GitHub 侧这些版本因 immutable releases 的 tag 记录限制正在恢复中，恢复后本节会更新。

### 4.2 从源码构建

Linux 上 Slint software renderer 只依赖系统字体，不需要 `libgl1`：

```bash
# 调试运行
cargo run

# 发布构建（体积最小化 profile：opt-level=z + LTO + strip + panic=abort）
cargo build --release --locked
./target/release/docker-panel
```

### 4.3 开发与验证

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo check --all-targets
```

更多细节（PR 流程、分支模型、代码规范）见 [CONTRIBUTING.md](CONTRIBUTING.md)；发版流程见 [docs/git-flow.md](docs/git-flow.md)。

## 5. 使用说明

1. 启动后默认显示容器台账视图，当前活动主机（默认本机）连接成功会自动加载。左侧 MACHINES 栏点主机行切换作用域，点「+ 添加主机」录入一台 SSH 远程主机。
2. `Ctrl+K` 或 `/` 聚焦搜索框，输入关键词即时过滤（容器 / 镜像 / 网络 / 卷）；`Ctrl+R` 手动刷新当前视图。
3. 容器台账行内按钮：▶/⏹ 切换状态、⟳ 重启、📜 查看日志、··· 更多操作；分组带上的同名按钮对组内全部容器生效（日志为整组合并流）。
4. 点击容器台账行 → 右侧抽屉显示详情 / 日志 / 环境；点击镜像 / 网络 / 卷行 → 对应资源详情。
5. `Ctrl+1`~`Ctrl+7` 切换 容器 / 镜像 / 网络 / 卷 / 终端 / 文件 / 隧道 视图（终端视图内按键交给终端）；`Esc` 关闭抽屉 / 弹窗或退出多选。
6. 容器视图点分组带的箭头或分组名展开 / 收起 Compose 分组；分组带 hover 后出现启动 / 合并日志 / 组菜单；镜像 / 网络 / 卷点表头按列排序。
7. 侧栏底部：切换主题 / 设置 / 检查更新 / 清理；页面头部：搜索 / 多选 / 刷新 / 拉取镜像；发现新版本时更新图标带徽标点。
8. 底栏只显示连接状态（就绪 / 已断开）与 Docker 版本；容器 / 镜像 / 网络 / 卷计数在侧栏导航与概览带，CPU / 内存 / 磁盘在台账行、分组带与右侧抽屉里。
9. 同一用户只允许一个实例：再次启动会提示已有实例运行并以非 0 退出，同时向已有实例发前置请求（`show` + 取消最小化 + 重绘）——**这只能是尽力而为**，是否置顶由 compositor / WM 决定（详见 §6 与 [使用指南](https://github.com/pengtang1024/docker-panel/wiki/Usage)）。`--version` / `-V` / `--help` 在拿锁之前处理，实例运行时照常可用。

## 6. 已知限制

> [!WARNING]
> 下面几条是**设计边界**而非待修缺陷。遇到「不是我预期的行为」时先对照这张表，能省一轮 issue 往返。

| 限制 | 说明 |
|------|------|
| 无 Compose 导入 / 导出、无定时清理 | 属[路线图](docs/roadmap.md)里的候选方向，未排期 |
| 镜像 / 网络 / 卷不支持多选批量 | 只有容器视图支持 CheckBox 多选；网络 / 卷当前没有行内删除入口 |
| 单实例前置请求只是尽力而为 | 第二个实例只提示并退出，同时给已有实例发一次前置请求（`show` + `set_minimized(false)` + `request_redraw()`）。GNOME Wayland 没有合法的窗口激活途径（终端启动的第二个进程拿不到 `XDG_ACTIVATION_TOKEN`；winit 在 Wayland 下 `focus_window()` 是空函数、`set_minimized()` 被忽略；`request_user_attention` 与 GTK `present()` 实测均无效；桌面文件无 `DBusActivatable`），**窗口不会自动到前台**，这是合成器协议层面的限制，不是本项目的实现缺陷。协议层细节与未来方案见 `src/single_instance.rs` 文件头 |
| 镜像行的 ▶（Run）按钮只回显提示 | 尚未接入真正的 `docker run` |
| 断流窗口的日志会补回，但单次最多 2000 行 | 仅 `json-file` 日志驱动生效；其它驱动 / 驱动探测失败仍不补回；时钟回拨时安全阀会丢弃游标退回 `tail=0` |
| 日志窗口最多保留 2000 行 | 合并日志的多个成员共享这一个窗口；「复制日志」复制的是窗口内容，不是容器全部历史 |
| 容器停止后不自动重连日志流 | 需重新切到日志 Tab；合并日志中某个成员停掉只会结束它自己那一路流 |
| `DOCKER_HOST` 为 tcp / http 明文地址 | 刻意不支持（安全边界）；本机 unix 与侧栏主机区里的 SSH 主机均可用 |
| SFTP 传输并发 | 目录递归上传/下载与可见传输队列已支持，但队列当前为串行（一次一个任务），不支持并行上限配置 |
| 容器 Shell | 通过 `docker exec -it <id> sh` 实现；依赖目标环境 `docker` CLI 与容器内 `sh`，无 shell 镜像（distroless）不可用；本机与 SSH 主机均支持 |
| 日志过滤 | 只对当前 2000 行日志窗口做大小写不敏感子串过滤；不支持正则 / 历史全文检索；过滤词不持久化，切换资源后保留直到清空或应用退出 |
| 隧道认证与进程模型 | 每条规则独立 `ssh -N` 进程，不共享 master；密码认证在未命中主机会话缓存时每条规则都会询问一次；应用被 systemd 单元回收时其 cgroup 内子进程随单元结束 |
| ProxyJump 目标主机密钥发现 | 0.19.0 起跳板机（含链式跳板）首次/变更主机密钥会在应用内逐跳确认；但若目标主机仅经跳板可达且密钥未知，`ssh-keyscan` 无法直连目标，仍需先写入目标 `known_hosts`（或先在终端确认一次） |
| SSH 主机要求远端装 `docker` CLI | bollard 的 ssh 传输在远端执行 `docker system dial-stdio`，纯 socket 转发在多数发行版默认被 sshd 禁用，因此不做端口转发备选 |
| 自动更新只支持 Linux 的 deb / 裸二进制 | 开发构建与其它平台只提示新版本并打开下载页 |
| deb 包本身没有 dpkg 签名（`debsig-verify`） | 但更新清单与 `checksums.txt` 都有 Ed25519 签名（公钥内置在 `packaging/release-signing.pub`），应用只装「签名清单声明且 SHA-256 匹配」的包，启动器启动前再独立复核一次；直接下载 deb 手工安装时仍只有 HTTPS + `checksums.txt` |
| 清单签名无法离线复核时无从判断真假 | 用 `openssl pkeyutl -verify -pubin -inkey <公钥> -rawin -in version.json -sigfile version.json.sig`（公钥可从 `packaging/release-signing.pub` 取，raw 32 字节 base64）；失败即证明清单或签名被改写 |
| 系统级 deb 安装的运行体仍由 dpkg 提供 | 首次安装 deb 要 root；之后升级落到 `~/.local/opt/docker-panel/versions/`，由 `/usr/bin/docker-panel` 启动器挑版本更高且验签通过的那份执行——不需要授权 |

## 7. 架构概览

**三线程架构**：主线程（Slint 事件循环）+ consumer 线程（消息泵 + `invoke_from_event_loop`）+ tokio runtime（bollard async）。列表刷新由 Docker `/events` 事件驱动（`event_watch::spawn` 常驻订阅 + 噪声黑名单过滤 + 400ms 合并 + 断流退避重连，连接建立补一次全量刷新，空闲零请求，**无定时兜底轮询**）；定时任务只剩 6s stats / 30s 磁盘占用 / 主题监听，仍走 tokio interval（软件渲染器下 Slint Timer 不触发）。

```text
主线程 (ui.run() 阻塞)          consumer 线程                  tokio runtime (多线程)
┌──────────────────────┐       ┌────────────────────────┐       ┌───────────────────┐
│ UI 回调（搜索/排序/    │       │ recv_timeout(≤100ms) 循环 │       │ docker /events 订阅 │
│  操作/快捷键）──lock─▶│ 分批 drain（≤2048 条/批） │       │ 6s stats interval   │
│ 窗口关闭 → shutdown   │ 按 120ms 窗口合并 UI 更新  │       │ spawn 异步任务      │
│   flag                │ 只重建变化区域（日志/列表）│◀──────│ bollard API 调用    │
│                        │ drop(s) ──────────────────lock rel│ tx.send(Msg)        │
│                        │ invoke_from_event_loop     │       │ follow_logs 流      │
│                        │   render 缓存 + apply_drawer       │                     │
└──────────────────────┘       └────────────────────────┘       └───────────────────┘
     Mutex<AppState>                 mpsc::Receiver<Msg>          spawn(async { ... })
   + shutdown: AtomicBool            （consumer 独占，不进 Mutex）
```

**关键设计取舍**：

| 决定 | 为什么 |
|------|--------|
| `Receiver<Msg>` 由 consumer 独占，**不**放进 Mutex | `rx.recv_timeout()` 永远不会阻塞主线程拿 state 锁 |
| **两阶段铁律**：锁内只做分片 drain（单批 ≤2048）+ build → drop lock → 锁外 `invoke_from_event_loop` | 闭包里绝不碰 state，杜绝「UI 线程等锁、consumer 持锁等 UI」死锁 |
| **UI 更新节流** 120ms；日志洪峰只**追加**日志行模型 | 避免无界 invoke 与重排压死 UI 线程；可见行不重排所以不卡 |
| 列表即时性靠 `/events`，**禁止定时兜底轮询** | 轮询每分钟白烧 dockerd 的 CPU，还会把「事件漏刷」这类真 bug 藏成「最多慢 15s」 |
| Docker 调用 10s 超时 + `refresh_inflight` 去重 | 守护进程无响应时任务不叠加、不耗尽 tokio 线程 |
| 所有 Docker 结果走 `tx.send(Msg)` | 后台线程不直接碰 Slint Model，统一由 consumer pump 更新 |

完整推导（线程模型、消息类型、回调边界、bollard 版本坑）见 [docs/architecture.md](docs/architecture.md)。

## 8. 项目结构

<details>
<summary><b>逐目录、逐文件的职责注释（点击展开）</b></summary>

```text
docker-panel/
├── Cargo.toml              # 依赖：slint 1.19.1 / bollard 0.21 / tokio / arboard / sha2 / futures
├── Cargo.lock
├── rust-toolchain.toml     # stable 通道 + rustfmt / clippy（CI 另钉 1.99.1）
├── deny.toml               # cargo-deny 许可证门禁（宽松许可 + Slint RF 2.0 allow-list）
├── build.rs                # slint_build::compile_with_config + with_bundled_translations("translations")
│
├── ui/                     # Slint UI 声明（按职责拆分，app.slint 唯一组装入口）
│   ├── app.slint           # MainWindow：根级 global-shortcuts FocusScope（快捷键）+ 布局组装
│   ├── overlays.slint      # 窗口级浮层：排序菜单 / 卡片与分组菜单 / 拉取与清理弹窗 / 自动更新弹窗 / 全局 TipLayer
│   ├── main-area.slint     # 页面容器：PageHeader + 容器筛选/批量条 + ListArea / SshTerminal / SftpView / TunnelView
│   ├── ui-state.slint      # 显示态 global：连接/采样状态 + 计数汇总 + 行模型 + 资源排序（Rust 单写入方）
│   ├── app-actions.slint   # AppActions global：UI → Rust 的唯一回调入口
│   ├── theme.slint         # 浅/深双套色板（石墨分层 + 钴蓝强调，含 surface/field/accent 等令牌）+ 字号/间距，theme_mode 三态
│   ├── material-theme.slint # M3 色板映射：Theme.* → MaterialScheme（@material 的 ScrollView/ListView 跟随应用主题）
│   ├── models.slint        # ContainerRow / ImageRow / NetworkRow / VolumeRow / DetailPair / LogRow / LedgerSummary struct
│   ├── sidebar.slint       # 宽屏侧栏（236px）：品牌/连接 + 主机区 + 资源/SSH 工作台导航 + 底部工具（主题/设置/更新/清理）
│   ├── sidebar-rail.slint  # 窄屏图标轨（64px）：主机点 + 4 个资源视图 + 设置/更多；SSH 与工具入口收进浮出菜单
│   ├── sidebar-parts.slint # 侧栏条目组件：NavItem / HostItem（含图标轨右侧 tooltip）
│   ├── rail-menu.slint     # 窄屏图标轨浮出菜单：SSH 工作台 / 更多（主题·检查更新·清理）+ 全窗口浮层宿主
│   ├── rail-menu-state.slint # 浮出菜单状态与锚点 global（RailMenu）
│   ├── page-header.slint   # 页面头部：标题/主机上下文 + 搜索 + 多选/刷新/拉取；<640px 两行式（标题/动作 + 搜索独立一行）
│   ├── page-header-search.slint # 搜索框组件：放大镜 + 占位/输入 + 清空 + Ctrl+K 徽标（宽/窄页头共用）
│   ├── ssh-guard.slint     # 本机主机下 SSH 工作台引导页（需要 SSH 主机 + 添加主机按钮）
│   ├── sub-bar.slint       # 容器筛选/排序条：状态分段 chips + 排序（仅容器视图）；窄条收成过滤按钮（浮出 FilterMenu）
│   ├── filter-menu.slint   # 容器状态筛选浮出菜单：全部 / 运行中 / 已停止 + 计数
│   ├── list-area.slint     # 资源列表区：容器视图走台账，镜像/网络/卷走表格列表（含空状态与背景点击层）
│   ├── ledger.slint        # 容器台账区：列宽计算 + 表头 + @material ListView 虚拟化台账行
│   ├── ledger-row.slint    # 台账行 delegate（34px）：状态轨 / 勾选框 / 微条 / 行内操作
│   ├── ledger-tree-row.slint # 台账内联树分组带 delegate（项目带 / 服务带：箭头 + 色点 + 计数 + 组内资源汇总 + 组操作按钮，通栏）
│   ├── ledger-band.slint   # 台账概览带：4 个计数 + CPU 占用 TOP4
│   ├── ledger-cols.slint   # 台账列宽契约 global（表头与行共用同一组列宽）+ row_h 台账行高令牌
│   ├── icon-paths.slint    # Lucide SVG path commands 全局常量表（IconPaths，等值重构时禁止“清理”）
│   ├── layout.slint        # 响应式断点 global：7 档宽度 micro/mini/tight/compact/standard/wide/full + short 高度档；gap/pad-x 随档位；各区只读
│   ├── image-list.slint    # 镜像表格列表（inherits TableShell）：repo:tag · 大小 · 创建时间 + 行内 play/more
│   ├── network-list.slint  # 网络表格列表（inherits TableShell）：名称 · driver · 子网
│   ├── volume-list.slint   # 卷表格列表（inherits TableShell）：名称 · 大小 · 挂载点
│   ├── components-list.slint # 列表共用基件：ListCols 列宽契约 + ListHeadCell 表头单元格 + TableShell 表格外壳
│   ├── skel.slint          # 骨架屏占位
│   ├── foot-bar.slint      # 底栏：连接状态 + Docker 版本（计数与资源合计在各自视图里）
│   ├── batch-bar.slint     # 批量操作浮动栏（选中容器才显示）
│   ├── drawer.slint        # 右侧抽屉：详情/日志/环境 三 Tab（四种资源共用；合并日志时 log_only 只展示日志）
│   ├── drawer-detail-row.slint # 详情/环境行（kind 区分 kv / 代码盒 / 挂载 chip）
│   ├── drawer-log-row.slint # 日志行 delegate（虚拟化 ListView 的一行 = 一条日志）
│   ├── dialogs.slint       # PullDialog + CleanupDialog 弹窗
│   ├── update-dialog.slint # 自动更新弹窗（版本对比 / 更新说明 / 进度 / 安装与重启）
│   ├── update-state.slint  # 自动更新 UI 状态 global（侧栏 / 弹窗 / Rust 共享）
│   ├── settings-dialog.slint # 设置弹窗（外观三选 + 自动更新三个开关）
│   ├── settings-state.slint # 设置弹窗开关 global
│   ├── menu-layers.slint   # 浮动菜单层：排序菜单 + 行「···」菜单（须在列表区之后渲染）
│   ├── components-*.slint  # 原子组件库按职能拆分：interact / tip / nav / form / chip / align / state / empty / feedback / dialog
│   ├── prototype.html      # HTML 视觉原型（可运行的交互/视觉演示，非上线产物）
│   └── PROTOTYPE_SPEC.md   # 原型设计定稿：Slint 落地的唯一视觉与交互规范源（对应 prototype.html）
│
├── src/                    # Rust 层（R2 口径实测：全仓 src/**/*.rs 与 ui/**/*.slint 正文均 ≤300；大文件已拆为目录模块/子文件）
│   ├── main.rs             # 组装入口：CLI 参数（--version/-V/--help/--status）→ 单实例锁 → i18n → AppState → MainWindow → consumer/bootstrap 启动 → ui.run() → 优雅退出
│   ├── cli.rs              # 命令行参数解析（纯函数 + 单测）：--version / -V / --help / --status；未知参数照常启动 GUI
│   ├── single_instance.rs  # 单实例锁（抽象 socket 互斥 + 文件 socket raise IPC；锁文件被删仍拦截，陈旧锁自动清理，Drop 时释放）
│   ├── slint_gen.rs        # slint::include_modules!() 集中入口
│   ├── stale.rs            # 采样过期判定：连续多轮无样本 → 边沿触发的状态位（stats 3 轮 / df 2 轮）
│   ├── i18n/               # locale 检测 + 运行时语言切换（mod / po）+ Rust 侧 t()/trf()/trfp()
│   ├── config/             # AppConfig 持久化（directories + 手写 JSON 原子写）
│   ├── theme.rs            # 系统主题检测（gsettings / GTK settings.ini）
│   ├── lock.rs             # 共享状态锁中毒诊断（poison / acquire，禁止静默吞掉）
│   ├── format.rs           # 中立格式化工具（format_bytes，UI 与 Docker 层共用）
│   ├── consumer/           # consumer 线程：分批 drain + UI 节流 + 变化区域重建（mod / snapshot / log / sessions / ui / throttle）
│   ├── event_watch/        # Docker /events 订阅：噪声黑名单过滤 + 双沿合并 + 断流退避重连（mod / filter / debounce）
│   ├── consumer/throttle.rs # UI 节流窗口（常规 8ms / 日志混批 120ms / 纯日志 250ms）
│   ├── bootstrap/          # 6s stats / 30s 磁盘采样 + 首屏加载 + 主题监听（mod / initial_load / theme_monitor）
│   ├── models/             # 数据结构与消息（mod / resource / image_tags / msg / view / sort / update）
│   ├── models/update.rs    # 自动更新类型：UpdateInfo / InstallPlan / UnsupportedReason（models 层，避免反向依赖）
│   ├── ui_state/           # AppState 与状态子模块（mod / log / log_sync / follow_state / refresh / rows_epoch / update / config_io / selection / cleanup / tests）
│   ├── ui_state/log.rs     # 日志面板状态：滚动窗口 + 跟随流账本（14 字段）
│   ├── ui_state/update.rs  # 自动更新状态：检查结果 / 进度 / 双向 busy 标志
│   ├── ui_state/follow_state.rs # 日志跟随状态机：单容器 / 分组合并日志的建流、Clear、幂等判定
│   ├── ui_state/log_sync.rs # 日志窗口裁剪 + UI 行模型同步账（LogSyncPlan：Append / Reset）
│   ├── ui_state/config_io.rs # AppState ↔ config.json 读写（字段搬运，越界值回落默认）
│   ├── ui_state/refresh.rs # 列表刷新去重（in-flight + 脏标记：本轮结束补跑一次）
│   ├── ui_state/rows_epoch.rs # 行模型代际账（per-list epoch，丢弃条件变更前的旧行）
│   ├── follow_runtime.rs    # 日志流运行时：建流（单流 / 分组合并多流，共享取消信号）/退避重连/探针判定/保活降级/结局分类
│   ├── log_status.rs       # 日志流状态提示文案唯一定义处（4 条 i18n key：重连中 / 已恢复 / 已停止 / 洪峰抽样）
│   ├── render.rs           # CachedModel 差量同步 + 日志行模型 Append/Reset 同步
│   ├── detail_fmt/         # 抽屉详情格式化：mod（公共 kv/head/format_bytes）+ container / image / netvol
│   ├── ui_rows/            # 行构建：mod（hit_any 搜索）+ containers（容器台账行）/ ledger（概览带）/ compose_tree（台账内联树行 + tests.rs）/ group_totals（分组资源汇总）/ images / netvol（网络/卷）/ sort（三个资源列表共用的「过滤→排序→映射」骨架）
│   ├── ui_update.rs        # 有上限 drain_messages + Msg → 变化区域聚合（日志洪峰防护）
│   ├── ui_update/drain.rs  # DrainResult：UiFlag 位掩码 + 声明宏生成三份清单与一致性测试
│   ├── ui_update/df.rs     # /system/df 结果 → AppState / DrainResult（从 ui_update 拆出，满足 R2）
│   ├── ui_update/log.rs    # 日志批 → AppState / DrainResult（从 ui_update 拆出，满足 R2）
│   ├── ui_update/update.rs # 自动更新消息 → AppState / DrainResult（从 ui_update 拆出，满足 R2）
│   ├── ui_apply.rs         # apply_drawer / refresh_lists_now / clear_log_panel / clear_log_status / toast
│   ├── batch.rs            # BatchState 多选状态
│   ├── callbacks/          # 回调绑定中枢 + restore_config（mod / top_bar / sub_bar / dialogs / confirm_dialog）
│   ├── callbacks_container.rs  # AppActions container_* 回调
│   ├── callbacks_drawer.rs     # 抽屉 Tab 切换（日志 Tab 触发 ensure_follow）+ 跟随/复制/清空
│   ├── callbacks_image.rs      # AppActions image_* 回调
│   ├── callbacks_netvol.rs     # 网络/卷 select / remove 回调
│   ├── callbacks_compose.rs    # 台账内联树回调（分组展开 / 收起 + 组操作：启动/停止/重启/删除/合并日志）
│   ├── callbacks_sort.rs       # 三个资源列表的表头排序回调（各自独立的状态 + 持久化）
│   ├── callbacks_update.rs     # 自动更新回调：检查 / 安装 / 打开下载页 / 重启 / 三个配置开关
│   ├── callbacks_settings.rs   # 设置弹窗：开关弹窗 / 显式设置主题（0=跟随系统 1=浅色 2=深色）
│   ├── update/                 # 自动更新：mod（任务编排 + 调度）/ discover（三级回退：静态清单 → jsDelivr @master → api.github.com，并取 `version.json.sig` 验签）/ manifest（清单解析 + 资产派生 + 一致性断言）/ github（API 兜底 + 带字节上限的 curl）/ version（版本比较）/ markdown（说明清洗）/ install（验签 + 下载 + SHA-256 + 原子安装；`install/managed.rs` = 启动器布局的版本目录与 `current` 软链）
│   ├── signature.rs        # 清单与 checksums 的 Ed25519 验签（公钥清单 `packaging/release-signing.pub` 编译期内嵌，支持轮换）
│   └── docker/
│       ├── mod.rs          # connect() + with_timeout（10s 调用上限）+ pub use 重导出
│       ├── containers.rs   # list / start / stop / restart / remove
│       ├── images.rs       # list / pull（含进度闭包）/ remove
│       ├── logs.rs         # follow_logs（Stream → 行批 tx.send，含空闲超时 + 复用定时器）
│       ├── log_batch.rs    # 行批投递：前缀拼接 / 正常段（每批解析最后一行推游标）/ 回放段投递
│       ├── log_ts.rs       # 时间戳游标：RFC3339Nano 解析 / 剥前缀 / 纳秒过滤 / 回放缓冲（纯逻辑）
│       ├── log_types.rs    # 日志流结束原因 / 错误分类 / 退避常量（纯类型，单测不依赖 Docker）
│       ├── stats.rs        # fetch_stats + compute_cpu_delta（双采样 CPU%）
│       ├── netvol.rs       # list_networks / list_volumes + volume_sizes（裸 HTTP 读 Volumes 键）
│       ├── raw_http.rs     # 裸 HTTP 请求（Unix socket + chunked 解码；bollard 未建模的接口）
│       ├── image_details.rs # inspect_image → ImageDetail
│       ├── container_detail.rs # inspect_container + probe_container（存活性探针）
│       └── system.rs       # cleanup prune + version（/version 守护进程版本）
│
├── translations/
│   └── zh_CN/LC_MESSAGES/docker-panel.po   # gettext 翻译（编译期嵌入）
│
├── .github/
│   ├── workflows/          # CI：quality（fmt/clippy/test）/ license（cargo-deny）/ release
│   ├── ISSUE_TEMPLATE/     # bug_report.yml / feature_request.yml
│   └── PULL_REQUEST_TEMPLATE.md
│
├── docs/
│   ├── architecture.md     # 架构总纲（技术栈 + 模块地图 + 文件规范 + 主题文档导航）
│   ├── arch/               # 架构主题文档：threading / ui-interaction / list-layout / docker-bollard / update-manifest
│   ├── configuration.md    # 配置手册（config.json 15 字段 / 环境变量 / CLI / 快捷键 / 更新调度）
│   ├── troubleshooting.md  # 故障排查（启动 / 连接 / 列表 / 更新 / 日志 / 安装卸载 / 数据安全）
│   ├── translations.md     # 翻译指南（274 条 msgid / t·trf·trfp / 新增语言步骤）
│   ├── agents-rules.md     # 规则配置层（规则地图 + 红线约束 + 四阶段门禁 + 冲突记录）
│   ├── git-flow.md         # Git Flow 分支与发版规范
│   └── evolution-assessment.md # 历史结构评估记录（问题已随 A1/A2/U-01 拆分修复，当前行数口径以 R2 实测为准）
├── launcher/               # deb 里的 /usr/bin/docker-panel 验签启动器（独立 workspace 成员）
│   ├── src/main.rs         # 候选收集（用户副本 / deb 种子）+ 版本排序 + --print-target
│   ├── src/verify.rs       # 用户副本验签 / 种子按 root 属主信任 / 运行体 sha256 校验
│   ├── src/exec.rs         # execveat(O_PATH fd)：校验与执行同一个 inode，消除 TOCTOU
│   └── src/version.rs      # 版本号解析与比较
│
├── packaging/
│   ├── release-signing.pub # 应用与启动器共用的公钥清单（唯一信任锚，支持轮换）
│   ├── debian/control
│   ├── debian/copyright    # DEP-5：自有 MIT + 第三方许可清单
│   ├── docker-panel.desktop
│   └── docker-panel.svg
├── material-1.1.0/         # Slint Material Components（第三方，MIT / SixtyFPS GmbH）
├── vendor/bollard/         # bollard 0.22.0 本地补丁（第三方，Apache-2.0；只加 SshOptions::with_remote_command）
├── vendor/i-slint-backend-winit/ # Slint 1.19.1 winit 后端本地补丁（zbus 6 适配，锁 6.10.0；Slint 许可）
├── licenses/               # 第三方许可全文（Apache-2.0 / BSD / ISC / Zlib / Unicode / Slint RF）
├── LICENSE                 # 自有代码 MIT
├── LICENSING.md            # 许可选择记录（Slint Royalty-free 2.0）
├── THIRD-PARTY-NOTICES.md  # 第三方组件清单与许可索引
├── CONTRIBUTING.md         # 贡献指南（开发环境 / 分支 / PR / 代码规范 / 文档同步）
├── CODE_OF_CONDUCT.md      # 贡献者行为准则（Contributor Covenant 2.1 + 执行分级）
├── SECURITY.md             # 安全策略（漏洞报告渠道 / 支持范围 / 安全模型边界）
├── SUPPORT.md              # 支持渠道与提问信息清单
├── AGENTS.md               # AI 协作入口（首次进入仓库请先读）
├── CHANGELOG.md            # 更新日志
└── README.md
```

</details>

## 9. 主要依赖（精确版本）

| crate | 精确版本 | Feature / 用途 |
|-------|----------|----------------|
| slint | **1.19.1** | `backend-winit` + `renderer-software` + `software-renderer-systemfonts` + `compat-1-18` + `std` |
| slint-build | **1.19.1** | build-dependency，`compile_with_config` + bundled translations |
| bollard | **0.21** | Docker Engine API 纯 async 客户端 |
| tokio | **1.x** | `rt-multi-thread` + `macros` + `time` + `sync` + `rt`（default-features=false） |
| futures / futures-util | **0.3** | `futures-util` 提供 `StreamExt`（`.next().await`） |
| serde_json | **1.x** | bollard 内部序列化 |
| anyhow | **1.x** | 错误上下文 |
| arboard | **3.x** | 剪贴板；Wayland 走 data-control 协议（无需外部 `wl-copy`） |
| sha2 | **0.11** | 自动更新包的 SHA-256 校验（HTTP 走系统 `curl`，不引入 TLS crate） |

> [!NOTE]
> 完整技术栈精确版本和**版本特有的 API 限制**（Slint 1.19 已踩的坑、bollard 0.21 类型变化、tokio 用法约束）见 [AGENTS.md](AGENTS.md) 与 [docs/arch/](docs/arch/)。

## 10. 许可证

本项目**自有代码**以 MIT 发布，全文见 [LICENSE](LICENSE)。

发行物（二进制 / deb）还静态链接了第三方组件，各自保留原许可证：

| 组件 | 许可 |
|------|------|
| Slint 1.19.1 | Slint Royalty-free 2.0（本项目选择的许可分支，署名见页首 “Made with Slint” 徽章） |
| Slint Material Components 1.1.0 | MIT（SixtyFPS GmbH） |
| 其余依赖 | Apache-2.0 / BSD / ISC / Zlib / Unicode-3.0 等宽松许可 |

完整清单与许可全文见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)，许可选择记录见 [LICENSING.md](LICENSING.md)。

---

## 文档地图

| 读者 | 入口 | 内容 |
|------|------|------|
| **只是想用** | [Wiki（GitHub）](https://github.com/pengtang1024/docker-panel/wiki) · [Wiki（Gitee）](https://gitee.com/pengtang1024/docker-panel/wikis) | 安装、使用、常见问题（两站内容一致，国内外访问速度不同可互为备份） |
| | [Home](wiki/Home.md) · [Installation](wiki/Installation.md) · [Usage](wiki/Usage.md) · [FAQ](wiki/FAQ.md) · [Changelog](wiki/Changelog.md) · [Contributing](wiki/Contributing.md) | 两站 Wiki 的六页规范源（仓库内可直接编辑，改动后同步到 GitHub / Gitee） |
| | [配置手册](docs/configuration.md) · [故障排查](docs/troubleshooting.md) · [翻译指南](docs/translations.md) | 改配置、修毛病、加翻译 |
| **想参与** | [贡献指南](CONTRIBUTING.md) · [行为准则](CODE_OF_CONDUCT.md) · [支持与求助](SUPPORT.md) · [安全策略](SECURITY.md) | 提 PR、提问、报漏洞 |
| | [路线图](docs/roadmap.md) | 下一步想做什么、明确不做什么 |
| **想读实现** | [架构设计](docs/architecture.md) · [文档风格规范](docs/style-guide.md) · [规则配置层](docs/agents-rules.md) · [Git Flow 规范](docs/git-flow.md) · [AGENTS.md](AGENTS.md) | 线程模型、模块地图、开发门禁 |
| | [历史结构评估](docs/evolution-assessment.md) · [UI 原型](ui/prototype.html) · [原型规范](ui/PROTOTYPE_SPEC.md) | 历史评估（问题已修复，当前口径以 R2 实测为准）、可运行视觉原型与 Slint 落地规范源 |
| **变更与法务** | [更新日志](CHANGELOG.md) · [许可证](LICENSE) · [第三方声明](THIRD-PARTY-NOTICES.md) · [许可选择](LICENSING.md) | 版本改了什么、许可义务 |
