---
doc: engineering/always-on-trial
title: 全天录音先导版技术方案（常驻录音）
status: active
updated: 2026-12-25
load: on-demand
owner: engineering
children: []
related:
  - ../prd/always-on-trial/INDEX.md
  - ../prd/always-on-trial/PRD.md
  - background-recording.md
  - voice-diary.md
  - memo-pipeline.md
  - pitfalls.md
---

# 全天录音先导版技术方案

> **D167（2026-12-25）**：产品入口已并入统一「日记」页（`ambient` 来源 = 连续记录）；原独立 `always-on-page` 拆成 `mobile/features/diary/` 内的分片卡片 + 控制卡。本文的采集/转写/声纹/账本/未验证矩阵仍全部适用；按天读模型见 [diary.md](./diary.md)。

> 对应 [PRD v0.6](../prd/always-on-trial/PRD.md)。本文回答“怎么实现”；产品规则以 PRD 为准。
> 状态：**2026-12-25 通宵先导版已实现并在 realme RMX3370 / Android 13 真机验证核心闭环**（前台服务、VAD 打包、暂停/继续、恢复、删除、播放、手机直连 ASR、端侧声纹试点）；4 h soak 与未闭环项以 §12 为准。尚未验证的部分明确标为“未验证/待后续”，不写成既成事实。

## 1. 范围与约束

- **平台**：Android 优先（手机独立），桌面只保留可选的只读/导出，**不做桌面依赖**。
- **采集端**：闲置 realme RMX3370（Android 13 / SDK 33）+ 手机内置麦；DJI Mic Mini 发射器尚未接入，本期只做系统输入设备识别与记录，真机蓝牙对照待设备可用时补。
- **P0 核心链路**：前台点“开始”→ `microphone` 前台服务 + `AudioRecord` 16 kHz 单声道 PCM16 → 保守 VAD 只保留人声（1.5 s 前后缓冲、≤3 s 间隙合并、封口成 ≤30 min WAV）→ 手机本机看文件/转写 → 手机直连百炼 ASR → 影子日记草稿（未核验的时间线摘录）。
- **声纹（试点缩小版）**：PRD 的 P0 包括声纹注册/判定/命名/改判/他人长期模板。本夜实现了 **sherpa-onnx + CAM++ 的端侧注册（6 段本人样本）与分片窗口相似度分析**，只输出「疑似我 / 待确认」，**不自动判他人**；匿名簇、命名、长期他人模板、改判撤销与 Gate 0 校准未做，详见 §8 与 §12。
- **硬规则**：只在用户前台点按后开始；不自动开始、不在崩溃/重启后自动续录；被暂停/中断/停止要写 gap/原因；App 私有目录（P0 明文，0600/目录 0700）；不录通话/系统内放；日志不写转写全文/完整路径不落日志。本期使用 debug 构建（release 同证书重签以保留数据）；**不发布**。

## 2. 前期实测（2026-12-24 深夜）

采集 6 段（2 段文本 × 近/远/仰头侧头三条件），每段 20 秒；手机内置麦、`VOICE_RECOGNITION`、16 kHz mono PCM16。全部可解码、无削波；内容抽检用本地 whisper tiny（同音字错误存在，仅作覆盖抽检）。

开源说话人 embedding 在本机 CPU 的小样初评（仅 1 位说话人，**无他人样本，不能计算误认率/EER，不能定阈值，不是 Gate 0 证据**）：

| 模型 | 大小 | 单段耗时（Mac CPU） | 同人 15 对余弦范围 |
| --- | --- | --- | --- |
| CAM++ 中文 | 28.3 MB | ~0.06 s | 0.743–0.905 |
| CAM++ 中英 advanced | 28.3 MB | ~0.06 s | 0.694–0.901 |
| ERes2Net Base 200k | 39.6 MB | ~0.20 s | 0.699–0.893 |

时长敏感度（同段滑窗的平均互余弦）：1 s ≈ 0.49、2 s ≈ 0.68–0.71、3 s ≈ 0.76–0.78、5 s ≈ 0.87–0.88、8 s ≈ 0.93–0.94。结论：**短于 3 s 不能当可靠判定依据；5 s 起较稳，8–10 s 更稳**。端侧声纹若落地，短句一律“待确认”。

## 3. 总体架构

```text
 React 手机页 app/src/mobile/features/always-on
   │ only via shared/lib/tauri.ts
   ▼
 Rust always_on（app/src-tauri/src/always_on/）
   ├─ 命令：权限/开始/暂停/继续/停止/状态、列表/删除/导出、转写队列、声纹
   ├─ 文件账本：sessions/*.json、transcripts/*.json、voiceprint/*
   └─ 手机直连百炼 ASR（复用 memo::mobile::cloud 的已验 wss 客户端）
   ▼ PluginHandle.run_mobile_plugin_async
 Kotlin AlwaysOnRecorderPlugin + AlwaysOnRecorderService（FGS, microphone）
   ├─ AudioRecord 16k mono PCM16（VOICE_RECOGNITION，失败回退 MIC）
   ├─ 能量 VAD + 分组/打包 + WAV 封口 + manifest 心跳
   ├─ 常驻通知：计时 + 暂停/继续 + 停止；点按回 App
   ├─ 低电/低存储/通话抢占停止；崩溃后启动恢复 .part
   └─ AlwaysOnVoiceprint（sherpa-onnx 2.0.4 + CAM++ 中文 16k，arm64 JNI）
        └─ 读取私有目录 WAV → 本机 fbank/embedding → 写 voiceprint/analysis/<chunkId>.json
```

**不经过桌面**：Rust 代码在手机 APK 内；ASR 仅直连百炼；电脑关机/不在局域网不影响录音、VAD、本地回看与（有网时）手机直连转写。

### 3.1 目录与路径

Tauri `app.path().app_data_dir()` 在 Android 上是 `activity.dataDir`（`/data/user/0/dev.sidekick.app`）；Kotlin 用 `File(applicationInfo.dataDir, "always_on")`，两端指向同一目录：

