#!/usr/bin/env bash
# 把 release 构建归档到 releases/<渠道>/<版本>/
#
#   bash scripts/release.sh                       # 默认 alpha，版本取 Cargo.toml + 当天序号
#   bash scripts/release.sh alpha 0.1.0-alpha.2   # 显式指定渠道与版本
#
# 渠道：alpha | beta | release（含义见 releases/README.md）

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CHANNEL="${1:-alpha}"
VERSION="${2:-}"

case "$CHANNEL" in
    alpha|beta|release) ;;
    *) echo "错误：渠道必须是 alpha / beta / release，收到 '$CHANNEL'" >&2; exit 1 ;;
esac

# shellcheck source=/dev/null
source "$ROOT/.toolchain/env.sh"

BIN="$CARGO_TARGET_DIR/release/linker.exe"
if [ ! -f "$BIN" ]; then
    echo "错误：找不到 $BIN，请先运行 bash scripts/build.sh" >&2
    exit 1
fi

if [ -z "$VERSION" ]; then
    BASE="$(grep -m1 '^version' "$ROOT/backend/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')"
    N=1
    while [ -d "$ROOT/releases/$CHANNEL/v$BASE-$CHANNEL.$N" ]; do
        N=$((N + 1))
    done
    VERSION="$BASE-$CHANNEL.$N"
fi

# 调用方可能已经带了 v 前缀（如 v0.1.0-alpha.1），统一去掉再拼，
# 否则会生成 vv0.1.0-alpha.1 这样的目录名。
VERSION="${VERSION#v}"

DEST="$ROOT/releases/$CHANNEL/v$VERSION"
if [ -d "$DEST" ]; then
    echo "错误：$DEST 已存在。版本号不可复用，请换一个。" >&2
    exit 1
fi

mkdir -p "$DEST"
cp "$BIN" "$DEST/linker.exe"

# Windows 的 certutil 在所有目标机器上都有，比 sha256sum 更可靠
HASH="$(certutil -hashfile "$DEST/linker.exe" SHA256 | sed -n '2p' | tr -d ' \r')"
STAMP="$(date '+%Y-%m-%d %H:%M')"
SIZE="$(wc -c < "$DEST/linker.exe" | tr -d ' \r')"
SIZE_MB="$(awk -v b="$SIZE" 'BEGIN{printf "%.1f MB", b/1048576}')"

cat > "$DEST/BUILD-INFO.md" <<EOF
# Release v$VERSION

| 项 | 值 |
|---|---|
| 版本 | \`$VERSION\` |
| 渠道 | **$CHANNEL** |
| 构建时间 | $STAMP |
| 产物 | \`linker.exe\`（$SIZE_MB） |
| SHA-256 | \`$HASH\` |
| 目标平台 | Windows x86_64（\`x86_64-pc-windows-gnu\`） |
| 构建命令 | \`bash scripts/build.sh\` |

## 运行

双击 \`linker.exe\`。会弹出小控制窗口并启动本地服务，点「打开 WebUI」进入界面。

- 便携模式：日志与最近项目写在 **exe 同目录的 \`data/\`**。
- 关闭控制窗口 = 完全退出，服务随之停止。
- 指定数据位置：设环境变量 \`LINKER_APPDATA=<绝对路径>\`。

## 验证状态

记录本版本实际跑过的命令与结果。**未跑过的项不要写。**

## 已知限制

见 \`docs/PROGRESS.md\` 的「已知限制」与「未验证」两节。

## 回滚

删除本目录即可。旧的 \`data/\` 与项目内 \`.linker/\` 不受影响。
EOF

echo "已归档：$DEST"
echo "版本：$VERSION   渠道：$CHANNEL"
echo "SHA-256：$HASH"
echo
echo "记得在 releases/README.md 更新「当前最新」，并补充本版本的验证状态与已知限制。"
