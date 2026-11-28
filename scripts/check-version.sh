#!/usr/bin/env bash
# 版本六处同步核对：Cargo.toml / packaging/debian/control / Cargo.lock /
# CHANGELOG.md（段落 + 底部链接）/ launcher/Cargo.toml / Cargo.lock 里的 launcher 版本
#
# 发版与 hotfix 收尾时跑一次，避免出现「deb 版本号与源码不一致」或「有 tag 没更新日志」。
#
# 用法：
#   scripts/check-version.sh            # 核对六处一致性（不要求已打 tag）
#   scripts/check-version.sh --tag     # 额外核对当前分支最新 tag 与六处一致
#
# 退出码：0 = 全部一致；1 = 存在不一致（逐条打印差异）

set -euo pipefail

cd "$(dirname "$0")/.."

fail=0

# ---- 读取四处版本 ----
cargo_ver=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
deb_ver=$(sed -n 's/^Version: \(.*\)$/\1/p' packaging/debian/control | head -1)
changelog_ver=$(grep -oE '^## \[[0-9]+\.[0-9]+\.[0-9]+\]' CHANGELOG.md \
  | head -1 | sed -E 's/^## \[([0-9.]+)\].*/\1/')

# CHANGELOG 里必须有该版本的段落与底部链接
has_section=$(grep -cE "^## \[$cargo_ver\]" CHANGELOG.md || true)
has_link=$(grep -cE "^\[$cargo_ver\]: " CHANGELOG.md || true)
has_unreleased_body=$(sed -n '/^## \[Unreleased\]/,/^## \[/p' CHANGELOG.md \
  | grep -cE '^(###|- )' || true)

echo "Cargo.toml            : $cargo_ver"
echo "packaging/debian/control: $deb_ver"
echo "CHANGELOG 最新版本段落 : ${changelog_ver:-<无>}"

if [ "$cargo_ver" != "$deb_ver" ]; then
  echo "✗ Cargo.toml($cargo_ver) 与 deb control($deb_ver) 不一致" >&2
  fail=1
fi

if [ "$cargo_ver" != "$changelog_ver" ]; then
  echo "✗ Cargo.toml($cargo_ver) 与 CHANGELOG 最新段落($changelog_ver) 不一致" >&2
  fail=1
fi

if [ "$has_section" -eq 0 ]; then
  echo "✗ CHANGELOG.md 缺少 ## [$cargo_ver] 版本段落（发版要把 [Unreleased] 改写过来）" >&2
  fail=1
fi

if [ "$has_link" -eq 0 ]; then
  echo "✗ CHANGELOG.md 底部缺少 [$cargo_ver] 链接行" >&2
  fail=1
fi

if [ "$has_unreleased_body" -gt 0 ]; then
  echo "✗ CHANGELOG.md 的 [Unreleased] 段仍有内容，发版时应改写为 ## [$cargo_ver]" >&2
  fail=1
fi

# ---- 核对 Cargo.lock 里的本包版本（漏改会让 CI 的 --locked 直接失败）----
lock_ver=$(awk '/^name = "docker-panel"$/{f=1;next} f&&/^version = /{gsub(/[",]/,"");sub(/^version = /,"");print;exit}' Cargo.lock)
echo "Cargo.lock 版本       : ${lock_ver:-<未找到>}"
if [ "$lock_ver" != "$cargo_ver" ]; then
  echo "✗ Cargo.lock 里的 docker-panel 版本($lock_ver) 与 Cargo.toml($cargo_ver) 不一致 —— 跑一次 cargo build 让它同步" >&2
  fail=1
fi

# ---- 启动器（workspace 成员）版本必须与主包一致：它随同一个 deb 发布 ----
launcher_ver=$(sed -n 's/^version = "\(.*\)"$/\1/p' launcher/Cargo.toml | head -1)
lock_launcher=$(awk '/^name = "docker-panel-launcher"$/{f=1;next} f&&/^version = /{gsub(/[",]/,"");sub(/^version = /,"");print;exit}' Cargo.lock)
echo "launcher/Cargo.toml   : ${launcher_ver:-<未找到>}"
if [ "$launcher_ver" != "$cargo_ver" ]; then
  echo "✗ launcher/Cargo.toml($launcher_ver) 与 Cargo.toml($cargo_ver) 不一致（启动器随同一个 deb 发布）" >&2
  fail=1
fi
if [ "$lock_launcher" != "$cargo_ver" ]; then
  echo "✗ Cargo.lock 里的 docker-panel-launcher 版本($lock_launcher) 与 $cargo_ver 不一致 —— 跑一次 cargo build 让它同步" >&2
  fail=1
fi

# ---- 签名公钥清单必须存在且至少一把钥 ----
keys_file=packaging/release-signing.pub
if [ ! -f "$keys_file" ]; then
  echo "✗ 缺少 $keys_file（应用与启动器的唯一信任锚）" >&2
  fail=1
elif [ "$(grep -cEv '^[[:space:]]*(#|$)' "$keys_file")" -eq 0 ]; then
  echo "✗ $keys_file 里没有任何公钥" >&2
  fail=1
fi

# ---- 可选：核对最新 tag ----
if [ "${1:-}" = "--tag" ]; then
  latest_tag=$(git tag --list '[0-9]*.[0-9]*.[0-9]*' --sort=-v:refname | head -1)
  echo "最新数字 tag          : ${latest_tag:-<无>}"
  if [ -z "$latest_tag" ]; then
    echo "✗ 仓库里没有任何数字版本 tag" >&2
    fail=1
  elif [ "$latest_tag" != "$cargo_ver" ]; then
    echo "✗ 最新 tag($latest_tag) 与版本号($cargo_ver) 不一致" >&2
    fail=1
  fi
fi

if [ "$fail" -ne 0 ]; then
  echo "版本同步核对失败" >&2
  exit 1
fi

echo "✓ 版本六处同步一致"
