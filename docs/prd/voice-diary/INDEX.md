---
doc: prd/voice-diary/INDEX
title: 语音日记（全天记录）
status: active
updated: 2026-12-19
load: on-demand
children:
  - PRD.md
  - GATE0.md
  - ACCEPTANCE.md
---

# 语音日记（全天记录）

> **与统一「日记」模型的关系（D167，2026-12-25）**：本轮只统一产品概念/入口/读模型，不启用本页的自动第一人称成文与说话人判定的生产实现；Gate 0 仍阻塞。见 [日记](../diary/INDEX.md)。

> **状态：Gate 0 预注册中，未进入实现。** 用户已拍板：保留完整环境音（本机）、自动认“我”为 P0 必须项、批处理 + 手动生成均可、不录通话/系统内放。
> 技术评审（2026-12-19）结论：现稿 Gate 0 不可判定，需先预注册、同链路重放和真实锁定集；3 小时只能做 pilot。

## 读哪篇

| 文档 | 看什么 |
| --- | --- |
| [PRD.md](./PRD.md) | 为什么做、P0 五个模块、产品规则、开放问题（v0.1 草稿） |
| [GATE0.md](./GATE0.md) | 采集前要冻结的预注册：主条件、样本/标签、指标口径（含 p 冲突）、停止规则、当前要用户确认/提供的输入 |
| [ACCEPTANCE.md](./ACCEPTANCE.md) | VD-G0 / VD-S1 / VD-G1 / VD-S2a-b / VD-S3 / VD-S4 的通过线与未执行声明 |
| [engineering/voice-diary.md](../../engineering/voice-diary.md) | 待验证架构：diary 有界上下文、唯一采集所有者、UploadWindow、加密/删除、LLM 校验器 |
| 背景 | [语音输入](../mic/PRD.md) · [语音备忘录](../memo/PRD.md) · [后台录音调研](../../engineering/background-recording.md) · [旧声纹探索](../../explorations/voiceprint/INDEX.md) · [D165](../../decisions.md) |

SPEC 暂未写：界面/状态/文案要等 VD-G0 预注册和用户输入确认后再设计，避免把未验证的交互先写死。

> 相关先导试验（不替代本 PRD、不触碰 Gate 0）：[全天录音先导版](../always-on-trial/INDEX.md) —— 闲置手机 + Mic Mini 蓝牙，手动开始/暂停/继续/结束、60s 分片落盘，先验证「录得到/存得住/转得出」。

## 当前边界

- 新链路独立于现有语音输入/语音备忘录/RemoteMicService；**旧规则（无后台录音、无音频落盘）仍适用于原语音输入，不套用到语音日记**（D165）。
- 完整环境音只在本机；只把 VAD 选出的语音窗口送云端 ASR、文本送云端 LLM；P0 不做桌面原始音频镜像、不做云备份。
- 自动认“我”是 P0：匿名 A/B 只能作中间产物；低置信可以“待确认”，但不得进第一人称正文，也不能靠大量待确认凑覆盖率。
- 在 VD-G0 预注册冻结、语料/同意/隐私边界确认前，不写采集/上传生产代码。

## 未决（阻塞）

见 [GATE0 §5](./GATE0.md#5-本次需要用户确认或提供)：语料与同意、云边界与发布口径、p 分层的“我”指标、基础假设（30 天/Opus/16h/仅手机）、抢占规则、设备与 spike 安排。**没有这些，不能采数据或冻结 Gate 0。**
