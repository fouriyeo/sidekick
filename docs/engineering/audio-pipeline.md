---
doc: engineering/audio-pipeline
title: 麦克风音频链路方案
status: active
updated: 2026-12-04
load: on-demand
owner: engineering
---

# 麦克风音频链路方案

> 这篇回答：手机按住说话与桌面快捷键多源采集（手机 / 外接耳机 / 电脑内置）→ 桌面百炼转写 → 输入到当前应用的端到端链路，以及 macOS 文本输入与安全边界。
> 不包含：消息字段与二进制帧（见 [protocol-audio.md](./protocol-audio.md)）、百炼会话/Key/错误码/用量口径（见 [asr-cloud-bailian.md](./asr-cloud-bailian.md)）、产品规则与文案（见 [mic PRD](../prd/mic/PRD.md) / [SPEC](../prd/mic/SPEC.md)）。
> 状态：手机云端链路与桌面多源路由（macOS AudioQueue + CoreAudio）已实现；真机/真窗口/耳机热插拔验收待补。

## 1. 范围与非目标

**范围**：手机采集 16kHz 单声道经局域网 WS，或桌面快捷键经 `mic_router.rs` 选择可用手机 / macOS 本地输入设备（`AudioQueue` 直接输出 16kHz PCM16） → `mic_session.rs` 单会话核实时转发百炼 → 流式回显中间文本 → 松手/停麦后落字；全链路状态回传手机与桌面 HUD。

**非目标**：本机/离线转写（whisper 已下线）、多厂商云端 ASR、后台录音、录音历史/回放/落盘、蓝牙传输（P2）。

## 2. 端到端流程

```text
手机麦克风
  → WebView getUserMedia，16kHz / mono / 2048 samples（约 128ms）PCM16
  → Tauri 命令 mic_frame（base64 PCM，Rust 组二进制帧）
  → WS 二进制帧（局域网，magic=SK01）
  → 桌面 axum 按 session 追加到内存缓冲
  → 会话开始读 asr.json（含本地 Key）；未同意/未配置/无 Key → mic.error
  → 百炼 WebSocket：run-task → task-started → 二进制 PCM → result-generated
  → mic.partial 50ms 节流回显手机/桌面
  → mic.stop(release/timeout) → finish-task → task-finished
  → 记 usage → 可选后置整理（≤1.2s，失败/超时回退原文）→ 最终文本一次性落字（剪贴板 + Cmd+V / 仅复制）
  → mic.result 回传手机 + 桌面浮层
  → 用户在结果卡片点「回车/清空」→ key.request → 校验目标窗口/密码框/辅助功能
  → core-graphics 合成 Return 或 ⌘A+Delete → key.result 回传手机 + 桌面浮层

异常兜底（两条都不转写、不插入）：
  桌面浮层点「取消录音」→ 本机 WS mic.cancel → 服务端 take active + abort 百炼
    → 广播 mic.state(cancelled) + mic.cancel(reason=desktop) → 手机停本地采集
  maxMs + 3s 没收到 mic.stop（手机卡死/停止消息丢失）→ 服务端看门狗 abort 百炼
    → 广播 mic.state(cancelled) + mic.cancel(reason=timeout)
```

关键点：

- 音频不经过 WebView 的 `new WebSocket`（混合内容限制），由 Rust 发送；桌面**不广播**音频，只在内存里按 session 路由。
- 音频在转写完成/失败/取消后立即丢弃，不写临时 WAV、不回退本机。
- 控制消息仍是 JSON；取消类 `mic.stop` 不转写。电脑端始终可以中断：浮层「取消录音」+ `maxMs + 3s` 看门狗，避免「桌面显示正在听但没有收尾」。
- 手机一次只允许一个启动中的会话（ref + lifecycle token）；启动中松手不会进入录音，桌面最多看到一个已取消的会话。
- 字段、状态机、超时、缓冲上限以 [protocol-audio.md](./protocol-audio.md) 为唯一事实源；云端会话细节见 [asr-cloud-bailian.md](./asr-cloud-bailian.md)。

## 3. 采集方案

使用 WebView `getUserMedia` + `ScriptProcessor(2048)`，在 Realme/WebView 103 实测可用：

