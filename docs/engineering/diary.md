---
doc: engineering/diary
title: 统一日记 · 技术方案（按天读模型与双端页面合并）
status: active
updated: 2026-12-25
load: on-demand
owner: engineering
children: []
related:
  - ../prd/diary/INDEX.md
  - ../decisions.md
  - memo-pipeline.md
  - always-on-trial.md
  - today.md
---

# 统一日记 · 技术方案

> 回答「怎么实现」。产品规则见 [prd/diary/INDEX.md](../prd/diary/INDEX.md)；取舍见 D167。
> 结论：**只统一产品概念、入口与按天读模型；底层三条已验证的存储/管道先保持不动。**

## 1. 边界（本轮一定要记住）

| 层 | 本轮状态 | 说明 |
| --- | --- | --- |
| 产品概念/入口 | ✅ 已统一 | 手机一个「日记」图标；桌面侧栏「备忘录 ⌘2」更名「日记 ⌘2」（路由 id 仍为 `memo`） |
| 共享读模型 | ✅ 新增 | `protocol/diary.ts` + `shared/lib/diary.ts`：`voice`/`ambient` → `DiaryRecord` |
| 手机页 | ✅ 合并 | `mobile/features/diary/diary-page.tsx`：说一段 + 连续记录 + 日历 + 按天时间线 |
| 桌面页 | ✅ 升级 | `desktop/pages/diary-page.tsx`：左日历 + 右（日记正文 + 待办 + 镜像的 voice 记录） |
| `today.db` | ✅ 小修 | `today_todo_list` 增加显式 `carry`；看历史日不再迁移待办 |
| `memo` 管道/库 | ❌ 未改 | 手机 SQLite、分段 ASR/LLM、局域网镜像、契约全部沿用 |
| `always_on` 管道/库 | ❌ 未改 | 前台服务、VAD、文件账本、手机 ASR、声纹试点全部沿用 |
| 跨端同步 | ❌ 未统一 | `ambient` 仍只在手机；桌面正文/待办仍不在手机；见 §6 |

## 2. 文件地图

```text
app/src/protocol/diary.ts                 DiaryRecord / DiarySource / DiaryRecordStatus
app/src/shared/lib/diary.ts               适配 + 合并 + 按天分组/计数/排序（纯函数）
app/src/shared/lib/diary.test.ts          适配/状态/排序/计数单测

app/src/mobile/features/diary/
  diary-page.tsx                          统一日记页（唯一手机入口）
  diary-calendar-view.tsx                 从原 memo 日历抽出的计数版（接 counts Map）
  diary-ambient-record.tsx                连续记录分片卡（原 always-on ChunkCard 抽出）
  diary-page.test.tsx                     合并页行为测试

app/src/desktop/pages/diary-page.tsx      桌面日记页（取代原 memo-page）
app/src/desktop/features/diary/
  diary-calendar-panel.tsx                桌面日历（接 counts + notedDays）

删除（被合并/抽取后无引用）：
  mobile/features/memo/memo-page.tsx、memo-calendar-view.tsx
  mobile/features/always-on/always-on-page.tsx（仅保留 store/format）
  desktop/pages/memo-page.tsx、desktop/features/memo/memo-calendar-panel.tsx
```

无新增依赖、无新存储、无新 Tauri 命令（只给现有 `today_todo_list` 加了一个参数）。

## 3. 读模型

```ts
type DiaryRecord = {
  id: string;
  day: string;              // 本机时区 YYYY-MM-DD，按记录开始时间归属
  at: number;               // 开始时间戳 ms
  source: "voice" | "ambient";
  title: string;            // voice：整理后的标题；ambient：固定「连续记录」
  summary: string;          // voice：AI 摘要；ambient：转写文字
  transcript: string;       // ambient：转写；voice 的全文仍在 MemoDetail
  durationMs: number;
  status: "ready" | "working" | "waiting" | "failed" | "untranscribed";
  hasAudio: boolean;
  synced: boolean | null;   // voice 有镜像；ambient 本轮仅本机（null）
  memo?: MemoSummary;       // 来源原始引用，供详情/播放/删除
  ambient?: AlwaysOnChunkEntry;
};
```

