---
doc: EXPLORATIONS_HARDWARE
title: AI 硬件 / 可穿戴全天录音预研
status: active
updated: 2026-12-24
children:
  - feasibility.md
  - diy-plan.md
  - phone-dji-mic.md
  - first-principles.md
  - batch-upload-variant.md
  - open-source-landscape.md
  - build-plan.md
  - software-first-trial.md
parents:
  - ../INDEX.md
---

# AI 硬件 / 可穿戴全天录音预研

> 2026-12-24 立项调研。回答：做一个"戴在手腕/脖子上的 AI 录音硬件，全天录、走百炼转写、自动写语音日记"可不可行、该怎么走。
> 状态：**只做了桌面调研与公开资料核对，没有买硬件、没有实测电流/续航/声学**。
> 用户已明确：**不买成品**（不接受每天手动导出，也不接受厂商 AI/会员订阅）→ 走 DIY 哑录音器路线。

## 读哪篇

| 文档 | 看什么 |
| --- | --- |
| [feasibility.md](./feasibility.md) | 结论、Sidekick 现状缺口、量化指标（存储/电量/同步/ASR 费用）、2026-12 硬件路线对比、推荐架构与三阶段验证计划、风险与待拍板问题 |
| [diy-plan.md](./diy-plan.md) | 不买成品的 DIY 实施方案：插电即自动回传（无手动导出）、XIAO ESP32S3 Sense 原型、固件模块、Mac 侧接入、里程碑、BOM、已知坑 |
| [phone-dji-mic.md](./phone-dji-mic.md) | 现有大疆 Mic Mini 发射器（无接收器/充电盒/内录）能不能当全天录音设备：官方规格、手机功耗估算与 1h 实测办法 |
| [first-principles.md](./first-principles.md) | 第一性原理：要解决什么问题、六个必要条件 + 四条硬约束、隐含假设、选项矩阵、6 个待排序的决策变量 |
| [batch-upload-variant.md](./batch-upload-variant.md) | 变体 D：领口麦克风本地录 + 定时/夜间批量传给手机（低手机耗电原理、代价、与 v1 有线分体的对比） |
| [open-source-landscape.md](./open-source-landscape.md) | 开源方案（AllDayRec / pocketmind / notapad / esp32-ble-audio-lab / open-plaud / Omi）、D1 成本拆解、影石 Insta360 Mic 官方规格核对 |
| [build-plan.md](./build-plan.md) | 用户拍板自研后的 v1 实施方案（大电池版）：一体式/有线分体、BOM、固件状态机、Mac 接收、里程碑、风险、待拍板 8 问 |
| [software-first-trial.md](./software-first-trial.md) | 软件先导试验讨论记录（正式需求见 [prd/always-on-trial/PRD.md](../../prd/always-on-trial/PRD.md) v0.2：VAD 人声片段 ≤30min/文件、手机独立调百炼） |

## 关联

- [语音日记 PRD](../../prd/voice-diary/INDEX.md) · [Gate 0](../../prd/voice-diary/GATE0.md) · [技术方案](../../engineering/voice-diary.md)
- [语音声纹探索（已归档）](../voiceprint/INDEX.md)
- [后台录音调研](../../engineering/background-recording.md) · [备忘录管道](../../engineering/memo-pipeline.md)

## 一句话结论

**可行，但硬件不是当前瓶颈**：采集端做成"哑录音器"（只负责录、存、同步）成本低、风险小；真正决定成败的仍是 Gate 0 的"自动认我"和日记证据回链。领口/腕上的固定拾音位置反而可能帮 Gate 0 破局（旧的远场声纹失败样本 RMS 只有 0.007–0.02），值得先用手机在领口做一次零成本 A/B。
