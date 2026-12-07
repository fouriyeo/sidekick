#!/bin/zsh
# 一次性打包桌面端 + 安卓端，产物覆盖 release/ 下同名文件
# 用法：
#   scripts/package-release.sh                  # tag = vYYYY.MM.DD（与 publish-release.sh 同规则）
#   scripts/package-release.sh --tag v0.1.0     # 指定 tag；publish-release.sh 也要传同一个 --tag
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

TAG="v$(date +%Y.%m.%d)"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --tag) TAG="${2:?--tag 需要一个值}"; shift 2 ;;
    *) echo "未知参数：$1（只支持 --tag）" >&2; exit 1 ;;
  esac
done

# tag → semver（逐段去前导零）：v2026.12.06 → 2026.12.6。
# Tauri 要求 version 是合法 semver；Android versionName/versionCode 由 Tauri CLI 从它派生。
VERSION="$(node -e '
  const tag = process.argv[1].replace(/^v/, "");
  const parts = tag.split(".");
  if (parts.length !== 3 || parts.some((p) => !/^\d+$/.test(p))) {
    console.error("tag 必须是 vYYYY.MM.DD 或 vMAJOR.MINOR.PATCH：" + process.argv[1]);
    process.exit(1);
  }
  console.log(parts.map((p) => String(Number(p))).join("."));
' "$TAG")"

# 临时把版本写进 tauri.conf.json，退出时还原（仓库不留脏文件）。
CONF="$ROOT_DIR/app/src-tauri/tauri.conf.json"
BACKUP="$(mktemp)"
cp "$CONF" "$BACKUP"
trap 'cp "$BACKUP" "$CONF"; rm -f "$BACKUP"' EXIT
node -e '
  const fs = require("fs");
  const [file, version] = process.argv.slice(1);
  const conf = JSON.parse(fs.readFileSync(file, "utf8"));
  conf.version = version;
  fs.writeFileSync(file, JSON.stringify(conf, null, 2) + "\n");
' "$CONF" "$VERSION"
echo "[release] 本次版本 $VERSION（tag $TAG）"

# 顺序不能反：桌面端 build.rs 会把 release/Sidekick-Android.apk 编译期嵌进二进制，
# 先打安卓再打桌面，DMG 里带的才是本次的新安装包（2026-11-06 踩过：反着打导致扫码下载到旧 APK）。
"$SCRIPT_DIR/package-android.sh"
"$SCRIPT_DIR/package-desktop.sh"

echo
echo "release/ 已更新："
ls -lh "$ROOT_DIR/release"
echo
echo "下一步（分发）：scripts/publish-release.sh   # 上传 GitHub Releases（release/ 不再入库，D125）"
echo "跨天发布或自定义 tag 时，publish-release.sh 要传同一个 --tag $TAG"