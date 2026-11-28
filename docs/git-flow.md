# Git Flow 协作规范

> **一句话**：docker-panel 的分支拓扑、发版顺序与流水线门禁的唯一权威源——**动分支、打 tag、发版之前先读这页**。
>
> 采用 [git flow](https://nvie.com/posts/a-successful-git-branching-model/) 分支模型，任何改动分支拓扑的操作都以此为准。

**对应源码**：`.github/workflows/{quality,license,release}.yml`、`scripts/check-version.sh`、`scripts/release-notes.sh`｜**相关页面**：[贡献指南](../CONTRIBUTING.md)、[更新日志](../CHANGELOG.md)

## 1. 分支模型

| 分支 | 职责 | 允许的写入方式 |
|------|------|----------------|
| `master` | 已发布版本，只接受发布产物 | 仅 `git flow release finish` / `git flow hotfix finish` |
| `develop` | 集成分支，日常合并目标 | feature / bugfix / release / hotfix 合并进入 |
| `feature/*` | 新功能，从 `develop` 切出 | 合并回 `develop` 后删除 |
| `bugfix/*` | 缺陷修复，从 `develop` 切出 | 合并回 `develop` 后删除 |
| `release/*` | 发版准备，从 `develop` 切出 | `git flow release finish` 合入 `master` 并回灌 `develop` |
| `hotfix/*` | 线上紧急修复，从 `master` 切出 | `git flow hotfix finish` 合入 `master` 并回灌 `develop` |

## 2. 铁律

1. **禁止直接合并 `develop` 到 `master`。**
   `master` 只能由 `git flow release finish` 或 `git flow hotfix finish` 写入。
   日常开发一律先合入 `develop`，发版时由 `release` 分支中转。

2. **禁止向 `master` 直接提交。**
   即使只有一个文件的改动，也必须走 `hotfix` 分支，否则发布历史会出现无法追溯的提交。

3. **`master` 的每次提交都必须对应一个签名 tag。**
   tag 由 git flow 在 finish 时创建，格式为纯数字 `X.Y.Z`（不带 `v` 前缀），
   与 Release 流水线的触发正则 `[0-9]+.[0-9]+.[0-9]+` 保持一致。
   新 tag 一律带 GPG/SSH 签名，必须 annotated + signed 一体：
   `git tag -s X.Y.Z -m "release: vX.Y.Z"`（git flow finish 询问说明时回车用默认说明），
   生成后 `git tag -v X.Y.Z` 必须出现 **Good signature** 且签名者身份正确，
   `BAD signature` / `no signature` / warning 一律当作发布阻断处理。
   所有**历史 tag 一律不改写、不删除、不重签、不强推覆盖**；历史遗留的无签名 tag 原样保留，
   只对本次新版本打新的签名 tag（见下文「签名 tag 约定」）。

4. **`release` 分支只做发版准备，不接受新功能。**
   切出后只允许：版本号同步、更新 CHANGELOG、发布前修复。功能需求应回到 `feature` 分支。

5. **版本号遵循语义化版本。**
   - `MAJOR`：不兼容的架构或数据格式变更
   - `MINOR`：向后兼容的新功能
   - `PATCH`：向后兼容的缺陷修复

6. **发版前本地必须通过检查。**
   ```bash
   cargo fmt --all -- --check
   cargo clippy --all-targets --all-features -- -D warnings
   cargo build --release --locked
   ```
   CI 在 develop / master 的 `push` 与 `pull_request` 上跑 Quality（fmt / clippy `-D warnings` / test）与 License（cargo-deny）两条门禁；Release 只在打 tag 时构建发布。本地仍需先跑上面的命令。

## 3. 发版流程

```bash
# 0. 发版前门禁（Quality / License 流水线已在 push/PR 上跑；本地先自检一遍）
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release --locked

# 1. 从 develop 切出发布分支
git flow release start 0.1.1

# 2. 同步版本号 + 写版本更新日志（六处必须一致，缺一不可）
#    a) Cargo.toml 的 version 字段
#    b) launcher/Cargo.toml 的 version 字段（启动器随同一个 deb 发布）
#    c) Cargo.lock 里 name = "docker-panel" 与 name = "docker-panel-launcher" 两处 version（跑一次 cargo build 自动写）
#    d) packaging/debian/control 的 Version 字段
#    e) CHANGELOG.md：把 [Unreleased] 段落改写成 ## [X.Y.Z] - YYYY-MM-DD，
#       并在底部链接区补一行 [X.Y.Z]: .../releases/tag/X.Y.Z（最容易漏 —— 漏了就出现「有 tag、没更新日志」的断档版本）
#       改完用 scripts/check-version.sh 核一遍六处是否一致。

# 3. 提交发版准备改动
git commit -am "chore: 发版 0.1.1"

# 4. 完成发布：合入 master、打 tag 0.1.1、回灌 develop
git flow release finish 0.1.1

# 5. 推送（tag 必须单独推：一次多 ref push 会吞掉 tag 事件，流水线不触发）
git push origin master develop
git push origin refs/tags/0.1.1

# 6. 等 CI 跑完：它只建**草稿** Release 并校验 8 个构建产物，不签名、不发布
gh run watch   # 或 gh run list --workflow=release.yml --limit 1

# 7. 本机离线签名并发布（0.8.0 起；私钥不在 CI，只有这一步能让 Release 对外可见）
scripts/sign-release.sh 0.1.1     # 签 version.json + checksums.txt → 补传 .sig → 发布
                                  # → 同步 master 的清单 → 刷 jsDelivr
scripts/sync-gitee-release.py 0.1.1
scripts/verify-release.sh 0.1.1   # 独立复核签名、哈希、资产数量
scripts/check-release-guards.sh
```

> **为什么签名不在 CI**：私钥进 secret 就等于把「谁能发布更新」交给 CI 供应链。现在流水线只产草稿（用户看不到），签名与发布都必须在本机、用离线私钥完成；CI 被攻破最多改草稿，签不出能通过客户端校验的清单（`packaging/release-signing.pub` 内置公钥清单，验不过一律 fail closed）。

`git flow release finish` 会询问 tag 说明，直接回车使用默认的 `release: vX.Y.Z` 即可。

### 签名 tag 约定（新 tag 必须签名，历史 tag 一律不动）

> 本节是发布 tag 签名的唯一权威约定：与仓库本地 git config 及 `scripts/check-release-guards.sh` 的检查项保持一致。

**配置（当前维护者机器已配好，仓库本地 config，不随 clone 分发）**

```bash
# 回读三项配置，缺一项就不要打 tag
git config --get gpg.format          # ssh
git config --get user.signingKey     # ~/.ssh/id_ed25519_github_docker_panel
git config --get tag.gpgSign         # true
# SSH 签名验签需要 allowedSignersFile，否则只报警告，必须指向仓库本地的信任锚
git config --get gpg.ssh.allowedSignersFile   # .git/allowed_signers
```

本仓库用 **SSH 签名**（`gpg.format=ssh`），专用密钥 `~/.ssh/id_ed25519_github_docker_panel`
（公钥指纹 `SHA256:rmD48/4QMXSKhsVWi85ks7TMYDXTwSVInMW2ioP3r/I`）已在 GitHub 账号登记为
SSH signing key（标题 `docker-panel signing (2026-11-20)`），因而 GitHub tag 页显示
**"This tag was signed with the committer's verified signature"**，右上角为 Verified 徽标。
`.git/allowed_signers` 存同一把公钥，使本机 `git tag -v` 能给出 Good signature；该文件位于 `.git/`，
不随仓库分发。**换机器 / 换密钥**时按需配置，不把私钥放进仓库或 CI。

**打新 tag（只允许新版本，禁止重签历史 tag）**

```bash
git tag -s X.Y.Z -m "release: vX.Y.Z"   # -s 强制 SSH/GPG 签名；tag.gpgSign=true 也是兜底
git tag -v X.Y.Z                         # 必须 Good signature，签名者 = 上述指纹/身份
```

- `git tag -v` 输出里出现 `Good "git" signature`（GPG 则 `Good signature`）才算通过；
  `BAD signature` / `no signature` / `cannot verify` 一律停手修配置，绝不退化成不带签名的 tag。
- 远端核对：GitHub tag 对象的 message 里含 `-----BEGIN SSH SIGNATURE-----` 载荷，
  且 tag 页显示 verified signature 文案。
- **所有历史 tag（含 0.8.3 / 0.8.2 / 0.7.19 等 annotated 但无签名的旧 tag）一律不改写、
  不删除、不重新签名、不强推覆盖**；它们属于已 immutable release 的历史记录。
  签名约定只约束**今后新建**的 tag。
- `scripts/check-release-guards.sh` 发版收尾会核对本地签名配置与文档约定；配置缺失或文档未写清即报错。

### 版本号同步的六个位置

> 六处由 `scripts/check-version.sh` 逐一核对。其中 `Cargo.lock` 的两处（`docker-panel` / `docker-panel-launcher`）记录 workspace 两个包的 `version`，改完两份 `Cargo.toml` 后必须再跑一次 `cargo build`（或 `cargo update -p`）让它同步。**漏掉它在本地毫无症状，但 CI 用 `cargo build --release --locked`，会直接报 `cannot update the lock file … because --locked was passed`（0.7.16 就这么炸过一次）。**

| 文件 | 字段 | 改法 |
|------|------|------|
| `Cargo.toml` | `version` | 改成 `X.Y.Z` |
| `launcher/Cargo.toml` | `version` | 改成 `X.Y.Z`（启动器随同一个 deb 发布，版本必须与主包一致） |
| `Cargo.lock` | `name = "docker-panel"` 的 `version` | 改完 `Cargo.toml` 后跑一次 `cargo build` 自动写；**不要手改** |
| `Cargo.lock` | `name = "docker-panel-launcher"` 的 `version` | 同上，随 `launcher/Cargo.toml` 自动写；**不要手改** |
| `packaging/debian/control` | `Version` | 改成 `X.Y.Z` |
| `CHANGELOG.md` | `## [X.Y.Z]` 段落与底部链接 | `[Unreleased]` 段落**改写**为 `## [X.Y.Z] - YYYY-MM-DD`（内容按 新增/变更/修复/移除 分类），底部链接区补 `[X.Y.Z]: .../releases/tag/X.Y.Z` |

漏掉任何一处都会导致 deb 包里的版本号与实际不符，或更新日志断档。

核对命令：

```bash
scripts/check-version.sh            # 比较六处版本（含 Cargo.lock 两条 + launcher）+ CHANGELOG 段落 + 当前 tag
```

### 发布之后：双平台补齐与核对

> 这一整段（提交 → 双平台推送 → 发版 → Gitee 补齐 → CDN 刷新）是**默认流程**：改动通过门禁后直接执行，不需要逐次找用户确认。只有「删 release / 改写历史 / 强推主干 / 改保护规则」四类破坏性操作必须先问（见 `AGENTS.md` 同名硬约束）。

GitHub 由 tag 触发的流水线自动发布；**Gitee 没有 CI，必须手工补一次**，否则会出现「GitHub 有新版本、Gitee 停在上一个版本」，用户点 Gitee 下载链接就是 404。

```bash
# 1. 推分支与 tag 到 Gitee（tag 不推则 Gitee 无法建 Release；
#    master 漏推会让 Gitee 的 release 分支合并与 CI 的 version.json 提交缺席）
git push gitee master develop
git push gitee refs/tags/X.Y.Z

# 2. 把 GitHub Release 同步成 Gitee Release（幂等，可重复执行）
export GITEE_TOKEN=<gitee 个人令牌，projects 权限>
scripts/sync-gitee-release.py X.Y.Z --dry-run   # 先看计划
scripts/sync-gitee-release.py X.Y.Z             # 实际执行
```

脚本会读 GitHub 的 `name` / `body` / 资产清单，逐个下载再上传到 Gitee，最后回读核对资产名（Gitee 额外附带 `<tag>.tar.gz` / `<tag>.zip` 两个源码包，属正常）。退出码非 0 表示有资产缺失，别当成功。

发版前先确认护栏还在（有人改过工作流或仓库设置时尤其要跑）：

```bash
scripts/check-release-guards.sh              # 离线核对工作流与文档
GH_TOKEN=<token> scripts/check-release-guards.sh   # 额外核对 immutable 与两个 ruleset
```

**发版后必做的两个核对**（两平台都要看，不是只看 GitHub）：

```bash
# 资产名与校验和一致
gh release view X.Y.Z --json assets -q '.assets[].name' | sort
curl -s "https://gitee.com/api/v5/repos/pengtang1024/docker-panel/releases/tags/X.Y.Z?access_token=$GITEE_TOKEN" \
  | python3 -c 'import json,sys; print("\n".join(sorted(a["name"] for a in json.load(sys.stdin)["assets"])))'

# 抽一个资产验字节（deb 的 sha256 应与同 Release 的 checksums.txt 一致）
curl -sL -o /tmp/x.deb https://gitee.com/pengtang1024/docker-panel/releases/download/X.Y.Z/docker-panel_X.Y.Z_amd64.deb
sha256sum /tmp/x.deb
```

### 发布产物不可变：出了错怎么办

仓库开启了 GitHub 的 **immutable releases**：Release 一旦发布（`draft: false`），资产不可增删改，tag 也不可再生。这不是障碍而是保护——但它把「出错」的处理方式定死了：

| 情况 | 正确做法 | 禁止做法 |
| --- | --- | --- |
| 资产传错 / 传漏 | 发一个 **patch 版本**（X.Y.Z+1），在 CHANGELOG 写清原因 | 删除 Release 重发同版本号 |
| 更新日志写错 | 用 `gh release edit` 改 body（body 不在不可变范围内，可改） | 删除重建 |
| tag 指错 commit | 发新版本；必要时在**未发布**的 draft 阶段修复 | 强推 / 删除 tag 重建 |
| 版本号已经发错（如核心功能坏的版本） | 立即发 patch 版本并在 Release 说明里提示升级 | 让用户“重装旧版本” |

**删已发布的 Release 会导致该 tag 名永久不可重建**：GitHub 会记录 `tag_name was used by an immutable release`，之后任何创建同名 ref 的路径都返回 422，仓库层面的 immutable 开关关掉也不解除，只能等 GitHub Support 清除记录（2026-11-16 的 0.4.3–0.7.14 就是这么丢的）。

流水线已按此顺序实装：**建 draft → 上传 8 个构建资产 → 校验齐全 → （本机）补传 2 个签名资产 → `draft=false` 发布**。前半段在 `.github/workflows/release.yml`（不含私钥、不做发布），后半段在 `scripts/sign-release.sh`。不要改回 `draft: false` + `files:` 的一步到位写法，那在 immutable 下必失败，而且失败时 Release 已经对外可见。

## 4. 线上紧急修复

hotfix 同样产出补丁版本，**同样要写版本更新日志**——热修不是"偷偷发个补丁"，
`CHANGELOG.md` 必须新增 `[X.Y.Z]` 段落，版本号六处同步不能省（含 `launcher/Cargo.toml` 与 `Cargo.lock` 两条）。

```bash
# 1. 从 master 切出热修分支
git flow hotfix start 0.1.2

# 2. 修复并提交
git commit -am "fix: ..."

# 3. 同步版本号 + 写版本更新日志（六处，与发版流程同，见上文清单）
#    Cargo.toml / launcher/Cargo.toml / Cargo.lock（docker-panel + docker-panel-launcher 两条）
#    / packaging/debian/control / CHANGELOG.md（新增 ## [0.1.2] - YYYY-MM-DD 段落 + 底部链接）
git commit -am "chore: bump version v0.1.2 (six-way sync)"
scripts/check-version.sh

# 4. 门禁（同发版流程）
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release --locked

# 5. 合入 master + 回灌 develop + 打 tag
git flow hotfix finish 0.1.2

# 6. 推送（tag 单独推）
git push origin master develop
git push origin refs/tags/0.1.2
```

hotfix 同样会触发 Release 流水线，产出补丁版本。

## 5. 流水线

仓库有三条工作流：

- [`.github/workflows/quality.yml`](../.github/workflows/quality.yml)：`push` / `pull_request` 到 develop / master 时依次跑 `cargo fmt --all -- --check` → `cargo clippy --all-targets --all-features -- -D warnings` → `cargo test`（Rust 工具链固定 `1.99.1`，`CARGO_INCREMENTAL=0`）。
- [`.github/workflows/license.yml`](../.github/workflows/license.yml)：同触发条件，用 `cargo-deny` 按 [`deny.toml`](../deny.toml) 校验许可证。
- [`.github/workflows/release.yml`](../.github/workflows/release.yml)：仅在推送 `X.Y.Z` tag 时触发，编译 → 打包 deb → 生成 sha256 → 提取版本更新日志 → 创建 GitHub Release。

> 工具链版本：本地 `rust-toolchain.toml` 走 stable 通道（rustfmt / clippy）；CI 的 quality / release 两条流水线固定 `1.99.1`（与 `Cargo.toml` 的 `rust-version = "1.99"` 配合，保证可复现）。

### Release 页面的更新日志

发版页面（`releases/tag/X.Y.Z`）的正文来自 **`CHANGELOG.md` 里该版本的完整段落**：

- 流水线用 `scripts/release-notes.sh X.Y.Z` 抽出 `## [X.Y.Z]` 段落写进 `release-notes.md`，
  再以 `body_path` 传给 `softprops/action-gh-release`；`generate_release_notes` 保留，
  GitHub 会把 `**Full Changelog**: <compare 链接>` 追加在后面。
- 段落缺失时流水线**直接失败**（`::error::`），避免发出一个没有更新日志的版本。
- 流水线修好之前发的版本，页面正文只有一行 `**Full Changelog**: ...`——发布后由
  「回填历史 Release 更新日志」步骤用同样的段落补齐（immutable release 改不了就跳过，不影响本次发布）。

本地预览某个版本的发布正文：

```bash
scripts/release-notes.sh 0.3.1
```

依赖更新走 [`.github/dependabot.yml`](../.github/dependabot.yml)：`cargo` 与 `github-actions` 两类依赖**每周一 04:00（Asia/Shanghai）自动开分组 PR**（Cargo 依赖按 `rust-dependencies` 分组，Actions 单独一组；各最多 5 个未关闭 PR，commit 前缀分别为 `chore(deps)` / `chore(actions)`）。这些 PR 由维护者 review 后再合入，不自动合并。

### CI 的系统依赖（改工作流前必读）

GitHub runner 镜像**不预装** fontconfig / freetype 的开发包，`cargo build` 会在
`yeslogic-fontconfig-sys` 的 build script 处 panic：
`The system library 'fontconfig' required by crate 'yeslogic-fontconfig-sys' was not found`。

工作流的 apt 列表必须包含 `libfontconfig1-dev`，它会连带装上
`libfreetype-dev` → `zlib1g-dev` / `libbz2-dev` / `libpng-dev` / `libbrotli-dev`，
缺任何一个都会导致 `fontconfig.pc` / `freetype2.pc` 的 `Requires` 解析失败。

本地复现该环境的方法（只暴露 CI 已安装的 `.pc`）：

```bash
mkdir -p /tmp/fake-pc && ln -sf /usr/lib/x86_64-linux-gnu/pkgconfig/{x11,xcb,wayland-client,wayland-cursor,wayland-egl,xkbcommon,gl,egl,glesv2}.pc /tmp/fake-pc/
PKG_CONFIG_LIBDIR=/tmp/fake-pc cargo build --release --locked   # 复现缺 fontconfig 的失败
```

## 6. 常见错误

| 现象 | 成因 | 正解 |
|------|------|------|
| master 上出现 `merge: develop 合入 master` | 直接把 develop 合进了 master | 走 `release` 分支，由 `release finish` 中转 |
| 推了 tag 但没有 Release | 只推了分支没推 tag | `git push origin refs/tags/X.Y.Z` |
| 推了 tag 但 Release 流水线没触发 | tag 用了 `v` 前缀，不匹配正则 `[0-9]+.[0-9]+.[0-9]+` | 用纯数字 `X.Y.Z` |
| 一次 `git push --all` 带上了 tag，流水线没触发 | 同一批 push 的 tag 事件被吞 | tag 单独 push 一次（`git push origin refs/tags/X.Y.Z`） |
| Release 页面没有更新日志（只有一行 Full Changelog） | 流水线只用了 `generate_release_notes` | 用 `body_path` 传 `scripts/release-notes.sh` 抽出的 CHANGELOG 段落 |
| CI 在 `cargo build` 处失败且报 fontconfig 缺失 | apt 列表缺 `libfontconfig1-dev` | 见上文「CI 的系统依赖」 |
| Release 页面没有更新日志 / CHANGELOG 断档 | 漏改 `[Unreleased]` 段落 | 发版与 hotfix 都要把 `[Unreleased]` 改写为 `## [X.Y.Z]` 并补底部链接 |
| deb 包版本号不对 | 只改了 Cargo.toml | 六处版本号一起改（含 `launcher/Cargo.toml` 与 `Cargo.lock` 两条；`scripts/check-version.sh` 可一键核对） |
| 推了 tag 但流水线没触发，重推后却跑出**两个** run，第二个报 `Cannot delete asset from an immutable release` | 第一次 run 已发布 Release 并把它设为 immutable；重推 tag 又触发一次 run，它想先删同名旧资产 → 被 immutable 拒绝 | 第二个 run 失败**不影响结果**（Release 与资产已由第一个 run 生成好）；排查时先确认 `gh release list` 里有没有该版本，再决定要不要重推。推 tag 前先 `git push origin refs/tags/X.Y.Z`，若 `gh run list` 查不到，等 1~2 分钟再重推（重推会留下两条流水线记录） |
| finish 报「无标签说明」 | tag 说明输入为空 | 回车用默认说明，或输入说明文字 |
| `git tag -v` 报 `error: ssh 签名验证需要 gpg.ssh.allowedSignersFile 被设置且存在` | SSH 验签缺少 allowed signers 文件 | 仓库本地配 `gpg.ssh.allowedSignersFile=.git/allowed_signers`，内容为 `git <公钥行>` |
| GitHub tag 页没有 "This tag was signed with the committer's verified signature" | 签名公钥未在 GitHub 账号登记为 SSH signing key | 停止发布，先核对 `gh api user/ssh_signing_keys`；新增账号级 key 须用户确认，不自行添加 |
| tag 是 annotated 但 `git tag -v` 没有签名载荷 | 用了 `git tag -a` / 未启用 `tag.gpgSign` | 仅对**新版本**用 `git tag -s` 重打；历史 tag 一律不改写、不重签 |

---

| ◀ 上一页 | 文档地图 | 下一页 ▶ |
|----------|----------|----------|
| [文档风格与排版规范](style-guide.md) | [README 文档导航](../README.md#文档地图) | [架构设计](architecture.md) |