- `memoToDiaryRecord`：`createdAt` 归日；`MemoStatus` → 统一状态（pending/offline→waiting，transcribing/structuring→working，done→ready，failed→failed）。
- `ambientToDiaryRecord`：`chunk.startedAt` 归日；无转写→untranscribed，done→ready，running/pending→working，offline→waiting，failed→failed。
- `mergeDiaryRecords(voice, ambient)`：合并后默认按 `at` 倒序（摘要/计数用）；`recordsForDay` 过滤某日并**正序**（日记页阅读顺序）。
- `flattenAmbientEntries(sessions)`：展开所有会话的分片（旧的 `groupChunksByDay` 复用它）。
- 适配器**不复制数据**、不改原对象；原 `memo` / `alwaysOn` 对象仍通过引用挂在新记录上。后续统一存储时替换这两个适配器即可，页面不用改。

## 4. 手机日记页

- **唯一入口**：宠物顶栏从「全天录音 + 备忘录 + 用量 + 英语角」变为「日记 + 用量 + 英语角」；`MobileView` 增加 `diary`，删除 `memo`/`always-on`；旧 DEV `?view=memo|always-on` 都归一为 `diary`。系统返回：月视角→周视角→宠物；录音中返回先停存。`pushBackHandler` 沿用原备忘录规则。
- **页面结构**：`PageHeader(日记)` → 日历 → 可滚动区（错误/Key 提示 → 连续记录卡 → 日期标题 + 转写/刷新 → 按天时间线 → 声纹试点卡 → 删除全部连续录音）→ 底部 `MemoRecordBar`。
- **连续记录卡**：idle 只展示一条说明 + 「开始连续记录」；recording/paused 展示计时、暂停/继续/结束、四项统计、电池优化设置入口（沿用原 always-on 页文案）；状态轮询/转写事件/前台恢复沿用原 1.5s 刷新与 `subscribeAlwaysOn`。
- **时间线**：同一天 `voice`（`MemoRecordRow`，保留原图标/状态色/未同步小圆点）与 `ambient`（`AmbientRecordCard`，含原音频播放、转写折叠、声纹 spans、重试、二次确认删除）按时间正序出现。`ambient` 的「转写」在手头一天的标题右侧，只提交当天已封口分片；单条重试用 `force=true`。
- **影子日记**：原「影子日记草稿」块删除；时间线本身就是按天的草稿载体，避免同一内容画两遍。`shadowDiaryEntries` 及其测试一并移除。
- **互斥**：开始连续记录前检查 `micBusyNow` / `memoBusyNow` 与当前 `recording`；说一段的 `useMemoRecorder` 仍自行检查 `alwaysOnBusyNow()`；连续记录活动时说一段会得到中文提示。
- **声纹试点**：只放日记页底部；仍用原 `enrollVoiceprint`/`analyzeVoiceprint`（全部分片），阈值/文案不改，明确「仅本机 · 未校准」。
- **Key 提示**：合并为一条（取 `memo.key` 或 `alwaysOnHome.keyConfigured`），点击进 `bailian-key` 设置。
- **降级**：`alwaysOnHome` 读不到时仍展示日记/说一段，只显示一行「暂时读不到连续记录状态」+ 重试；开发 mock 已补空 `always_on_home` 便于浏览器 QA。
- **底部**：沿用 `MemoRecordBar` 的 C 双模、隐私告知、上滑取消、屏幕常亮；录音结束 `onSaved` 跳回记录所属日。`localStorage` 日历偏好改为 `sidekick:diary:calendar`（读旧 `?memoView` 仅 DEV 兼容）。

## 5. 桌面日记页与今天页

- **侧栏/标题**：`DESKTOP_NAV` 的 `memo` 项 label 改「日记」（`id` / `⌘2` 不变，避免快捷键与旧链接脑裂）；`VIEW_TITLE` 同步。`?view=diary` 别名指向同一页；`?view=memo` 与 `?tab=memo` 继续兼容。
- **日记页**：`DiaryPage` 复用 `useTodayStore`（正文/待办）与 `useDesktopMemoStore`（镜像记录）。选日 → `loadToday(selectedKey)` + 日历 `notedDays` 来自 `week`。右栏三块：日记正文（可编辑，复用 `DiaryEditor`）+ 待办（`DayTodoSection`，勾选/添加，写入当前选中日）+ 记录（`ListGroup/ListRow` + 原只读详情 Dialog 播放/复制）。页内明确写出「连续记录目前只在手机」的边界。
- **日历**：`DiaryCalendarPanel` 从原 `MemoCalendarPanel` 改名，prop 从 `items: MemoSummary[]` 改为 `counts: ReadonlyMap<string, number>` + `notedDays?: ReadonlySet<string>`；圆点覆盖记录与日记正文；aria label 相应加「与日记 / 有日记」。手机日历同理由 items 改 counts。
- **今天页**：`MemoCard` 标题改「今日记录」、按钮「查看日记」、只显示 `dayKey(createdAt) === todayKey()` 的两条；文案去「备忘录」。待办卡/日记卡/英语卡不动。
- **今天 store**：`load(requestedDay?, carry?)` 默认 `carry = day === todayKey()`；切换日期时先清空旧日 diary/todos/week，避免加载中串日。`todayTodoList(day, carry)` 新签名；dev mock 忽略 carry（无跨日迁移逻辑）。

