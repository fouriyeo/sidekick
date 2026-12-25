# Sidekick 事件协议

当前用于局域网 MVP：WebSocket 文本帧 + 麦克风/备忘录二进制帧。文本消息是 JSON，用 `type` 区分；音频帧按 session 路由，**不广播**。

> 这篇回答：所有已实现消息的类型、字段语义与兼容规则。
> 不包含：麦克风消息与 `SK01` 帧格式（唯一归属 [docs/engineering/protocol-audio.md](../docs/engineering/protocol-audio.md)）、云端识别与用量（[asr-cloud-bailian.md](../docs/engineering/asr-cloud-bailian.md)）、备忘录管道（[memo-pipeline.md](../docs/engineering/memo-pipeline.md)）、发现（[lan-discovery.md](../docs/engineering/lan-discovery.md)）。

服务端把 `chat` / `system` / `status` / `desktop.status` / `usage` / `mic.*` / `key.*` 控制消息广播给所有已连接客户端（调试可见）；`status.request` 只回一次当前快照（`status` + `desktop.status`）；`focus.request` 由桌面处理并回 `focus.result`；`key.request` 由桌面校验后合成按键并回 `key.result`；麦克风音频帧只进入对应会话缓冲。MVP 阶段无鉴权。

## 连接

- 地址：`ws://<电脑IP>:<端口>/ws`；端口由桌面端在候选端口（默认 `47810`）中取第一个可用的
- 手机一般不用手填：App 启动后通过局域网 UDP 发现自动拿到电脑地址与真实端口，详见 [docs/engineering/lan-discovery.md](../docs/engineering/lan-discovery.md)
- 编码：UTF-8 JSON 文本帧，一条消息一帧

## 鉴权（auth.*，v1 追加）

LAN 客户端连上 `/ws` 后，桌面先发 `auth.required {nonce, desktopId}`；手机必须先用一次性码或长期 token 完成挑战应答，**之后才进入正常消息**。桌面本机回环客户端（127.0.0.1/::1）直通。

| 方向 | type | 字段 |
| --- | --- | --- |
| 桌面 → 手机 | `auth.required` | `nonce`、`desktopId`、`ts` |
| 手机 → 桌面 | `auth.pair` | `code`（6 位）、`deviceId`、`deviceName`、`ts` |
| 手机 → 桌面 | `auth.token` | `deviceId`、`proof`、`ts` |
| 桌面 → 手机 | `auth.ok` | `deviceId`、`desktopId`、`token`（仅配对时）、`ts` |
| 桌面 → 手机 | `auth.error` | `code` ∈ `pair_failed` / `unauthorized` / `bad_request`、`message`、`ts` |

- 二维码内容：`http://<ip>:<port>/?pair=<6 位码>`；码 5 分钟有效、错 3 次作废、成功即作废。
- `proof = sha256(token + nonce)`；`auth.ok` 的 `token` 只在下发时出现，之后不上线。
- 未鉴权连接只会收到 `auth.required`，不订阅广播、不拿 AI/桌面状态；发其它消息回 `auth.error` 并断开。
- 这是身份鉴权，不是加密；局域网仍是明文 WS。

## 消息类型

### chat

双向聊天消息。

```json
{ "type": "chat", "from": "desktop", "text": "hello", "ts": 1730000000000 }
```

- `from`：`desktop` 或 `phone`；`ts`：毫秒时间戳

### system

服务端生成的系统提示（连接、断开等）。可选 `clients` 字段表示当前在线客户端数（含桌面本机窗口与网页预览；旧服务端不发送，旧客户端忽略）。

```json
{ "type": "system", "text": "客户端已连接，当前 2 个", "clients": 2 }
```

### status

AI 联动状态（桌面 → 手机）。桌面把 DSH 的聚合状态与会话列表广播给所有已连接客户端；手机用聚合四态驱动宠物，用 `sessionList` 渲染会话列表。

