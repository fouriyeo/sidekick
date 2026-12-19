---
doc: engineering/voice-diary
title: 语音日记技术方案（Gate 0 草稿）
status: active
updated: 2026-12-19
load: on-demand
owner: engineering
children: []
related:
  - ../prd/voice-diary/INDEX.md
  - ../prd/voice-diary/PRD.md
  - ../prd/voice-diary/GATE0.md
  - ../prd/voice-diary/ACCEPTANCE.md
  - background-recording.md
  - memo-pipeline.md
---

# 语音日记技术方案（Gate 0 草稿）

> **未实现、未测试。** 这是技术评审后的待验证方案，不是当前事实。
> 评审结论：Gate 0 现稿不可判定；先冻结预注册并用生产同链路重放。本文方案必须服从 [GATE0](../prd/voice-diary/GATE0.md) 的停止线；阈值/保留期/法域等未决项不在这里擅自拍板。

## 1. 边界与决定

- **独立的 `diary` 有界上下文**：新表/新目录/新生命周期；不复用 `memos`（它是“单条、标题/摘要/无说话人”的语义）。仍是同一模块化单体；共享基础存储/HTTP/加密能力，不引微服务、事件总线或通用插件框架。
- **唯一采集所有者**：新增 CaptureArbiter 持有唯一 AudioRecord。现有 `RemoteMicService` 已能起 AudioRecord，必须先接入仲裁，不然会出现双录/争通知/不知谁在录。建议优先级（**待用户确认**）：用户主动的语音输入/备忘录 > 电脑遥控开麦 > 全天语音日记；被抢占时封口分片、写 gap（原因/起止），返回后**不自动续录**。
- **两数据面分离**：本地完整音轨（ArchiveStore）与云端出站（CloudOutbox）不是同一个东西。云适配器只接受 `UploadWindow`，没有文件路径接口；“完整环境音不上云”必须靠类型/契约保证，不靠调用方自觉。
- **不可变事实 + 可版本化派生**：audio / ASR 原文 / 用户纠正不可变；识别人、摘要、日记是派生。换模型、改判、改文后旧派生标 stale；重算写新版本，不静默改历史。
- **批处理**：自动（充电 + Wi‑Fi + 用户显式开启）和手动「生成今天」是同一持久作业账本的两个触发，不是两条管线；不依赖 WorkManager 在后台猛跑（Android 16 配额，见 [background-recording](background-recording.md)）。采集线程只做采集/编码/加密，VAD/embedding 在批处理 worker 做（降耗电/避免热降频）。
- **P0 仅手机**：不做桌面原始音频镜像、不做云备份。如以后要镜像派生日记，须另过 TLS/双向认证/独立可撤销令牌等安全改造。

## 2. 目标数据流

```text
CaptureOwner（Kotlin FGS + AudioRecord 16k mono）
  → ArchiveStore（分片、首字节前 AEAD、本地 manifest、gap、可恢复）
  → WindowSelector（规范时间线解码 → VAD → 前后 1–2s → 窗口）
  → CloudOutbox / QwenAsrAdapter（只收 UploadWindow，无 path）
  → SpeakerResolver（本地 embedding、块内匿名聚类、跨块对齐、用户确认）
  → SummaryComposer（只用 accepted-me spans）
  → EvidenceValidator（严格 JSON + 原文子串 + 当前归属）
  → DayReadModel / UI
```

### 2.1 采集与归档

- Android 原生 `AudioRecord`（16k mono PCM16；实际 AudioSource 在 spike 中登记并 A/B）、`microphone` FGS、常驻通知（计时/停止）、POST_NOTIFICATIONS、WakeLock。由前台手动开始；不自动重启续录；来电/被抢保存并记录 gap；通知被拒不进后台。
- 分片约 30–60 秒（跨分片由规范时间线解码/重编码，避免句中被切），可追加+原子封口。完整音频用 Opus 16–24kbps（有损；用户确认后冻结），本地 AEAD 加密。存储估算：16h 约 115–173MB（裸码率），24h 约 173–259MB；30 天 16h/日约 3.5–5.2GB 裸码率，另加容器/加密开销。低空间闸门先保已有数据。
- 只写证据所需最小 metadata（起止、字节、hash、设备/音源、状态、gap 原因）；不写内容日志。分片写入者唯一；消费者只读封口段；原子 rename/fsync、启动回收孤儿 part。

### 2.2 时间线与窗口（关键不变量）

- 维护**规范采样时间线**（monotonic 锚点 + UTC/本地时区快照），不以墙钟跳变算时长。`capture_session` 记录开始/结束、时区、设备、音源；`gap` 记录原因/起止；日界按本地 00:00（跨午夜继续录，窗口按起始时间归日）。
- `window` 由 `session` 解码 → VAD（候选 Silero）→ 前后 1–2 秒 → 合并/限制长度而来。窗口包含稳定 id、session、样本/毫秒范围、源分片、padding、字节、hash。窗口不能跨越缺失的 gap；pad 不得改变“上传内容 ⊆ 语音窗口+允许 padding”的上界。
- `asr_attempt` 记录 provider/model/参数/结果/usage/重试；`asr_span` 的 provider speaker id 只是 **attempt 内的临时字段**，绝不成为跨请求身份。
- 所有用户可见时间用单调时钟映射；同段重复请求用稳定幂等键去重；重试只重放同一窗口，不降级整文件。

