---
doc: VOICEPRINT_APPROACHES
title: 语音声纹识别 · 技术路线与取舍
status: archived
updated: 2026-12-06
parents:
  - INDEX.md
---

# 技术路线与取舍

## 问题拆解

「只识别我自己的声音」可以拆成两个独立问题：

1. **切分**：这段音频里，谁在什么时候说话？
2. **身份**：这些说话人里，哪一个是我？

整段 PCM 算一个 embedding 的做法，把两个问题合并成一次判断；一旦一段里有两个以上说话人，信息就丢了。正确方向必须是「先切分，再逐段判断」。

## 路线对比

| 路线 | 切分能力 | 身份判断 | 延迟/成本 | 结论 |
| --- | --- | --- | --- | --- |
| 整段 CAM++ | 无 | 本地 cosine | 低 | 已否决：最后/最响的人主导 |
| 流式 ASR 句级时间戳 | 按 VAD/断句，不按说话人 | 本地 cosine | 低 | 不可靠：常只有一句 |
| 非实时 Qwen-Audio diarization + 本地逐组 | 云端按 speaker 切句 | 本地 cosine | +0.7–2s，约 2× ASR | 技术可行，已实现并验证 |
| 本地 sherpa-onnx 离线 diarization | pyannote 分割 + 聚类 | 本地 cosine | 本地、无云端费用；实现复杂 | 调研过，未落地 |
| ERes2NetV2 | 不切分，只换 embedding | 本地 cosine | 模型 68MB、CPU 更慢 | 比 CAM++ 好，但仍不够 |
| 云端声纹检索（AnalyticDB / 腾讯 VPR） | 逐句 speaker_identified | 云端声纹库 | 需要单独服务/开通 | 未采用 |

### 1. 整段 CAM++

- 模型：CAM++ 中文通用，192 维，27MB。
- 优点：最小、最快、离线；注册复用语音输入。
- 失败原因：整段 embedding 是加权平均，最后/最响的语音主导。实测「机主+旁人+机主」的混合质心，和机主质心的 cosine 仍有 `0.962`，整段门控必然全放行。
- 结论：只适合「整段只有一个说话人」的场景，不适合多人环境。

### 2. 流式 ASR 句级时间戳

- 想法：用 `result-generated.sentence.begin_time/end_time` 切 PCM，逐句打分。
- 现实：`qwen-audio-3.1-asr-flash-streaming` 的能力表明确 **Speaker Diarization: Unsupported**；sentence 时间是 VAD/断句，不是说话人切换。两个人连着说时只有一句，逐句门控退化成整段。
- 结论：不能作为切分依据。

### 3. 非实时 Qwen-Audio diarization + 本地逐组

- 模型：`qwen-audio-3.1-asr-flash`（非实时同步接口），`parameters.speaker_diarization_enabled=true`。
- 返回：`output.sentences[]`，每句带 `text`、`begin_time`、`end_time`、`speaker_id`（匿名 0/1/2）。
- 流程：流式 ASR 照常跑 → 收尾并行发一次同步请求 → 按 `speaker_id` 分组 → 每组 PCM 拼接 → 本地 CAM++/ERes 算组级 cosine → 只保留机主组。
- 实测：10 秒 A-B-A 正确返回 `0/1/0`，云端约 1.1 秒；3.8 秒 A-B 约 0.71 秒。
- 优点：云端一次给出「句子 + 时间 + 匿名说话人」，不需要本地再做文本对齐。
- 缺点：同步接口增加延迟；usage 未计入看板；匿名 ID 仍需本地身份判断；重叠说话无法拆。
- 结论：这是整个探索里最正确的架构方向，但成本/延迟与最终效果仍不划算。

### 4. 本地 diarization / VAD

- `sherpa-onnx` 提供 `OfflineSpeakerDiarization`（pyannote segmentation + speaker embedding + clustering）和 Silero VAD。
- 本地 diarization 只给时间段，不给文本；要么再跑一遍 ASR，要么做词级时间对齐，复杂度高。
- VAD 只能按静音切，遇到快速抢话仍会合并。
- 结论：可作为云端 diarization 的离线替代，但在本项目里没有足够收益。

### 5. ERes2NetV2

- 3D-Speaker 中文通用，192 维，68/71MB；ERes2NetV2 在中文近音色上的分离优于 CAM++。
- 对已有 17 条录音：日常句从 `0.666/0.732` 提到 `0.706/0.774`，10cm `0.802`，拿低 `0.779`；但 21:01 的脏样本仍只有 `0.607–0.679`。
- 结论：有改善，但不是质变；在低信噪比/远场下仍然不能稳定区分机主与旁人。

### 6. 云端声纹检索

- 阿里云 AnalyticDB MySQL 的「实时 ASR 与声纹检索」可以在逐句返回 `speaker_identified`，需要 `/voice/enroll` 预先录入声纹，属于另一套服务。
- 腾讯云 VPR 也可与实时 ASR 组合。
- 结论：会引入第二套云服务、额外计费和声纹上传；与本项目「单百炼 Key、本地声纹」的边界冲突，未采用。

## 最终取舍

- 切分：云端非实时 diarization 是当前最省事的方案，但成本和延迟高。
- 身份：本地 CAM++/ERes 够快，但在手机远场/轻声下不够稳。
- 产品：两者叠加仍然无法达到「默认门控不误伤机主」的底线，因此移除。
