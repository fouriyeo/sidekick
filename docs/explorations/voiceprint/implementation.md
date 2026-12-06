---
doc: VOICEPRINT_IMPLEMENTATION
title: 语音声纹识别 · 曾经的实现方案
status: archived
updated: 2026-12-06
parents:
  - INDEX.md
---

# 曾经的实现方案（已删除）

> 这里描述的是 2026-12-05 到 2026-12-06 之间存在过的代码；当前分支已全部移除。保留它，是为了以后重建时不用从零踩坑。

## 1. 总体链路

```text
手机/本机麦克风
   │ 16k mono PCM16
   ▼
流式 ASR（qwen-audio-3.1-asr-flash-streaming）
   │ 最终文本 + 可选 sentences（只是断句，不是说话人）
   ├──────────────┐
   │              │ 收尾并行（仅声纹开启时）
   │              ▼
   │      非实时 ASR（qwen-audio-3.1-asr-flash）
   │      speaker_diarization_enabled=true
   │      → sentences[]：text / begin / end / speaker_id
   │              │
   │              ▼
   │      按 speaker_id 分组 → 每组 PCM 拼接
   │      → 本地 CAM++ / ERes2NetV2 算组级 cosine
   │      → 只保留机主组；全不是机主则拒绝
   ▼
最终文本 → 剪贴板 + 合成 Cmd+V
（被拒绝的组不碰剪贴板）
```

## 2. 注册

- 设置页「机主声纹 → 录 3 段」后，接下来 3 次正常语音输入被桌面截留，不落字、不插剪贴板，只算 embedding。
- 注册复用现有麦克风链路，保证注册和使用是同一只麦克风。
- 3 段后：
  - `self_score = min(cosine(第 i 段, 3 段质心))`；
  - `< 0.80` 拒绝，重置「还差 3 段」；
  - 通过则写 `~/.sidekick/voiceprint.json`（0600）；
  - 阈值曾用固定 0.78，后来改为 `clamp(self_score - 0.13, 0.75, 0.80)`。
- 多角度版本：3 段分别正对 30cm / 左偏 45° / 右偏 45°。

## 3. 门控

- 整段模式：整段 PCM 算一个 cosine。
- 逐句模式：按 ASR `begin_time/end_time` 切 PCM，逐句打分；时间戳缺失/只有一句时回退整段。
- 逐组模式：非实时 diarization 的 `speaker_id` 分组；组 PCM 拼接后打分。
- 判定：
  - `Owner`：插入；
  - `Other` / `TooQuiet`：不写剪贴板、不粘贴；
  - `Unknown`（太短/模型缺失）：按正常插入，避免误杀；
  - `mixed`：只插入机主句子，丢掉的句子数写进 `mic.result.speaker.dropped`。

## 4. 配置与数据

- 模型：`~/.sidekick/models/campplus.onnx`（27MB）→ 后期 `eres2netv2.onnx`（68MB）。
- 模板：`~/.sidekick/voiceprint.json`（0600），含 `centroid`、`threshold`、`selfScore`、`embeddingModel`、`debugAudio`。
- 诊断音频：`~/.sidekick/voiceprint-audio/`，最多 50 条 WAV + 同名 JSON。
- 运行时：`sherpa-onnx 2.0.3` shared dylib，仅 macOS 桌面包；`build.rs` 加 rpath，`app/.cargo/config.toml` 指向 vendored dylib。
- 模型下载：`scripts/fetch-voiceprint.sh`（后改为 ERes2NetV2）。

## 5. 协议 / 命令（已删除）

- `mic.result` 可选 `speaker`：
  - `decision`: `owner | other | too_quiet | mixed | unknown | enroll`
  - `score`、`count/required`、`dropped`、`groups`、`groupScores`
- Tauri 命令：
  - `voiceprint_status`
  - `voiceprint_arm_enroll`
  - `voiceprint_cancel_enroll`
  - `voiceprint_set_enabled`
  - `voiceprint_set_threshold`
  - `voiceprint_set_debug_audio`
  - `voiceprint_delete`
- 事件：`voiceprint-changed`
- 前端：`voiceprint-panel.tsx` / `voiceprint-store.ts`，挂在「语音」页；`mic-status-copy` 增加声纹文案。

## 6. 诊断音频

- 开关打开后，每次语音（含注册）保存：
  - `*.wav`：16k mono PCM16；
  - `*.json`：时间、来源、RMS、阈值、自检分、ASR 文本/分句、diarization 句子、`groupScores`、outcome/reason。
- 复算工具：`scripts/voiceprint-replay.sh` + `app/src-tauri/examples/voiceprint_replay.rs`，读当前模板重新算 whole/组分数。
- 目录 0700、文件 0600；最多 50 条，按 mtime 删旧。

## 7. 删除原因

- 效果不稳定：角度/内容/音量都会让机主分掉到旁人重叠区；
- 误拒机主比偶尔收旁人更伤主链路；
- 云端第二遍 +0.7–2s、约 2× ASR 费用；
- 本地模型/依赖/诊断音频带来的体积、构建和隐私复杂度；
- 用户实际使用中反复被拒，体验成本已经超过收益。

## 8. 重建时的最小要求

1. 先定义可接受的 EER/误拒率，用真实办公数据评估；
2. 输入侧先解决近场/麦克风，不要用远场手机硬扛；
3. 切分和身份分开做，不要整段 embedding；
4. 模板 bank / 负样本校准优先于固定阈值；
5. 失败时默认放行或只提示，不要阻断语音输入。