```text
<app_data>/always_on/
├─ sessions/<sessionId>.json      # 会话、分片、gap、事件、统计
├─ audio/<sessionId>-c0001.wav    # 已封口；写入中为同名 .part
├─ transcripts/<chunkId>.json     # 逐分片转写结果/进度/语段缓存
├─ voiceprint/
│  ├─ enroll/*.wav                # 「我的声纹」注册样本（16k mono WAV；私有 0600）
│  ├─ templates.json              # 我的模板向量（192 维 L2 归一）+ 未校准阈值
│  ├─ models/campplus_zh_16k_common.onnx  # 首次使用从 APK assets 复制
│  └─ analysis/<chunkId>.json     # 每个分片的 5 s 窗口标签与分数
└─ debug_limits.json              # 仅 debug 构建读取的测试阈值（见 §11）；release 忽略
```

APK 额外打包：arm64 `libonnxruntime.so` + `libsherpa-onnx-jni.so`（约 27.6 MB）及 CAM++ 模型（约 28.3 MB，assets 压缩后约 25.9 MB）；debug APK 经 release 同证书重签后约 247 MB。大文件不入库，`scripts/fetch-sherpa-voiceprint.sh` 重新拉取并校验 SHA-256。

## 4. 原生采集服务

### 4.1 状态机（要求级）

`idle → starting → recording ⇄ paused → stopping → ended`；对外只暴露 `idle | recording | paused`（`ended` 回到 idle 并由磁盘 session 保留）。

- 只有用户前台动作可进入 `starting`；`START_NOT_STICKY`，被杀不自动重启。
- `pause`：封口当前分片，记 `gap(reason=user_pause)`，进入 `paused`（通知保留，麦克风释放）。
- `resume`：关闭 gap，**新开分片**，重新建 `AudioRecord`；不续写旧分片。
- `stop`：封口当前分片，写 `endedAt/stopReason`，移除 FGS 通知并 `stopSelf`。
- 异常/抢占：写 gap + 结束，不自动续录；通知栏停留一次“已停止：原因”的非常驻通知（低打扰通道）。

### 4.2 前台服务与通知

- `AlwaysOnRecorderService`：`foregroundServiceType="microphone"`、`exported=false`、`stopWithTask=false`；`onTaskRemoved` 不停止。
- 通知：channel `sidekick-always-on`，`IMPORTANCE_LOW` + `setShowBadge(false)` + `VISIBILITY_PRIVATE`（锁屏不显示内容）；`setOngoing(true)`、`setOnlyAlertOnce(true)`；`setUsesChronometer(true)` 显示 elapsed；按钮：`暂停/继续`、`停止`；点击回 `MainActivity`。
- `startForeground` 在收到 ACTION_START 后立即执行（Android 12+ 约 10 s 限制）；带 `FOREGROUND_SERVICE_TYPE_MICROPHONE`（API 29+）。
- `PARTIAL_WAKE_LOCK`（10 小时超时，停止释放）；暂停时释放，继续时重拿；不依赖屏幕常亮。
- FGS 内的采集线程独立于 WebView；Activity 被回收/切后台/锁屏/划掉任务不影响。

### 4.3 音频采集

- `AudioRecord.Builder`：`VOICE_RECOGNITION` 优先，失败回退 `MIC`；16 kHz、mono、PCM16、buffer ≥ max(minBuf×2, 8192)。
- 每次读 640 B = 20 ms/帧（320 采样），不足累积成帧；连续 0 帧 > 2 s 或 `read<0` → `preempted` 停止。
- 每帧（20 ms）检查 `AudioManager.mode`：`MODE_IN_CALL / MODE_IN_COMMUNICATION / MODE_RINGTONE` → `call` 停止。
- 每 50 帧（~1 s）检查电量（sticky `ACTION_BATTERY_CHANGED`）与 `StatFs(dataDir).availableBytes`：≤15% → `low_battery`；≤200 MB → `low_storage`（阈值按 PRD 建议默认，技术方案可后续调）。触发后先封口，再停止。
- 输入设备：起录后读 `AudioRecord.routedDevice`，回退到 `AudioManager.getDevices(GET_DEVICES_INPUTS)` 的内置/蓝牙/USB 归类；每秒比较一次，变化写 `events(type=device)` 并更新 `inputDevice`。不强制切 SCO、不要求换麦自动重启；蓝牙断开后由系统路由或 `preempted` 处理。Mic Mini 实测待补。

### 4.4 WAV、封口与恢复

- 标准 44 字节 RIFF/WAVE，PCM 16-bit mono 16 kHz；单文件数据上限 **57,600,000 B（30 min）**。
- 先写 `<chunkId>.part`（44 B 占位头 + PCM）；采集线程每 ~1 s 调用 `out.flush()` 并把 session manifest 原子写盘（`framesSinceLive >= 50`）；组结束也会 flush + persist。**占位头只在封口时补全**。
- 封口顺序（重要，见 pitfalls §29）：`out.flush()` → `out.fd.sync()` → 关闭文件 → `AlwaysOnStorage.repairPart(part)` 按实际 PCM 字节数重写 RIFF/data 长度并 `fd.sync()` → `rename` 成 `.wav` → 标 `sealed=true` 并写 session。若先 rename 后修头或漏掉修头，文件头里 data size 为 0，WebView 播放器可能仍能凭文件大小显示时长，但严格解析器/ffprobe/声纹引擎会读到 0 帧。
- `chunkId = <sessionId>-c<seq 四位>`；sessionId 用本地时间 `YYYYMMDD-HHMMSS-NNN`（毫秒后缀防重）。
- 崩溃/掉电：`AlwaysOnStorage.recoverAll()` 在 **插件构造（App 进程启动）**、`status`（若尚未执行）、以及服务 `startSession` 开头（无活动会话时）运行：扫描 `.part`、按实际长度重写 WAV 头并 rename；未结束 session 标 `interrupted`（`stopReason=crash`）、补 `gap(crash)`、写 `events(type=recover)`；已封口 `.wav` 全部保留。恢复不依赖用户先进入「全天录音」页；**重启后不自动开录**。
- debug 限额测试钩子：仅 `BuildConfig.DEBUG` 时服务 `onCreate` 读取 `always_on/debug_limits.json` 覆盖 `maxChunkMs` / `lowBatteryPercent` / `lowStorageBytes`；release 永远忽略该文件。测试后删除此文件，恢复真实阈值 30 min / 15% / 200 MB。
- 掉电最多丢当前心跳周期内元数据；PCM 已写入的字节尽量保住（WAV 修复按文件实际长度）。

## 5. 保守 VAD 与分片打包（关键设计）

