# 第三方组件与许可证通知

本文件适用于 docker-panel 的**二进制发行物**（`docker-panel`、`docker-panel_*.deb`）。
仓库自有代码的许可证见 [`LICENSE`](LICENSE)（MIT），许可选择记录见 [`LICENSING.md`](LICENSING.md)。

## 1. 本项目自有代码

**MIT**。全文见 [`LICENSE`](LICENSE)，覆盖 `src/`、`ui/`、`translations/`、`docs/`、`scripts/`、`packaging/` 等原创文件。

## 2. UI 框架：Slint 1.19.1

- 上游许可：`GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`
- 本项目选择：**`LicenseRef-Slint-Royalty-free-2.0`**
- 许可全文：[`licenses/Slint-Royalty-free-2.0.md`](licenses/Slint-Royalty-free-2.0.md)
- 署名（许可 §2(b)）：README 顶部 “Made with Slint” 徽章 + GitHub Release 说明页
- 静态链入二进制（均为 1.19.1）：`slint`、`i-slint-core`、`i-slint-common`、`i-slint-backend-selector`、`i-slint-backend-winit`、`i-slint-renderer-software`
- 仅编译期使用（不进入二进制，均为 1.19.1）：`slint-macros`、`i-slint-core-macros`、`i-slint-compiler`、`slint-build`
- 本地补丁：`vendor/i-slint-backend-winit/` 是 `i-slint-backend-winit` 1.19.1 的补丁副本（`[patch.crates-io]` 指向该目录），将 `xdg_desktop_settings.rs` 适配到 `zbus` 6.10.0；许可与本项相同，本项目同样按 Royalty-free 2.0 分支使用。

> `Cargo.lock` 还锁定 `i-slint-backend-linuxkms`、`i-slint-backend-testing`、`i-slint-renderer-skia`。它们未在 Linux 目标启用，不会编译进发行物；许可与本项相同。

## 3. Slint Material Components 1.1.0

- 位置：`material-1.1.0/`（编译进 UI）
- 许可证：**MIT**，Copyright (c) 2026 SixtyFPS GmbH
- 全文：[`licenses/MIT-SixtyFPS.md`](licenses/MIT-SixtyFPS.md)

## 4. 其他第三方组件（按许可证分组）

> 下表列出直接依赖与主要传递依赖。**完整依赖图以 `Cargo.lock` 为准**（565 个锁定包，Linux 目标 356 个 normal 依赖（不含根包））。

| 许可证 | 组件（版本） | 全文 |
|--------|--------------|------|
| **Apache-2.0** | `bollard` 0.22.0（vendor 补丁，Docker API）、`russh-sftp` 4.0.0（SFTP 客户端，直接依赖）、`bollard-stubs` 1.57.0-rc.29.10.0、`winit` 0.30.13、`ab_glyph` 0.2.33（终端字形，原为 Slint 传递依赖）、`ab_glyph_rasterizer` 0.1.10、`owned_ttf_parser` 0.25.3、`gethostname` 1.1.0、`unicode-linebreak` 0.1.5 | [`licenses/Apache-2.0.txt`](licenses/Apache-2.0.txt) |
| **MIT** | `portable-pty` 0.9.0（SSH 终端 PTY）、`fontdb` 0.24.0（终端字体数据库）、`dashmap` 6.2.1（SFTP 并发映射）、`tokio` 1.55.0、`hyper` 1.12.0、`zbus` 6.10.0、`zbus_macros` 6.11.0、`zbus_utils` 6.2.1、`zocket` 0.2.2 / 0.3.0、`zruntime` 0.3.1、`wayland-*` 0.31.x / 0.32.x、`wayland-protocols-misc` 0.3.12、`wayland-protocols-experimental` 20250721.0.1、`calloop-wayland-source` 0.3.0 / 0.4.2、`smithay-client-toolkit` 0.19.2 / 0.20.0、`smithay-clipboard` 0.7.3、`parley_emoji` 0.12.0、`taffy` 0.15.1、`pulldown-cmark` 0.13.6、`nix` 0.28.0、`filedescriptor` 0.8.3、`fontconfig-parser` 0.5.9、`os_pipe` 1.2.3 等（Linux normal 树共 85 个，不含根包） | [`licenses/MIT.txt`](licenses/MIT.txt) |
| **BSD-3-Clause** | `tiny-skia` 0.11.4 / 0.12.0、`tiny-skia-path` 0.11.4 / 0.12.0、`curve25519-dalek` 5.1.0、`ed25519-dalek` 3.0.0、`subtle` 2.6.1（更新清单 Ed25519 验签） | [`licenses/BSD-3-Clause.txt`](licenses/BSD-3-Clause.txt) |
| **BSD-2-Clause** | `arrayref` 0.3.9 | [`licenses/BSD-2-Clause.txt`](licenses/BSD-2-Clause.txt) |
| **ISC** | `libloading` 0.8.9 | [`licenses/ISC.txt`](licenses/ISC.txt) |
| **Zlib** | `foldhash` 0.1.5 / 0.2.0、`slotmap` 1.1.1、`zlib-rs` 0.6.8 | [`licenses/Zlib.txt`](licenses/Zlib.txt) |
| **Unicode-3.0** | ICU4X 组件：`icu_*`、`fixed_decimal`、`litemap`、`potential_utf`、`tinystr`、`writeable`、`yoke*`、`zerofrom*`、`zerotrie`、`zerovec*`（共 25 个） | [`licenses/Unicode-3.0.txt`](licenses/Unicode-3.0.txt) |