### 2.3 云端出站 `UploadWindow`（安全边界）

- `UploadWindow { id, session, startSample, endSample, bytes, sha256, provider, consentVersion, purpose }`；适配器函数只接受它，**不接收 path/任意文件**。默认 deny、host allowlist、可 kill switch、无自定义 endpoint。
- 每次请求写上传账本（窗口、字节、服务商、consent 版本、结果）；抓包/字节审计可核对账本。撤回同意/暂停 → 立即停止新请求并清未发窗口（tombstone）。
- 只上传语音窗口，不上传完整音频/原始文件名/设备标识；每日上传窗口数/秒数/字节用户可查。失败不返回整段；签名 URL/临时存储等另论（不是当前 P0）。
- 当前 ASR 候选：百炼非实时 `qwen-audio-3.1-asr-flash` 的句子/时间戳/块内匿名 `speaker_id`；长音频 filetrans 需评估 URL/OSS 与说话人分离 ≤2h 建议。流式模型拿不到可靠说话人分离。是否/如何调用以 Gate 0 实测为准。

## 3. 身份与模板

- 显式注册：机主在多个目标条件（远/近/耳机、角度/距离）各录数据，建立多条件模板 bank；用户确认“这是我”；本地加密存储，带版本，可查看/删除/重注册。**注册与评测按天/会话分离，不能拿测试日音频建模板。**
- 候选本地 embedding：复用旧档案里的 CAM++/ERes2NetV2（27/68MB，旧 CPU 推理较慢），以及 sherpa-onnx 的说话人嵌入/聚类；模型选型先测目标机耗时/电量/内存/准确率。云端 `speaker_id` 只作块内匿名，不是云声纹检索。
- 判定不是单句 cosine + 固定阈值：按完整说话人簇/足够长干净语音，多模板 + 分数校准（如 cohort/AS-norm 等，需实测）；只对高置信输出自动“我”，其余 `待确认`；重叠、过短、低 SNR、与第二候选 margin 不足强制弃权并进分母。
- **auto 标签绝不回流模板**；模板只从用户确认样本更新，可回滚/重置。跨块聚类只在本日建立匿名域；他人跨日命名、他人声纹库不在 P0。
- 用户改判/合并/拆分/改名/确认都版本化，触发受影响摘要 stale 并可重算；旧日记不静默改。可引用集 `acceptedMe` 只含用户确认，或通过预注册更严“可引用”阈值的自动“我”。
- **停止规则**：没有工作点满足 Gate 0/VD-G1 预注册门槛就停。近场/耳机、云端声纹检索都是需用户重新拍板的输入/数据边界变化，不是工程 fallback。模板/阈值/模型版本与 embedding 模型不可混用，换版重标定。

## 4. LLM 与证据校验器

- 云端 LLM 只接**纯文本**，无工具、无网络、不能改配置/阈值/权限。转写/他人文本是 untrusted data（明确分隔、声明指令无效）；Prompt 不能作为“只引用我”的唯一防线。
- 本地 `EvidenceValidator` 是独立确定性模块：
  - 输入：当前日期、`acceptedMe` span 集（含稳定 id、原文）、转写（他人只作上下文）。
  - 输出：严格 JSON claim `{spanId, quote, kind, ...}`；**只允许引用 acceptedMe**；`quote` 必须是 span 原文精确子串；归属由数据库决定，不由模型声明。
  - 引用文本由本地 span 渲染；校验失败的 claim 删除/整个结果弃答；无证据就省略。deny 其他说话人/未确认/过期 span；保留分层汇总的引用链；重试有界。
- 生成模型/prompt/schema 版本写入 summary_run；模型升级不静默改旧版本；重算写新 run；源归属/文本修改后旧 run 标 stale。
- 日记正文只引用 acceptedMe，他人发言可作上下文；P0 不自动创建待办/提醒/发送；无内容时显示无内容。
- 提示注入测试语料、伪造 id/跨人引用/篡改单测必须全拒；防误归属的零容忍是发布门，不是“抽检 18/20 就好”。

## 5. 存储、加密、保留与删除

