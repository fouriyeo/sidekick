---
doc: prd/today/SPEC
title: 今天（工作台首页）· 设计/交互
status: active
updated: 2026-12-05
load: on-demand
---

# 今天（工作台首页）· 设计/交互

## 1. 结构

```
侧栏 224
├─ 今天（首项，无快捷键）
├─ 工具：剪贴板 ⌘1 / 备忘录 ⌘2 / 用量 ⌘3 / 语音 ⌘4 / 英语角 ⌘5
├─ AI 等你决定（仅 asking）
└─ 设置 ⌘6

主区（PageShell wide 956）
├─ 页头：问候（34/600）+ 日期/邀请 + 搜索 / 隐私 / 记一条
└─ 12 栏网格
   ├─ 备忘 7 栏（左上）｜待办 5 栏（右上）
   └─ 日记 6 栏（左下）｜英语 6 栏（右下）
```

- 960 内容 730 时仍保持 7/5/6/6，不横向溢出。
- 卡片 16 圆角、白底、0.75px 描边；备忘/待办 min 238，日记/英语 min 248。
- 图标块 28×28、9 圆角、低饱和底 + 彩色线图标：备忘紫 / 待办蓝 / 日记深玫 / 英语绿。
- 页头 actions 在 sticky 玻璃工具栏；未滚动透明，滚动后玻璃 + 紧凑标题。

## 2. 组件

| 组件 | 行为 |
| --- | --- |
| `MemoCard` | `useDesktopMemoStore`；最新 2；行点击 `open(id)` + `go("memo")`；播放按钮 `memoGet` + `convertFileSrc` 直接播；同步状态；capture。 |
| `TodoCard` | `useTodayStore`；勾选/添加/撤销；「完成 N / M」；空态邀请。 |
| `DiaryCard` | `useTodayStore`；大日期、今天一句、周点阵；「补一句/写一句」开编辑。 |
| `DiaryEditor` | Dialog；打开当天日记、光标就位；⌘↵ 保存；空文本删除；保存后更新卡片/点阵。 |
| `EnglishCard` | `useWordsStore`；最新 ready 词 + 最近 3；「复习一组」进英语角；无配额。 |
| `SearchPalette` | 全局层；⌘K；输入 150ms 防抖；↑↓/↵/esc；分组标签；结果跳转。 |
| `TodayPage` | `PageShell wide` + `PageHeader`；组合四卡；初始化隐私；⌘⇧H；focus 跨天重载。 |

## 3. 状态

- **加载**：卡片显示「正在读取…」，不闪空态。
- **空**：每卡一句邀请 + 一个动作；不出现四个「你还没有」、0/5、0/7。
- **错误**：卡片级 `role=alert` 文案 + 不吞错；搜索「暂时不可用」。
- **隐私**：正文替换成固定块；不渲染原文；搜索/编辑器提示；记忆。
- **AI**：asking 一行；标题为空用「新会话 xxxx」；等待时长每 30s 刷新；点击 focus 失败用现有 toast。
- **跨天**：页面 focus / 重新进入重算 day；待办在 `today_todo_list` 内迁移；日记保存时用打开时的 day（跨天提示由编辑器日期可见）。

## 4. 搜索

- 后端 `today_search`：today.db 的日记/待办 + `memos.title/summary/transcript` + `memo_segments.text` + 生词。
- 每类最多 10 条，聚合后按 `at` 倒序、截 30；查询空/超过 100 字返回空。
- 结果点击：日记 → 打开对应日编辑器并回今天；备忘 → 打开详情并进备忘录；生词 → 打开详情并进英语角；待办 → 回今天。
- 只搜本机；不联网；不建跨设备索引。

## 5. 隐私

- 顶栏眼睛 + `⌘⇧H`；localStorage `sidekick:today:privacy`；跨会话记住。
- 卡片在 privacy 时只渲染占位块；`aria-label`/标题属性也不带正文；播放按钮用「播放录音」。
- 搜索面板在隐私态显示提示、不请求；编辑器按钮禁用；AI 标题遮住。
- v1 只覆盖今天页与侧栏 AI 行；其他页面的隐私后续再做（剪贴板已有自己的模式，不混用）。

## 6. 视觉

- 画布：浅色 `#ffffff`，侧栏 `#fafbfc`；深色 `#000000`。
- 卡片：`--card-shadow` 0.75px + 极浅阴影；不做彩色氛围背景。
- 侧栏：去 ambient；工具分组标签 10.5；AI 行 40 高；设置底部。
- 用量页：`dsl-usage-canvas` 改为中性白/黑底，数据色保留；不做绿色背景。
- 兼容：hex、flex；不用 oklch/dvh/color-mix/CSS translate；reduce-motion 关闭过渡。

## 7. 键盘

- `⌘1–⌘6` 工具/设置不变；今天无快捷键，侧栏首项可达。
- `⌘K` 搜索；`⌘⇧H` 隐私；`⌘↵` 保存日记；`Esc` 关闭搜索/编辑器。
- 输入框内不劫持数字快捷键；搜索面板 ↑↓/↵/esc。