### 5.1 为什么不是“一开口就一个文件”

PRD 同时要求：只存人声、前后 1–2 s 缓冲、相邻语音间隙 ≤3 s 合并、单文件最长 30 min，以及 AC-2 `文件数 ≤ ceil(语音时长/30min)+2`、8 h 典型 ≤15 个文件。若“>3 s 间隙就封一个文件”，对话多停顿会产生几十到上百个小文件，违反文件数验收。因此把两个维度拆开：

1. **语音组（segment）**：VAD 连续检出语音，间隔 ≤3 s 视为同一组；每组保存前后缓冲。
2. **分片文件（chunk）**：录音会话内持续把多个语音组追加进同一个 `active chunk`，忽略组间长期静音（只保留各组前后 1.5 s 缓冲）；累计保存音频到 30 min（或暂停/停止/异常）才封口。每个组在 chunk 里记录 `fileOffsetMs` 与原始 `startedAt/endedAt`，因此可以点回原时段；长期静音不保存、不上传。

手动 `pause → resume` 按 PRD 规则新开文件；持续录音中的长静音不封口，以免制造文件碎片。

### 5.2 选择：P0 用“自适应能量 VAD”，不引模型

- 20 ms 帧 RMS dBFS：初始噪声底 `-60 dBFS`；静音帧以 0.02 系数 EMA 跟随（下限 `-75`，上限 `-45`）；门限 `max(-50, noiseFloor + 8 dB)`。
- 连续 2 帧（40 ms）高于门限触发候选语音；组内遇静音帧先放 `pendingTail`，≤150 帧（3 s）内再现语音 → 把 `pendingTail` 原样写入，合并为同一组；超过 3 s 无语音 → 只写 `pendingTail` 前 75 帧（1.5 s 后缓冲）并结束该组；剩余静音丢弃。
- 语音开始前写 `preRoll` 最近 75 帧（1.5 s）→ 每组准确带 1.5 s 前缓冲。
- “宁留勿删”：不设频率/过零硬门限、不按说话人过滤；门限偏低。风险是持续宽带噪声（空调、音乐）可能被识别为人声，需要真机环境实测；升级路线是给 VAD 换 Silero ONNX，接口不变（`frame -> speech?`）。
- 不把 VAD 用于说话人判断；声纹只用已保存的人声片段，且 <3 s 的短段不稳。

### 5.3 统计口径

- `recordingMs`（有效时长）：RECORDING 状态实际经过的墙钟毫秒（不含 PAUSED）。
- `processedMs = 处理帧数 × 20 ms`；`speechMs = 判为语音的帧数 × 20 ms`。
- `savedMs = 所有已写入（含未封口缓冲）PCM 字节 / 32`；`discardedMs = processedMs - savedMs`（丢弃的无人声）。
- `fileCount`/`totalBytes` 包含当前未封口文件；页面显示“语音时长 / 保留音频 / 丢弃时长 / 文件数 / 占用”。

## 6. Session 数据模型（`sessions/<sessionId>.json`）

数字时间统一 epoch ms；字段用 camelCase，便于 Rust 直接 serde：

```json
{
  "version": 1,
  "sessionId": "20261225-010500-123",
  "startedAt": 1766596800000,
  "endedAt": null,
  "state": "recording",
  "stopReason": null,
  "inputDevice": "内置麦克风",
  "audioSource": "VOICE_RECOGNITION",
  "recordingMs": 12345,
  "processedMs": 12000,
  "speechMs": 6400,
  "savedMs": 9800,
  "discardedMs": 2200,
  "fileCount": 1,
  "totalBytes": 313644,
  "gaps": [{"startedAt": 0, "endedAt": 0, "reason": "user_pause"}],
  "events": [{"at": 0, "type": "start", "detail": "VOICE_RECOGNITION"}],
  "chunks": [{
    "id": "20261225-010500-123-c0001",
    "seq": 1,
    "fileName": "audio/20261225-010500-123-c0001.wav",
    "sealed": true,
    "startedAt": 0, "endedAt": 0,
    "durationMs": 9800, "bytes": 313600, "speechMs": 6400,
    "segments": [{"startedAt": 0, "endedAt": 0, "fileOffsetMs": 0, "durationMs": 3000}]
  }]
}
```

- `state`: `recording | paused | ended | interrupted`；`stopReason`: `user_stop | low_battery | low_storage | call | preempted | error`；pause 是 gap 不是 stopReason。
- session 写盘：状态变化、组结束、分片封口、以及采集循环每 50 帧（~1 s）心跳；原子写（`<id>.json.tmp` → rename）。
- 文件列表按 chunk `startedAt` 本地日期分组；删除后同步清理 session 中对应 chunk 与 transcripts，空 session 可标记/移除；不静默删未封口文件（先恢复/封口才能删）。

## 7. 手机独立转写与影子日记

- **Key**：沿用备忘录的 `memo/secure.json`（`apiKey`，0600，App 私有；本夜用桌面 `~/.sidekick/asr.json` 的已有 Key 写入手机 `memo/secure.json`，不落日志/聊天）。不新建第二套 Key 存储。UI 没 Key 时引导去「设置 › 备忘录与英语角 › 百炼 Key」。
- **传输**：复用 `memo::mobile::cloud::transcribe`（`qwen-audio-3.1-asr-flash-streaming`，wss，16k PCM）。只上传**已封口人声 WAV 的 PCM**，不上传未封口文件、环境静音或声纹向量；不自动重传成功分片。段级缓存已成功的 `idx`，重试只补未成功段。
- **长分片切段**：单 chunk 可达 30 min；一次流式调用音频过大易超时/占内存。队列按 **5 min PCM**（9.6 MB）切段依次转写，逐段缓存到 `transcripts/<chunkId>.json` 的 `segments[]`，成功后拼成文本。**5 min 切段目前有 Rust 单测，未用 >5 min 真音频实测**（通宵只真机实测 23.36 s 单段）。
- **触发**：只做手动「转写 / 重试」（卡片级失败重试、日期级批量、空数组语义=全部可转写）；充电+Wi‑Fi 自动触发未做（P0 手动已够先导；后续可加）。
- **队列**：`tokio::sync::Mutex` 单飞；状态 `pending/running/done/offline/failed`；每段最多串行处理一个队列；单次队列累计音频上限 **20 min**（`MAX_AUDIO_PER_RUN_MS`，按 chunk 粒度检查，超限写 `failed` 并提示）；网络/超时错误→`offline`，其他→`failed`，每段更新 emit `always-on` 事件，前端轮询/事件刷新。`offline` 状态与失败展示已实现但**未做真实断网 e2e**（避免关 Wi‑Fi 影响无线 ADB）；重试逻辑按代码/单测验收。
- **费用**：本夜仅对 1 个 23.36 s 分片发起真实 ASR，返回成功；无批量上传、无自动转写。用户预算 ≤ ¥10；没有打印或保存服务端账单金额，实际扣费以阿里云百炼账单为准（预期为分钟级极小费用）。
- **影子日记**：不做“保证正确的日记”。手机端把成功转写按**自然日**、按开始时间排成「影子日记草稿」时间线，明确标示「未核验 · 仅摘录」，不做改写、不声称说话人正确；LLM 改写/摘要留到声纹和 Gate 0 之后。