## 6. 尚未统一（下阶段明确要做的）

1. **`ambient` 上桌面**：目前 `alwaysOn` 只有手机本地账本/转写；桌面日记页看不到连续记录。需要同步协议 + 分片音频/文字策略 + 加密/鉴权评审，不能直接复用明文文件路径。
2. **桌面正文/待办上手机**：目前手机日记页没有桌面正文/待办；需要双向/主从同步、冲突与离线规则。
3. **统一存储**：`memo` SQLite、`always_on` 文件账本、`today.db` 仍是三套；等 1/2 有明确方案后再考虑迁移，并为迁移写一次性脚本与回滚。
4. 候选待办一键加入当天待办、统一搜索（目前 ⌘K 聚合仍是 today/memo/word 三类）、导出/分享、加密、多设备。
5. 自动说话人/第一人称日记：仍按 [voice-diary](../prd/voice-diary/INDEX.md) Gate 0，不因本轮合并而解锁。

## 7. 验证

- `pnpm typecheck`、`pnpm lint`、`pnpm test`（含新增 `shared/lib/diary.test.ts`、`mobile/features/diary/diary-page.test.tsx`、`desktop/pages/diary-page.test.tsx`）、`pnpm build`。
- `cargo test --lib`：`today::db` 新增 `todo_list_without_carry_never_moves_undone_items`，并更新原 carry 测试。
- `node scripts/check-docs.mjs`、`node scripts/check-boundaries.mjs`。
- **真机回归（2026-12-25 晚，RMX3370 / Android 13）**：debug APK 同证书重签覆盖安装（数据保留）；真实触摸/滑动/返回键验证了顶栏单入口、周/月日历、空日与回到今天、连续记录 开始/暂停/继续/结束、说一段（隐私告知→保存→整理→详情→删除）、设置文案、浅/深主题、时间线滚动与底部布局。说一段（1:06）经重新配对后镜像到桌面并同步删除墓碑。发现并修复连续记录卡在 360 dp 下被「上次：手动结束」挤换行的头部布局：头部三段 `whitespace-nowrap`，上次原因挪到说明下独立一行（重打包真机复测）。测试创建的 1 条说一段与 3 个连续记录分片已删除，恢复原有 11 条分片。
- **镜像配对注意**：LAN 显示已连接不代表说一段已配对；覆盖安装/清数据/换机后需确认 `memo_key_status.paired`，未配对时 `memo_sync_now` 静默返回（见 pitfalls §32）。本轮真机走查时旧配对已失效，重新配对后同步恢复。
- 手机真机未复测：TalkBack、录音条按住/上滑取消手势、320 dp 实机、转写/声纹按钮实点；这些能力沿用旧管道，本轮未改其内部实现。桌面新包已安装并运行、手机已重连；桌面窗口目检未做（CUA 授权超时），浏览器 QA 已过。

## 8. 声音导出到电脑（D168，2026-12-25）