- 优先创建 `AudioContext({ sampleRate: 16000 })`；设备拒绝时回退默认采样率，并用连续线性重采样到 16k。
- 每块 PCM16 立即通过 `mic_frame` 交给 Rust，不在 JS 缓存整段；避免 base64 WAV 和临时文件。
- Tauri 移动端需要 `on_permission_request` 允许 `Microphone`；manifest 声明 `RECORD_AUDIO` / `MODIFY_AUDIO_SETTINGS`。
- 首次使用前展示 3 行权限说明；拒绝后显示系统设置步骤，不重复弹系统框。

不采用 Kotlin `AudioRecord` 插件：当前采集稳定性、格式与 60 秒录音已满足 P0；若出现爆音/延迟问题再切换。

> 2026-11-14 增补：为了验证「手动选麦」，另加了设置页实验卡片（Kotlin `AudioRecord` + `setPreferredDevice`）；按住说话仍走上面的 WebView 链路。结论与边界见 [mic-selection.md](./mic-selection.md)。

## 4. 音频格式

- 16kHz / 单声道 / 16bit / 小端。
- WebView 103 的 `ScriptProcessor` buffer 必须是 2 的幂；2048 samples ≈ 128ms，约 8 帧/秒。
- 局域网带宽约 32KB/s；10 秒语音约 320KB；不落盘。
- 转发百炼时去掉 `SK01` 28 字节头，只发 PCM16 payload；不重采样、不重编码。

## 5. 传输

- 复用现有 WS 通道：音频走二进制帧，控制消息走 JSON；编码器/解析器在 `mic_protocol.rs`。
- 音频帧只按 session 追加到内存缓冲，**绝不广播**；未知 session/非 owner 直接丢弃。
- 单会话约束、`mic.stop` 的 owner + session 校验、65 秒 / 2.2MB 缓冲上限、单帧 64KB 上限、看门狗取值，全部见 [protocol-audio.md](./protocol-audio.md)。

## 6. 云端转写

- 桌面直连百炼 WebSocket：模型与默认参数、`run-task`/`finish-task`、句子组装、错误码、usage 记账口径见 [asr-cloud-bailian.md](./asr-cloud-bailian.md)。
- 本链路只负责三件事：`task-started` 前缓存、收到后补发并实时转发 PCM；把可见文本按 50ms 节流回显；收尾时调用统一落字 `desktop_mic::insert_transcript`。
- 未同意/地址或模型无效/无 Key → `mic.error`，不建立会话；失败不插入、不重试、不切换引擎。

## 7. 文本输入（macOS）

### 7.1 目标应用校验

1. 录音开始时记录前台应用（bundle id + display name）。
2. 插入前再次读取前台应用；bundle id 不一致 → 不自动输入，只复制。
3. `IsSecureEventInputEnabled()` 为真（密码框等）→ 只复制。
4. 辅助功能未授权 → 只复制，并提示在设置里授权。
5. 读取焦点 UI 元素是否为可编辑输入框为 P1；当前用前台应用 + 安全输入两道检查。
6. 以上任一不满足，桌面浮层显示“已复制”，手机显示原因。

### 7.2 输入方式

- 首选：辅助功能权限 + `arboard` 写剪贴板 + `core-graphics` 合成 `Cmd+V`（keycode 9 + Command）。
- 备选：仅复制，用户手动粘贴；不直接改目标控件值（兼容性差、可能破坏撤销）。
- **绝不自动发送 Return/Enter**；只有用户在手机结果卡片主动点按「回车」时，才在最近一次插入的目标窗口里合成一次 Return（见 7.3）。
- 输入后系统撤销（⌘Z）应能撤回该段文本；不做自建撤销栈。
- 权限被拒/未授权：不阻塞录音与转写，只降级。设置页提供“请求权限 / 打开系统设置 / 在 Finder 中显示当前程序 / 重新检测”。

### 7.3 手动按键（回车 / 清空）