## 8. 端侧声纹试点（已落地：注册 + 窗口相似度；阈值未校准）

**已落地（本夜真机验证）**

- **运行时**：sherpa-onnx 2.0.4 Android arm64（`libonnxruntime.so` 21 MB + `libsherpa-onnx-jni.so` 6.6 MB，来自官方 release，Apache-2.0）+ CAM++ 中文 16k 模型 `3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx`（28.3 MB，`speaker-recongition-models` release）。模型与运行库不入库，`scripts/fetch-sherpa-voiceprint.sh` 拉取并用 SHA-256 校验；`AlwaysOnVoiceprint.kt` 封装全部本机推理。
- **模型加载**：首次从 APK assets 复制到私有 `always_on/voiceprint/models/campplus_zh_16k_common.onnx`；用普通文件路径构造 `SpeakerEmbeddingExtractor`（2 线程 CPU，192 维）。真机日志：装载约 0.43 s，随后 6 段 14–16 s 样本的嵌入 + 去静音总耗时约 2.3 s；9 个分片（总共约 1 分 42 秒）分析总耗时 < 1 s（不含初次装载）。
- **我的模板注册**：`AlwaysOnVoiceprint.enroll()` 读取私有 `voiceprint/enroll/*.wav`（16k mono PCM16），每段按 −58 dBFS 能量帧去首尾静音（至少 2 s 有效、最长取前 30 s），逐段嵌入 → L2 归一 → 写入 `voiceprint/templates.json`（0600；带模型名、来源、`calibrated:false`、阈值占位 0.62/0.45）。本夜把用户此前同意的 6 段本人样本（近/远/仰头 × 2 文本）通过 `run-as` 放入私有目录，UI 按钮「注册我的声纹（6 段样本）」完成注册：**6 段模板，0 跳过**。重新注册覆盖模板；删除/重置入口未做。
- **分片分析**：`AlwaysOnVoiceprint.analyzeChunk()` 对每个已封口分片按**非重叠 5 s 窗口**切分（最后一个不足 5 s）；每窗口先数 20 ms 帧 RMS > −58 dBFS 的有效人声：`< 250 ms` 忽略；`< 3 s` 标 `pending(reason=too_short)` 不嵌入；`≥ 3 s` 才做嵌入，与我的模板取最大余弦相似度。**只有 ≥0.62 才输出 `me`（UI 显示「疑似我」），其余一律 `pending`（待确认）**。本期**不会自动输出「他人」**：没有他人模板与校准，且实测轻声/远场/回放会让本人分数偏低，自动判他人会把本人误标成他人。结果写 `voiceprint/analysis/<chunkId>.json`（0600）：`{chunkId,analyzedAt,model,provisional:true,calibrated:false,thresholds,durationMs,spans[],summary}`；删除分片同步删除分析。
- **页面**：声纹卡显示已注册模板数、样本数、已分析分片数、未校准声明与按钮（注册/重新注册/分析已封口录音）；每个分片在播放器下显示窗口标签、时间范围与相似度 tooltip（疑似我/待确认）。声纹结果**不写入转写文本、不影响影子日记草稿**。

**本夜真机结果与负向发现**

- 真机模型与 Kotlin 管线输出与 Python sherpa-onnx（同一模型、同样 5 s 窗口）逐窗口交叉核对：同窗口最高余弦 **0.411（Python）vs 0.411（Kotlin）**，证明 JNI/嵌入/归一/读取 WAV 链路数值一致。
- 6 段原始本人样本之间的模板两两余弦（Python 复核）：0.743–0.905（近/远/仰头跨条件）；样本条件好时同人可分。
- 但把「手机通过外放回放 Mac 播放的本人样本」得到的 VAD 分片当作测试输入时，5 s 窗口对模板最高余弦只有 **0.35–0.44**（Kotlin 与 Python 一致）：低声、远场、房间混响与回放域偏移使本人也不像模板。因此：**0.62 阈值在这些分片上全部待确认是预期行为；不能据此证明或否定真实近场录音的识别率**。这直接支持「阈值必须用真实数据校准、不能自动判他人」的决定。
- 初次实现用 −50 dBFS 统计窗口活跃度，回放片段大多不足 3 s → 所有窗口 `too_short`；改为声纹门限 −58 dBFS 后才有可嵌入窗口（录音保存的 VAD 门限不变，仍是 §5.2）。这一改动只影响是否拿窗口做嵌入，不影响哪些音频被保存。

**未做 / 不做声称**

- 没有他人（真人）样本：**不能计算 FAR/EER/TPR、不能定稿阈值、不是 Gate 0 证据**；`me=0.62` 仅为占位。
- 没有预注册；没有本人近场新录音的正例验证（用户授权夜间不叫醒；回放样本 ≠ 近场）；没有匿名簇、用户命名他人、他人长期模板、多人分离/重叠说话处理、改判为「我」的一步入库/撤销、条件匹配与按说话人过滤转写文本。
- 没有独立的管理入口：注册样本从私有目录放入（仅开发/试点）；普通用户还没有「录 3–5 段注册并确认」的引导 UI。模板存储未加密（P0 私有目录明文口径）。
- 后续：M2 补齐采集/注册/命名/改判撤销与多条件模板，按 Gate 0 预注册采真人 + 他人样本后校准；合规评估前不把声纹用于身份认证，不自动把 `pending` 当他人或我。

## 9. 手机端 UI（新页面「全天录音」）