- 位置：桌面日记页日期头右侧「导出声音」按钮；记录详情弹窗底部「导出音频」（仅当 `hasAudio`）。导出文件固定写用户主目录 `~/.sidekick/exports/<YYYY-MM-DD>/`（macOS 桌面；`diary_export_open_folder` 调 Finder 显示）。手机端不建目录、不上传。
- 文件命名：说一段/原声 `HHMMSS_说一段_<清洗后标题>_<id前8>.wav`；`ai_status=="hifi"` 或标题以「原声」开头 → `HHMMSS_原声_...`；连续记录 `HHMMSS_连续记录_<chunkId>.wav`。`sanitize_name` 把 `/ \ : * ? " < > | .`、控制字符、空白变 `_`、去边界 `_`/`.`、截断约 32 字、空为「未命名」；`HHMMSS` 取开始时间本地时钟（`format_date` 的 `HH:MM:SS`）。
- 说一段/原声：直接复制桌面镜像 `memo/audio/<id>.wav`（与源同字节；不转码）；当天按 `created_at` 落在 `[fromMs,toMs)` 的 voice 行全部导出。`diary_export_memo(memo_id)` 单条导出不受日期选择影响（按记录创建日目录）。
- 连续记录：桌面 `diary_export_day(day)` 计算本地日界 `[fromMs,toMs)` → 建目录 → 复制 voice → `pull_phone_day` 发 `diary.export.request`（广播所有 WS 客户端，见 pitfalls §33）→ 收 `manifest` / `chunk` / `item.end` / `done`；手机 `diary_export_mobile::run` 只读 `always_on` 账本中 `sealed` 且音频存在的分片，按 `startedAt` 排序回传，base64 分块 48 KB，桌面写 `.part` 再 rename。手机离线/2.5s 无首包/60s 超时/错误 → `phone.status` 记录（`offline`/`error`），voice 文件仍成功并 `Ok(report)`；UI 用 Dialog 显示「N 个文件」、保存路径、手机状态（成功/空/错误/警告）、文件列表、「在 Finder 中显示」「完成」。
- 协议字段与类型：`protocol/README.md`「日记导出」、`app/src/protocol/diary.ts`（`DiaryExportFile`/`DiaryPhoneExport`/`DiaryExportReport`）；Rust `diary_export.rs`（桌面命令、纯函数命名/日界/报告）、`diary_export_mobile.rs`（手机 agent）、`mobile_client.rs` 读循环先交 `diary_export_mobile::handle_server_message`；`desktop_server.rs` 前缀 `diary.export.` 交 `export_hub.handle_text`，不进聊天。
- QA 入口：仅环境变量 `SIDEKICK_QA_EXPORT_DAY=YYYY-MM-DD`（+ `SIDEKICK_QA_EXPORT_REPORT`，默认 `/tmp/sidekick-export-report.json`）时桌面启动后在后台等客户端稳定约 6 s 再调同一 `export_day_impl` 并写 JSON 报告，供无界面验收；正常 UI 不依赖。
- 已验证：`diary_export` 4 单测 + 桌面 Rust 356 全量；`diary-page.test.tsx` 8 例覆盖整天导出/手机离线仍导出 voice/单条导出；真机 2026-12-25 报告 `files=12`（voice 1 + ambient 11）、`phone:{status:"ok",count:11}`，导出目录总字节 12,437,008，原声导出与桌面镜像 SHA-256 一致。未验：桌面按钮实点/窗口目检（CUA 不可用）、长时/大量分片导出、权限异常目录/Finder 实开。

## 9. 高保真原声卡与实时虚拟麦入口（D169，2026-12-25）

- 手机日记页在日历下方、连续记录卡上方新增 `HifiAudioCard`（`mobile/features/diary/hifi-audio-card.tsx`），两个按钮：`录一段原声`（开始/结束并保存）、`给电脑当麦克风`（开始/停止，显示 `正在当电脑麦克风 → <deviceName>` 与计时）；卡片标题 `高保真原声` + `48 kHz · 原声 WAV`。与「说一段」录音条互斥：主 recorder 在录时放原声/live；hifi 卡录原声或 live 时禁用；记录原声时页面隐藏（切后台/锁屏）和组件卸载会触发 `hifiRecordStop` 保存进日记（最长 10 分钟），live 则交给原生 FGS 继续。
- 原声条目：`aiStatus="hifi"`，标题 `原声 · HH:mm`，列表行 meta 来源显示「原声」而非「说一段」，aria-label 也是「原声 ...」；详情副标题显示「原声 · HH:mm · 时长」，全文区提示「这是原声母带，没有转写文字；需要文字记录请用「说一段」。」。桌面日记详情对 hifi 显示「高保真原声」副标题与对应母带提示；可正常播放/导出/删除/同步。
- 桌面入口：`语音` 页折叠区「手机当电脑麦克风」（`hifi-mic-panel.tsx`，meta `48 kHz 原声`）：未开启说明 + 开启后显示正在接收设备名、计时、帧数、停止按钮与错误。
- 完整音频/协议/时序与验证矩阵见 [audio-pipeline.md](./audio-pipeline.md) §16 与 [protocol/README.md](../../protocol/README.md)；决策 D168/D169。
