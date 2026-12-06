---
doc: EXPLORATIONS
title: 探索归档
status: active
updated: 2026-12-06
children:
  - voiceprint/INDEX.md
---

# 探索归档

> 这里放「做过、验证过、最后没有进主线」的功能探索。目标不是保留代码，而是保留判断：试过什么、数据长什么样、为什么停。

## 目录

- [语音声纹识别（voiceprint）](./voiceprint/INDEX.md)
  - 技术路线与取舍 → [approaches.md](./voiceprint/approaches.md)
  - 曾经的实现 → [implementation.md](./voiceprint/implementation.md)
  - 踩过的坑 → [pitfalls.md](./voiceprint/pitfalls.md)
  - 实测数据 → [measurements.md](./voiceprint/measurements.md)

## 已归档结论

| 探索 | 结论 | 日期 |
| --- | --- | --- |
| 语音声纹识别 / 只识别机主 | **已从主线移除**：手机远场 + 办公室轻声下，1:1 声纹的误拒/误收无法同时接受；恢复纯 ASR 语音输入 | 2026-12-06 |