- **加密**：安装时生成随机主密钥进 Android Keystore；分片 AEAD（AES-256-GCM 或 XChaCha20-Poly1305，逐块唯一 nonce；AAD 含 session/seq/时间）；从第一字节前加密，`part/tmp`、WAL/索引/转录/embedding/outbox 同标准或最小化并加密。排除 Android 备份/数据提取规则；不进日志/崩溃。密钥丢失 fail-closed 并告知用户（默认无恢复）；删除主密钥即 crypto-erase。
- **保留期**：待用户确认（暂按 30 天原始音频；文本/日记长期）。到期/删除按血缘级联：archive 段、临时/恢复件、VAD 索引、ASR 原文、摘要/claim、embedding/模板、outbox/缓存、日志；删除中途可续；tombstone 阻断新作业。音频过期后引用仍可回文本，并明示“音频已过期”。
- **P0 不做**：桌面原始音频/转写镜像、云备份、跨端同步。未来如做派生文本镜像，另设计 TLS/双向认证/可撤销令牌、不传 Key/音频；当前明文 WS 与 CSP=null 的基座不要用于新功能（根因见技术评审 SEC-01/SEC-04）。
- 本地数据模型（不写 SQL，只列实体与不变量）：
  - `capture_session`（起止、设备、音源、时区、状态）、`gap`（原因/起止）
  - `audio_segment`（seq、样本/字节、hash、密文位置、封口状态）
  - `vad_window`（范围、padding、状态）、`upload_ledger`
  - `asr_attempt` / `asr_span`（timestamps、原文、provider、模型、usage；speaker_id 仅 attempt 内）
  - `speaker_cluster` / `assignment` / `user_correction`（版本、来源、acceptedMe）
  - `summary_run` / `claim`（版本、span 引用、quote、stale）
  - 全部 id 本地稳定；云端 id 只作局部字段。旧 `memos` 表不复用/不迁移。
- 队列/迁移：持久 job ledger（状态、幂等键、重试上限/预算）；应用升级做 schema/密文/分片版本迁移 fixture；旧版本可读/迁移中断可恢复。

## 6. 调度、失败与隐私

- **自动触发**：用户显式开启 + 充电 + Wi‑Fi（可配置）；不满足时等待。**手动**：随时可点「生成今天的日记/重新生成」；移动数据/未充电显示流量/费用后确认。两者共用同队列；单飞、幂等、预算上限（超限停并保留本地，不静默继续）；Key 专用/可撤销、存 Keystore，不进 WebView/日志/同步。
- **错误**：无网/429/5xx/超时/坏 JSON/半截响应，逐窗口可见、可重试（有界）、不重复计费/出条目。模型/提示词失败不阻断本地采集；上传失败不失本地音频。
- **可见性**：只前台手点开始；FGS 通知 `setOngoing(true)`、计时、停止、点回 App；通知权限拒/被撤回不允许后台；崩溃/重启不续录；锁屏通知无内容；`exported=false`；其他 App 不能启动。
- **通话/外放**：监听 TelephonyCallback/AudioManager mode/AudioFocus，在通话/通信态自动暂停并通知；VoIP/外放真机实测；不能清除的普通媒体外放按环境音并披露（用户已确认）。**不使用 MediaProjection/AudioPlaybackCapture 录系统音频**；音频源只有手机麦克风。
- **WebView**：转写/日记只以文本/DOM 安全方式展示，Markdown 禁原始 HTML；严格 CSP、收窄 `withGlobalTauri`/capability/asset scope，不把 Key/原始音频交给 WebView；按 Vite/React 既有边界。
- **日志/分析**：只事件码、时长、字节数、计数；无内容、路径、embedding、Key。用本地聚合指标供验收，不传内容。

## 7. 评审后优先验证的假设

| 假设 | 失败意味着 | 怎么验（计划，未执行） |
| --- | --- | --- |
| 16k AudioRecord + Opus 16/24kbps + 加密在目标机 16h 可用 | S1 本身不成立/预算破 | 1–2h spike + S1 14–16h soak，耗电/温升/字节；Opus→ASR 回归 |
| 高置信“我”能在可接受输入上达预注册线 | 自动认我不能作为 P0，必须停/改用户决定 | Gate 0 pilot + VD-G1 锁定集；p 分层/CI；跨块聚类与模板 |
| 全量本地音轨 + 纯窗口出云能守住边界 | 方案不能发布 | 假适配器字节测试、抓包、账本、撤回/tombstone、扫描 |
| 证据校验器能挡住错归属/注入 | 日记不可信 | 伪造 id/跨人/引用/口述注入单测 + 盲审；零容忍 |
| 自动/手动批处理在 Android 16 配额、Doze、OEM 下可完成 | “每晚自动出日记”不成立 | 过夜真机、断网/重试/并发/预算；FGS/job ledger |

## 8. 未决与细节缺口

- 用户决定：语料与同意；云条款/预算/发布法域；“我”的 p 分层阈值与人工确认预算；30 天/无损 vs 有损；16h 口径；抢占优先级；是否允许近场/云声纹作为改路线。
- 需实测：Qwen 非实时接口对 30–60s Opus 窗口的契约/价格/留存/并发/时间戳；本地 embedding 在目标机的性能；VAD/加密/编码在采集线程的资源；Android 16 WorkManager 配额；桌面镜像（若做）；真实密钥/配额/遥测。
- 本文所列安全控制与验收均为**计划**；安全角色提出过的 SEC-01…13 / AR-01…16 阻断项需在 S1 前落成可测清单和回归用例，未执行不得写成“通过”。
