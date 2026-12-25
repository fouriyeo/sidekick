# 端侧声纹试点的第三方文件

`AlwaysOnVoiceprint.kt` 使用 [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4（Apache-2.0）的 Android arm64 JNI 运行库与 **CAM++ 中文 16k** 声纹模型；模型来自 sherpa-onnx 的 `speaker-recongition-models` release（由 3D-Speaker 的 CAM++ 导出，仅在本机推理，不在本期上传任何声纹向量或注册音频）。

| 文件 | 来源 | 大小 | SHA-256 |
| --- | --- | --- | --- |
| `jniLibs/arm64-v8a/libonnxruntime.so` | `sherpa-onnx-v2.0.4-android.tar.bz2` | 21 MB | `33847ad4…cf2da1` |
| `jniLibs/arm64-v8a/libsherpa-onnx-jni.so` | 同上 | 6.6 MB | `1df70a2f…ac49853` |
| `models/3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx` | release `speaker-recongition-models` | 28.3 MB | `e6af4d4c…3561ed25` |

- `kotlin-api/{Speaker.kt,SpeakerEmbeddingExtractorConfig.kt,OnlineStream.kt}` 是从 sherpa-onnx 仓库 `sherpa-onnx/kotlin-api/` 同步的薄 JNI 封装源码（Apache-2.0），随仓库入库；`scripts/patch-android-manifest.mjs` 会把它们同步到 `gen/android/.../java/com/k2fsa/sherpa/onnx/`。
- 运行库与模型**不入库**（`.gitignore` 已忽略）；清空工作区后运行 `scripts/fetch-sherpa-voiceprint.sh` 重新拉取并校验 SHA-256。随后 `node scripts/patch-android-manifest.mjs`（或 `scripts/build-android.sh`）会把 `.so` 放进 `jniLibs/arm64-v8a/`、把模型放进 APK `assets/`。
- 首次使用某份 App 数据时，`AlwaysOnVoiceprint` 把模型从 assets 复制到 App 私有目录 `always_on/voiceprint/models/campplus_zh_16k_common.onnx`，再从普通文件路径加载；私有目录里的模型与模板目录均为 0600/0700。
- 这是**先导试点**：阈值未用他人样本校准，没有他人长期模板/匿名簇/命名/改判撤销；不要把本目录里的模型存在当成 Gate 0 通过。
