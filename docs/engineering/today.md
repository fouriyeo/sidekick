---
doc: engineering/today
title: 今天（工作台首页）· 实现
status: active
updated: 2026-12-05
load: on-demand
owner: engineering
related:
  - ../prd/today/PRD.md
  - ../prd/today/SPEC.md
  - ../prd/today/ACCEPTANCE.md
  - ../standards/engineering.md
  - ../../app/src/desktop/styles/today.css
---

# 今天（工作台首页）· 实现

> 回答「怎么实现」。产品规则见 [PRD](../prd/today/PRD.md)，交互见 [SPEC](../prd/today/SPEC.md)。桌面专属；不改 WS 协议。

## 1. 文件

```text
app/src-tauri/src/today/
  mod.rs        TodayHub（data_dir()/today.db）
  db.rs         SQLite：diary + todos + 搜索
  types.rs      serde camelCase
  desktop.rs    Tauri 命令 + today_search 聚合

app/src/protocol/today.ts          # 命令/搜索结果类型
app/src/shared/lib/tauri.ts        # COMMANDS + wrappers
app/src/desktop/pages/today-page.tsx
app/src/desktop/features/today/
  day.ts / today-store.ts / privacy-store.ts / search-store.ts
  components/today-card.tsx / today-tile.tsx
  components/memo-card.tsx / todo-card.tsx / diary-card.tsx
  components/diary-editor.tsx / english-card.tsx / search-palette.tsx
app/src/desktop/styles/today.css
app/src/dev/tauri-mock.ts          # 浏览器 mock
scripts/qa-desktop-ios.mjs         # 今天页截图 + 960
```

导航：`desktop-nav.ts` 的 `DesktopView` 加 `today`，`DESKTOP_NAV` 加 `group: "home" | "tools"`；`initialRoute()` 兜底 today；`overview`/`sessions` 别名落 today。侧栏分组渲染；AI 行在工具下方；设置仍在底部。

## 2. 数据

`data_dir()/today.db`，`PRAGMA user_version = 1`，文件 0600：

```sql
CREATE TABLE diary (
  day TEXT PRIMARY KEY, text TEXT NOT NULL, updated_at INTEGER NOT NULL
);
CREATE TABLE todos (
  id TEXT PRIMARY KEY, text TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0,
  day TEXT NOT NULL, created_at INTEGER NOT NULL, done_at INTEGER, carried_from TEXT
);
CREATE INDEX todos_day ON todos(day, done, created_at);
```

- `day` 是本地 `YYYY-MM-DD`（用 `dayKey()`，不用 `toISOString`）。
- **D167**：`todo_list(day, carry)` / `today_todo_list(day, carry)` 增加显式 `carry`；只有查看今天（`day === todayKey()`）时前端传 true 并迁移更早的未完成项。浏览历史日期不迁移、不改写待办（避免日记页看昨天时把待办搬过去）。`today-store.load` 默认 `carry = day === todayKey()`，换日先清空旧日 diary/todos/week。
- `today_todo_list(day)` 先把 `day < 当前` 且 `done = 0` 的项迁到当前日（`carried_from` 记来源），再按 `done ASC, created_at ASC` 返回。
- 日记空文本保存 = 删除；上限 10k 字；待办 trim 后 1–200 字。
- 没有手机同步/事件；单窗口。备忘/生词变更由现有 `memo-changed` / `word-changed` 刷新。

命令（`lib.rs` 注册）：`today_diary_get/save/week`、`today_todo_list/add/toggle/remove`、`today_search`。

## 3. 搜索

- `today.db.search`：日记文本 + 待办文本；`LIKE ... ESCAPE '\'`，参数化。
- `MemoDb::search`：`memos.title/summary/transcript` + `memo_segments.text`；按 `created_at` 倒序、去重、截断。
- `WordHub.list(Some(q))`：词/释义查询。
- `today_search` 聚合三类，按 `at` 倒序、最多 30；查询空或 >100 字返回空。
- 前端 `SearchPalette`：输入 150ms 防抖；结果按 kind 分组展示；↑↓/↵/esc；隐私态不请求。

## 4. 隐私

- `useTodayPrivacyStore`：localStorage `sidekick:today:privacy`；`⌘⇧H`/眼睛；记忆。
- 组件按 `privacy` **不渲染正文**，只给 `<Redacted>` 固定块；`aria-label`/`title` 不带正文；播放按钮改成「播放录音」；AI 行标题遮住。
- 搜索/编辑器在隐私态提示先关闭；这是「不把正文塞进 DOM」，不是 CSS 模糊。
- v1 只覆盖今天页 + 侧栏 AI 行；其他页面后续。

## 5. 侧栏 AI

- `visibleSessions(sessionList,{})` 取 asking；`sessionTitle` + `waitText(lastEventAt)`；点击 `connection.requestFocus(id)`。
- 只有 asking 时渲染；没有 asking 时整行消失；服务未启动行保持。
- 等待时间每 30s 刷新；隐私时标题换成 `.sidebar-ai-redacted`，`aria-label` 也不带标题。

## 6. 视觉

- `ios.css`：删除 `.desktop-ios` 与 `html.dsl-vibrancy .dsl-main` 的 ambient radial；浅色 `--background #ffffff`、`--sidebar #fafbfc`、`--muted #f5f6f8`、`--accent #f4f5f7`、`--card-shadow` 0.75px；深色保持黑底。
- `.dsl-sidebar` 背景改 `var(--sidebar)`；vibrancy 下保留系统材质；透明小窗（`.dsl-transparent-window`）不动。
- `usage.css` 的 `dsl-usage-canvas` 浅/深改中性白/黑；数据色保留。
- `today.css`：12 栏 7/5/6/6、卡片、图标底色、四卡内部、隐私块、搜索面板、侧栏 AI 行。
- 兼容：hex、flex；无 oklch/dvh/color-mix/CSS translate；reduce-motion 关过渡。

## 7. 测试与坑

- Rust：`today::db` 的日记/待办/跨日/搜索；`memo::db` 的全文/分段搜索。
- 前端：`today-store`、`privacy-store`、`diary-card` 隐私不渲染、`search-palette` 防抖/键盘；`app.test`/`desktop-nav.test` 更新默认页/分组/旧别名。
- QA：`qa-desktop-ios.mjs` 增加今天；1180/960 浅深；无溢出/console error。
- 已知坑：`memo/db.rs` 的 `ESCAPE '\'` 在 Rust 字符串里要写 `'\\'`；`today_todo_list` 先在锁内迁移再查，别嵌套锁；隐私不要用 blur；`color-mix` 在 WebView 103 不生效。
