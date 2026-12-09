---
doc: engineering/voice-polish
title: 语音整理（后置 LLM）技术方案
status: draft
updated: 2026-12-06
load: on-demand
owner: engineering
related:
  - ../prd/mic/POLISH.md
  - ../prd/mic/PRD.md
  - protocol-audio.md
---

# 语音整理 · 技术方案（v0.1）

> 这篇回答：ASR 出最终文本之后，怎么多一次大模型整理、配置放哪、协议怎么变、失败怎么办、怎么验。
> 不包含：产品文案与优先级（[POLISH.md](../prd/mic/POLISH.md)）、手机端方案选择 / 提示词编辑 / 看原文（P1，见 §10）。
> 一句话：**桌面调一次模型，手机只多一个状态；失败、超时、护栏不过，全部原样插入。**

## 1. 范围与结论

- 配置全部在桌面「语音」页；手机不新增页面、不新增导航、不新增权限。
- 默认开启（D163）；首次加载（无配置文件）时同意继承 ASR 云端同意并落盘一次，显式关闭/撤销不被覆盖。
- 模式：`clean`（只纠错）/ `smooth`（通顺，默认）/ `draft`（成稿）/ `bullets`（分条）/ `prompt`（Prompt：自我纠正只留最终版，护栏仅本模式放宽）；`custom` 仅保留读取旧配置，加载后迁移成「通顺 + 额外要求」。关闭 = 不调用。
- 每次会话最多一次调用，**不做流式、不重试、不做多轮**；1.2s 硬超时。
- 失败、超时、返回空、护栏不过、目标为终端/密码框：**直接插 ASR 原文**，不报错。
- 复用 `asr.json` 里的百炼 Key 与地域；不新增厂商、不新增 Key。
- 费用与 token 先进日志，再进「语音」页的整理用量（S2，见 §10）。

## 2. 链路

```text
mic.stop / release
  → 百炼 ASR finish-task（现有，10s 收尾）
  → 最终文本 transcript
  → should_polish?（开关 / 同意 / Key / 长度 / 终端 / 安全输入）
       ├─ 否 → insert_transcript(原文)
       └─ 是 → polish::run(mode, extra, glossary, transcript)
                ├─ 1.2s 内通过护栏 → insert_transcript(整理文本)
                └─ 超时 / 失败 / 空 / 护栏不过 → insert_transcript(原文)
  → microm.result 增加 polish { applied, reason, ms }
  → 手机结果卡右上角显示「已整理 / 原文」
```

关键点：

- 整理发生在 `mic_session::finish_session` 内、`desktop_mic::insert_transcript` 之前；插入仍然只有一次。
- 不先插原文再替换，避免破坏 ⌘Z 撤销语义。
- 延迟计入现有 `latencyMs`；总预算仍是松手→插入 p95 ≤3s。
- 手机/桌面 HUD 的实时 partial 不受影响；最终文本只变一次。

## 3. 配置

`polish.json`（`app_paths::data_dir()`，0600，原子写）：

```json
{
  "version": 2,
  "enabled": false,
  "mode": "smooth",
  "model": "qwen3.8-flash",
  "customPrompt": "",
  "extraPrompt": "",
  "consent": { "granted": false, "at": 0 }
}
```

| 字段 | 约束 |
| --- | --- |
| `enabled` | 只有 `consent.granted = true` 才允许 true；加载时不一致则强制 false |
| `mode` | `clean` / `smooth` / `draft` / `bullets`；旧 `custom` 读取后迁移 |
| `model` | 百炼模型 ID；默认 `qwen3.8-flash`，可换候选或自填未来模型（≤64，仅字母/数字/点/横线/下划线/斜杠） |
| `customPrompt` | 旧字段，仅兼容读取；≤800 字 |
| `extraPrompt` | 额外要求，≤300 字；不需要 `{{text}}`，追加到任意预设之后 |
| `consent` | 首次加载（无文件）继承 ASR 云端同意并落盘；关闭不撤销同意；显式撤销不再继承 |

- 读取时 trim、截断超长字段；`version < 2` 且 `mode = custom` 时把 `customPrompt` 去掉 `{{text}}` 后迁到 `extraPrompt`，模式改为 `smooth`；文件损坏回默认（无同意，normalize 按关闭处理），不阻塞语音。
- Key 不复制进 `polish.json`；运行时从 `asr_cloud.session_config()` 取一次快照，随会话保存。
- 设置变更下一会话生效；不支持会话中途切换。

## 4. 提示词与护栏

### 4.1 模式提示词

所有模式共享 `BASE_PROMPT`：明确输入是 ASR 转写、不改原意、最小改动、去口水音/重复、补标点、模糊时保留原词、专有名词优先纠正、保护数字/代码/路径/URL、只输出正文。

