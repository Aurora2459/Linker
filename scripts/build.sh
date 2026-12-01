#!/usr/bin/env bash
# Linker 可重复构建脚本（Windows / MSYS2 bash）
#
# 顺序不可颠倒：后端用 rust-embed 在编译期把 webui/dist 嵌入 exe，
# 前端必须先产出真实 dist，否则 exe 会嵌入占位页。
#
#   bash scripts/build.sh          构建 release（默认）
#   bash scripts/build.sh debug    构建 debug

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROFILE="${1:-release}"

# 工具链固定在项目内，绝不写 C 盘
# shellcheck source=/dev/null
source "$ROOT/.toolchain/env.sh"

echo "==> 1/4 前端依赖"
cd "$ROOT/webui"
if [ ! -d node_modules ]; then
    npm ci
fi

echo "==> 2/4 前端类型检查"
npx vue-tsc --noEmit

echo "==> 3/4 前端构建"
npm run build

if [ ! -f "$ROOT/webui/dist/index.html" ]; then
    echo "错误：webui/dist/index.html 未生成" >&2
    exit 1
fi
if [ ! -d "$ROOT/webui/dist/assets" ]; then
    echo "错误：webui/dist/assets 不存在，前端构建产物不完整" >&2
    exit 1
fi

echo "==> 4/4 后端构建（$PROFILE，嵌入前端资源）"
cd "$ROOT/backend"
if [ "$PROFILE" = "release" ]; then
    cargo build --release --locked
else
    cargo build --locked
fi

echo
echo "构建完成。"
if [ "$PROFILE" = "release" ]; then
    BIN="$CARGO_TARGET_DIR/release/linker.exe"
else
    BIN="$CARGO_TARGET_DIR/debug/linker.exe"
fi
ls -lh "$BIN"
echo "运行：$BIN"