```json
{
  "type": "status",
  "v": 1,
  "source": "dsh",
  "state": "working",
  "sessions": 1,
  "resume": null,
  "remainingMs": null,
  "sessionList": [
    {
      "id": "…",
      "title": "修复登录",
      "source": "dsh",
      "state": "working",
      "askKind": null,
      "tool": "bash",
      "lastEventAt": 1730000000000,
      "completedAt": null
    }
  ],
  "ts": 1730000000000
}
```

- `state`：`idle` / `working` / `asking` / `completed`（产品里的静态 / 工作中 / 等你决定 / 完成）；`source`：`dsh`（P0），后续 `claude-code` / `qoder`
- `sessions`：进行中的顶层会话数；只用于桌面调试，手机不展示数字
- `resume` / `remainingMs`：仅 `completed` 有值；桌面 3 秒后补发该状态，手机也可用 `remainingMs` 本地兜底倒计时
- `sessionList`：可选，最多 50 条；旧版桌面不发送，旧版手机忽略
  - `id`：DSH 会话 id（不透明，≤128）；`title`：单行 ≤80 字符，可空；`source`：P0 恒为 `dsh`
  - `state`：`idle` / `working` / `asking`；**不含 completed**，完成态由 `completedAt` 推导
  - `askKind`：`approval` / `question` / null
  - `tool`：可选，仅 `state=working` 有值；粗粒度枚举白名单 `bash` / `read` / `edit` / `search` / `web` / `agent` / `plan` / `tool`。桌面桥对未知值折叠为通用 `tool`（不保留原文），手机端对未知值/非 working 归一为 `null`
  - `lastEventAt`：最近有意义事件的桌面时钟 ms；`completedAt`：最近一轮完成的桌面时钟 ms，null 表示没有完成记录
- 隐私：只同步会话 id、标题、状态、askKind、时间与粗粒度工具类别；**不读取/外发**提示词、回复、工具参数、文件路径、模型名或工具名原文
- 新客户端连接、手机发 `status.request` 时，桌面立即回当前快照（含 `sessionList`）；旧手机按未知类型/未知字段忽略

### status.request

手机 → 桌面，请求一次当前状态快照；桌面收到后回一条 `status`。

```json
{ "type": "status.request" }
```

### desktop.status

电脑侧就绪状态（桌面 → 手机），给手机首用清单的 ③ 百炼 Key / ④ 辅助功能提供真实完成态。只含布尔与时间戳，**不含 Key、掩码、路径或任何内容**。

```json
{
  "type": "desktop.status",
  "v": 1,
  "asrConfigured": true,
  "asrHasKey": true,
  "accessibilityTrusted": true,
  "ts": 1730000000000
}
```

- `asrConfigured`：百炼已配置完整（已同意 + 已存 Key + 地址/模型校验通过）；`asrHasKey`：Key 已保存（允许「已保存但配置不完整」的中间态）；`accessibilityTrusted`：macOS 已授权辅助功能（非 macOS 恒为 false）
- 发送时机：新客户端连接时直发一条；手机发 `status.request` 时随 `status` 快照一起广播
- 旧桌面不发送：旧手机忽略未知类型；旧桌面/未收到时手机 ③④ 显示「在电脑上完成」，**不伪造完成态**

### usage.request / usage

手机用量页请求一份 Token 用量快照（桌面 → 手机）。桌面只读本机 DSH cost-meter 账本后广播聚合结果；不含提示词、回复、工具参数、文件路径、cwd。模型 ID 是否下发受「在手机显示模型分组」开关控制（D83）。

