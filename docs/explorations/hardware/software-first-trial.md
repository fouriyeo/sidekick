---
doc: EXPLORATIONS_HARDWARE_SOFTWARE_TRIAL
title: 软件先导试验：手机端常驻录音（手动开始/暂停）
status: draft
updated: 2026-12-24
load: on-demand
parents:
  - INDEX.md
related:
  - build-plan.md
  - ../../engineering/background-recording.md
  - ../../engineering/voice-diary.md
---

# 软件先导试验：手机端常驻录音（手动开始/暂停）

> 2026-12-24 · 用户在购物车加购后改主意：**先不碰硬件，先在 Sidekick 里加「一直录音」功能，用麦克风录音，手动开始/暂停，先凑合用**。
> 2026-12-24 晚：用户定为 **闲置安卓手机 + DJI Mic Mini（蓝牙）**，需求方案正式稿见 [docs/prd/always-on-trial/PRD.md](../../prd/always-on-trial/PRD.md)（交另一个 AI 拆技术方案）；本文保留讨论记录。
> 2026-12-24 修订（用户反馈，PRD 已同步到 v0.2）：**60s 分片改为「VAD 人声片段，单文件 ≤30 分钟」；无人声不保存；手机独立联网（手机直接调百炼），不依赖电脑在线**。
> 2026-12-24 v0.4：新增**声音识别与声纹标定**（识别「我」+ 他人匿名簇命名标定；声纹只存本机；门槛按 Gate 0 预注册）。
> 2026-12-24 v0.5：他人声纹**长期保存**；我的声纹 **3–5 段 + 多条件（近/远/仰头）**，可把误判片段**改判为「我」增量入库**；声纹模型**先采数据（含同位置重复两段）后由另一个 AI 评估**（优先看百炼是否现成）。
> 结论：**值得做**——零成本验证「一天录下来 → 存得住 → 进百炼 → 出日记」，硬件到货后只是换采集端。本文是 MVP 规格。

## 1. 为什么值得

- **验证的正是最不确定的软件环节**：FGS 保活、分片落盘、掉电恢复、VAD/ASR/日记管线；硬件只是把采集从手机搬到挂坠。
- **复用已有调研与设计**：[background-recording.md](../../engineering/background-recording.md) 的 §5（原生 `AudioRecord` + `microphone` 前台服务 + 常驻通知 + 分片）和 [voice-diary.md](../../engineering/voice-diary.md) 的 ArchiveStore / WindowSelector 都是为这件事写的；现在还没实现，正好当它的第一块落地。
- **可以先用闲置安卓手机**：不动主力机电量（用户约束 4：手机额外耗电 <10%）。
- **代价**：手机在兜里，拾音位置不如领口（但这正好给后续"领口麦/吊坠是否值得"提供对照）。

## 2. MVP 范围（只做这个，不扩）

1. **唯一入口**：Sidekick 新增「全天录音」页面 + 常驻通知。
   - 开始 / 暂停 / 继续 / 结束（手动，符合用户"我能主动暂停与开始"）。
   - 通知栏显示：已录时长、分片数、暂停/继续、停止；点通知回 App。
2. **采集**（照 background-recording §5 的架构）：
   - 原生 Kotlin `AlwaysOnRecorderService`（FGS, `foregroundServiceType=microphone`）+ `AudioRecord` 16 kHz mono PCM16（`VOICE_RECOGNITION`，失败回退 `MIC`）。
   - `PARTIAL_WAKE_LOCK`；`POST_NOTIFICATIONS` + `setOngoing(true)`；通知权限被拒不允许进后台。
   - 复用 `RemoteMicService` 的 `CaptureArbiter` 思路：与语音输入/备忘录互斥（同一时间只能一个 AudioRecord）。
3. **存盘**：
   - 每 60s 一个 `<tmp>/…part` → 回填 WAV 头 → 原子 rename 到 `always-on/<YYYY-MM-DD>/<HHMMSS>_<seq>.wav`（MVP 先明文，手机私有目录；加密按 voice-diary 方案二期）。
   - `session.json`：sessionId、开始/暂停/继续/停止时间、音源（内置/蓝牙/USB）、电量。
   - 掉电/进程被杀：已封口分片保留；重开 App 提示"上次未封口，可恢复或丢弃"；**不自动续录**。
   - 来电/麦克风被抢占：封口、记录 gap、停止（不静默续录）。
4. **UI 状态**：录音中/已暂停/已结束；存储占用；当前输入设备名（`AudioManager.getDevices(GET_DEVICES_INPUTS)`）；提示加电池白名单（realme 等 OEM）。
5. **处理（可分开做）**：
   - 第一步：只落盘 + 页面能看到/回放（先用手机文件）。
   - 第二步：结束/夜间把分片走现有语音日记管线（VAD → 百炼 ASR → 影子日记），手动触发也行。
6. **不做**：自动开始；后台静默重启；设备端 VAD；跨端同步；iOS。

## 3. 麦克风选择（安卓输入路由，实测再定）

| 音源 | 怎么连 | 预期 | 备注 |
| --- | --- | --- | --- |
| 手机内置麦 | 无 | 最简单，兜里闷声 | 默认 v0 |
| Insta360 Mic Pro | 蓝牙直连手机 / 接收器 USB-C | 音质好 | 蓝牙直连可能走 HFP/SCO（16k，强降噪）；USB-C 需接收器；需实测 `AudioRecord` 实际拿到哪个设备 |
| DJI Mic Mini 发射器 | 蓝牙直连手机 | 一般 | 此前确认无内录、默认强降噪；仅作对照 |

记录实际 `AudioSource` 与输入设备名，填入 spike 记录。

## 4. 测试口径（先导）

- 4h → 8h soak（优先闲置机；主力机记录电量曲线，验证相对用户 <10% 约束差多少）。
- 锁屏、切 App、划掉任务、来电/被抢占、低电、重启手机各测一次。
- 文件完整性：每个分片可播、WAV 头正确、掉电最多丢当前片。
- 串到百炼：拿当天 1h 样本跑 VAD + ASR，看转写质量（对比 Mic Pro 领口样本）。

## 5. 需要余老板确认

1. **哪台手机做先导**：主力机（realme，电量受限）还是闲置安卓（不心疼电量）？闲置机的主力/备用影响体验。
2. **用哪个麦**：手机内置 / Mic Pro（蓝牙或 USB-C 接收器）/ Mic Mini？先用内置麦跑通也行。
3. **先做到哪一步**：① 只做"录 + 存 + 能回放"；② 连上百炼出影子日记。
4. 暂停时是**继续同一个分片**还是新开分片（建议新开，边界清楚）？这个你无所谓就按我的建议。
5. 文件先明文存手机私有目录（MVP）还是直接按 voice-diary 加密方案（更慢但一步到位）？
