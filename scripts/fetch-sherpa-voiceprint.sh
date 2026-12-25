#!/bin/bash
# 拉取「全天录音·端侧声纹试点」的大文件：sherpa-onnx 2.0.4 Android arm64 运行库 + CAM++ 中文 16k 模型。
# 这些二进制不入库（见 .gitignore）；build 前运行本脚本即可复现。附 SHA-256 校验。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SHERPA="$ROOT/app/src-tauri/mobile/sherpa"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/sidekick-sherpa.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$SHERPA/jniLibs/arm64-v8a" "$SHERPA/models"

RUNTIME_URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-android.tar.bz2"
MODEL_URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx"

echo "→ 下载 sherpa-onnx Android 运行库（约 51 MB）"
curl -fSL --retry 2 -o "$TMP/sherpa.tar.bz2" "$RUNTIME_URL"
tar -xjf "$TMP/sherpa.tar.bz2" -C "$TMP" ./jniLibs/arm64-v8a/libonnxruntime.so ./jniLibs/arm64-v8a/libsherpa-onnx-jni.so
install -m 644 "$TMP/jniLibs/arm64-v8a/libonnxruntime.so" "$SHERPA/jniLibs/arm64-v8a/libonnxruntime.so"
install -m 644 "$TMP/jniLibs/arm64-v8a/libsherpa-onnx-jni.so" "$SHERPA/jniLibs/arm64-v8a/libsherpa-onnx-jni.so"

echo "→ 下载 CAM++ 中文 16k 声纹模型（约 28 MB）"
curl -fSL --retry 2 -o "$SHERPA/models/3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx" "$MODEL_URL"

check_sha() {
  local file="$1" expected="$2" actual
  actual="$(shasum -a 256 "$file" | awk '{print $1}')"
  if [ "$actual" != "$expected" ]; then
    echo "SHA-256 不符：$file" >&2
    echo "  expected $expected" >&2
    echo "  actual   $actual" >&2
    exit 1
  fi
}
check_sha "$SHERPA/jniLibs/arm64-v8a/libonnxruntime.so" "33847ad43bffe204699fd4a27f7f3603452a8cdaf2f9a44983a0bc31ffcf2da1"
check_sha "$SHERPA/jniLibs/arm64-v8a/libsherpa-onnx-jni.so" "1df70a2f964d0a5d0ecc91c68fb989c2d3e65a012da20d64e7118994dac49853"
check_sha "$SHERPA/models/3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx" "e6af4d4c444f3dab01d991bb9b7d5af98eb979e329f6c8880a19d5553561ed25"
echo "完成：运行库与模型已就位并通过 SHA-256 校验。接着运行 node scripts/patch-android-manifest.mjs（或 scripts/build-android.sh）。"