```json
{ "type": "usage.request", "v": 1, "range": "7d", "ts": 1730000000000 }
{
  "type": "usage",
  "v": 1,
  "ts": 1730000000000,
  "data": {
    "range": "7d",
    "generatedAt": 1730000000000,
    "summary": {
      "tokens": 481854387, "input": 3017736, "output": 1247899,
      "cacheRead": 471288704, "cacheWrite": 0, "reasoning": 0,
      "costCnyMicros": 29842039, "estimatedCostMicros": 0,
      "costSource": "ledger", "calls": 1939, "sessions": 15,
      "cacheHitPct": 98.15
    },
    "previous": { "tokens": 0, "costCnyMicros": 0, "costSource": "unknown" },
    "days": [
      { "date": "2026-11-05", "tokens": 481854387, "input": 3017736,
        "output": 1247899, "cacheRead": 471288704, "cacheWrite": 0,
        "costCnyMicros": 29842039, "calls": 1939 }
    ],
    "groups": {
      "clients": [ { "key": "dsh", "label": "DeepSeek Harness", "tokens": 481854387,
        "costCnyMicros": 29842039, "sharePct": 100, "costSource": "ledger" } ],
      "sessions": [],
      "models": [ { "key": "opencode-go:deepseek-v4.1-flash",
        "label": "deepseek-v4.1-flash", "tokens": 481000000,
        "costCnyMicros": 29800000, "sharePct": 99.8,
        "modelId": "deepseek-v4.1-flash", "provider": "OpenCode Go",
        "price": { "inputCnyPerM": 0.288, "outputCnyPerM": 0.067,
          "cacheReadCnyPerM": 0.227, "cacheWriteCnyPerM": 0, "source": "seed" } } ],
      "modelsHidden": false
    },
    "pricing": {
      "source": "remote", "updatedAt": 1730000000000, "lastAttemptAt": 1730000000000,
      "lastError": null, "stale": false, "autoRefresh": true,
      "modelCount": 548, "fxCnyPerUsd": 6.6723, "fxSource": "ledger",
      "mobileModels": true
    },
    "coverageDays": 6,
    "ledger": { "available": true, "reason": null }
  }
}
```

- `range`：`today` / `7d` / `30d` / `180d`；非法值按 `7d`。`summary` / `days` / `groups` 与桌面 `token_usage_stats` 返回结构同构；金额单位人民币微元（1 元 = 1,000,000），`costSource` 为 `ledger` / `estimated` / `mixed` / `unknown`。
- `previous` 是上一等长周期，用于对比；`coverageDays` 是区间内实际有数据的天数。
- 关闭「在手机显示模型分组」时 `groups.models` 为空数组、`groups.modelsHidden = true`；`status.sessionList` 仍不含模型名（D78 不变）。
- 旧手机忽略未知类型；旧桌面不发送 `usage`，不影响聊天/麦克风/状态。

### focus.request / focus.result

手机点「等你决定」的会话时，请求电脑把对应软件切到前台（没开则启动）。桌面只接受 `source = dsh`，应用名硬编码映射，不接受手机传来的应用路径。

```json
{ "type": "focus.request", "v": 1, "requestId": "f-…", "source": "dsh", "sessionId": "…", "ts": 1730000000000 }
{ "type": "focus.result", "v": 1, "requestId": "f-…", "source": "dsh", "ok": true, "error": null, "ts": 1730000000001 }
```

- `requestId`：手机生成，用于把结果对回发起方；`ok=false` 时 `error` 只回错误码：`bad_request` / `rate_limited` / `unsupported_source` / `unsupported_platform` / `launch_failed`
- 桌面全局 1.5s 限频；不自动回答、不发送任何内容

### key.request / key.result

语音输入的结果卡片上，用户主动点「回车」或「清空」时，请求电脑在**最近一次插入文本的目标应用**里合成一次按键。**不自动发送**：只有用户点按才发生。

```json
{ "type": "key.request", "v": 1, "requestId": "k-…", "session": "mic-session-uuid", "action": "enter", "ts": 1730000000000 }
{ "type": "key.result", "v": 1, "requestId": "k-…", "action": "enter", "ok": true, "error": null, "ts": 1730000000001 }
```