- 入口：宠物页顶栏新增 `AudioLines` 图标（aria-label 全天录音；顶栏变 6 个热区），返回回宠物；`?view=always-on` 浏览器调试。系统返回键在 `app.tsx` 统一映射回宠物页（页面内无二级层；录音不因切页停止）。
- 页面结构（与备忘录同一套 13/15/17 字号、圆角卡片、薄荷 primary 令牌）：
  1. 页头：返回 +「全天录音」+ 副标题「只存人声 · 30 分钟一片 · 手机独立」+ 刷新按钮。
  2. 状态大卡：状态点 + 文案（未在录音 / 正在录音 / 已暂停）+ `hh:mm:ss` 有效计时；开始 / 暂停 / 继续 / 结束并保存大按钮（≥44 dp，防重复提交）；真实指标格：语音时长（VAD）与占比、保留音频、丢弃静音、文件数/占用/输入设备；底部「打开系统电池优化设置」入口。
  3. 百炼 Key 提示条：无 Key 时显示「去设置」进入 `bailian-key`；录音不受影响。
  4. **声纹试点卡**：已找到样本/已注册模板数、未校准说明、注册/重新注册/分析已封口录音按钮与已分析计数（见 §8）。
  5. 按日期（本地时区）分组的分片列表：日期头显示段数、人声时长/保留时长/占用，右侧「转写」与「删除当天」；每段卡片显示开始时间、时长、大小、输入设备、原生 `<audio controls preload="metadata">` 播放（`convertFileSrc` + `assetProtocol.scope: $APPDATA/always_on/**`）、声纹窗口标签（若有）、转写状态/文本（>180 字可展开）；单段删除在 3 秒内二次确认，录音中的会话/分片拒绝删除；底部「删除全部录音」二次确认。
  6. 影子日记草稿卡：每个日期下按时间排列已完成转写摘录，标明「未核验 · 仅摘录」。
- 页面轮询 `always_on_home`（1.5 s，仅前台可见时），并订阅 `always-on` 转写事件即时刷新；离开页面/切后台由原生服务继续，回前台立即刷新。
- 电池白名单：页内小字入口跳系统电池优化设置（只引导，不强行 `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` 弹窗）。本夜未手动改动系统白名单，用于观察默认 OEM 存活表现。

## 10. 互斥

- 原生侧：`AlwaysOnRecorderService.isActive()`（含 paused）＋ `RemoteMicService.snapshot()`：插件 start 时若后台待命/遥控麦克风非 IDLE 则拒绝 `other_recorder_active`；`RemoteMicService.startCapture` 在 always-on 活动时直接返回（不抢麦）。
- 前端：`always-on-store` 暴露 `alwaysOnBusyNow()`；语音输入（`mic-button`）与备忘录（`memo-recorder`）开始时检查并给出中文提示；全天录音页开始时若 `micBusyNow()`/`memoBusyNow()` 为真也弹出提示并拒绝。上述双向互斥已有代码与既有测试回归，但「全天录音进行中按住麦克风/录备忘录」尚未在真机逐条点击验收（夜间人不在，且不能伪造按住手势）。
- 被其它 App 抢占/来电：按 §4.3 停止并保存；恢复后用户手动点继续，不自动续录。

## 11. 验证与夜间测试

夜间按以下顺序执行；**实际结果在 §12 记录**（未跑的不勾）：

1. 账本逻辑/解析/恢复/WAV 修复 Rust 单测；前端 store/页面/时间格式 Vitest。
2. 构建并安装 debug APK（用 release 同 keystore 重签以便保留数据/`run-as`），真机：
   - 权限：首次授权；拒绝/撤回不允许开始。
   - 开始→锁屏 1 min→切后台→回 App 接上状态；通知暂停/继续/停止。
   - 静音 20 s 不产生文件；用手机播放人声样本/说话触发 VAD 生成文件，校验 WAV 格式、时长、前后缓冲、丢弃统计。
   - 暂停→继续：封口旧 chunk、新开 chunk、gap 记录；结束：封口 + 摘要。
   - 强制杀进程→重开：`.part` 恢复为可播 WAV、session 标 interrupted、不自动开录。
   - 低电/低存储：用阈值配置/真机条件验证（至少单元/日志可控测试）。
   - 45 min 跨 30 min 切分逻辑：先 Kotlin/Rust 单测 + 可用短上限注入真机验证。
   - 4 h soak：锁屏、充电、联网、静音环境（或定时播放样本）；记录存活、耗电、内存/文件、无异常停止。若时间不够，如实记录时长与状态，不写“4 h 通过”。
   - 百炼 ASR：先本地将 6 段样本测试云链路（仅在预算内，记录上传音频时长）；再在真机对录制 chunk 触发转写，验证本机显示、断网走 offline、重试补跑。
3. 声纹：若端侧可运行，用 6 段样本做注册/同人一致性/短句待确认/改判撤销的冒烟；如果不可运行，输出阻塞与下一步，不声称通过。

## 12. 实测证据（2026-12-25 夜）

> 设备：realme RMX3370 / Android 13（SDK 33）/ arm64；无线 ADB（192.168.3.24）。环境：夜间室内安静，手机接电源（AC 100%，约 23.7°C）。APK 为 debug 构建，用 `~/.sidekick/android-release.jks` 重签；与已安装 release 证书 SHA-256 相同（`c25b5c04…`），`adb install -r -d` 保留数据安装。把桌面 `~/.sidekick/asr.json` 的已有 Key 写入手机 `memo/secure.json`（0600）；Key 未出现在日志、文档或回答中。

### 12.1 构建与静态门