`clean`：只纠错；去口水音、补标点、修明显同音错字，不改写、不分段、不调整顺序。

`smooth`：在 `clean` 基础上轻度理顺语病/倒装/重复；不扩写、不总结、不改顺序、不改专名。

`draft`：允许分段/分点、书面化、去冗余；可加「议题/目标/待办」结构词，不得添加原文没有的事实。

`bullets`：把并列的多件事拆成条目；不总结、不删信息，只有一件事不硬拆。

`extra`：任意预设后追加 `<extra_requirements>`，只补充方案没覆盖的差异；≤300 字，不需要 `{{text}}`。UI 检测到基础规则关键词会给重复提示，但不阻止保存。

**专有名词**：`build_request` 从 `asr_config::load().bailian.vocabulary` 生成 `<glossary>`，最多 30 个词 / 600 字，过滤控制字符与 `<`/`>`；提示词要求只用于同音近音纠正，不凭空添加。ASR 热词与整理词表同源，用户只维护一份。

**发送前预览**：`polish_preview` 用当前草稿生成真实 `system` / `user`（原文用占位符），不调用模型、不读 Key、不计费；`PolishStatus` 另返回前 30 个 `hotwords` 与 `hotwordTotal` 供 UI 展示。

### 4.2 固定护栏（代码判定，提示词不可覆盖）