### 仅构建期 / 非 Linux 目标解析的组件

以下组件位于 `Cargo.lock`，但不进入 Linux normal 依赖树（仅构建期、仅 Windows / wasm32 目标或未启用的可选后端，不进入发行物）：`cfg_aliases` 0.1.1 / 0.2.2（构建期，MIT）、`winreg` 0.10.1（Windows，MIT）、`winapi` 0.3.9 / `winapi-i686-pc-windows-gnu` 0.4.0 / `winapi-x86_64-pc-windows-gnu` 0.4.0（Windows，MIT/Apache-2.0）、`winapi-util` 0.1.11（Windows，Unlicense OR MIT）、`shared_library` 0.1.9（Windows，Apache-2.0/MIT）、`windows-link` 0.2.1 / 0.101.0（Windows，MIT OR Apache-2.0；0.101.0 由 `tokio` 1.55.0 与 `windows-sys` 0.101.0 引入）、`windows-sys` 0.52.0 / 0.59.0 / 0.61.2 / 0.101.0（Windows，MIT OR Apache-2.0；0.101.0 由 `zbus` 6.10.0、`zocket` 0.3.0、`zruntime` 0.3.1 引入）、`nix` 0.31.3（仅锁文件，MIT，来自未构建的 `i-slint-backend-linuxkms`）、`gloo-timers` 0.4.1（wasm32，MIT OR Apache-2.0，`russh-sftp` 引入）、`jiff-static` 1.1.1（仅锁文件，Unlicense OR MIT，`jiff` 的 `cfg(any())` 依赖，不参与实际构建）、`zoter` 0.3.0（仅锁文件，MIT，`zbus` 6.10.0 的可选 `handover` 特性依赖，未启用不参与构建）；同时锁定版本更新：`js-sys` 0.3.108、`web-sys` 0.3.108、`wasm-bindgen` 0.2.131（wasm 绑定，MIT OR Apache-2.0）与 `log` 0.4.35（MIT OR Apache-2.0，在 Linux 树内）。

