---
doc: EXPLORATIONS
title: 探索归档
status: active
updated: 2026-12-24
children:
  - voiceprint/INDEX.md
  - hardware/INDEX.md
---

# 探索归档

> 这里放「做过、验证过、最后没有进主线」的功能探索。目标不是保留代码，而是保留判断：试过什么、数据长什么样、为什么停。

## 目录

- [语音声纹识别（voiceprint）](./voiceprint/INDEX.md)
  - 技术路线与取舍 → [approaches.md](./voiceprint/approaches.md)
  - 曾经的实现 → [implementation.md](./voiceprint/implementation.md)
  - 踩过的坑 → [pitfalls.md](./voiceprint/pitfalls.md)
  - 实测数据 → [measurements.md](./voiceprint/measurements.md)
- [AI 硬件 / 可穿戴全天录音预研](./hardware/INDEX.md)（进行中，未实测）
  - 可行性调研 → [feasibility.md](./hardware/feasibility.md)
  - DIY 哑录音器方案（自动回传，不买成品）→ [diy-plan.md](./hardware/diy-plan.md)
  - 手机 + 大疆麦克风可行性 → [phone-dji-mic.md](./hardware/phone-dji-mic.md)
  - 第一性原理分析 → [first-principles.md](./hardware/first-principles.md)
  - 定时批量传手机变体 → [batch-upload-variant.md](./hardware/batch-upload-variant.md)
  - 开源方案与影石 Mic 调研 → [open-source-landscape.md](./hardware/open-source-landscape.md)
  - 自研 v1 实施方案（大电池版）→ [build-plan.md](./hardware/build-plan.md)
  - 软件先导试验：手机常驻录音 MVP → [software-first-trial.md](./hardware/software-first-trial.md)

## 已归档结论

| 探索 | 结论 | 日期 |
| --- | --- | --- |
| 语音声纹识别 / 只识别机主 | **已从主线移除**：手机远场 + 办公室轻声下，1:1 声纹的误拒/误收无法同时接受；恢复纯 ASR 语音输入 | 2026-12-06 |