- 入口：手机结果卡片左右的圆钮；**只在 `outcome=inserted` 时出现**，仅复制/失败不显示。
- 「回车」：一次点按合成 Return（keycode 36）；「清空」：`⌘A` + 40ms + `Delete`，需点两次确认（第一次变「再点一次」，3 秒失效）。
- 安全闸门与自动粘贴一致并更严格：目标应用必须仍是插入时记录的前台应用；密码/安全输入拒绝；辅助功能未授权拒绝；非 macOS 不支持。
- 时效：插入后 30 秒内有效，成功一次即作废；全局 500ms 限频；只认发起该麦克风会话的连接。
- 错误只回错误码（`no_target` / `session_mismatch` / `target_mismatch` / `secure_input` / `accessibility_off` / `send_failed` / `rate_limited` / `unsupported_platform`），手机显示中文原因；不发送文本、不记录应用名。
- 「清空」对终端等非标准输入框可能不生效或只选中不删除；以 macOS 标准输入框为准，绝不因此回退成发送回车。

### 7.4 安全边界

- 不读取剪贴板历史；只写入本次转写。不记录目标应用名称到日志，只记类别。
- 不在密码框、支付、密钥管理类应用中自动输入；目标应用切换时宁可只复制，不冒险输错。

## 8. 延迟预算

| 阶段 | 预算（p95） | 说明 |
| --- | --- | --- |
| 按下 → 倾听视觉 | ≤100ms | UI 先反馈，不等权限/网络；首次权限弹窗给“准备中” |
| 采集分片 | 100ms 级别 | 2048 samples ≈ 128ms 一包 |
| 局域网 RTT | ≤20ms | 同一 Wi-Fi，可信网络 |
| 云端首条 partial | ≤1.5s | 从开口算；含连接/补发 |
| 云端收尾 | ≤8s | `finish-task` 到 `task-finished` |
| 后置整理（可选） | ≤1.2s | 超时/护栏不过直接插原文；p95 目标 ≤0.8s，见 [voice-polish.md](./voice-polish.md) |
| 文本输入 | ≤150ms | 剪贴板 + Cmd+V |
| **松手 → 输入完成** | **≤3s** | 目标值；p50 ≤1.5s |

- 首次连接/权限弹窗不计入稳态延迟，但要有“准备中”反馈。
- 网络抖动时优先保证不丢整段；超过 2 秒积压就停止并提示，不静默失败。

## 9. 失败处理

| 失败 | 处理 | 用户看到 |
| --- | --- | --- |
| 手机麦克风权限拒绝 | 不采集；引导设置 | “需要麦克风权限…” |
| 录音中被其他应用占用 | 停止并丢弃 | “麦克风被其他应用占用。” |
| WS 断开 | 停止并丢弃 | “连接断了，这段没有发送。” |
| 云端未配置/未同意/无 Key | 不建立会话；回 `mic.error` | “云端还没配置，去电脑「语音」页…” |
| 写失败/握手/收尾失败 | 不插入；回失败码 | “连不上百炼 / 响应超时” |
| 云端返回空文本 | 不插入；仍记 usage | “没听清，靠近一点。” |
| 整理超时 / 失败 / 护栏不过 | 不阻塞，插原文；`mic.result.polish.applied=false` | 无错误提示；桌面 HUD 标注「原文」 |
| 辅助功能未授权 / 目标窗口变化 / 密码框 / 无输入框 | 只复制 | “已复制…” + 原因 |
| 手机停止消息丢失/浮层卡住 | 看门狗或电脑端「取消录音」→ abort 云端、停手机采集 | “录音超时，已自动停止。”/“电脑端已取消录音。” |
| 文本超长 | 截断到 2000 字 | “太长了，先输入前 2000 字。” |

- 云端错误码全表与文案见 [asr-cloud-bailian.md](./asr-cloud-bailian.md) §11；手机端文案表见 [mic SPEC](../prd/mic/SPEC.md) §7。

## 10. 隐私与安全

- 原始音频只在内存；转写完成/失败/取消后立即释放；不写临时文件、不做录音缓存、不做后台重试队列。
- 日志只记阶段、错误码、时长、tokens；不记音频、全文、剪贴板、目标应用名、API Key。
- 音频直达用户配置的百炼地域，不经 Sidekick 服务器；使用前必须在「语音」一级页勾选同意。
- Key 与用量文件的存储口径见 [asr-cloud-bailian.md](./asr-cloud-bailian.md) §6；录音时手机端始终有可见指示，App 后台立即停止。
- 当前局域网无鉴权/加密：仅可信网络；公共 Wi-Fi 明确警告；P1 做配对与加密。