- `action`：`enter`（Return）或 `clear`（`⌘A` + `Delete` 清空整个输入框）；其它值回 `bad_request`
- `session`：必须是最近一次 `mic.result(outcome=inserted)` 的会话，且只认发起该会话的连接
- 安全闸门：目标应用必须是插入时记录的前台应用（否则 `target_mismatch`）、不能是密码/安全输入框（`secure_input`）、桌面辅助功能必须已授权（`accessibility_off`）；非 macOS 回 `unsupported_platform`
- 时效与限频：最近一次插入后 30 秒内有效；成功一次即作废；桌面全局 500ms 限频
- `ok=false` 时 `error` 只回错误码：`bad_request` / `no_target` / `session_mismatch` / `target_mismatch` / `secure_input` / `accessibility_off` / `send_failed` / `rate_limited` / `unsupported_platform`
- 结果不含文本、应用名与按键序列；旧版桌面会把 `key.request` 当普通文本广播，解析方按未知类型忽略

## 麦克风消息（v1，已实现）

语音识别只由桌面直连百炼，手机不接触 API Key，失败直接报错、不回退本机。消息为 `mic.start` / `mic.ready` / `mic.partial`（`text` 为完整可见文本，可选 `confirmed` 是已定稿前缀）/ `mic.result`（可选 `polish { applied, reason, ms }`）/ `mic.state` / `mic.error` / `mic.stop` / `mic.cancel`；音频是 `SK01` 二进制帧（`magic + version + flags + session UUID + sequence + PCM16`），只按 session 进入内存缓冲、**绝不广播**；`mic.stop` 的 `reason` 为 `release` / `cancel` / `timeout` / `background` / `disconnect` / `mic_lost`，只有 `release` / `timeout` 转写；单端重复 `mic.start` 以最新会话为准，异端回 `mic.error(session_busy)`；`mic.cancel` 是权威中止（桌面人工/`maxMs + 3s` 看门狗），手机收到必须停采集；取消不转写、不插入、不写用量。

**字段、帧布局、状态机、测试要点以 [docs/engineering/protocol-audio.md](../docs/engineering/protocol-audio.md) 为唯一事实源，本文不再复制。**

## 麦克风遥控（mic.remote*，v1 追加）

桌面全局快捷键（手机当麦克风）用的三条消息，**会话本身仍是 `mic.start`/`mic.stop`**，音频、转写、插入链路不变：

| 方向 | 类型 | 字段 | 说明 |
| --- | --- | --- | --- |
| 桌面 → 手机 | `mic.remote` | `requestId`（≤64）、`action`: `start`\|`stop`\|`cancel`、`ts` | **只允许桌面后端（快捷键）发起**，绝不接受 WS 客户端触发；LAN 连接已要求先完成 `auth.*` 鉴权（本机回环直通） |
| 手机 → 桌面 | `mic.remote.ack` | `requestId`、`action`、`ok`、`code`、`ts` | 命令回执；`code` ∈ `remote_disabled` / `not_pet_page` / `standby_off` / `notification_denied` / `service_failed` / `busy` / `permission_denied` / `audio_blocked` / `not_recording` / `disconnected` / `cancelled` / `mic_start` / `bad_request` |
| 手机 → 桌面 | `mic.remote.status` | `enabled`、`standby`、`ready`（可选）、`ts` | 手机连上、开关/页面/前后台变化时上报；`standby` 表示后台待命 FGS 已挂起；`ready` 表示此刻可立即开麦（`enabled && (standby || 前台宠物页)`），缺省时旧客户端按 `enabled` 处理 |

- 另有一条轻量电平 `mic.level`（手机 → 桌面，随音频帧约 8Hz）：`{session, level: 0..100, ts}`，只用于顶部状态条的波形，不广播、不落库。

- 手机未就绪（`ready=false`）时，桌面端多来源麦克风路由器可在自动模式下 0ms 跳过手机并切到电脑外接或内置麦；只在手机被命中且恰好 1 台就绪时下发 `mic.remote`。
- 手机回执只带稳定错误码，不带任何内容；桌面 2s 等不到 ack 就按「手机没有响应」提示。

