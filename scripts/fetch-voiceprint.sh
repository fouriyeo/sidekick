#!/usr/bin/env bash
# 机主声纹的本地依赖：sherpa-onnx 2.0.3 动态库 + CAM++ 模型。
#
# 为什么不用 cargo 自动下载：sherpa-onnx-sys 从 GitHub Releases 拉静态包，
# 国内网络经常卡在 0 字节；这个脚本改用 pip wheel 自带的 2.0.3 dylib，
# 并把手动下载的模型放到 ~/.sidekick/models。
#
# 用法：scripts/fetch-voiceprint.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LIB_DIR="$ROOT/app/src-tauri/vendor/sherpa-onnx/lib"
MODEL_DIR="${HOME}/.sidekick/models"
MODEL_URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx"
PYTHON="${PYTHON:-python3}"
# sherpa-onnx 2.0.3 的 wheel 对 Python 版本有要求；默认 python3 太旧时用 3.11。
if ! "$PYTHON" -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 10) else 1)' 2>/dev/null; then
  if command -v python3.11 >/dev/null 2>&1; then
    PYTHON=python3.11
  fi
fi

mkdir -p "$LIB_DIR" "$MODEL_DIR"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "==> 下载 sherpa-onnx 2.0.3 wheel（只取 dylib）"
"$PYTHON" -m pip download --no-deps --only-binary=:all: --dest "$TMP" "sherpa-onnx==2.0.3"
WHEEL="$(ls "$TMP"/sherpa_onnx-2.0.3-*.whl | head -1)"
unzip -q "$WHEEL" -d "$TMP/wheel"

for lib in libsherpa-onnx-c-api.dylib libonnxruntime.dylib; do
  cp "$TMP/wheel/sherpa_onnx/lib/$lib" "$LIB_DIR/$lib"
done
echo "    -> $LIB_DIR"

if [ ! -f "$MODEL_DIR/campplus.onnx" ]; then
  echo "==> 下载 CAM++ 模型（约 27MB）"
  # GitHub 的 HTTP/2 在某些网络下会卡住，强制 HTTP/1.1。
  curl --http1.1 -L --fail --silent --show-error \
    -o "$MODEL_DIR/campplus.onnx" "$MODEL_URL"
else
  echo "==> CAM++ 模型已存在，跳过"
fi
echo "    -> $MODEL_DIR/campplus.onnx"
echo "完成。重新跑 pnpm tauri dev 即可。"