## 11. 电量与热

- 单次最长 60 秒、后台停止、不做常驻录音；PCM16 32KB/s，10 次/分钟以内对电量影响可控。
- 波形用轻量 Canvas/CSS，不用 WebGL，只动 transform/opacity；录音中降低宠物 idle 频率，避免同时跑重动画与音频编码。
- 真机测 30 分钟混合使用掉电与温度，写入 [quality.md](./quality.md)。

## 12. 权限矩阵

| 平台 | 权限 | 时机 | 拒绝后 |
| --- | --- | --- | --- |
| Android | `RECORD_AUDIO` | 首次按下前说明，再请求 | 引导系统设置；不能录音 |
| Android | `INTERNET` | 已有 | 无 |
| macOS | 辅助功能（自动输入 / 全局热键） | 首次自动粘贴或快捷键前引导 | 自动输入降级为仅复制 |
| macOS | 麦克风（`NSMicrophoneUsageDescription`） | 自动/固定路由命中电脑本地麦或设置页主动授权时请求 | 提示未授权并提供系统设置入口；不影响手机麦克风继续使用 |

不申请后台服务、通知、定位等无关权限。

## 15. 桌面多来源路由与本地采集（macOS，D154）

- **统一会话核（`mic_session.rs`）**：把会话所有权拆成 `SessionOwner::{Remote(client_id), Local}`，手机与电脑共用单会话互斥锁、63 秒看门狗、百炼流式、落字与用量记账（仅手机远端插入成功才登记 `KeyRegistry` 供结果卡片回车/清空）。
- **设备归类与热插拔（`desktop_audio.rs`）**：直调 CoreAudio C FFI 枚举输入通道设备，`BuiltIn` + `emic`（3.5mm 有线麦）归入 `External`，其余 `BuiltIn` 归 `Builtin`；`Virtual` / `Aggregate` / `ContinuityCapture` 归入 `Virtual`（自动模式跳过、固定模式折叠可选）；监听 `dev#` / `dIn ` 并 150ms 防抖推送 `mic-routing-changed`。
- **原生采集与停机**：`AudioQueueNewInput` 直接按 16kHz / 1ch / PCM16 分配 3×3200B（100ms）缓冲回调推帧与 RMS 电平；同步停机（`flush=true`）前先置 `enqueue=false` 再 `AudioQueueStop(queue, 0)` → `AudioQueueDispose(queue, 1)` → 释放上下文，避免音频线程重入挂起。
- **0ms 降级与 HUD**：手机通过 `mic.remote.status` 上报实时 `ready`，`mic_router.rs` 按快捷键瞬间 O(1) 判定；遇 `standby_off` / `not_pet_page` 竞态拒单时在 `auto` 模式下立即刷新 `ready=false` 并回退下一本地麦；顶部 300×40 HUD 在 `listening` 态直接展示极短来源名（如 `手机` / `AirPods Pro` / `Mac 麦`）。

## 13. 测试计划

- 30 句固定测试集：中文 15、代码术语 10、中英混说 5；安静/有风扇噪声各一遍。
- 延迟：5/10/30 秒语音各 20 次，记录 p50/p95。稳定性：连续 20 次录音、60 秒长录音、录音中切后台/来电/断网。
- 输入安全：密码框、无输入框、目标窗口切换、全屏应用、终端/编辑器/浏览器。
- 隐私：应用目录无音频文件；抓包只连用户配置的百炼地址；无 Key/全文日志。
- 电量：30 分钟混合使用掉电/温度。用例清单见 [quality.md](./quality.md) 与 [mic ACCEPTANCE](../prd/mic/ACCEPTANCE.md)。

## 14. 实现状态与未验证