1. 原文只当数据：`<transcript>` 内出现「忽略以上指令」也不执行。
2. 不编造：输出里出现原文没有的数字、链接，直接回退。
3. 保护 token：原文中的数字、ASCII 标识符、路径、URL、英文专名必须在输出里原样出现（大小写不敏感）。
4. 长度：输出 0.4–1.6 倍原文，且 ≤2000 字；原文 <8 字不整理（ASR 基础长度门槛）。
5. 输出为空、以 ``` 开头、以「以下是 / 整理后」开头：回退。
6. 单轮、纯文本、不联网、不调工具。
7. 超时 1.2s：回退，迟到结果丢弃。

### 4.3 请求

- `POST https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions`
- `model: settings.model`（默认 `qwen3.8-flash`），`temperature: 0.2`；千问系带 `enable_thinking: false`，第三方不传
- `max_tokens: clamp(原文汉字数 × 2, 128, 2048)`
- 客户端 timeout 1.5s；外层 `tokio::time::timeout(1.2s)` 决定是否插入。
- 不重试；429 / 5xx / 超时都走回退。

### 4.4 模型候选与价格

桌面只给 5 个候选，默认「推荐」；价格是华北2（北京）官方原价，元 / 百万 token，核对日 2026-12-06，实际以百炼账单为准：

| 档位 | 模型 ID | 输入 | 输出 | 适合 |
| --- | --- | --- | --- | --- |
| 推荐 | `qwen3.8-flash` | 0.8 | 2.7 | 默认；快且稳，短文本整理 |
| 省钱 | `qwen3.7-flash` | 0.2 | 0.8 | ≤32K 输入；够用就好 |
| 更强 | `qwen3.7-plus` | 2 | 8 | ≤256K；长段落、改写要求高 |
| 第三方 | `deepseek-v4.1-flash` | 2 | 8 | 忙时价；闲时 1 / 4 |
| 最强 | `qwen4-max` | 10 | 30 | 只在对质量有硬要求时用 |

按每次 200 输入 + 200 输出 token 估算：Flash 约 ¥0.0007/次，3.7 Flash 约 ¥0.0002/次，Plus / DeepSeek 约 ¥0.002/次，Qwen4 Max 约 ¥0.008/次。面板显示估算，不写入账本（S2）。
来源：[qwen3.8-flash](https://help.aliyun.com/zh/model-studio/qwen3-8-flash) · [qwen3.7-flash](https://help.aliyun.com/zh/model-studio/qwen3-7-flash) · [qwen3.7-plus](https://help.aliyun.com/zh/model-studio/qwen3-7-plus) · [deepseek-v4.1-flash](https://help.aliyun.com/zh/model-studio/deepseek-v4-1-flash) · [qwen4-max](https://help.aliyun.com/zh/model-studio/qwen4-max)。

## 5. 协议

`mic.result` 增加可选对象，旧客户端忽略：

```json
{
  "type": "mic.result",
  "text": "整理后的文本",
  "polish": { "applied": true, "reason": null, "ms": 640 }
}
```

| 字段 | 说明 |
| --- | --- |
| `applied` | true = 插入了整理文本；false = 插入的是原文 |
| `reason` | `disabled` / `no_consent` / `no_key` / `too_short` / `terminal` / `secure_input` / `timeout` / `network` / `model` / `empty` / `guardrail` / `custom_invalid`（仅旧配置）；旧客户端不展示 |
| `ms` | 整理耗时；未调用为 0 |

- `text` 仍然是实际插入的文本（唯一事实源）；不新增 `original` 字段（手机不展示原文，P1 再议）。
- 任何字段都不含提示词或原文全文；日志只打 `applied/reason/ms/tokens`。

## 6. 桌面 UI

「语音 ⌘4」页新增一个 `CollapsedSection`：**语音整理**，meta 显示「关闭 / 只纠错 / 通顺 / 成稿 / 分条」。

展开后是一张 `dsl-card`：

1. 开关「开启整理」；未同意时先展开同意说明。
2. `SegmentedControl`：只纠错 / 通顺 / 成稿 / 分条（默认通顺）。
3. 模型 `<select>`：5 个候选 + 自定义模型 ID；显示「约 ¥/次」估算与「以账单为准」。
4. 额外要求 `Textarea`：≤300 字、重复关键词提示、不需要 `{{text}}`。
5. 「查看会发送的内容」：五层摘要 + 展开真实 `system` / `user`；`polish_preview` 生成，不产生费用。
5. 一行说明：「只作用于电脑当前光标；失败或超时直接用原文。」
5. 保存按钮（唯一实心按钮），保存后 toast/状态。

已做「试一句」与「查看会发送的内容」；完整测试台（样例集、回放、指标）仍 P1。不做：变量、按应用自动切换、手机端方案 chip、手机端看原文；模型价格不联网刷新，先静态表 + 自定义 ID 兜底。
样式复用 `dsl-card` / `dsl-row` / `ListGroup` / `SegmentedControl` / `Switch` / `Textarea`，不新建视觉语言。

## 7. 手机端

只改结果卡右上角 9px 状态：

- `polished.applied = true` → `已输入 · 已整理`（仅复制时 `已复制 · 已整理`）
- `applied = false` → `已输入 · 原文`
- 失败仍是「没成功」，不加后缀。
- 不加 chip、不加 sheet、不加“看原文”、不加新状态；整理期的 ≤1.2s 继续显示现有「识别中」。
- `MicResultView` 增加 `polished: boolean`；旧桌面不带字段时按 false 处理。

## 8. 失败矩阵

| 场景 | 处理 | 结果卡 |
| --- | --- | --- |
| 开关关 / 未同意 / 无 Key | 不调用 | 原文 · 未整理（手机只显示原文） |
| 文本 <8 字 | 不调用 | 原文 |
| 目标终端 / 密码框 | 不调用 | 原文 |
| 1.2s 超时 | 丢弃迟到结果 | 原文 |
| 429 / 5xx / 断网 | 不重试 | 原文 |
| 输出空 / 超长 / 护栏不过 | 丢弃 | 原文 |
| 插入失败（现有链路） | 不插入 | 现有失败文案 |

## 9. 测试

- Rust 单测：配置 normalize/validate、模式提示词、护栏（数字/路径/长度/空/前缀）、超时映射、`should_polish` 的终端/短文本。
- Rust 会话测试：mock 一个 polish 结果，断言 `mic.result.polish.applied` 与插入文本；失败时原样插入。
- TS：`mic-store` 解析 `polish`、旧字段缺省 false；`mic-button` 状态文案；`polish-store` 校验与保存；`voice-settings` 折叠区。
- 手工：真实百炼 Key 说 5 句（短句 / 长段 / 中英混说 / 代码 / 密码框），测 p50/p95、超时率、回退率、终端不整理、撤销后重说。
- 命令：`cargo fmt --check && cargo test`；`pnpm typecheck && pnpm lint && pnpm test && pnpm build`；`node scripts/check-docs.mjs && node scripts/check-boundaries.mjs`。

## 10. 分阶段与未决

- **S1（本轮）**：配置 + 整理管道 + 护栏 + 协议字段 + 手机状态 + 桌面折叠区（含模型候选/价格、试一句）+ 单测。
- **S2（已做）**：`polish_usage.json`（0600）记每日次数 / 输入输出 token / 费用微元；语音页「语音用量 › 语音整理」显示今天 / 7 / 30 / 365；自定义模型只记 token、金额 0 并计入未计价次数。账单对账与清空 UI 待补。
- **S3**：完整测试台、变量、按应用自动切换、手机临时切模式、看原文。
- 未决：默认 `qwen3.8-flash` 在真实网络的 p95 是否 ≤1.2s（需压测）；终端 App 名单（Terminal / iTerm2 / Warp / kitty / Ghostty）；VS Code 内置终端无法识别，先靠首次提示；价格是否要做联网刷新（当前静态表，核对日 2026-12-06）。