- 源码在 `app/src-tauri/mobile/android/{AlwaysOnStorage,AlwaysOnRecorderService,AlwaysOnRecorderPlugin,AlwaysOnVoiceprint}.kt` + `app/src-tauri/src/always_on/{mod,store,asr}.rs` + `app/src/mobile/features/always-on/*` + `app/src/protocol/always-on.ts`；`scripts/patch-android-manifest.mjs` 同步 Kotlin/sherpa 并注入 manifest；`RemoteMicService.kt` 增加 always-on 互斥；`app/src-tauri/tauri.conf.json` asset scope 加 `$APPDATA/always_on/**`。
- Rust：`cargo test --lib always_on` → **8 passed**（帐本构建、ID 安全、转写往返、转写选择、删除、5 min 分段、段序拼接、声纹概览/分析读取/目标校验/删除清理）；宿主全量 `cargo test --lib` → **350 passed / 0 failed**（2026-12-25 01:50）。
- 前端：`pnpm --dir app typecheck` 通过、`pnpm --dir app lint` 通过（仅 2 个非阻塞 warning）、`pnpm --dir app test` → **1046 passed / 132 files**、`pnpm --dir app build` 通过（含 `always-on` format 3 项 + store 5 项；top-bar 入口测试更新为 6 热区）；Android debug build 的 `tsc && vite build` 与 Gradle Kotlin 编译通过。`node scripts/check-docs.mjs` 通过（3 条既有/叶子超 300 行 warning）；`node scripts/check-boundaries.mjs` 通过。
- 最终安装 APK：`artifacts/always-on-trial-build.apk`（debug 重签，247 MB，SHA-256 `a2cab36a7da5894c7f9220f354307f0a9ecf130fb625274e57addb328e16644d`）；versionCode 1000 / versionName 0.1.0（debug）；未发布、未上传 GitHub。
- 注：中途 debug APK 因 Gradle zipflinger 对齐占位膨胀到 399 MB；`zip -d META-INF/*` + `zipalign` + `apksigner` 后为 247 MB（见 pitfalls §29）。

### 12.2 真机功能验证

| 项目 | 结果与证据 |
| --- | --- |
| 启动与入口 | 覆盖安装后冷启动正常；宠物页顶栏出现 `AudioLines` 入口；点击进入「全天录音」页；截图 `artifacts/always-on-trial-phone-2.png`、`artifacts/always-on-page-after-restart.png`。 |
| 权限与首次开始 | Android 13 首次点「开始录音」弹通知权限（`POST_NOTIFICATIONS`）；点允许后前端自动继续，`AlwaysOnRecorderPlugin.prepare` 返回 ok；日志 `capture start session=20261225-005311-318 source=VOICE_RECOGNITION device=内置麦克风`；`dumpsys activity services` 显示 `AlwaysOnRecorderService isForeground=true foregroundId=4786`；截图 `artifacts/always-on-trial-phone-4.png`。 |
| VAD 只存候选片段 | 静音 3 s 时无文件；用 Mac `afplay` 逐段回放本人样本 01–05（06 未回放；手机在桌面附近，经室内声学回放，不是线路输入）后出现 chunk。首个 81.1 s 会话（`20261225-005311-318`，仅回放 01_near_A）统计：`recordingMs=81140`、`speechMs=4920`、`savedMs=23360`、`discardedMs=57780`、1 个 chunk 23.36 s / 747,564 B（含 44 B 头）。3 个语音组（3.0 s / 16.96 s / 3.4 s）中只有 16.96 s 一组对应约 20 s 回放主体；另两个 3 s 左右短段来自操作/环境声，**能量 VAD 误把非目标声纳入**，属于已知噪声风险（见 §13）。这也说明低音量回放时 `speechMs` 只计超过门限的帧、`savedMs` 包含缓冲/合并，二者差值大。 |
| WAV 校验与封口修复 | 首次普通停止后发现 `.wav` 头 `RIFF size=36 / data size=0`（WebView 播放器仍能播放并显示 0:23；`afinfo` 逐字节检查暴露）；原因：封口前漏调 `repairPart`。已改为封口前 `repairPart`（重写长度+fsync）再 rename；旧测试文件用同算法补头后 `afinfo` 显示 `WAVE / 1 ch, 16000 Hz, Int16 / 23.36 s / audio bytes 747520`。**修复后复验**：4 h soak 于 05:28:34 通过服务停止动作正常封口 `20261225-012410-013-c0001.wav`（430,764 B）；`RIFF size=430,756 = fileSize-8`、`data size=430,720`、`afinfo` 显示 `WAVE / 1 ch, 16000 Hz, Int16 / 13.46 s / audio bytes 430720`，均正确。 |
| 暂停 / 继续 / 停止 | 会话 `20261225-010107-588`：录音→暂停（`state=paused`，`gaps=[{reason:user_pause,endedAt:null}]`，旧 chunk `c0001` 封口 15.76 s）→继续→播放样本→停止：`state=ended, stopReason=user_stop`；`gaps[0].endedAt` 已填；生成新 chunk `c0002` 18.12 s；`recordingMs=55820, speechMs=5880, savedMs=33880, fileCount=2, totalBytes=1084160`。日志：`ended session=... reason=user_stop`；截图 `artifacts/always-on-paused.png`、`artifacts/always-on-after-resume-stop.png`。 |
| 强制杀进程恢复 | ① 活动录音会话 `20261225-010231-610` 在强杀时留有 `.part`（339,244 B）；重新打开后恢复为 `.wav`（339,244 B，data 339,200 B），session `state=interrupted, stopReason=crash`，补 `gap(crash)` 与 `events(type=recover)`，不自动开录。② 修好插件初始化自动恢复后，再测 `20261225-012343-720`：force-stop 后重启 App **不进入全天录音页**，日志 `AlwaysOnPlugin: recovered on plugin init: 1`，session 直接变为 `interrupted/crash`。 |
| 8 s 上限注入（代替等 30 min） | `debug_limits.json={"maxChunkMs":8000}`；播放两段本人样本，会话 `20261225-005921-749`：生成 `c0001`–`c0004` 四个封口分片，各 **8,000 ms / 256,044 B**（data 256,000 B），随后 `c0005` 继续写入（2.12 s）；`c0003` 含两个 segment（跨切分点）；证明达到阈值先封口旧片、随后新开片且不丢帧。**30 min 真实阈值未等待验证**：同一 `limitMaxChunkBytes` 逻辑由 `30*60*1000*32 = 57.6 MB` 驱动；8 s 注入值由 `debug_limits.json` 提供，只 debug 构建生效。 |
| 低电 / 低存储自动停止 | ① `{"lowBatteryPercent":100}` → 会话 `20261225-010040-201` 约 0.98 s 后 `state=ended, stopReason=low_battery`，`fileCount=0`；② `{"lowStorageBytes":999999999999}` → `20261225-010052-337` 约 0.98 s 后 `low_storage`。测试后删除 `debug_limits.json`；真实 15%/200 MB 阈值未在真机等到（手机 AC 供电、存储充足）。 |
| 本地回放 | 转写列表中 `<audio controls preload="metadata">` 通过 Tauri asset 协议加载；UI 从 `0:00 / 0:23` 起播，进度到 `0:02 / 0:23` 且按钮变暂停；logcat `AudioFlinger_PlaybackThreadExtImpl ... sampleRate:16000 format:5 channelcount:1`（pid 为 WebView）。非只听元数据，确认 AudioTrack 创建。截图 `artifacts/always-on-playback-test.png`。 |
| 删除 | 后端单测覆盖删除 chunk/transcript/空 session 清理与活跃会话保护；UI 单段/当天/全部为「3 s 内再点一次」二次确认；本夜未在真机点删实际 soak 数据（保留证据）；`alwaysOnDelete` 检查活动会话。**真机删除 UI 待补点**。 |
| 手机直连百炼 ASR | 对 `20261225-005311-318-c0001`（23.36 s，747,520 B PCM）从「转写」触发；UI 先显示「正在转写…」，约 5 s 后变成转写文本与影子日记草稿卡（截图 `artifacts/always-on-transcribe-1.png`、`artifacts/always-on-transcribe-2.png`）；`transcripts/…json`: `status=done, error=null, model=qwen-audio-3.1-asr-flash-streaming, audioMs=23360, doneMs=23360, segments=[{idx:0,...}]`。**上传音频仅 23.36 s（0.39 min），1 次调用**。返回文本能读出原样本的「今天下午天气很好…一步一步来，找到办法」，也有漏字/插入（省略部分句子），不保证完整。未做更多音频上传。 |
| 影子日记草稿 | 由 `done` 且非空转写按自然日/时间升序生成，展示在日期分组下方，标「未核验 · 仅摘录」；不做改写，未验证滚动视图的最底部截图（页面代码 + 单测 `shadowDiaryEntries` 覆盖）。 |
| 端侧声纹 | 见 §8：6 段模板注册成功（`AlwaysOnVoiceprint: CAM++ extractor ready dim=192`、`enrolled my voice templates=6 skipped=0`）；9 个分片分析成功（<1 s）；Kotlin 与 Python 同窗口最高分均 **0.411**；截屏 `artifacts/always-on-voiceprint-enrolled.png`、`artifacts/always-on-voiceprint-analyzed3.png`；真机数据为低音量回放，故**无 `疑似我` 正例**，全部「待确认」。未做：他人样本、隐私阈值校准、匿名簇/命名/改判撤销。 |