- 已实现：采集（getUserMedia + 16k + `ScriptProcessor(2048)`）、`mic.*` + `SK01` 单会话缓冲（不广播、不落盘）、云端流式（`mic.partial` 50ms 节流）、断连/看门狗取消、`arboard` + `core-graphics` 落字、结果卡片「回车/清空」（2026-11-04）。
- 待验证：真实百炼账号、真机流式与失败路径、用量统计准确性、辅助功能自动粘贴、60 秒/断连、30 句准确率、手动按键的焦点切换矩阵。
- 未决问题（Opus/BLE、自动粘贴兼容矩阵、独立浮窗是否升级、AX 焦点检查、局域网配对/加密）统一记在 [engineering/INDEX.md](./INDEX.md)「未决技术问题」，本文不再重复。

## 16. 高保真原声与手机实时虚拟麦克风（D169）

> 与 §1–15 的 16 kHz 语音输入/ASR 链路**相互独立**：48 kHz 原声既不进 ASR/LLM，也不改写原 `mic.*`、ASR、剪贴板/粘贴流程；实时麦也不占原 `mic.start` 的会话与内存缓冲。

### 16.1 文件地图

| 端 | 文件 | 职责 |
| --- | --- | --- |
| Android 原生 | `app/src-tauri/mobile/android/HiFiMicService.kt` | `object HiFiAudio`（48 kHz mono PCM16；`openRecord` 按 `UNPROCESSED → CAMCORDER → MIC → VOICE_RECOGNITION` 尝试；帧 20 ms = 960 samples / 1920 B）；`HiFiMicService` microphone 前台服务，通知 channel `sidekick-hifi-mic` / id `4784`，停止 action 写 `<path>.stop`（reason），实时 PCM 写 `hifi-live/<session>.pcm` |
| Android 原生 | `app/src-tauri/mobile/android/HiFiAudioPlugin.kt` | Tauri 插件 `hifi-audio`：`prepare`（请求 RECORD_AUDIO + POST_NOTIFICATIONS）、`recordStart` / `recordStop` / `recordStatus`（10 分钟上限的原声临时 PCM 线程）、`liveStart` / `liveStop` / `liveStatus`（单例 FGS；实时状态 `idle`/`starting`/`live` + source/bytes/error） |
| 手机 Rust | `app/src-tauri/src/hifi_audio.rs` | 命令 `hifi_prepare`、`hifi_record_start/stop/status`、`hifi_live_start/stop/status`。原声：`hifi_record_stop` 把临时 PCM 封 48 kHz mono WAV（Rust 手写 44 B 头，偶数对齐），写 `memo` row（`ai_status=Some("hifi")`、title `原声 · HH:mm`、summary、`status=Done`、无需转写、rev 1），emit `memo` + `memo::mobile::sync::kick`，删临时文件。实时：发 `hifi.live.ask` → 等 `hifi.live.ready` → 启动 FGS → 轮询 `liveStatus` 到 `live` → 发 `hifi.live.begin` → 读线程按 20 ms 组 `SK03` 帧发 WS |
| 共享协议 | `app/src-tauri/src/hifi_protocol.rs` | `SK03`：magic 4 + session UUID 16 + sequence u32 BE + payload（≤16 KB，偶数）；`build_frame` / `parse_frame`，带往返单测 |
| 桌面 Rust | `app/src-tauri/src/hifi_mic.rs` | `HiFiHub`：`hifi.live.ask` 选虚拟输入设备并 pending、`hifi.live.begin` 启动输出、active 状态（session/device/frames/bytes/startedAt）、`hifi.live.end`、`hifi.live.abort`、断连清理；桌面命令 `hifi_live_status` / `hifi_live_stop`；emit 事件 `hifi-live-changed` |
| 桌面 Rust | `app/src-tauri/src/desktop_audio.rs` | `pick_virtual_output`（virtual 输入中优先名字含 `blackhole`，否则第一个）；`AudioOutput` / `start_output`：CoreAudio AudioQueue **输出**，48 kHz stereo PCM16，3 个 40 ms buffer，回调从有界延迟队列取 pending（最多保留 600 ms，防抖动累积延迟；不足补零保持虚拟麦在线）；`push_mono` 把 mono 样本左右复制 |
| 桌面接线 | `app/src-tauri/src/desktop_server.rs` | `AppState.hifi`；WS 文本前缀 `hifi.` 交 `hub.handle_text(client_id,text)` 不广播；二进制以 `SK03` 开头 → `parse_frame` → `push_frame(session, sequence, payload)`；断连 `hub.on_disconnect(client_id)` |
| 共享/前端 | `app/src/protocol/hifi.ts`、`app/src/shared/lib/tauri.ts` | TS 类型与命令/事件绑定：`hifiPrepare`、`hifiRecordStart/Stop/Status`、`hifiPhoneLiveStart/Stop/Status`（同 invoke 名 `hifi_live_*`）、`hifiDesktopLiveStatus/Stop`、`subscribeHifiLive` |
| 手机 UI | `app/src/mobile/features/diary/hifi-audio-card.tsx` | 日记页「高保真原声」卡：录一段原声（开始 / 结束并保存，计时）；给电脑当麦克风（开始/停止，设备名，状态轮询 800 ms）；录原声期间页面隐藏/卸载自动结束并保存；live 在锁屏/后台由 FGS 继续 |
| 桌面 UI | `app/src/desktop/features/models/hifi-mic-panel.tsx`（挂在 `voice-settings.tsx` 折叠区「手机当电脑麦克风」） | 未开启提示、正在接收状态（设备名/时长/帧数）、停止按钮、错误文字 |