## 日记导出（diary.export.*，v1，已实现）

桌面把某一天的手机声音拉到电脑 `~/.sidekick/exports/YYYY-MM-DD/`。说一段/原声由桌面已有镜像直接复制；连续记录只在手机，走下面的只读拉取。导出请求会发给所有已连接 WS 客户端（桌面自身 WKWebView 也有一条本地 WS），只有手机内置 Rust 会应答。

| 方向 | 类型 | 字段 | 说明 |
| --- | --- | --- | --- |
| 桌面 → 所有客户端 | `diary.export.request` | `v:1`、`requestId`（UUID）、`day`（`YYYY-MM-DD`）、`fromMs`、`toMs`（本地日界的毫秒时间戳，半开） | 2.5s 内等首包，整体 60s 超时；桌面只接收同一 `requestId` 的事件 |
| 手机 → 桌面 | `diary.export.manifest` | `requestId`、`items:[{id,startedAt,bytes}]` | 仅列 `sealed` 且音频文件存在的分片，按 `startedAt` 升序 |
| 手机 → 桌面 | `diary.export.chunk` | `requestId`、`itemId`、`offset`、`data`（base64，原始 WAV 字节，约 48 KB/块） | 桌面按 offset 写入临时 `.part`，不完整不发布 |
| 手机 → 桌面 | `diary.export.item.end` | `requestId`、`itemId`、`bytes` | 校验字节数并 rename 为 `HHMMSS_连续记录_<chunkId>.wav` |
| 手机 → 桌面 | `diary.export.done` | `requestId`、`ok`、`count` | 结束导出 |
| 手机 → 桌面 | `diary.export.error` | `requestId`、`error` | 单个失败如实上报；说一段仍保留已复制文件 |

导出文件名：`HHMMSS_说一段_<安全标题>_<id前8>.wav`；标题以「原声」开头或 `aiStatus=="hifi"` 时为 `HHMMSS_原声_<安全标题>_<id前8>.wav`；连续记录为 `HHMMSS_连续记录_<chunkId>.wav`。桌面 UI 在日记页「导出声音」与记录详情「导出音频」；QA 无界面触发：启动桌面时设 `SIDEKICK_QA_EXPORT_DAY=YYYY-MM-DD`（报告写到 `SIDEKICK_QA_EXPORT_REPORT`，默认 `/tmp/sidekick-export-report.json`），正常使用不设置。

## 高保真原声与实时麦克风（hifi.* / SK03，v1，已实现，D169）

独立于 16 kHz `mic.*`/SK01 ASR 链路。手机原生 48 kHz mono PCM16：录一段原声由 Rust 封装成 WAV 写入 `memo`（`aiStatus="hifi"`，标题 `原声 · HH:mm`，不经过 ASR/LLM，可镜像/导出）；「给电脑当麦克风」把同一 48 kHz 原声实时送到桌面虚拟输入设备（优先 BlackHole 2ch）。

| 方向 | 类型 | 字段 | 说明 |
| --- | --- | --- | --- |
| 手机 → 桌面 | `hifi.live.ask` | `session`（UUID）、`sampleRate:48000`、`channels:1`、`frameMs:20` | 请求预约虚拟设备 |
| 桌面 → 手机 | `hifi.live.ready` | `session`、`ok`、`deviceName`；失败时 `code`（`no_virtual_mic` / `busy`）、`message` | 3s 内等 ready；无虚拟输入或正忙不下发音频 |
| 手机 → 桌面 | `hifi.live.begin` | `session`、`sampleRate`、`channels`、`frameMs`、`source` | 手机原生 FGS 已进入 live 后发送；桌面开始 AudioQueue 输出 |
| 手机 → 桌面 | `hifi.live.end` | `session`、`reason`、`frames`、`bytes` | 手机停止（通知/页面/桌面 stop/异常）；桌面清 active |
| 桌面 → 手机 | `hifi.live.stop` | `session`、`reason`（`desktop_stop` / `output_failed` / `device_failed`） | 桌面停止或输出初始化失败；手机停止原生服务并回 `hifi.live.end` |
| 手机 → 桌面 | `hifi.live.abort` | `session` | 取消尚未 begin 的预约 |