> `cfg_aliases` 0.1.1 / 0.2.2 随包提供 `NOTICES.md`：其 `cfg_aliases!` 宏复用 [`tectonic_cfg_support::target_cfg!`](https://github.com/tectonic-typesetting/tectonic/blob/f2439b936470ad27bdf92882064bc4702ee01899/cfg_support/src/lib.rs#L166) 的代码，`tectonic_cfg_support` 以 MIT License 授权；许可全文同 [`licenses/MIT.txt`](licenses/MIT.txt)。

### 双许可组件（本项目选择的分支）

| 上游表达式 | 代表组件 | 本项目选择 |
|------------|----------|------------|
| `MIT OR Apache-2.0` | `futures` 0.3.34、`serde` 1.0.230、`image` 0.25.10、`arboard` 3.7.0、`openssh` 0.11.6（vendor 补丁）、`serde_bytes` 0.11.19（SFTP 序列化）、`url` 2.5.9、`form_urlencoded` 1.2.3、`x11rb` 0.13.2、`sha2` 0.11.3、`digest` 0.11.3、`block-buffer` 0.12.1、`crypto-common` 0.2.2、`typenum` 1.20.1、`cpufeatures` 0.3.1、`base64` 0.23.1（清单/签名 base64 编解码）、`libc` 0.2.192（启动器 exec 参数）、`unicode-width` 0.2.3（终端宽字符）等 143 个 | MIT |
| `Apache-2.0 OR MIT` | `indexmap` 2.14.2、`pin-project` 1.1.13、`polling` 3.11.0、`ed25519` 3.0.0、`signature` 3.0.0、`zeroize` 1.9.1、`vte` 0.15.0（ANSI/VT 解析）、`usvg` / `resvg` 0.49.0、`parley` 0.12.0、`parley_data` 0.12.0、`parley_engine` 0.12.0、`fontique` 0.12.0、`swash` 0.2.10 等 33 个 | MIT |
| `MIT/Apache-2.0`（旧式写法） | `shell-words` 1.1.1（PTY 命令行解析）、`downcast-rs` 1.2.1、`shell-escape` 0.1.5、`quick-error` 2.0.1、`serde_urlencoded` 0.7.1 等 9 个 | MIT |
| `Apache-2.0/MIT`（旧式写法） | `rustc-hash` 1.1.0 | MIT |
| `Unlicense OR MIT` | `memchr` 2.8.3、`byteorder-lite` 0.1.0、`jiff` 1.1.1、`jiff-core` 1.1.1（SFTP 时间处理） | MIT |
| `CC0-1.0 OR Apache-2.0` | `imgref` 1.12.3 | Apache-2.0（规避 CC0 的 OSI 认定问题） |
| `0BSD OR MIT OR Apache-2.0` | `adler2` 2.0.1 | MIT |
| `BSD-3-Clause OR Apache-2.0` | `moxcms` 0.8.1、`pxfm` 0.1.30、`serial2` 0.2.41（串口/PTY） | Apache-2.0 |
| `Apache-2.0 OR BSL-1.0` | `ryu` 1.0.23 | Apache-2.0（BSL-1.0 是 Boost 许可，非 BUSL） |
| `MIT OR Zlib OR Apache-2.0` | `miniz_oxide` 0.8.9 / 0.9.1 | MIT |
| `Zlib OR Apache-2.0 OR MIT` | `bytemuck` 1.25.2、`tinyvec` 1.13.3 | MIT |
| `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | `rustix` 0.38.44 / 1.1.5、`linux-raw-sys` | MIT / Apache-2.0 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | `zerocopy` 0.8.63 | MIT |
| `MIT OR Apache-2.0 OR Zlib` | `raw-window-handle` 0.6.2、`xkeysym` 0.2.1、`zune-core` / `zune-jpeg` | MIT |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | `unicode-ident` 1.0.27 | MIT（同时遵守 Unicode-3.0） |

### 未构建的可选组件

`r-efi` 5.3.0 / 6.0.0 的上游表达式含 `LGPL-2.1-or-later` 分支，但它是 UEFI 目标依赖，**不参与 Linux/macOS/Windows 桌面构建**；本项目未选择 LGPL 分支。

## 5. 完整清单与复现方式

许可全文在 deb 的 `/usr/share/doc/docker-panel/licenses/`，或 Release 附件 `licenses.tar.gz`。

```bash
cargo metadata --format-version 1   # 每个包的 license / license_file 字段
cargo tree --target x86_64-unknown-linux-gnu -e normal   # 实际参与构建的依赖树
```

Linux 目标实测：356 个 normal 依赖（不含根包；含根包 357），其中静态链入的 copyleft 选项组件只有 Slint 一组，已按 Royalty-free 2.0 合规；其余均为 MIT / Apache-2.0 / BSD / ISC / Zlib / Unicode 等宽松许可。

## 6. 维护规则

- 升级或新增依赖后，重新核对本表与 `Cargo.lock`；
- 引入 GPL / AGPL / LGPL / SSPL / BUSL / Commons Clause 前必须停下评估，不得直接合入；
- 上游提供 `NOTICE` 文件时，必须把其内容转抄到本文件（当前仅 `cfg_aliases` 提供 `NOTICES.md`，已记录于 §4；其余组件未提供 NOTICE）。

---

最后更新：2026-12-28（当前版本 0.24.0；随 Cargo.lock 复核：0.16.0 新增 `russh-sftp` 4.0.0 直接依赖及 `dashmap` 6.2.1、`serde_bytes` 0.11.19、`jiff` / `jiff-core` / `jiff-static` 1.1.1、`gloo-timers` 0.4.1 等传递依赖，并更新 `js-sys` / `web-sys` / `wasm-bindgen` / `log` 锁定版本；0.17.0 隧道与 0.18.0 SFTP 队列/递归仅用标准库 + 既有运行器，无新增依赖；0.18.1 锁定版本更新 `ab_glyph` 0.2.33、`libc` 0.2.192、`mio` 1.2.6、`owned_ttf_parser` 0.25.3、`tokio` 1.55.0、`unicode-width` 0.2.3，并新增 Windows 目标 `windows-link` 0.101.0；0.18.2 升级 Slint / i-slint-* 至 1.19.1，新增/变更 `calloop-wayland-source` 0.4.2、`smithay-client-toolkit` 0.20.0、`smithay-clipboard` 0.7.3、`parley` / `parley_data` / `parley_emoji` / `parley_engine` 0.12.0、`taffy` 0.15.1、`resvg` / `usvg` 0.49.0 等，`grid` 移除；0.18.3 vendor `i-slint-backend-winit` 1.19.1（`xdg_desktop_settings.rs` 适配 zbus 6）并引入 zbus 6 系列（`zbus_macros`、`zbus_utils`、`zocket`、`zoter`、`zruntime`），旧 zbus5 传递依赖移除；0.19.0 安全修复更新 `pulldown-cmark` 0.13.6、`url` 2.5.9、`form_urlencoded` 1.2.3；0.20.0 UI 重设计、0.20.1 终端渲染修复与 0.21.0 搜索/快捷键/引导与 0.22.0 容器 Shell 均无新增依赖；0.23.0 日志过滤无新增依赖，安全升级 `zbus` 6.10.0、`zbus_macros` 6.11.0、`zbus_utils` 6.2.1、`zruntime` 0.3.1，新增 `zocket` 0.3.0（保留 0.2.2）；锁定包 565 个，Linux normal 依赖 356 个）