### 16.2 原声保存与镜像

- `hifi_record_stop` 成功返回 `MemoSummary`（日记列表刷新走页面 `onSaved` → 切到录音创建当天 + `loadMemos()`）；`durationMs` 按 48 kHz mono 16-bit 计算（`data_bytes/2/48000`），`audioBytes` 为 WAV 文件长度；`aiStatus="hifi"` 让手机列表/详情标为「原声」（不回显成「说一段」），详情空文本提示「这是原声母带，没有转写文字；需要文字记录请用『说一段』」。
- 镜像：沿用 `memo.push` + `memo.audio.*` / `SK02`；桌面 `~/.sidekick/memos/audio/<id>.wav`，桌面日记详情可播；导出按 D168 复制原文件。不触发 ASR/整理，也不占百炼额度。
- 权限：首次点按钮 `hifiPrepare` 会请求 `RECORD_AUDIO` 与 `POST_NOTIFICATIONS`；未全允许返回 `ok:false`，UI toast「需要麦克风和通知权限，允许后再点一次」。FGS 必须由用户前台触发；`HiFiMicService`/`HiFiAudioPlugin` 与 `AlwaysOnRecorderService`、`RemoteMicService` 互斥（原生活跃则返回 busy/失败）。
- 临时目录：`app_data_dir/hifi/tmp/<session>.pcm`（原声临时文件，stop 成功/失败后删）；`hifi-live/<session>.pcm` + `.stop`（实时）。

### 16.3 实时链路时序

1. 手机 `hifi_live_start`：检查无本地 live、WS 已连接、`clear_stale_live_files()`（清 `hifi-live/` 旧残留）→ 插件 `prepare` → 发 `hifi.live.ask`（session UUID）3s 等 `hifi.live.ready`；桌面无虚拟输入回 `code=no_virtual_mic`、正忙回 `busy`。
2. 手机 `startForegroundService(HiFiMicService)`；**`startForegroundService` 是异步的**：Rust 轮询插件 `liveStatus` 最多 40×50 ms，`idle` 且 `error` 为空是服务尚未进入 `onStartCommand`（给约 1s 宽限，不当作失败）；只有出现明确 `error` 或 `live` 超时（20 次 idle ≈1s）才失败并 `liveStop`。
3. 服务 `onStartCommand` → `startForeground`（通知「正在给电脑当麦克风」+「停止」）→ 打开 48 kHz `AudioRecord` → 写 PCM 文件 → 状态 `live`。Rust 记录 source/startedAt，发 `hifi.live.begin`，启动读线程 `read_live`（文件按 20 ms=1920 B 组 `SK03` 帧，发送前等文件出现，最长 2 小时；WS 断开→`disconnected`）。
4. 桌面收到 `hifi.live.begin` 启动 `AudioOutput`（优先 BlackHole 2ch）；active 时只接收该 session 的 `SK03`，`push_mono` 写输出队列；桌面 UI 订阅 `hifi-live-changed` 并轮询状态。桌面初始化输出失败 → 清状态并给手机发 `hifi.live.stop {reason:"output_failed"}`，手机停止并报「电脑端虚拟麦克风启动失败，手机录音已停止」。
5. 停止路径：手机页面/`hifi_live_stop`（`stop=true` + 插件 `liveStop`）；通知栏「停止」（服务写 `.stop {reason}`，reader 看到 marker 后 `marker_stopped=true`）；桌面「停止」（`stop_from_desktop`：drop `AudioOutput`、发 `hifi.live.stop`）。reader 退出前 drain 残余 PCM、发完整尾帧 + `hifi.live.end {reason,frames,bytes}`、清 `state.live`，并发送 `hifi.live.end` 给桌面清 active；最后设置 last_error 仅在 `error`/`mic_lost`。
6. 清理顺序（pitfall §35）：marker 已由服务写的，安全直接删；否则**异步 `liveStop` 等原生服务真正停完，再删 `<path>` 与 `.stop`**，否则服务退出时写的 marker 会残留；每次新 `hifi_live_start` 先清 `hifi-live/` 中旧文件兜底。