二进制实时帧 `SK03`（手机 → 桌面）：`magic "SK03"(4)` + `session UUID 16 字节` + `sequence u32 BE` + `payload PCM16`（48 kHz mono LE，20 ms = 1920 B；帧总长 24–16408 B，payload 必须偶数）。首尾帧不足 20 ms 时按 2 字节对齐发送。音频只走局域网、不落盘、不进聊天广播；桌面只接受当前 active session 的帧。手机用 foreground service（microphone）保持采集，通知栏可停止；临时原始文件在 `hifi/tmp`、实时文件在 `hifi-live`，会话结束清理（先停服务再删文件）。字段细节与验证见 [docs/engineering/audio-pipeline.md](../docs/engineering/audio-pipeline.md#16-高保真原声与手机实时虚拟麦克风d169)。

## 规划中的事件（均未实现）

以下类型只是名称与用途预留，当前**任何一端都不发送**；实现时先补本文与 `protocol-audio.md` 的字段表，再改两端解析：

| 类型 | 预留用途 |
| --- | --- |
| `ask` | AI 需要用户决策（权限确认、反问），带 `id` 与 `options` |
| `answer` | 用户对 `ask` 的回复，通过 `id` 配对 |
| `notify` | 单向通知（任务完成等），带 `level` |
| `input` | 用户回传（语音文字、快捷指令等），带 `kind` |

## 语音备忘录（memo.*，已实现）

手机是唯一写者，电脑只读镜像。所有 `memo.*` 控制消息都**不进入聊天广播**；Key、token、音频 ack 通过定向发送只回发起连接；配对结果由手机 Rust 直接落盘，Key 不进 WebView。管道细节见 [memo-pipeline.md](../docs/engineering/memo-pipeline.md)。

### 配对（一次性 6 位码）

> 先通过 §鉴权（auth.*）；本节的 memo token 是备忘录同步的二级授权，不替代 WS 鉴权。

- 桌面「语音 › 手机备忘录 › 配对手机 / 发送 Key」调用 `memo_pair_code_create` 生成 6 位码，2 分钟有效、错 3 次作废。
- 手机 → 桌面：`memo.pair.request {code, deviceId, deviceName}`；桌面 → 手机（定向）：`memo.pair.result {ok, token, key}`。
- 失败时 `ok:false` + `error`。`key` 可能为 `null`（电脑没配百炼）。手机把 token/Key 存 App 私有目录（MVP，Keystore 留 P1）。

### 同步

手机连上电脑后先 `memo.hello {deviceId, token}`，再推未同步条目：

- `memo.push {memos:[...]}`：元数据批量（≤50/批），电脑 upsert 后回 `memo.push.ack {ids}`；墓碑用 `deletedAt`。
- `memo.audio.begin {memoId, bytes, sha256}` → 电脑回 `memo.audio.begin.ack {memoId, offset}`；音频分块用二进制 `SK02` 帧：`SK02` + `memoId` 长度(u16 LE) + `memoId` + `offset`(u64 LE) + payload。
- 每块电脑回 `memo.audio.ack {memoId, offset}`；偏移不连续直接 `memo.error`。
- `memo.audio.commit {memoId}` → 电脑校验大小与 sha256，回 `memo.audio.committed {memoId, ok}`；手机收到 `ok:true` 才写 `synced_at`。
- `memo.delete {memoId}` 可显式墓碑；当前实现也接受 `memo.push` 里的 `deletedAt`。

未配对连接发 `memo.push/audio.*` 一律 `memo.error{code:"sync_failed"|"audio_*_failed"}`，不落库。同步是手机单写者，不做 CRDT/双向编辑。

## 英语角词库（word.*，已实现）

词库是**双向同步**：桌面与手机各自持有本地 SQLite，连上后合并。WS 先过 §鉴权；词库层再复用备忘录配对令牌（先 `memo.hello` 或直接带 token 的 `word.hello`）；未配对一律 `word.error{sync_failed}`，不落库。合并是字段级、幂等的（见 `docs/engineering/english-corner.md §5`）。

- 握手：手机 → 桌面 `word.hello {deviceId, token, since}`；桌面校验后回 `word.hello.ack {ok}`，随后分批下发快照。
- 下行：桌面 → 手机 `word.snapshot {words:[…], done, serverNow}`，每批 ≤100 条，`updatedAt > since`（含 90 天内墓碑）；`done:true` 时手机把游标设为 `serverNow`（桌面时钟权威）。
- 上行：手机 → 桌面 `word.push {words:[…]}`（≤200/批，只发本地 dirty 条目）→ `word.push.ack {ids, cursor}`。
- 变更广播：任一端变更后桌面广播 `word.changed {words:[…]}` 给其他已配对连接。
- 词条字段：`id`（=归一化词形）、`word`、`normalized`、`status`（pending/ready/failed）、`explanation`（对象或 null）、`note`、`context`、`source`、`createdAt`、`updatedAt`、`explainedAt`、`deletedAt`、`model`、`promptVersion`、`rev`、`lastError`。
- 隐私：只同步词条本身；不同步剪贴板历史、设备信息、音频。日志不打印词条正文。

## 实现映射（当前代码）

- 桌面服务端：`app/src-tauri/src/desktop_server.rs`（axum `/ws`、动态端口、UDP 发现、麦克风会话）
- 桌面 UI：`app/src/desktop/lib/ws-client.ts`（本机回环）；麦克风状态浮层 `desktop/features/mic-receiver`
- 手机 App：`app/src-tauri/src/mobile_client.rs`；前端通过 `connect_server` / `send_chat` / `mic_*` 命令与 `conn` / `chat` 事件通信
- 麦克风协议：`app/src-tauri/src/mic_protocol.rs`、`app/src/protocol/messages.ts`、`audio-frame.ts`（细节见 [protocol-audio.md](../docs/engineering/protocol-audio.md)）
- 结果卡片手动按键：`app/src-tauri/src/desktop_keys.rs`（安全闸门/按键计划/目标注册表）、`desktop_server.rs`、`mobile_client.rs`、`app/src/mobile/features/mic/mic-store.ts`
- 英语角：`app/src-tauri/src/word/`（desktop/mobile/sync/llm/usage/db）、`app/src/protocol/words.ts`、`app/src/desktop/features/words/`、`app/src/mobile/features/words/`
- 云端识别：`app/src-tauri/src/asr_config.rs`、`asr_keychain.rs`、`asr_cloud.rs`、`bailian_asr.rs`、`asr_usage.rs`、`asr_pricing.rs`（见 [asr-cloud-bailian.md](../docs/engineering/asr-cloud-bailian.md)）
- 局域网发现（UDP，非本协议）：`app/src-tauri/src/discovery.rs`，报文与算法见 [lan-discovery.md](../docs/engineering/lan-discovery.md)
- AI 状态：`app/src-tauri/src/dsh_hook.rs`（回环接收/聚合/广播/快照）、`app/src/dsh-hook/sidekick-hook.mjs`、`app/src/mobile/features/pet/ai-status.ts`（手机四态）
- AI 会话列表：`app/src/mobile/features/sessions/`；focus 唤起：`app/src-tauri/src/app_focus.rs`、`desktop_server.rs`、`mobile_client.rs`
- 首用清单电脑侧状态：`desktop_server.rs`（`desktop_status_message` / 新连接直发 / `status.request` 广播）、`app/src/protocol/messages.ts`、`app/src/mobile/features/first-use/store.ts` 与 `settings/more-page.tsx`
- 手机浏览器落地页：`app/src-tauri/mobile/index.html`（仅调试/下载入口，不是正式客户端）