### 12.3 未验证 / 已知未过项（诚实清单）

- **真实 30 min 切分**、**>5 min 单分片 ASR 分段**、**真实 15%/200 MB 阈值**、**真实来电/其他 App 抢占**、**蓝牙 Mic Mini**、**通知栏「暂停/继续/停止」按钮真机点击**、**锁屏锁屏界面显示内容/隐私**（只验证了锁屏后服务继续+`mWakefulness=Asleep`）、**断网 offline 状态重试**、**无效 Key/限流错误 UI**、**麦克风/备忘录与全天录音互斥真机点击**、**8h soak** 均未完成。不要把 §1–§10 的设计文字或本表已过项扩展成全部 AC 通过。
- **4 h soak 已通过本轮场景**（4 h 4 min 23.8 s 连续录音，见 §12.4）；不等同于 8 h/未插电/其他 OEM 或全部验收项通过。
- **声纹 Gate 0 未做**：无他人样本，无法算 FAR/EER/TPR；所有阈值仅占位；不把「待确认」自动归为他人/我；模板未加密。
- **UI 未全量走查**：只在 1080×2400 真机竖屏看过浅/深色（系统跟随深色）；未在 320 宽/英文长文/巨量分片（>50）下测滚动/虚拟化；没有分页/导出到电脑；没有首次使用引导；没有自动转写队列取消按钮。
- **测试债务**：前端无组件级渲染测试（store/format 有单测）；Kotlin VAD/切分/资源停止依赖 debug 上限与真机日志，无 JVM/Robolectric 单测；APK 里的 sherpa 模型/运行库约 56 MB 未做 ABI 裁剪以外的体积优化，也未在 release 构建验证。

### 12.4 4 h soak：**通过本轮场景**（01:24:10 → 05:28:34，4 h 4 min 23.8 s）

- **条件**：锁屏（`input keyevent 26` 后 `mWakefulness=Asleep`、`mScreenState=OFF`）、插电（`AC powered: true`、电量 100%）、无 SIM 卡、夜间室内安静；**未加系统电池白名单/自启动等特殊设置**，使用 realme 默认 OEM 策略。因插电，本测试**不证明真实耗电曲线**，只验证长时间锁屏存活、数据完整性、无异常停止/自动续录和文件数预算。
- **会话 `20261225-012410-013`**：`startedAt=1798133050013`（01:24:10.013）；约 05:28:34 由 `adb shell run-as dev.sidekick.app /system/bin/am startservice --user 0 -a dev.sidekick.app.always_on.STOP … --es reason user_stop`（App 同 UID、user 0，走服务自身 ACTION_STOP 路径；因锁屏且不知锁屏密码，未在 UI 点击停止，也**没有绕过锁屏**）干净停止，日志 `AlwaysOnRecorder: ended session=20261225-012410-013 reason=user_stop savedMs=13460 files=1`。结束状态：`state=ended, stopReason=user_stop, endedAt=1798147714078`；`recordingMs=14,663,800`（244.4 min，与墙钟一致）、`processedMs=14,663,800`、`speechMs=380`、`savedMs=13,460`、`discardedMs=14,650,340`、`fileCount=1`、`totalBytes=430,720`；`gaps=[]`；chunk `20261225-012410-013-c0001` 封口 13,460 ms / 430,720 B PCM / 4 个语音组（`speechMs=380`——能量 VAD 把夜间 4 次环境短声保存，其余 14,650 s 静音丢弃）；最终 WAV 430,764 B，头校验正确（见 §12.2）。
- **监控**：`artifacts/always-on-soak/monitor.sh` 每 2 min 写 `monitor.log`；`artifacts/always-on-soak/latest.json` 为最后一份 session 副本。统计：**123 条记录**（122 条 recording + 1 条 ended；采样间隔中位数 121 s、最大 121 s，无缺失）；**全程同一 `pid=13294`**、`fg_services=1`、`state=recording`；`battery=100%`、`ac=true` 全程；温度 **18.7–23.8 °C**。`saved_s` 只在 01:24:40（3.0 s）、01:26:41（7.5 s）、02:43:00（10.5 s）、02:51:02（13.5 s）四个时点增长，之后到 05:27:42 保持 13.5 s / 1 文件；**没有出现 >30 min 的 chunk，也没有被 OEM 杀掉或自动重开第二个会话**。05:29:43 监控记录 `state=ended rec_s=14663.8 files=1 sealed=1 open=0 … fg_services=0` 后退出；结束后 `dumpsys activity services` 无 `AlwaysOnRecorderService`，进程仍在但未续录。
- **证据文件（artifacts 不入库）**：`artifacts/always-on-soak/monitor.log`、`artifacts/always-on-trial/soak-final-session.json`、`artifacts/always-on-trial/soak-final.wav`、`artifacts/always-on-soak-wake4.png`（锁屏界面，仅证明测试在锁屏条件；不含任何转写/内容）。本机 `afinfo` 验证见 §12.2。
- **边界**：4 h 4 min 只覆盖「安静夜间 + AC + 无 SIM + 默认 realme 设置 + 无通话/无其他录音抢占」；没有验证 8 h、没有验证未插电耗电/Doze、其他厂商或蓝牙 Mic Mini，也没有在 soak 中途通过 UI/通知栏点暂停/继续（此前单独 UI 会话已验证暂停/继续/停止）。保存量仅 13.46 s，没有触及 30 min 切分；30 min 上限仅通过 8 s debug 注入验证逻辑。