### 16.4 桌面输出实现注意

- `AudioOutput` 的 CoreAudio 实现在 `desktop_audio.rs` 的 macOS 模块内：`AudioQueueNewOutput` + 48 kHz stereo Linear PCM ASBD（16-bit，`bytesPerFrame=4`），3 个 `AudioQueueAllocateBuffer` 40 ms（7680 B）buffer 先入队；`AudioQueueSetProperty(kAudioQueueProperty_CurrentDevice, CFString(device_uid))` 绑定设备；`AudioQueueStart` 成功才返回 `Ok`，错误码 `audio_output_open_failed` / `audio_output_device_failed` / `audio_output_buffer_failed` / `audio_output_start_failed` 或超时 `audio_output_timeout`。
- 回调只做：从共享 `VecDeque` 取 ≤容量字节写 buffer、不足补零、`AudioQueueEnqueueBuffer`；被 15 ms 阻塞的发送线程喂数据，发送队列蓄积上限 600 ms（超了丢头保持时延）。`AudioOutput::drop` 置 stop、丢弃 sender、join 回调线程后再 `AudioQueueStop/Dispose`，防 UAF。
- 无虚拟输入时，桌面 `pick_virtual_output` 为 None，`prepare` 回 `no_virtual_mic` 并在桌面 UI 显示先装 BlackHole 2ch 的提示；不静默改路由到扬声器。
- 原 `desktop_audio` 采集/多源路由代码不动；新输出只在 `hifi_mic` 持有。

### 16.5 验证（2026-12-25 真机 / 自动化）

- 真机（realme RMX3370 / Android 13，debug 重签 `adb install -r -d`）：原声 37.26 s → `memo/audio/<id>.wav` 48 kHz mono PCM16 3,577,004 B；`ffprobe` 48 kHz mono pcm_s16le，rms 非零；桌面镜像到 `~/.sidekick/memos/audio/<id>.wav`；手机详情 `<audio>` duration 37.26 / readyState 4；桌面导出 12 文件（1 原声 + 11 连续记录），镜像原声与导出文件 SHA-256 相同。
- 实时麦：真机点「给电脑当麦克风」→ 15 s 内 719 帧 / 1,380,480 B（≈96 KB/s，20 ms 帧，`UNPROCESSED`，`BlackHole 2ch`）；`ffmpeg -f avfoundation -i ':0'` 从 BlackHole 2ch 录回 14.12 s，测试音播放段在 1320 Hz 出现频谱峰（端到端出声）；页面/命令停止后 FGS 日志 `live stop reason=user`，状态回 idle，无崩溃。
- 未验/限制：桌面窗口「停止」按钮/UI 实点（本机 CUA 不可用，仅 Rust 命令/事件与浏览器单测覆盖）、会议软件（Zoom/飞书等）里选 BlackHole 后的真实通话、3.5 mm/蓝牙外置麦的 48 kHz 硬件路由质量、长时 2 h 实时与锁屏实时 soak、Android permission 首次弹窗自动继续（当前需再点一次）、320 dp 窄屏（360 dp 实测无横向溢出）。