## 13. 风险与后续

- **能量 VAD** 对稳态噪声/操作声会把非人声当候选：本夜首个回放测试会话中，除 16.96 s 的回放主体外还生成了 2 个 3 s 左右的非目标短段；9 个测试分片里 4 段来自 8 s 上限注入、2 段来自暂停/继续、1 段来自强杀恢复，不能把 9 当典型文件数。后续：先分析真实夜间环境分布，再决定提高门限/最短组/持续噪声抑制；模型 VAD（Silero）留待 spike。另注意：`speechMs` 只统计超过阈值的帧，低音量回放时 `savedMs` 可以远大于 `speechMs`（前后缓冲+≤3 s 间隙合并），这是设计口径，但 UI 用户可能需要解释。
- **realme/OPPO OEM 保活**：FGS + 10h partial wake lock + 常驻通知是标准路径；本夜不修改电池白名单，直接观察默认行为：4 h 4 min 锁屏 + AC + 无 SIM 的安静夜间存活（同一 pid/服务全程、无自动续录）。这不证明未插电/Doze/8 h/其他 OEM 或强清理下的存活；若被杀：服务 `START_NOT_STICKY`，不自动续录；重开 App 只恢复 `.part` 并标 `interrupted`。
- **通知操作按钮**：已实现「暂停/停止」「继续/停止」PendingIntent 动作与一次性的「已停止」通知；本夜 UI 按钮实测，通知栏按钮未逐一点击；下次真机手测矩阵。
- **蓝牙 Mic Mini**：未接入，系统路由/强降噪、HFP 16k 音质未实测；服务会记录输入设备名称并在变化时写事件，但无真机数据。`AudioManager.mode` 只看 `IN_CALL/IN_COMMUNICATION/RINGTONE`，实际来电/系统录音抢占是否总进入这些模式需真机来电图验证。
- **端侧声纹**：运行库/模型/推理链路真机跑通，但缺他人样本、缺预注册、缺真人近场新录音正例；回放域偏移导致本人分数低，说明阈值不可拍脑袋。隐私上 `enroll` 样本与模板为明文私有文件，尚未做加密/安全删除/权限审计。运行时使 debug APK 增加约 53 MB（压缩后）；release 需关注 ABI 裁剪（当前只 arm64）与 Play/应用市场体积。仅 arm64，x86 模拟器不支持声纹。
- **百炼 ASR 长音频/费用/限流**：5 min 分段缓存可重试，但未用 >5 min 真音频实测；`MAX_AUDIO_PER_RUN_MS=20 min` 是本地安全阀，非账户预算硬上限。实扣以百炼账单为准；不要连续点重转写上传重复音频。断网/无效 Key 的 UI 状态尚未真机演练。
- **数据与版本**：本夜 APK 是 debug 构建、versionCode 1000 / versionName 0.1.0（用 release 证书重签才能 `-r -d` 覆盖保留数据；这不等于可发布 release 包）。`gen/`、`artifacts/`、大型 sherpa 二进制不入库；生产化需按 release 流程重新打包并确认依赖许可清单。
- **P0 明文存储**仅 App 私有目录 0600/0700；正式版按 voice-diary 加密方案，本期不做 Keystore。上传边界：ASR 只上传已封口分片 PCM；本夜唯一真机上传 23.36 s；声纹全本地。

## 14. 分阶段开发计划（完整版见晨间交付）

| 阶段 | 内容 | 验收出口 |
| --- | --- | --- |
| M0 夜间先导（已实现，验证见 §12） | Kotlin FGS + VAD chunk + manifest/recover；Rust store/ASR；手机页；真机验证与 ≤4 h soak；端侧声纹注册/窗口分析（缩小版） | 核心闭环真机有证据；4 h soak 结果与未过项如实列出 |
| M1 先导收口（待做） | UI 精修（首次使用/权限引导、设置入口、重试/取消队列、离线状态）、通知栏按钮/来电/互斥真机矩阵、蓝牙 Mic Mini、真实阈值验收、默认电池白名单指引、8h 门槛 | PRD AC-1~AC-8 真机通过；无自动续录/丢失；soak 达标 |
| M2 声纹试点（部分完成，待做） | 已做：端侧 embedding + 6 段注册/窗口分析/待确认保守策略。待做：真实近场/他人样本采集、匿名簇/命名、他人长期模板、改判一步入库 + 撤销、条件匹配、删除/重置/导出、另一 AI 评估与 Gate 0 预注册校准 | PRD FR-12~16、NFR-11~12、AC-9~11 有数据；不设硬阈值前绝不宣称识别通过 |
| M3 先导封版（待做） | 稳定化、release 构建（含 ABI/模型依赖与许可、版本号、体积）、真实日记价值评估、文档/打包/验收 | 先导三问有结论；决定是否进入 voice-diary S1 |
