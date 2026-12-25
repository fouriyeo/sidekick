# 变更历史

> 2026-10-31 → 2026-11-13 的变更记录，按日期排序；每条保留主题、决策编号（D）、结论/影响与验证证据，细节见 [decisions.md](./decisions.md)，当前快照见 [status.md](./status.md)。
> 编号只作文档索引：原 `status.md`「时间线」1–44 条 + 末尾错位追加的 45–63 条合并重排为 1–64（重复编号「46」的两条按不同主题分别保留）。

## 变更时间线

1. **2026-10-31 · 立项与命名** — 命名「小跟班 / Sidekick」，创建仓库 `fouriyeo/sidekick`（2026-11-08 起公开）。
2. **2026-10-31 · 环境与安卓工程** — 装 Rust、JDK 21、Android cmdline-tools/SDK/NDK，配好 Tauri 安卓工程。
3. **2026-10-31 · 蓝牙预研** — Python `bless` 验证 Mac 可作 BLE 外设；后暂停，主线转局域网（见 [ble-notes.md](./ble-notes.md)）。
4. **2026-10-31 · 局域网 MVP 实现** — 桌面 axum HTTP/WS 服务 + 二维码 UI；安卓 App 用 Rust WS 客户端 + 手机 UI。
5. **2026-10-31 · 首版黑屏修复** — CSS 类名冲突把 `<body>` 隐藏；删旧 DOM/styles 重新出包安装。
6. **2026-10-31 · 双向收发真机验证** — 手机 App ↔ 桌面端双向消息通过（Realme RMX3370 / Android 13，无线 adb）。
7. **2026-10-31 · 工程清理** — 清模板残留与未用插件；包管理器 npm → pnpm（`pnpm-lock.yaml` 入库）。
8. **2026-10-31 · 前端重构脚手架** — React 19 + Tailwind v4 + shadcn/ui（Base UI, base-nova）+ Motion + Zustand；Biome/Vitest/别名就位，旧 UI 未迁移；证据：`pnpm test` 2 个冒烟用例。
9. **2026-10-31 · 文档树与 PRD 落地** — `docs/INDEX.md` + product/standards/prd/engineering 四分支；宠物与麦克风 PRD/SPEC/ACC；子智能体与 Skill；`scripts/check-docs.mjs`。
10. **2026-10-31 · 前端 Phase 1** — React 双 entry（`entries/desktop|mobile`）、连接/聊天 1:1 迁移、`protocol/messages.ts`、`shared/lib/tauri.ts`；删旧 `main.ts`/`styles.css`；证据：40 tests + tsc/lint/build、`check-boundaries`，Realme 真机双向收发通过。
11. **2026-10-31 · 宠物 P0 代码** — 状态机/手势/精力亲密度/确定性存档/静态舞台/双姿态/命名/设置 + 宠物主界面与聊天入口；证据：84 tests、debug APK、`check-boundaries`，无头 Chrome 视觉验证通过。
12. **2026-10-31 · 宠物姿态随屏幕方向** — `useOrientation`（matchMedia + resize/orientationchange），横屏 docked / 竖屏 handheld，设置可手动覆盖；真机旋转验证通过（2026-11-03 起锁竖屏，方向能力已删）。
13. **2026-10-31 · 手机自动发现电脑** — UDP 广播探测（固定 47820）+ 桌面单播回主机名/真实端口；服务端口改候选 47810–47814、8848 回退；启动即自动连接、桌面二维码改按需展开；证据：logcat「发现 1 台 → 连接」、占 47810 后回退 47811 真机通过。
14. **2026-10-31 · 麦克风 spike** — WebView `getUserMedia` + PCM16 → 手机 Rust → 桌面 whisper.cpp 本机转写 → `arboard` 写剪贴板；证据：真机 5 秒长按（约 143KB WAV）与合成中文 WAV 转写通过（本机转写 2026-11-02 已下线）。
15. **2026-10-31 · 麦克风 P0 后端** — 二进制 PCM16（`mic.*` + `SK01` 帧）、服务端单会话缓冲、whisper-rs 预热转写、CGEvent 自动粘贴（未授权复制）、手机波形/上滑取消/结果卡；证据：Python WS 客户端 3.9 秒中文返回 `mic.result(copied, accessibility_off)`，预热后转写 0.2–0.3s。
16. **2026-10-31 · 桌面设置页 + 剪贴板历史** — 语音模型下载/选择/删除/预热、辅助功能授权卡片、语音状态浮层；剪贴板文本历史/搜索/置顶/隐藏内容过滤/`0600` 持久化；证据：复制后 1 秒内落盘、Concealed 类型不记录（模型部分 2026-11-02 移除）。
17. **2026-11-01 · 断连自动重连** — 退避 1s→2s→4s→8s→16s→30s，每次先静默 UDP 重新发现再连；多台回上次那台、无地址停止；切后台暂停、回前台立即重试；聊天页常显倒计时 + 立即重连/重新搜索；证据：杀桌面后真机按退避重试、桌面恢复与端口回退 47811 均自动连上，重连 UI 147 tests。
18. **2026-11-01 · 宠物页屏幕常亮** — 设置「显示 → 屏幕常亮」真开关（默认开）；`set_keep_screen_on` 用 JNI 加/清 `FLAG_KEEP_SCREEN_ON`，仅宠物页前台生效；旧存档 `"never"` 归一化为开；证据：`dumpsys window` 含 KEEP_SCREEN_ON 且切页释放，159 tests。
19. **2026-11-01 · 手持录音 UI 修复** — 录音条/结果卡/临时提示移入独立绝对定位覆盖层，右下 96dp 麦克风按住后不再被撑宽居中；证据：无头 Chrome + Realme CDP 实测按钮中心偏差 0px。
20. **2026-11-01 · 语音转写结果入库** — `write_text_and_record` 写系统剪贴板后以 `kind="voice"` 记入历史（暂停记录只写剪贴板、不入历史）；剪贴板 UI 显示 `N / 100 条` 并给语音条目加标签；证据：`record_item` 单测（去重保置顶/100 条裁剪）、164 tests / 24 Rust。
21. **2026-11-01 · 手持语音交互调整** — 去掉矛盾的左下 X 取消按钮（按住时点它必须先松手，松手即已结束），取消只保留上滑；语音按钮改底部居中、录音条/卡片在其上方；取消提示「已取消，没有发送。」
22. **2026-11-01 · WebView 103 居中偏移修复** — Tailwind v4 的 `translate` 工具类输出 CSS `translate` 属性，WebView 103 忽略导致按钮偏右 48px；改 `inset-x-0 + flex` / `mx-auto`；证据：真机 CDP 复验中心偏差 0px。
23. **2026-11-02 · 触感接管 + 可配时长** — 关 WebView 默认长按震动（`setHapticFeedbackEnabled(false)`），App 用 `performHapticFeedback` 发轻/中/成功/失败（不申请 VIBRATE）；麦克风按下中震、宠物页禁长按选中；自动变暗默认 5 分钟、常亮上限默认 2 小时可调；证据：真机 logcat 无默认长按震动、waveform 45ms，174 tests。
24. **2026-11-02 · AI 联动（DSH hook）开发** — `docs/prd/hook` 落地；桌面「AI 联动」页 + 本地脚本注入 + Rust 回环桥 + `status` 协议 + 手机四态动作/三音效；首次开启需重启 DSH 一次、之后热开关；证据：291 tests / 36 files、Rust 71、脚本 32 通过（真实 DSH 加载待验）。
25. **2026-11-02 · 百炼云端唯一** — 下线本机 whisper（`asr_models.rs`、`whisper-rs`、cmake/libclang 前提、模型管理命令）；`AsrSettings` 只留 `{version, consentCloud, apiKey, keyPresent, keyHint, bailian}`，旧字段忽略；未配置/未同意/无 Key 直接 `mic.error`、不回退；协议移除 `engine/model/fallback`。
26. **2026-11-02 · 语音配置页 + 用量统计** — 桌面导航加「语音」；百炼只填完整 URL + Key/模型/语言/场景/热词/同意/测试/保存/清除（Key 存 `asr.json` 0600，不读 Keychain）；用量区间切换（今天/7/30/365，今天无明细、1 年按月）、`asr_usage.json` 0600 最多 400 天、北京/新加坡价估算。
27. **2026-11-03 · AI 会话列表 + 竖屏单布局** — `status` 增 `sessionList`（最多 50 条），DSH 插件维护标题/状态/完成时间；手机宠物页上方会话列表（收起 1 / 展开 5 / asking 自动展开 / 本地清除）；点 asking 发 `focus.request` 唤起 DSH（1.5s 限频）；删方向/双姿态、Android 锁竖屏；麦克风改 56px 胶囊。
28. **2026-11-03 · 固定文件名安装包（D63，已被 D125 撤销）** — `release/Sidekick-macOS.dmg`（3.8MB，未签名）+ `release/Sidekick-Android.apk`（7MB，release 构建 + 本地 keystore 签名，`apksigner verify` 通过）；新增 `scripts/package-{desktop,android,release}.sh`，每次覆盖同名文件、不建版本目录（D125 起产物不入库，改 GitHub Releases 分发）。
29. **2026-11-04 · 结果卡片手动「回车 / 清空」（D68）** — 新增 `key.request`/`key.result` 与 `desktop_keys.rs` 安全闸门（目标窗口=插入时前台应用、密码框/未授权/非 macOS 拒绝、30s 时效、成功作废、500ms 限频）；清空两次确认；仍绝不自动回车/发送。
30. **2026-11-04 · 下线宠物触摸互动（D69）** — 删手势识别、点击/抚摸、爱心、亲密度、`interacting` 与设置「无障碍互动」；点宠物无任何反应；保留命名爱心、AI 四态、睡眠/06:00 醒来、自动变暗；存档 version 1 不变。
31. **2026-11-04 · 麦克风会话稳定性 + 电脑端中断（D70）** — 手机启动串行化（`startingRef`/token/pointerup 兜底）；服务端同端重复 start 取最新、`maxMs+3s` 看门狗、`mic.stop` 严格 owner+session；新增 `mic.cancel`，桌面浮层「取消录音」1 秒内两端 idle、不转写不插入；超时提示「录音超时，已自动停止。」。
32. **2026-11-04 · 视觉系统方向 B「深潜声呐」+ 双主题（D71）** — `tokens.css` 重写深海语义色板（全 hex，默认深色）；主题运行时（`sidekick:theme` system/light/dark、防闪内联脚本、`shared/lib/theme.ts`、`data-theme`+`.dark` 双写、Sonner 跟随）+ 设置「外观」；桌面/手机换皮、宠物图集不重绘；`design-lab/` 评审稿删除。
33. **2026-11-04 · Android 16+ 局域网权限（D72）** — `targetSdk ≥ 36` 需运行时 `ACCESS_LOCAL_NETWORK`，缺它时广播与 TCP 全被拦（`appops` 显示 ignore、shell `curl` 却能通）；manifest 声明 + `MainActivity.kt` 请求；证据：授权后局域网直连成功、重启 8 秒内重连（该办公网仍抑制广播，自动发现 0 台）。
34. **2026-11-04 · 手机扫电脑二维码连接（D74）** — 企业网只放行单播时的兜底；桌面二维码内容不变；手机 `getUserMedia` + `jsqr` 逐帧解码（懒加载 43KB gzip），只认 IPv4、忽略 path/query；相机权限由 wry 自动弹系统授权；真机修掉扫码页首开失败与返回键层级。
35. **2026-11-04 · 外观默认跟随系统 + 宠物舞台随主题（D76，取代 D71 两点）** — `sidekick:theme` 缺失/非法一律 `system`；`--pet-*` 随主题，浅色「海玻璃舞台」（`--pet-bg #dcebe7` 等）+ `--pet-coral-foreground`；始终深色的桌面麦克风浮层用 `.deep-sea-scope` 钉住；鲸鱼不加 filter。
36. **2026-11-04 · 宠物交互收敛 + 会话行工具类别（D77/D78）** — 删手机舞台声呐环、宠物不再响应麦克风（去 `MIC_*` 事件/姿态/心情/音效）、done 改 loop（1.6s/轮）；修 `phaseUntil` 到点补 TICK；hook v3 + 双端白名单只同步粗粒度工具类别（bash/read/edit/search/web/agent/plan/tool），不读提示词/回复/参数/路径。
37. **2026-11-05 · 首次命名/改名下线** — 删 `name-prompt`/宠物爱心/`NAME_SET`/`celebrating`/`happy`/`phaseUntil`/`setName`；存档 version 1 保留、旧 `name` 忽略；宠物固定「小跟班」、首见文案改「你来了。我是小跟班。」；设置页删名字表单并重排 01 反馈 / 02 外观 / 03 显示 / 04 重置宠物 / 05 关于。
38. **2026-11-05 · 指挥舱 A 重设计（D79；桌面已被 D85–D87 取代）** — 桌面 5 视图 + 48 全局状态条 + 72 图标导航 + 56 页头 + 全局麦克风浮层，聊天降级为「系统 › 消息」；共享状态/会话/活动底座与 `system.clients`；手机部分由 D80 取代；状态词表（连接 7 / AI 4 / 麦克风 9）继续有效。
39. **2026-11-05 · 手机干净版两页壳（D80）** — 只留宠物（根）/ 设置（二级），删动态页与底部 tab；宠物页 = 顶栏 → 会话卡（折叠 1 / 展开 5 / working wash / × 二次确认）→ 无底色鲸鱼（230）→ 居中 56 薄荷麦克风；结果卡三段弹窗；新增 `.mobile-clean` 作用域令牌；证据：591 tests / 72 files，真机 Realme 基础页通过、390/320 浅深截图通过。
40. **2026-11-05 · 手机字体收敛（D81）** — CDP 确认 WebView 把 `sans-serif` 解析成 OPPO Sans；真机对比后选 MiSans Normal 400（3.9MB WOFF2），标题 16→15、设置说明行高 1.625→1.45（2026-11-06 又换 HarmonyOS Sans SC，见 43 条）。
41. **2026-11-06 · Token 用量看板 V1（D82–D84）** — 桌面「用量」+ 手机用量页；只读 `~/.dsh/storages/cost-meter/ledger.json`，按客户端/会话/模型分组；`usage.request`/`usage` 协议带 `data` 包装（不含提示词/路径/cwd）；价格 seed + 本地缓存 + overrides + DeepSeek 峰谷，实际 `costCny` 优先；证据：602 tests / 74 files、Rust 161、真实账本 7 天直算一致（¥128.93 / 2,174,514,477 tokens）。
42. **2026-11-06 · 电脑端菜单栏常驻（D88）** — 关窗 = 隐藏窗口（`prevent_close`+`hide`），HTTP/UDP 发现/hook 桥/剪贴板监听继续跑；Accessory 隐藏 Dock；36×36 单色模板托盘图标，右键「显示主窗口 / 退出 Sidekick」是唯一退出入口；托盘失败退回「关窗即退出」；证据：47810/47820/47815 同时监听、`ApplicationType="UIElement"`、592 tests。
43. **2026-11-06 · 手机设置页排版 + 鸿蒙字体（D90/D91）** — 行标题 15/21、说明 13/19、卡片行高 56/60、间距 20、分段 36；字体换随包 HarmonyOS Sans SC Regular（8.1MB TTF，许可禁转 WOFF2），删 MiSans；证据：Honor BKQ-AN10（Android 17 / WebView 156）CDP 确认实际渲染，冷启动字体加载约 430ms。
44. **2026-11-06 · 首用清单 ③④ 真实状态（D92）** — 新增 `desktop.status`（`asrConfigured`/`asrHasKey`/`accessibilityTrusted`/`ts`，只含布尔+时间戳）；桌面在连接与 `status.request` 时下发；手机连接/回前台/开设置页刷新，③④ 为 true 才显示「已完成」，旧桌面仍显示「在电脑上完成」。
45. **2026-11-06 · 手机顶栏 v17（D93）** — 连接状态收成信号塔图标（连上只显示图标、未连上补短词），右侧今日用量数字（13/400 tabular，点开用量页），设置页删用量入口；`usage-store` 加独立 `today` 快照；证据：618 tests、390/320 浅深 QA 无溢出。
46. **2026-11-06 · 语音录音/结果 UI 重做（D100）** — 录音胶囊深石墨 `#2C2C2E` + 向上阴影，取消提示移胶囊上方；实时卡/结果卡共用白卡（距底 170→110），去掉 grabber/复制/时间/卡内动作；清空/回车改麦克风左右两个 56px 圆钮、仅 `inserted` 出现；证据：672 tests，debug APK 构建成功。
47. **2026-11-06 · App 图标与品牌标记换「随身卡」（D99）** — 歪 3.5° 奶油卡 + 穿透挂孔 + 斜切一角 + 琥珀灯，深青底 `#0F3A3E`；App 图标走位图 `brand/appicon.png`，小尺寸走 `scripts/gen-brand-mark.py` 矢量派生；重生成全平台图标并修 Android 自适应白边；三条图标规则（差异只在轮廓、底色抢边界、玻璃不当材质）；Dock/菜单栏/真机主屏待目检。
48. **2026-11-06 · 语音收回「设置 › 语音输入」单页（D101，导航部分已被 D104 取代）** — 当时桌面一级回到 概览 ⌘1 / 内容 ⌘2 / 用量 ⌘3 / 设置 ⌘4；设置新增语音单页（百炼配置 + 关键词 + 用量三段、内部不 push）；删旧语音一级页与 3 个二级页；关键词单列表 2000 上限/权重 4、`asr_keywords_save` 保留。
49. **2026-11-07 · 语音升为第 4 个一级入口（D104，取代 D101 导航）** — 桌面 5 项：概览 ⌘1 / 内容 ⌘2 / 用量 ⌘3 / 语音 ⌘4 / 设置 ⌘5；语音单页三段不 push，未配置时侧栏 6px 琥珀点；设置删「语音输入」行；`?view=voice`/`?view=models` 落语音页。
50. **2026-11-07 · 语音用量记账修复（D105）** — 百炼 `task-finished` 只回 `payload.output={}`，usage 实际在部分 `result-generated.payload.usage`；改为逐事件累计、task-finished 自带优先、为空用快照兜底；证据：12 个 bailian 测试全绿，价格 ¥6/¥4.5（北京）与账本自洽（368×6+46×4.5=2415 微元）。
51. **2026-11-07 · 手机会话卡改浮层（D107）** — 会话卡绝对定位浮在宠物舞台上（top 8 / 左右 16），展开只加 `max-height` 124→325（260ms），鲸鱼固定 230 零位移；字号收一档（标题 13/18、行高 50）；完成态自动展开 + 薄荷对勾 + 1.4s 脉冲，可点发 `focus.request`；证据：692 tests、390/360/320 浅深宠物坐标零位移。
52. **2026-11-07 · 菜单栏 Token 用量小看板（D108，取代 D88「左键显示主窗口」）** — 独立 `usage-panel` 预创建隐藏窗口，左键贴图标下方弹 320×392 只读卡片；点外部/Esc/Cmd+W 收起不销毁；「打开用量页」显示主窗口并发 `sidekick-navigate`；只读复用 `token_usage_stats`、不新增协议；证据：Rust 184（含 6 个定位单测）、698 tests、58 张 QA 截图。
53. **2026-11-07 · 看板分组 tab + 占比条加粗（D109，补 D108）** — 分组区改「客户端/会话/模型」三档下划线 tab（默认模型、切 tab 不重读账本），每组按金额 Top 3；占比条 2px→4px 圆角底轨 + 填充 75%，组内无数据给空文案；证据：`usage-panel.test` 7 例、QA 面板 4 张更新。
54. **2026-11-07 · 动效图标统一到 `shared/ui/motion`（D110）** — 5 个基础件 `LoadingOrbit`/`LoadingDots`/`HintCheck`/`HintAsk`/`HintError`：只吃 currentColor、尺寸走 size、默认 aria-hidden、尊重减少动效；环加粗放慢；手机接入会话行/麦克风/连接页；证据：706 tests，试样台删除。
55. **2026-11-07 · 看板留白 + 近 7 天柱悬停（D111，补 D108/D109）** — 卡片 320×392→320×432（窗口 360×468），分组行 26→32、行间 gap 5、tab 间距 16；迷你柱加鼠标命中高亮 +「日期 · 金额」气泡；证据：60 张 QA、`usage-panel.test` 8 例。
56. **2026-11-07 · 看板卡片上移 + 阴影外扩（D116，补 D108–D111）** — `GAP` 6→0，透明留白改左右 20 / 上 8 / 下 28，阴影 `0 8px 18px` + `0 2px 6px` 落在留白内；窗口层不铺底色/阴影；证据：Rust 184、QA 60 张（卡片 320×432 不裁切）。
57. **2026-11-07 · 语音备忘录需求定稿（D115，未写代码）** — 只做 AI 处理管道（语音 → 分段 ASR → LLM 出标题/类型/摘要/待办），不做完整 AI 会话；手机主设备、录音默认保留、只做局域网同步；产出 `docs/prd/memo/*` + `docs/engineering/memo-pipeline.md`；实现前先做锁屏录音存活与手机直连百炼 TLS 两个 spike。
58. **2026-11-08 · 语音备忘录范围调整（D118，调整 D115）** — 锁屏/后台录音、发热/耗电与成本估算移 P2 暂缓；MVP 改 WebView `getUserMedia` + PCM 分片（仅前台/亮屏）、音频先存 WAV（约 115MB/h）；验收 M-02 改前台限制、M-02b 标 P1。
59. **2026-11-08 · 「内容」改名「剪贴板」+ 设置收回剪贴板页（D119）** — ⌘2 页改名（视图 id 仍 `content`，`?view=content`/`?view=clipboard` 双别名）；删「设置 › 剪贴板」二级页、设置首页该行与 `SettingsSection` 的 `clipboard`；剪贴板页开关组加「设置」组标题；证据：708 tests、58 张 QA 无溢出。
60. **2026-11-08 · 剪贴板「最多保留」可配（D121，补 D44）** — 默认 100、范围 10–200（`clamp_max_items`），存 `~/.sidekick/clipboard.json › maxItems`（旧文件缺字段回落 100）；剪贴板页「设置」组加「最多保留」iOS 分段 20/50/100/200；`clipboard_set_max_items` 夹取后即时按置顶优先裁剪、原子落盘并广播；证据：Rust 188、709 tests。
61. **2026-11-08 · 语音备忘录 S1+S2（D122，实现 D115/D118）** — 手机：前台录音 1 秒分片直写 WAV（崩溃可恢复）、rusqlite、5 分钟分段百炼 WS 转写、qwen-plus 结构化、单飞管道与重试、全屏备忘录页；Key 由电脑 6 位一次性码配对下发（MVP 存 App 私有文件 0600，Keystore 列 P1）；桌面：`memo.*` 路由 + SK02 分块、`sidekick.db` 只读镜像（sha256 校验后 committed）、语音页「配对手机」；证据：Rust 201、前端 724 tests / 84 files、debug APK 299MB。
62. **2026-11-08 · 看板卡片区铺原生磨砂「真玻璃」（D120，补 D108/D116）** — `backdrop-filter` 采不到透明窗口背后像素，改 `panel_glass.rs` 只给 320×432 卡片区（圆角 18）垫 `NSGlassEffectView`（低版本退 `NSVisualEffectView`），不铺整窗；`panel_glass_ready` 为 true 才把卡片换薄 tint；`SIDEKICK_UI_VIBRANCY=off` 回退；二次收紧去掉描边/投影并裁掉玻璃外溢柔光；证据：Rust 184、708 tests、A/B 区块 stdev 69.6→48.2。
63. **2026-11-08 · 桌面备忘录独立一级页（D123）** — 桌面一级从 5 变 6：概览 ⌘1 / 剪贴板 ⌘2 / 备忘录 ⌘3 / 用量 ⌘4 / 语音 ⌘5 / 设置 ⌘6；剪贴板恢复单一职责、删分段与 `topSlot`；新增 `memo-page.tsx`（只读镜像，桌面不编辑不删除）；旧 `?view=content&tab=memo` 重定向 `?view=memo`；证据：731 tests / 86 files、QA 66 张截图。
64. **2026-11-08 · 备忘录交互改版 v0.3（D124）** — 手机底部固定录音条（64、距底 24+safe-area）+ C 双模（按住 ≥400ms 松手存；轻点 ≤400ms 锁定再点结束；上滑 80dp 取消）；周/月双视角日历（周条 44×52 可横滑、月网格 42 格 44×44、录音中全锁）；补首录隐私 Sheet、`memoBusyNow()` guard、取消二次确认、触感、`aria-live`、详情复制全文；桌面改宽幅两栏（`PageShell size="wide"` 956）；日期语义抽 `shared/lib/calendar.ts`；证据：761 tests / 89 files、`scripts/qa-memo.mjs` 14 用例、debug APK 314MB。

65. **2026-11-08 · 仓库开源（D127）** — 仓库由私有转公开，源码 MIT；`LICENSE` / `NOTICE.md`（宠物图集例外、HarmonyOS Sans 字体协议全文）/ `.github`（贡献、安全、issue 模板、PR 模板、CI）/ 中文开源版 README（4 张 dev-mock 截图）；历史里真名、个人/公司邮箱、本机路径、公司 WiFi 名用 `git-filter-repo` 替换后 force push。证据：`check-docs` 通过、CI 首跑、公开后匿名 clone 通过。
65. **2026-11-09 · 英语角（生词本）双端落地（D128/D129）** — 桌面第 7 个一级页「英语角 ⌘7」+ 手机全屏页（顶栏原消息位）；Rust `word` 模块（SQLite 词库、百炼 `qwen3.8-flash` 解释/造句、JSON 修复兜底、日用量 `word_usage.json`、字段级双向同步 `word.*`）；桌面/手机各自本地库，配对后局域网合并；Key 复用桌面 `asr.json` 与手机备忘录配对下发；证据：Rust 231 tests、前端 838 tests / 100 files、`pnpm typecheck/lint/build`、`qa-desktop-ios.mjs` 72 张截图无溢出、Android debug APK 构建通过；真机（Android 13 / ColorOS）双向同步已验证（桌面 → 手机快照、手机离线新增 dirty → 联网补推、ack 清 dirty）；账单对账待补。
66. **2026-11-10 · 英语角语音朗读（D130）** — 接入 qwen-audio-3.1-tts-plus：单词 0.85 语速、例句自然语速、`language_hints:["en"]` + 指令控制；音频按 `sha256(model|voice|rate|text)` 缓存到 `word_audio/`，重复播放 0 请求 0 费用；桌面失败回退 macOS `say`；用量新增语音合成次数/字符/估算费用。证据：真机（Android 13）单词与例句合成成功（mp3 24kHz）、二次播放缓存命中（文件数/计费不变）、按字符记账正确；Rust 235 tests、前端 105 files / 872 tests、桌面 QA 72 截图无溢出。

67. **2026-11-13 · 玩法模块方案 + K歌/扩音调研（D131）** — 新增 `docs/prd/playground/`：非主功能小功能候选池（入口、Gate 0、生命周期、候选表）；K歌/人声扩音完成产品/UX/架构三方评审与可行性调研：蓝牙音响 + 手机麦（E）最可行、手机喇叭 + 耳机麦（A）最难、电脑放伴奏 + 手机无线麦（D）最稳；结论是**暂不开发**，先用现成扩音 App 试听感；证据：`docs/prd/playground/INDEX.md`、`karaoke.md`、`node scripts/check-docs.mjs` 通过。

68. **2026-11-13 · 桌面快捷键遥控手机录音（D132/D133）** — 桌面新增全局快捷键：默认关闭、默认单键「按一下右 Command」，可自由改左/右 Command、Control、Shift、Option 或任意单键，也可录制组合键（组合键可切按住式）；Rust 新增 `hotkey`（NSEvent 全局+本地旁听、不吞键、单键按一下判定 + 剔除 ⌘C 类误触、Esc 取消、`~/.sidekick/hotkey.json`）、`mic_remote`（单手机路由、2s ack 超时、多手机拒绝）、`mic_hud`（always-on-top 非激活窗口、2.5s 自动收起）；协议新增 `mic.remote` / `mic.remote.ack` / `mic.remote.status`；手机端新增「电脑遥控录音」开关（更多 › 麦克风，默认开）与 `AudioBlockedError → audio_blocked` 明确失败；语音页新增「键盘快捷键」卡。证据：Rust 新增 11 条单测（hotkey 判定 10 + remote 1）、前端 894 tests / 109 files、`pnpm typecheck/lint/build`、`cargo check --tests`、`check-docs`/`check-boundaries`；真机与真窗口验收待补。

69. **2026-11-13 · AI 音效开工音按会话触发 + 完成态时钟容差（D134）** — 手机端 `pet-store` 比对 `status.sessionList` 里处于 working 的会话 id：任一会话新开工就响开工音（5 秒限流、首份快照只建基线不补响），解决多会话并行时聚合状态长期 working、发消息不响的问题；`ai-status` 给 completed 的迟到估算加 5 秒时钟容差（本机手机比 Mac 快约 2.1 秒），避免完成音被误判过期。证据：pet/ai-status 139 tests 通过、`pnpm typecheck` 通过；真机验收待补。

70. **2026-11-13 · 菜单栏看板间隙收到 4pt + 钉住（D135）** — 把原来兼任「窗口上举量」和「卡片间距」的 8pt 顶部留白拆成 `WINDOW_LIFT = 8`（窗口位置公式不动，托盘图标点击区零影响）与 `PAD_TOP = 4`（卡片视觉间隙 8→4pt），窗口 360×468→360×464，玻璃底衬矩形与 `.dsl-panel` 顶部留白同步；面板 header 新增 pin：钉住后只豁免失焦收起（点其它 App / 桌面仍挂最上层），Esc / 再点图标 / Cmd+W 照收，收起不取消钉住、重启重置。证据：Rust 251 tests（`usage_panel` 9 例，含钉住往返与失焦闸门）、前端 113 files / 937 tests（面板 12 例）、`pnpm typecheck/lint/build`、`check-docs`/`check-boundaries`；真窗口间隙与钉住目检待补。


71. **2026-11-14 · 宠物换装 BoopFace + 12 个动作（D136/D137）** — 手机宠物从 OpenPets 图集（`sprite-*` + 760KB WebP）换成 `boopface@0.8.0` 原生 Web Component，固定皮肤 201「冰透蓝」、圆度 50、按压/拖天线/视线跟随全关；新增动作总线（`pet-action.ts` 优先级纯函数 + `pet-reaction.ts` 瞬态反应 + `pet-reaction-wiring.ts` 边沿触发），动作从 4 态扩到 12 个：录音中 `input`、转写中 `inspect`、上屏 `affirm`、失败 `failure`、断连 `failure`、重连 `affirm`（首连不算）、新会话 `surprise`、回来问候 `love`；等待态用 `waiting-wave`（`waiting-spin` 会重叠成独眼、`waiting-wrap` 会空白脸）。**推翻 D77 的「麦克风不产生宠物事件」视觉部分**，保留录音静音音效/触感与「触摸无互动」。授权侧同时清掉 D127 唯一无 LICENSE 的图集资产，NOTICE 改为 BoopFace 声明（代码 MIT、形象不转让）。证据：前端 113 files / 931 tests、`pnpm typecheck/lint/build`、构建产物无 WebP 图集；真机（RMX3370 / Android 13 / WebView 103）working 态 rAF 60fps、`data-pet-action` 四态正确、深浅主题通过；30 分钟 soak 与动作逐项触发待补。


72. **2026-11-13 · 菜单栏看板顶部指引尖（D138）** — 卡片顶部加 16×8 三角指向托盘图标：窗口位置公式不动，顶部留白 4→10（尖 8 + 顶缝 2），尖顶离菜单栏 2pt；尖的横向位置每次定位按「图标中心 − 卡片左边」重算（夹 28–292），写进 CSS 变量并同步重建原生蒙版；玻璃态把圆角裁剪换成「圆角矩形 + 三角」的 `CAShapeLayer` 蒙版（尖与卡片同一块材质），实色态阴影从 `box-shadow` 换成外壳 `filter: drop-shadow()`（投影跟着轮廓走）；新增 `SIDEKICK_PANEL_ARROW=off` 应急开关。证据：Rust 252 tests（`usage_panel` 10 例含尖锚点夹取）、前端 113 files / 939 tests（面板 14 例）、`pnpm typecheck/lint/build`、QA 72 张截图（360×470，卡片 320×432 不裁切）；真窗口用 `SIDEKICK_PANEL_PREVIEW` 截图验证：尖端与卡片是同一块玻璃、贴边夹取时尖跟着图标走、`SIDEKICK_PANEL_ARROW=off` 时玻璃被蒙版裁回卡片矩形（卡上方无磨砂带）。


73. **2026-11-14 · 录音中完成音改为释放后 3 秒补一声（D139）** — `pet-store` 在 `completed` 遇到 `micListening` 时只记一个 pending，麦克风释放 `setMicListening(false)` 后 3 秒补一次完成音；只补最近一次，等待中又开录则顺延，进入 asking 取消；设置页说明补全「只在宠物页前台播放；录音时不响，结束后 3 秒补一声」。原因：真机调试发现用户常在语音输入时完成任务，完成音被录音门禁完全吞掉，视觉会话卡容易被漏看。证据：`pet-store.test.ts` 29 tests（新增 6 个延迟/顺延/去重/asking/离页/后台用例）、mobile 515 tests、`pnpm typecheck/lint/build`、`check-docs`；真机（RMX3370 / Android 13）注入 completed 验证：录音中 0 个振荡器、麦克风释放后 3 秒 3 个振荡器（响一声），真实 DSH 完成链路待回归。

74. **2026-11-14 · 排查日志 + 启动即解锁 Web Audio（D140）** — 手机端加 `[pet-hook]`（收到 status）、`[pet-ai]`（状态/门禁/补音）、`[pet-sound]`（开始/结束）与 Rust `[mobile] status recv` 日志；真机日志抓到 `[pet-sound] complete blocked: not unlocked`：App 重启后未触摸手机，`AudioContext` 未解锁，完成事件与四道门都正常但音效静默。`PetStage` 挂载时主动 `unlock()` 并保留 pointerdown/试听兜底；Wry 在 Android WebView 已关闭 `mediaPlaybackRequiresUserGesture`，真机重启后不触摸即可 `unlocked ctx=running`。证据：`pet-store.test.ts` 29 tests、mobile 515 tests、`pnpm typecheck/lint/build`、`check-docs`；真机（RMX3370 / Android 13）验证：不触摸启动后注入 completed → `complete start/done` 3 个振荡器；录音中注入 → `completed muted by mic` / `defer armed` / 释放 3 秒后 `defer fire` 响一声；真实 DSH 完成链路由用户测试。

75. **2026-11-14 · 菜单栏看板：收起时清掉 DOM 焦点（D138 补）** — 窗口只 hide 不销毁，页面 `activeElement` 留在上次点过的「今天 / 7 天」上；再打开时 WebKit 把焦点还给按钮、按键盘焦点重算 `:focus-visible`，顶部 tab 带一圈薄荷焦点环，看着像被选中。改为 `blur` / `visibilitychange(hidden)` 时 blur 掉活动元素，重新获得焦点后再兜一刀（键盘用户按过 Tab 的不动）。证据：`usage-panel.test.tsx` 15 例（新增 1 例）、`pnpm typecheck/lint` 通过。

76. **2026-11-14 · 清理陈旧 blocked asking，修复完成音永久静音（D141）** — 真机日志旁路抓到插件聚合 `state=asking`、`sessions=2`、`list=36`：2026-11-08 的旧会话「备忘录录音与日记方案」由 `turn/end blocked` 留下 `askKind=null`、无 pending 的 asking，插件用全部 36 个原始会话判断，导致所有 completed 脉冲被 `pulseForCompletedTurn()` 吞掉；桌面桥按归档过滤后手机只看到 4 个会话/working，手机音效与桥本身正常（手动向桥 POST completed → `[pet-sound] complete start/done`）。插件新增 `pruneStale()`：陈旧 blocked asking 10 分钟按 idle、24h 无事件的 idle 会话移除；真实 asking/working 不清。证据：`dsh-hook` 57 tests（新增 fresh blocked / stale blocked / 24h GC 3 例）、`node --check`、`pnpm typecheck/lint`；2026-11-14 19:22 重启 DSH 加载新插件后，真实 DSH 完成链路验证：`[mobile] status recv state=completed` → `[pet-ai] transition working->completed` → `[pet-ai] completed: play now` → `[pet-sound] complete start/done`，完成音响，旧 asking 会话已从列表消失（list=3）。

77. **2026-11-14 · asking 下完成音降级为轻提示（D142）** — 视觉优先级不变，声音不再严格互斥：`pet-store` 比较 `status.sessionList` 的 `completedAt`，首份/断线（>30s 无状态）快照只建基线，只对 15 秒内新完成、在聚合 asking 时调 `playCompleteSoft()`；单音 E6、约 120ms、gain 0.1（峰值 0.39），5 秒最多一次。视觉/文案/宠物姿态保持 asking，不闪 completed；无 asking 时仍播完整 C5–E5–G5 完成音。证据：`pet-store.test.ts` 35 tests（新增基线/asking 轻提示/非 asking/5s 限流/旧完成/断线基线 6 例）、`sound.test.ts` 12 tests（含单音 E6 与门禁）、`pnpm typecheck/lint`；手机 APK 已重打包并安装；真机（RMX3370 / Android 13）注入 asking + completedAt：`[pet-ai] soft complete: asking 下补一声` → `[pet-sound] complete-soft start/done`，宠物保持 asking/wary；真实 DSH asking + 完成场景待用户回归。

## 验证记录（原「已验证」小节，未进时间线的项）
- **2026-10-31 · 早期 MVP 端到端** — 手机浏览器扫码打开桌面 `http://<IP>:<端口>/`；桌面窗口显示地址/二维码、展开出现 160px 二维码；`/download/apk` 返回带正确 content-type 与文件名的 APK；安卓 App 安装启动、双向消息与气泡方向通过（Realme RMX3370 / Android 13）。
- **2026-11-06 · 电脑端「简约 iOS」重做（D85，结构/导航已被 D104/D119/D123 迭代）** — 4 个一级页 + 216 侧栏 + iOS 分组列表 + 设置 push；证据：588 tests / 71 files、`scripts/qa-desktop-ios.mjs` 36 张截图无溢出/无 console error；真实窗口交通灯/拖动区待人工目检。
- **2026-11-06 · Liquid Glass 质感层（D86）** — 224 玻璃侧栏 / sticky 玻璃工具栏 / 胶囊控件 / spring / grain，玻璃只做控件层，`prefers-reduced-motion` 与 `prefers-reduced-transparency` 双退化；证据：592 tests / 72 files、44 张截图 + CDP 实测（数字补间、按压缩放、弹层 token）。
- **2026-11-06 · 窗口级材质（D87）** — 透明窗口 + `NSVisualEffectView`（`macOSPrivateApi`），`.dsl-vibrancy` + `sidekick:vibrancy=off` 回退；证据：`pnpm tauri dev` 启动成功、46 张截图 vibrancy 段通过；真实窗口材质观感待人工目检。
- **2026-11-06 · 语音一级页 + 关键词（D94，导航部分已被 D101/D104 取代）** — 根页三组摘要 + push 二级页，关键词单列表 2000 上限/权重 4；证据：644 tests / 77 files、Rust 174、桌面 QA 全页截图无溢出；真实百炼 Key 下 2000 词首包延迟待验。

78. **2026-11-14 · 删桌面「概览」页，状态改沉默即正常（D143）** — 用户判断「服务 / 手机 / AI / 当前会话 / 最近一次语音」没有一条读了会改变动作，整页删除：一级 6 个 剪贴板 ⌘1 / 备忘录 ⌘2 / 用量 ⌘3 / 语音 ⌘4 / 英语角 ⌘5 / 设置 ⌘6，默认页与兜底页 = 用量（先落剪贴板，同日按用户要求改为用量看板）；`?view=overview` / `?view=sessions` 重定向默认页。侧栏三行状态摘要改为「只在需要出手时出现」：`服务 未启动`（connection.status === "error"）与 `AI 等你决定`（`visibleSessions` 里 asking 一条，点击发 `focus.request`）；自动输入未授权从「概览顶部提示条」改为「设置」项 6px 琥珀点（新增 `useAccessibilityStore`，壳层读一次 + `window.focus` 重判）。删除 `overview-page.tsx` / `overview-page.test.tsx` / `accessibility-hint.tsx` / 其测试，清掉 `ChatSection.onOpenOverview` 与 `SettingsPage.nav` 两个死参数，QA 脚本页列表与 README 截图名同步为 clipboard。证据：`pnpm typecheck` / `lint` / `build` 通过，`pnpm test` 111 files / 951 tests 全绿（app.test 14 例：默认用量、⌘1–⌘6、⌘7 无动作、服务异常行、asking 行唤起、working 不出行、旧链接回落），`node scripts/check-docs.mjs` 通过；真窗口目检与 qa-desktop-ios 全页截图待补。

79. **2026-11-15 · 菜单栏看板修掉「卡片外一圈底色」（D144 回归）** — 用户截图反馈「卡片还有一圈边框，大框外面有一层底色」。根因：D144 给主窗口补的 `:root.desktop-ios { background-color: var(--background) }` 是 0,2,0，压过 `panel.css` 的 `html.desktop-ios { background: transparent }`（0,1,1），整个 360×470 面板窗口被刷成页面底色（浅色 #f2f2f7 / 深色 #000），左右 20 / 上 10 / 下 28 的透明留白就成了一层底；同一块不透明画布还让 `NSGlassEffectView` 采不到壁纸，卡片退化成一片平白（实测卡片色正好是 30% 白叠在 #f2f2f7 上）。修法：`entries/panel.tsx` 与 `entries/mic-hud.tsx` 给 `<html>` 同时挂 `.dsl-transparent-window`，`panel.css` / `hud.css` 用 `html.desktop-ios.dsl-transparent-window`（0,2,1）压过 ios.css，不依赖两个 CSS 的导入顺序；麦克风 HUD（同一写法、同一症状）一并修掉。证据：浏览器 `?window=panel` 计算样式 `html/body/#root` 由 `rgb(242,242,247)` 变 `rgba(0,0,0,0)`；`SIDEKICK_PANEL_PREVIEW="200,100"` 真窗口截图（浅/深两套）卡片外无底色、玻璃透出壁纸模糊；新增 `entries/panel.test.tsx`（1 例）守 JS 半；`pnpm typecheck/lint/test`、`check-docs` 通过。
80. **2026-12-04 · 桌面默认页改为剪贴板，首屏加结论条（D155）** — 用户从产品设计角度重审 5 个一级页，认为「默认页 = 用量」与定位不符：用量是事后核对的报表，菜单栏看板已承担「扫一眼」，早上常是 ¥0.00 把沉默读成故障，且撞反原则「不做效率仪表盘」。三份并行评审一致认为用量不该占首屏、大改排序收益低（现顺序本就是频率降序），错配只在默认页。落地：`initialRoute()` 兜底改 `content`，旧 `?view=overview` / `?view=sessions` 跟着落到剪贴板；剪贴板页重排为「结论条（最新一条：来源 · 相对时间 · 两行正文 · 复制）→ 搜索 → 历史（从第二条起）→ 记录设置（折叠沉底）」，并加页头隐私模式（正文模糊、来源与时间保留、`localStorage` 记忆）。视觉稿与规格在 `artifacts/design-review/`。证据：`pnpm typecheck` / `lint` / `build` 通过，`pnpm test` 全绿，`qa-desktop-ios` 68 张截图无溢出 / 控制台错误，深浅主题与 1180 / 960 目检通过。

## 2026-11-14 · 桌面与手机玻璃改成「凝态玻璃」（D144）

- 材质：`.dsl-glass` 从「一条 0.5px 顶线 + blur 30」换成**九层 inset 边**（外轮廓 → 顶棱 → 三层倒角 → 底棱）；blur 收敛到 16px、saturate 185%。新增 `--g-*` 一组 token（`tint` / `tint-panel` / `edge-*` / `spring` / `press` / `sink`），侧栏 tint 提到 `.52`（浅色）/`.30`（深色），内侧加 0.5px hairline 分界。
- 交互：hover 从「整块提亮」改成**光从边缘往内渗**（26px + 62px 两层 inset），且不再需要挂类，所有 `.dsl-glass` 自动生效并用 `@media (hover: hover)` 门控；按下统一成 90ms 快进 → 800ms 过冲 2.4 回弹。
- 组件：主按钮加顶棱底棱、hover 删掉 `filter: brightness`；开关开态改成顶棱亮的玻璃管、关态凹槽；输入框从填充色块改成**凹槽**（顶暗底亮），focus 改成薄荷光渗入；新增 `.dsl-flat`（无玻璃版容器）与 `.dsl-gloss`（实色块微光泽）。
- 手机端：首次引入玻璃，只给会话卡（`.ms-feed`）与麦克风（`.mic-gesture`），其余保持实色；录音中不上玻璃。
- 文档：`standards/visual.md` §2 材质章节重写、`standards/style-guide.html` 数值同步、`engineering/pitfalls.md` 新增 §6.5 四条玻璃坑；过程稿（试炼场 / 组件库 / 整屏预览 HTML）按现有规矩不入库。

## 2026-11-15 · 后台录音调研（只出结论，未改代码）

- 结论：备忘录「前台开始 → 锁屏/切后台继续」可做，标准方案 = 原生 `AudioRecord` + `microphone` 前台服务 + 常驻通知 + 分段落盘；键盘遥控/语音输入在手机锁屏后由电脑开麦，Android 14+ 不允许后台新建麦克风 FGS，只能常驻「待命服务」并把采集/推流搬出 WebView，本期不做。
- 产出：[engineering/background-recording.md](./engineering/background-recording.md)：系统限制（Android 12/13/14/15/16）、同类产品（Pixel Recorder / Voice Memos / 飞书妙记 / 讯飞听见 / Otter / RTC SDK）、路线对比、文件级改动清单、验收与风险；同步 [memo-pipeline.md](./engineering/memo-pipeline.md) 的 P1 说明、[status.md](./status.md) 的 P1 与偏差行、[prd/memo/PRD.md](./prd/memo/PRD.md) 的 P1 行。
- 证据：`node scripts/check-docs.mjs` 通过；未新增依赖、未改运行时代码。
- 追加（同日）：用户明确要求场景 B（手机切到别的 App/锁屏后，Mac 快捷键仍能开麦）；补充 §6.2「待命 FGS + 原生采集」方案与 §6.3 代价（常驻通知/鉴权/2–3 周），待确认后先做 2–3 天 spike。

## 2026-11-15 · 键盘遥控「后台待命」（D145）

- 目标：手机切到别的 App / 锁屏后，Mac 全局快捷键仍能让手机开麦，并把 PCM 实时送到电脑走现有 ASR/插入。
- 手机：新增 `RemoteMicService`（`microphone` FGS，待命/录音两态，常驻通知、partial wake lock、AudioRecord 16k mono PCM16 → `remote-mic/<session>.pcm`）与 `RemoteMicPlugin`（权限申请、待命启停、采集启停、状态）；`scripts/patch-android-manifest.mjs` 同步两个 Kotlin 文件并注入 FGS/通知/WakeLock 权限与 `<service>`。
- Rust：新增 `remote_mic.rs`，在 `mobile_client` 读循环里接管 `mic.remote`；待命开启时启动服务、`mic.start`、tail 文件按 100ms 组 `SK01` 帧、读 `.stop` 后发 `mic.stop`；新增 `remote_mic_prepare/standby_start/standby_stop/standby_status/set_foreground` 命令；`mic.remote.status` 加 `standby`，ack 加 `standby_off`/`notification_denied`/`service_failed`。
- 前端：`settings.remoteMicStandby`（默认关）+ 设置页「后台待命」开关/权限引导/通知说明；`app.tsx` 连接后启动待命、visibilitychange 上报前后台；HUD 新增待命错误文案。
- 证据：`scripts/build-android.sh` 通过（Kotlin/Rust 均编译）；真机 RMX3370 / Android 13 打开待命 → 按 Home + 锁屏 → 模拟桌面 `mic.remote`：收到 `mic.start(frameMs=100)`、57 帧 / 183,996 字节、`mic.level`、`mic.stop(release)`；播放 660Hz 测试音后帧 RMS 0.002–0.015、`mic.level` 2–34（非静音）；60 秒自动停 599 帧 / 1,933,572 字节并回 `mic.stop(timeout)`；写 `.stop=release`（通知「停止」同路径）回 `mic.stop(release)`；`pnpm typecheck` / `lint` / `test`（113 files / 964 tests）通过。真实热键（F8 临时绑定）在手机切后台时已触发「正在录音」并写出 64KB PCM；桌面同协议探针（16k PCM TTS）完成 `mic.result`：文本「后台录音测试成功。这是一段5秒钟左右的测试语音。」、`audioDurationMs=5000`、84 tokens、剪贴板写入；右 Command 后续用合成 flagsChanged 验证，通知按钮实点与 OEM 白名单待补验。

## 2026-11-15 · 键盘遥控快捷键「时灵时不灵」修复（D146）

- 复现：手机切后台、待命通知在 → 杀掉电脑端 Sidekick → 旧的 `on_disconnect` 立即 `standbyStop`；手机后台无法重新拉起 FGS，快捷键从此无响应；重开电脑端也不会自动连回。点一下手机录音/打开 App 会触发 `app.tsx` 待命重启，所以表现成「点一下又好了」。
- 修复：手机断线不再立刻停待命，Rust 记住最近地址并每 2 秒重连（最多 3 分钟），成功后先补发 `mic.remote.status`；后台跳过 WebView `emit`（冻结时可能卡住重连任务），连接锁等待加 6s 超时。桌面 `RemoteMic` 在手机断连/关开关时复位 `idle`，ack 成功后 3 秒没等到 `mic.start`/`mic.ready` 就回 `idle` 并显示 `start_timeout`，避免卡在 `connecting` 吞掉后续快捷键。
- 证据：Android 构建通过；真机断电脑端后通知「电脑遥控待命」仍在；持续断 50 秒 logcat 仍每 2 秒重连（tick 23，旧实现约 18 tick 卡死），重开电脑端后恢复 `status recv`，直接按右 Command 能触发「正在录音」，再按回「待命」。假手机 ack 探针第一次 ack 后不发 `mic.start`，4 秒后第二次按右 Command 仍收到 `START #2`，验证 3s `start_timeout` 复位。右 Command 用 `flagsChanged` 合成事件验证；通知按钮实点与 OEM 仍待补验。

## 2026-11-15 · 扫码配对与 WS 鉴权（D147）

- 目标：给局域网 WS 加身份层，同时保留「扫码即连」的方便；桌面本机 WebView 不被锁死。
- 桌面：新增 `pairing.rs`（一次性 6 位码 / token / `sha256(token+nonce)` 挑战 / 0600 设备表）+ `pairing_code_create/devices/revoke` 命令；`desktop_server` 用 `ConnectInfo` 区分回环，LAN 先 `auth.required`，通过后才发快照/广播；设置页二维码带 `?pair=` 并显示 6 位码。
- 手机：`connect_server(addr, pairCode)`；扫码解析 `pairCode`；token 存 App 私有 `pairing.json`，后续挑战应答；未配对/失效给中文错误，提示重新扫码。
- 协议：[protocol/README.md](../protocol/README.md) 新增 `auth.*`；工程方案 [pairing-auth.md](./engineering/pairing-auth.md)；D147。
- 证据：LAN 假手机 `auth.required → auth.pair → auth.ok → auth.token` 通过；手机 CDP 实际配对并写 token，重连状态正常；杀桌面后手机后台重连、右 Command 仍能录音；前端 968 tests、Rust 252 + pairing 3 tests 通过；`check-docs` 仅因新文档尚未 git add 报错（提交时补齐）。

## 2026-11-15 · 快捷键失败可见反馈 + 测试键位（D148）

- 复现：手机断开后按右 Command，`[hotkey]` 有事件、桌面完全无提示；根因是 `mic_hud::show` 在迁移到原生 NSPanel 后被留成 no-op，`mic_remote` 的 no_phone/ack_timeout/start_timeout/手机拒绝/识别失败分支都只调它。
- 修复：`mic_hud` 改为语义层（state/reason → 标题 + 下一步），`mic_panel` 保持 300×40 单行胶囊（原因作为标题后的短句，放不下省略），失败态 4.5 秒；`on_trigger` 在 Connecting/Processing 不再静默；stop/cancel 立即显示「正在结束/取消」。
- 诊断：`hotkey_test_arm/disarm` + `hotkey-tested` 事件，测试键位 10 秒内只检测不录音；状态 hint 加 macOS「安全输入」提醒。前端 970 tests、Rust 261 tests 通过；真机/真窗口待回归。

## 2026-12-01 · macOS 27 改了 `lsappinfo` 输出：快捷键只复制不粘贴（D149）

- 复现：用户反馈「电脑端快捷键输入不会自动进输入框」，桌面胶囊稳定显示「已复制；焦点已变」。用安装版二进制在终端启动抓 stderr：`[mic] insert outcome=copied reason=target_mismatch same_app=false secure=false trusted=true`——信任有、不是密码框，就是「以为焦点变了」。
- 根因：`front_app()` 只认 `"CFBundleIdentifier"` / `"LSDisplayName"` 两个 marker，macOS 27.2.1（26B131）改成首行 `"X" ASN:…` + `bundleID="…"`，两字段全空 → `same_as()` 恒 false → 每次都跳过合成 ⌘V。与权限、打包无关（TCC 日志对 `/Applications/Sidekick.app` 返回 `authValue=2`）。
- 修复：`parse_front_app()` 同时认新旧两套格式；`lsappinfo_front_info()` 拆出原始输出以便单测；新增真机探针单测。`cargo test --lib` 269 passed（`desktop_mic` 7 项）。

## 2026-12-02 · 手机浅色底改 `#fcfcfc`，body 同色防首屏露青灰（D150）

- 目标：按用户确认的「FCFCFC 版本」把手机浅色页底从 `#f7f8f8` 改成近白中性 `#fcfcfc`，并修掉冷启动时 body 露出的青灰 `#e7efed`。
- 改动：`app/src/mobile/styles/clean.css` 浅色 `--background` / `--pet-bg` 改 `#fcfcfc`；`app/index.html` 首屏脚本在手机入口打 `data-platform="mobile"`，内联规则刷 body；`app/src/entries/mobile.tsx` 挂载时补打标记；`visual.md` 增加手机例外说明，`pitfalls.md` 新增 body 底色坑，`decisions.md` 新增 D150。
- 证据：`pnpm typecheck` / `lint` 通过；`pnpm test` 115 files / 974 tests 通过；`check-docs` / `check-boundaries` 通过；`scripts/build-android.sh` 构建 debug APK 成功；真机（RMX3370 / Android 13 / WebView 103，无线调试，`scripts/build-android.sh` + `install-android.sh` 覆盖安装后冷启动）：舞台与备忘录空白区截图取样 251–252 / 252（旧 `#f7f8f8` 为 247–248）；WebView 经 devtools 读到 UA 含 Android、`data-platform="mobile"`、body `rgb(252,252,252)`、`--pet-bg` / `--background` `#fcfcfc`、boop-face 皮肤 201；无崩溃、进程未重启。首帧（挂载前）的 body 底色由桌面浏览器延迟 `main.tsx` 验证，真机未逐帧抓取。

## 2026-12-02 · 手机设置改三级（D151）

- 目标：手机设置一级 11 个分组混在一条长列表里，进去不知道这页管什么。按 D151 分三级：首页只留 6 行入口 + 外观卡，二、三级页第一句话说明管什么，系统返回逐级回退。
- 改动：新增 `app/src/mobile/features/settings/`：`settings-nav.ts`（层级表）、`settings-ui.tsx`（卡片行、开关行、分段控件、页壳）、`first-use-steps.ts`（首用清单口径，纯函数 + hook）、`settings-page.tsx`（分发 + 返回栈）、`pages/` 下 9 个页面；删除 `more-page.tsx` 与其测试，换成 `settings-page.test.tsx`、`settings-nav.test.ts`。`ui-store` 增 `settingsRoute` / `openSettings` / `setSettingsRoute`；齿轮、英语角、备忘录、新增单词、聊天页返回改用新入口；`app.tsx` 的返回层级随之更新；`mic-probe-card` 去掉与页标题重复的头部；`memo-key-section` 改为 `MemoKeyPanel`（百炼 Key 三级页内容）；`clean.css` 增子页入场动效，分段滑块的过渡加上 top / height。重置宠物的说明改为与 `resetPet` 的实际行为一致。文档同步：`ux.md`、shell `SPEC` / `PRD` / `INDEX`、pet `PRD` / `ACCEPTANCE`（PET-AC-32）、`status.md`、`pitfalls.md`（§18）、`decisions.md`（D151）。
- 修复（浏览器与真机发现）：入场位移挂在页面根节点上，撑宽 WebView 布局视口，整页可横向拖 16px → 位移移到 `overflow-hidden` 的内层；分段换行时滑块整块拉高 → 滑块按选中项实测 top / height，「最长常亮」5 档改为一行；重置说明与行为不一致 → 改文案并加测试；两处说明文字的孤字断行 → 缩短。
- 证据：`pnpm typecheck` / `lint` 通过；`pnpm test` 116 files / 984 tests 通过；`check-docs` / `check-boundaries` 通过；`scripts/build-android.sh` 构建成功两次，`scripts/install-android.sh` 覆盖安装；真机 23 项导航检查全过（系统返回键逐级回退、消息通道返回数据与关于、重置页返回键先收起确认、宠物页底部无横向溢出）；真机截图存于 `artifacts/device-qa/`（不入库）：设置首页、宠物页（顶 / 底）、语音与麦克风、麦克风选择（实验）、百炼 Key、数据与关于。

## 2026-12-02 · 发布 v2026.12.02 同日更新（构建自 b4b6de3）

- 目标：把手机设置三级（D151）、浅色底 `#fcfcfc`（D150）与电脑端「全局监听」状态打进当日安装包。按 [发版 runbook](engineering/release.md) §4 同日重发沿用同一 tag，覆盖两个 asset；tag 不移动，仍指向 `e79d127`，说明里写明构建提交。
- 过程：`scripts/package-release.sh` 先打安卓 release（aarch64，apksigner 证书 `CN=Sidekick`，SHA-256 `c25b5c04…`，与上一版相同，覆盖升级无需换 key），再打桌面 DMG（「Sidekick Dev」签名，未公证）；`publish-release.sh --dry-run` 预览后正式上传；说明用 `gh release edit` 手写（脚本对已存在的 release 不改说明）。
- 证据：GitHub 上两个 asset 的 digest 与本地 sha256 一致：APK `f91d8dbc…`（16620114 字节），DMG `0471073b…`（23513818 字节）；APK 原生库与上一版内容不同（嵌入前端 chunk 由 `mobile-Ck8EnS14.js` 变为 `mobile-BTn-80zx.js`）；`hdiutil verify` 通过。未做：真机安装 release 包（真机当前是 debug 签名，覆盖安装会失败，需先卸载并清空 App 数据，待确认）；桌面 `/download/apk` 内嵌包哈希比对（需运行桌面端）。

## 2026-12-04 · 桌面快捷键多来源麦克风路由与 macOS 本地采集（D154）

- 目标：支持在电脑端按优先级自动选麦（`手机 > 外接耳机与麦 > 电脑内置`）或固定锁定某一只麦，手机离线/锁屏未待命时电脑可 0ms 降级用电脑麦完成百炼流式语音输入。
- 改动：
  - 协议与手机端：`protocol/README.md` 与 `remote-mic.ts` 扩展 `mic.remote.status` 可选 `ready`；`mobile/app.tsx` 结合 `standby || (!hidden && view === "pet")` 实时上报，`remote_mic.rs` 切后台未待命即时推 `ready=false` 并在后台重连恢复后补推。
  - 会话解耦与原生采集：抽离 `mic_session.rs`（`SessionOwner::{Remote, Local}` 共用单会话锁/看门狗/百炼/落字/记账）；新增 `Info.plist`（`NSMicrophoneUsageDescription`）与 `desktop_audio.rs`（直调 macOS CoreAudio/AudioQueue/AVFoundation，零新增 Rust crate，含 `TransportType` 分类、`emic` 3.5mm 外接识别、热插拔监听、16kHz PCM16 采集与安全停机）。
  - 路由器与界面：新增 `mic_router.rs`、`mic-routing-store.ts`、`mic-routing-panel.tsx`；改造 `hotkey.rs`、`mic_remote.rs`、`desktop_server.rs`、`mic_hud.rs`、`voice-settings.tsx`、`flow-hero.tsx`、`hotkey-card.tsx`；顶部 HUD 录音态直接展示短来源名。
- 证据：Rust `cargo test --lib` 全量通过；前端 `pnpm typecheck && pnpm lint && pnpm test && pnpm build`、`check-docs`、`check-boundaries` 全部通过；macOS 真机权限弹窗、耳机热插拔、手机切后台 0ms 降级待人工实测验收。

## 2026-12-04 · 语音顶部状态条适配多显示器鼠标定位

- 目标：解决多显示器下鼠标在外接屏、顶部录音胶囊仍固定弹在笔记本主屏的问题，并消除波形刷新导致中途跳屏的风险。
- 改动：`app/src-tauri/Cargo.toml` 为 `objc2-app-kit` 开启 `NSScreen` 特性；`app/src-tauri/src/mic_panel.rs` 新增 `pick_screen_index`（先半开后闭区间防邻接边重叠）与 `panel_origin`，改用 `NSEvent::mouseLocation()` 匹配 `NSScreen::screens()` 选屏并基于 `visibleFrame()` 统一顶距 `12pt`；拆出 `Show / Retry / Level` 运行模式并以 `LINGER_GEN < generation` 隔离滞留期重按，使录音波形与同轮状态切换锁定原屏。
- 证据：`cargo test --lib` 288 passed（含 `mic_panel::tests` 新增的 3 项多屏布局与边界钳位单测）；`pnpm typecheck / lint / test / build`、`check-docs`、`check-boundaries` 全部通过，桌面端 `tauri dev` 实测确认后纳入发布打包。

## 2026-12-04 · 安装 v2026.12.02 release 包（桌面 + 真机）

- 目标：把 12-02 的发布包装到本机，顺带补掉上一节的两条遗留项（真机装 release 包、桌面 `/download/apk` 内嵌包哈希比对）。
- 桌面：挂载 `release/Sidekick-macOS.dmg`，旧包先移到 `~/Downloads/Sidekick-2026-12-01.app` 备份，再 `ditto` 到 `/Applications/Sidekick.app`。签名 `Sidekick Dev`（2026-12-02 09:39:35），`codesign --verify --deep --strict` 通过；`spctl` 因未公证被拒，但本地安装不带 quarantine，正常启动，HTTP 服务在 47810 监听。
- 内嵌 APK：对运行中的桌面端 `GET /download/apk` 取到 16620114 字节，sha256 `f91d8dbc…`，与 `release/Sidekick-Android.apk` 及 GitHub release asset 三处一致 → status 里那条待验项关闭。
- 真机（RMX3370 / Android 13，无线调试）：先 `adb install -r` 确认 `INSTALL_FAILED_UPDATE_INCOMPATIBLE`，卸载 debug 版（数据清空）后装 release APK（v3 签名 `686f0097`），启动进程存活、无 FATAL 日志；截图 `artifacts/device-qa/release-20261202-firstlaunch.png`（不入库）。配对端口 42113 与连接端口 41411 不同，踩坑记入 [pitfalls §12](engineering/pitfalls.md)。
- 待办：真机是全新安装、数据为空，需重新扫桌面二维码配对（桌面设置 → 手机连接）；`/Applications` 里仍是未公证的 Dev 签名版，正式签名/公证未做。

## 2026-12-04 · 「补充说明」空态一键填入场景模板（D156）

- 目标：语音 › 专有名词 ›「补充说明」打开后是一片空白，用户不知道写什么；给一个可改可删的起点，但不做预填（`input.context` 是识别偏置通道，预填会让「可选」失真并让用户不知情地每次外发）。
- 改动：`keywords-panel.tsx` 新增导出常量 `CONTEXT_TEMPLATE`（中文口述 + 少量英文术语 + 给 AI 编程助手写 prompt / 文档 / 注释 + 要求简洁书面、去口头禅），补充说明展开且为空时在计数左侧显示「填入常用模板」，点击即写入输入框，保存才生效；`docs/prd/mic/SPEC.md` 同步。
- 证据：`pnpm typecheck` / `lint` / `build` 通过；`pnpm test` 119 files / 996 tests 全绿（新增 1 项用例）；`check-docs` 通过（仅 `visual.md` 300 行老警告）；决策记入 [decisions D156](decisions.md)。

## 2026-12-04 · 顶部语音胶囊实时显示转写文字（D157）

- 目标：按住快捷键说话时能在屏幕顶端直接看到"话被转成了什么"，不用等落字后再回头看结果卡；专有词错了当场就能察觉。
- 改动：`mic_panel.rs` 窗口改固定 460×40 + 透明背景（`drawsBackground` KVC 关掉、`setIgnoresMouseEvents`），内嵌 HTML 让胶囊自己在 200–460 之间随内容撑开（rAF 插值、波形固定 8 根与计时同宽、到顶才锚右 + 行首渐隐、已定稿实色 / 当前句浅色、成功态右端挂 chip），新增 `set_text` / `set_final_text`（走 `RunMode::Level`，不自增 generation）；`mic_hud.rs` 新增 `watch` 订阅 WS 广播解析 `mic.partial` / `mic.result`，`show` 追加成功 chip；`bailian_asr.rs` 的 `mic.partial` 增 `confirmed` 前缀（`Assembler::confirmed_text`）；`lib.rs` 接线 + `SIDEKICK_HUD_PREVIEW` 自检喂一段逐步变长的假文本；`protocol/README.md` 与 `messages.ts` 同步可选字段。
- 证据：`cargo test --lib` 297 passed；`pnpm typecheck / lint / build` 通过，`pnpm test` 119 files / 996 tests 全绿；排版与动画在 `artifacts/design-review/mic-hud-text.html`（可点按钮回放，不入库）；真窗口手感待目检。

## 2026-12-05 · 修复扫码页关闭后相机不释放

- 症状：手机扫码配对后关掉扫码页，状态栏摄像头绿点一直亮，重开再关才灭；用户据此怀疑「用过摄像头就一直没关」，并担心麦克风同样常开耗电。
- 原因：`startScan` 在途（`jsqr` 动态 chunk + `getUserMedia` + `play()`）时 `stopCamera()` 停不到它；晚到的 `MediaStream` 被遗忘，`track.stop()` 从未执行。旧代码的 `if (!open)` 用的是 effect 创建回调时的闭包快照，恒为 `true`，兜底形同虚设。
- 改动：`scan-view.tsx` 增 `startTokenRef`——`stopCamera()` 自增作废在途启动，`startScan().then` 里 token 不匹配就 `session.stop()`；`app.tsx` 的 `onClose` 改稳定 `useCallback`，避免根组件重渲染把相机重启一次。
- 麦克风复核（本次只读不修）：`mic-button` 的 `lifecycleRef` token + 松手/切后台/断连取消、`voice-recorder`/`memo-recorder` 的 `track.stop()` + `AudioContext.close()`、原生 `RemoteMicService` 的 60s 硬超时与 `release()`，待命态显式不碰麦克风——未发现同类「会话结束采集不停」。
- 证据：`scan-view.test.tsx` 新增 2 条回归用例（修前失败、修后通过）；`pnpm test` 119 files / 998 tests 全绿，`typecheck` / `lint` / `build` 通过。真机绿点复验待做（当前无设备连接）。

## 2026-12-05 · 语音粘贴成功后清空系统剪贴板（D158）

- 目标：语音已经落进输入框之后，不该继续占着系统剪贴板——否则下一次 ⌘V 会粘出这段语音，敏感文字也会一直躺在系统剪贴板里；反过来只复制没粘贴时必须保留，那是唯一能拿到字的地方。
- 改动：`clipboard_manager.rs` 新增 `clear_system_text()`（写空串、走同一条 `skip_next` 通道，历史不动）；`desktop_mic.rs::insert_transcript` 在 `outcome = inserted` 时起一个后台线程，250ms 后清空（合成 ⌘V 后目标应用是异步读剪贴板的，立刻清会粘出空）；新增 `clears_clipboard()` 判定与单测。
- 证据：`cargo test --lib` 全绿（新增 1 项）；粘贴时序与"偶尔粘出空"的坑记入 [pitfalls §23](engineering/pitfalls.md)。


## 2026-12-05 · 桌面首页改为「今天」：生活台四卡 + 工具留侧栏（D159）

- 背景：用户要求给项目加「工作台」并作为首页，先调研市面工作台，再起真实用户子代理评审，最后出 HTML 示意图。第一版 AI 中控台被否；第二版生活台四卡，两轮共 8 个用户评审。结论：备忘左上、待办第二、日记/英语降级、搜索刚需、隐私不够、AI 回侧栏；名字 4/4 选「今天」。用户同时否掉绿色渐变，要求白色/浅灰/纯白。
- 落地：默认页/兜底页改 today；侧栏「今天」+「工具」5 项 + 设置（⌘1–⌘6 不重排）；今天页四卡（备忘 7 / 待办 5 / 日记 6 / 英语 6）；新增 `today.db`（日记 + 待办 + 跨日迁移）与 `today_search`（日记/待办/生词 + 备忘标题/摘要/全文/分段）；⌘K 搜索面板；⌘⇧H 隐私（正文不渲染 DOM）；侧栏 AI 行（只 asking，标题 + 等待时长，隐私遮标题）；记一条复用 `MicRouter::on_trigger`；全局去 ambient、纯白画布、0.75px 描边、低饱和图标；用量页画布也中性化。
- 证据：`pnpm typecheck` / `lint` / `build` 通过；`pnpm test` 1007 tests 全绿（新增 today store / 隐私 / 日记卡 / 搜索面板 + 导航/默认页更新）；`qa-desktop-ios` 72 张截图（含今天页、1180/960、浅深）无溢出/console error；CDP 实测 ⌘K 搜「牙医」、隐私后 DOM 无日记/备忘/单词、日记保存、待办新增到 2/5、记一条 toast。设计/评审/规格在 `artifacts/workbench/`；文档 `docs/prd/today/`、`docs/engineering/today.md`、D159。

## 2026-12-05 · 桌面端开机自动启动（D160）

- 背景：用户问「电脑端能不能加开机启动，现在有吗」——查完确认从来没有（无 autostart 依赖、无 LaunchAgent、设置页无入口，status.md 也写着「未开机自启」）。选择「默认开启、设置里可关」。
- 落地：新增 `app/src-tauri/src/autostart.rs`——LaunchAgent plist（`~/Library/LaunchAgents/dev.sidekick.app.plist`，`RunAtLoad` + `Aqua` + `Interactive`）、偏好 `~/.sidekick/autostart.json`（缺省开）、`autostart_status` / `autostart_set` 两个命令；`lib.rs` 启动时校正登录项 + 认 `--hidden`（setup 最前面就藏窗口，抢在首帧前，不弹主窗口；**没有**改用 `window.visible:false`，实测那样会丢前台 Space）；设置页新增「启动 › 开机自动启动」开关（dev/非 macOS 禁用并说明原因）；`tauri-mock` 补假状态给浏览器 QA 走查。
- 边界：dev 模式不注册（裸二进制），只做 macOS；不引 `tauri-plugin-autostart`（要 npm 包 + capability，且控不住「默认开 + 静默参数 + 路径自愈」）。
- 证据：`cargo test --lib` 307 passed（新增 5 项：plist 内容/XML 转义/写删幂等/偏好往返/dev 不自称打包版）；`pnpm test` 124 files / 1012 tests 全绿（新增 AutostartRow 5 条）；`typecheck` / `lint` / `build` 通过；release 打包后装到 `/Applications/Sidekick.app` 实测：登录项写入并指向 `Contents/MacOS/desktop --hidden`，`--hidden` 启动无窗口但服务/47810 正常，正常启动窗口照旧到前台（`CGWindowListCopyWindowInfo` 校验 `onscreen`）。「登录真自启」必须重启一次才能验，留给你。

## 2026-12-06 · 语音整理 S1：后置 LLM 管道 + 桌面配置 + 手机状态（D161）

- 背景：ASR 输出仍是「听写稿」，用户还要手动改一遍。D152/D153/D156 的「不加 LLM 整理层」针对的是 ASR run-task 没有 system 字段；独立后置调用不冲突。产品结论：移动端不建模式 chip/sheet，设置全在桌面，手机只多一个结果状态。
- 落地：新增 `app/src-tauri/src/polish.rs`（`polish.json` 0600、四个预设 + 额外要求 + 预览、固定护栏、1.2s 超时、失败回退原文、默认 `qwen3.8-flash` + 5 个候选/自定义模型 ID）；`mic_session.rs` 在 ASR 最终文本与 `insert_transcript` 之间调用，`mic.result` 增加 `polish { applied, reason, ms }`；手机 `mic-store` / 结果卡显示「已整理 / 原文」；桌面语音页新增「语音整理」折叠区（开关 / 只纠错 / 通顺 / 成稿 / 分条 / 额外要求 / 发送前预览 / 同意 / 模型候选与价格 / 试一句；专有名词自动注入 / 展示说明）；`tauri-mock` 补浏览器 QA 假数据。
- 边界：手机不加 chip / sheet / 看原文；S2 费用记账后来已做；变量、按应用自动切换、完整测试台仍 P1/S3；终端/密码框/短文本不调用。模型候选默认 `qwen3.8-flash`，价格静态表 2026-12-06 核对，不联网刷新。
- 证据：`cargo test --lib` 330 passed；`pnpm test` 126 files / 1024 tests 全绿；`typecheck` / `lint` / `build`、`check-docs` / `check-boundaries` 通过；浏览器 QA 实测折叠区开关、同意、保存、额外要求、预览、模型切换、「试一句」与「已保存」。桌面 HUD 已补「正在整理 / 已整理」标签；真实百炼 Key 的延迟/准确率与真机待验。整理用量账本 `polish_usage.json` + 语音页「语音整理」汇总已做（S2），账单对账待补。

## 2026-12-07 · 关于页真实版本 + 检查更新（D162）

- 背景：双端关于页版本号写死 `0.1.0`，与实际 Release tag（v2026.12.06）脱节，也没有任何更新入口。用户拍板只做「检查 + 提示 + 跳转下载」，不做应用内安装与 updater（后者要先补 Apple 签名/公证基建）。
- 落地：`package-release.sh` 支持 `--tag`（默认当天），把 tag 转 semver 临时写进 `tauri.conf.json`（退出还原），Android versionName/versionCode 由 Tauri CLI 派生；新增 `update_check.rs`（`check_update` 查 GitHub releases/latest 比对 tag、`open_external_url` 只放行 github.com https，桌面 `open` / Android JNI ACTION_VIEW），双端注册；前端 `useAppVersion`（0.1.0 哨兵显示「开发版」）+ `protocol/update.ts` + 双端 `UpdateRows`（检查中/已是最新/有新版/失败可重试，新版给说明摘要与下载按钮）；dev mock 补三个命令。顺手修 `today-store.test.ts` 写死日期跨周必挂的既有问题（pitfalls §26）。
- 边界：不做后台自动检查/自动下载；手机直连 GitHub 失败只提示重试；同日同 tag 覆盖重发检查不出新版；跨天打包/发布须给两个脚本传同一 `--tag`（release.md §4）。
- 证据：`cargo test update_check` 7 项；`pnpm test` 129 files / 1035 tests 全绿；typecheck/lint/build、check-docs/check-boundaries 通过。正式包版本显示与真机检查更新待验。
- 发版（同日）：v2026.12.07 已发布（APK 16.6MB / DMG 23.8MB，签名 CN=Sidekick）；本机 /Applications/Sidekick.app 已替换为 2026.12.7 并启动，`/download/apk` 内嵌包与 release APK 哈希一致（c6702aec…）。本次桌面为 ad-hoc 签名（钥匙串缺「Sidekick Dev」身份，辅助功能需重新授权；重建跑 scripts/setup-dev-signing.sh）。

## 2026-12-09 · 语音整理默认开启 + 按语义重断句（D163）

- 背景：用户反馈语音输入文本带「停顿句号」（如「之后我们再。讨论一下」），怀疑整理不生效。排查：本机 `~/.sidekick/polish.json` 不存在 → D161 默认关，整理层一次没跑，插入的一直是 ASR 原文；句号来自 ASR `max_sentence_silence_ms=800` 按停顿断句，`input.context` 里写的整理指令是无效通道（D156）。
- 落地：`polish.rs` 默认 `enabled=true`（含 serde 缺省），首次加载继承 ASR 云端同意并落盘一次（`inherit_consent`），BASE_PROMPT 增加「已有标点不作数、按语义重断句」；dev mock 同步默认开与继承；POLISH.md / voice-polish.md / status.md 同步默认与同意口径。
- 边界：显式关闭/撤销不被覆盖；超时、护栏、模型候选、手机不改；前端零改动。
- 证据：`cargo test --lib`、`pnpm test`、typecheck/lint、check-docs/check-boundaries 通过。本机仍为 v2026.12.7 旧包，需重新打包替换才生效；真实 Key 延迟与重断句效果待真机验收。

## 2026-12-09 · 语音整理新增 Prompt 模式（D164）

- 背景：D163 之后用户进一步反馈：口述提示词时常「说到一半用『不是』推翻前面」，期望只留最终版；拍板用独立模式承载，而不是全局放宽护栏。
- 落地：`polish.rs` 新增 `PolishMode::Prompt` 与 PROMPT_TASK（自我纠正只留最终版、合并停顿碎片、保留指令语气）；guard 改为按模式区分：Prompt 长度下限 0.2、技术 token 保护反方向防编造，其他模式不变；前端 polish-panel 选项与提示、voice-settings meta、tauri.ts 类型、dev mock 同步；POLISH.md / voice-polish.md 模式口径同步。
- 边界：其他模式护栏不变；默认模式仍通顺；手机不改。
- 证据：cargo test --lib、pnpm test/typecheck/lint、check-docs/check-boundaries 全绿；真机验收同 D163 一并待做。
- 发版（同日）：v2026.12.09 已发布（APK 16.6MB / DMG 23.8MB，APK 签名 CN=Sidekick）；本机从 Releases 下载 DMG 替换 /Applications/Sidekick.app 并重启（2026.12.9），下载包与本地构建哈希一致（175df251…），`/download/apk` 内嵌包与 release APK 哈希一致（53a306ec…）。启动后 `polish.json` 自动生成（enabled=true + 继承同意），D163 首载播种真机验证通过。桌面仍 ad-hoc 签名，辅助功能需重新授权；默认模式仍通顺，Prompt 待用户自选后真机验收。

## 2026-12-19 · 重新打包发布 v2026.12.19（本机替换实测）

- 背景：用户要求拉最新代码、重新打包、装上电脑并启动、发布云端。拉取前本机 `main` 在 `f7ce22f`（v2026.12.06），快进 7 个提交到 `29c917b`；`v2026.12.09` 之后另有两条桌面分段控件修复。核对发现 `/Applications/Sidekick.app` 实际仍是 12-06 23:58 的构建（`Info.plist` 0.1.0，进程自 12-06 23:59 未重启），此前 12-07/12-09 写的「已替换本机」与实机不符；本次以落盘版本和运行进程实测为准。
- 打包与发布：`scripts/package-release.sh --tag v2026.12.19` 先安卓后桌面，`release/Sidekick-Android.apk` 16.7MB（versionName 2026.12.19 / versionCode 2026012019，CN=Sidekick 签名通过，SHA-256 `b5545e57…`）、`release/Sidekick-macOS.dmg` 23.7MB（SHA-256 `6f99ca37…`）；`scripts/publish-release.sh --tag v2026.12.19` 创建 GitHub Release 并上传两资产，云端回下载哈希与本地一致。
- 本机安装与验收：退出旧进程后备份旧 App 到 `/tmp`，将 DMG 内 App 装入 `/Applications/Sidekick.app`；落盘 `CFBundleShortVersionString` / `CFBundleVersion` 均为 `2026.12.19`，`Sidekick Dev` 签名校验通过，17:59:50 正常启动（PID 20794），47810 监听、`/` 与 `/download/apk` 均 200，内嵌 APK 与 release APK 逐字节一致。自动化门：Vitest 130 文件 / 1038 用例、`cargo test --lib` 340 项、typecheck/lint/build、check-docs/check-boundaries 通过；`cargo fmt --check` 仍有既有文件格式差异（本次未改 Rust）。
- 手机端（RMX3370 / Android 13 / 无线 adb）：`adb pair` 配对后连上 `192.168.3.24:40041`；原装 v2026.12.06（versionName 0.1.0 / versionCode 1000）的证书与新 release 包同为 `CN=Sidekick`（SHA-256 `c25b5c04…`），`adb install -r` 覆盖成功保留数据；安装后 versionName `2026.12.19` / versionCode `2026012019`，拉回的 APK 与 release 包哈希逐字节一致（`b5545e57…`），启动后 MainActivity 在前台、进程存活。旧版没有应用内更新入口，本次为手动下载包经无线 adb 安装；v2026.12.07+ 起可在「设置 → 数据与关于 → 检查更新」下载新版。

## 2026-12-19 · 语音日记立项；技术团队评审并要求重写 Gate 0（D165）

- 背景：用户提出全天录音 + 语音转文字 + 去空文本 + 云端 LLM + 声纹分离；两轮讨论拍板保留完整环境音、自动认“我”为 P0、批处理+手动生成、不录通话/系统音频，并要求启动智能体团队推进到需要用户为止。
- 评审：Technical Review Team（架构/安全/验收）独立静态评审原 Gate 0 草案；结论是方向对但现稿不可判定：3h 只能做 pilot；缺预注册、标签/样本量/CI、生产同链路、唯一采集所有者、UploadWindow、加密/删除与 p 分层指标（TPR 85%+FPR 5% 时需 p≥34.6% 才有 Precision 90%）；S1 需按用户确认的全天时长验收（评审建议 14–16h 级）并前移安全基线，S2 拆影子/可见，G1 锁定集另设。未运行任何真机/云端/LLM/加密/故障注入测试。
- 落盘：新增 `docs/prd/voice-diary/{INDEX,PRD,GATE0,ACCEPTANCE}.md` 与 `docs/engineering/voice-diary.md`；索引、scope、engineering 规范、status 与 D165 同步（旧“无后台/无落盘”限定为原语音输入链路）。当前无生产代码、无功能实现。
- 阻塞：Gate 0 预注册待用户确认/提供：语料与同意、云边界/发布口径、p 分层门槛与人工确认预算、30 天留存/Opus 有损/16h/仅手机/抢占规则、真机 spike 安排；见 [GATE0 §5](./prd/voice-diary/GATE0.md)。

## 2026-12-24 · 修复顶部语音胶囊长期运行后消失（旧 NSPanel 被 WindowServer 判为 occluded）；打包 v2026.12.24 装到本机

- 背景/诊断：用户反馈语音输入时电脑顶部的小弹窗提示不见了。语音链路正常（`clipboard.json` 23:11–23:12 多条 `kind=voice` 落字、`asr_usage.json` 当天 7 次识别），运行中的 v2026.12.19 进程（PID 20794，12-19 17:59 起）里 HUD 窗口 2825 仍在（460×40、layer 1000、顶部居中）但 `CGWindowListCopyWindowInfo` 的 `onscreen=false`；系统日志 `isViewVisible(): viewWindow … window visible 1, view hidden 0, window occluded 1`（23:07–23:12 每次弹出都如此）。同配置新建 NSPanel 探测窗正常上屏（`occlusionVisible=true`、`cgOnscreen=true`），确认是长期复用的旧窗口脱离可见集合，不是层级/显示器问题。
- 修复：`app/src-tauri/src/mic_panel.rs` 保存最近 `HudState`（status / 文字 / 电平）；每次 `show_status` 显示后约 300ms 在主线程核对 `panel.occlusionState().contains(.visible)`，若 `isVisible()` 为 true 却被判 occluded，则丢弃旧窗口重建 NSPanel + WKWebView，并把最近状态多次补发到新 WebView（`loadHTMLString` 异步）；每个 generation 最多重建一次。新增 2 项单测（`needs_rebuild` 判定、replay JS 拼装），记录 pitfalls §28。
- 验证：`cargo test --lib` 342 passed（含新增 2 项）；`pnpm typecheck` / `lint`、`pnpm test` 130 文件 / 1038 用例通过；`rustfmt --check src/mic_panel.rs` 通过。真实语音下「被遮挡的旧进程」能否在约 300ms 后自动重建并显示胶囊，需用户按快捷键实测（本次安装后为全新进程，观测不到旧窗口的 occluded 路径）。
- 打包与本机安装：`scripts/package-release.sh --tag v2026.12.24`（只本地打包，未执行 `publish-release.sh`，未上传 GitHub）；`release/Sidekick-Android.apk` 16.7MB（SHA-256 `8562aca7…`）、`release/Sidekick-macOS.dmg` 23.7MB（SHA-256 `5bbe22c7…`）。退出旧进程后备份旧 App 到 `/tmp/Sidekick-2026.12.19-backup.app`，把 DMG 内 App 装入 `/Applications/Sidekick.app`；落盘 `CFBundleShortVersionString` / `CFBundleVersion` = `2026.12.24`，`Sidekick Dev` 签名 `codesign --verify --deep --strict` 通过，23:30:43 启动（PID 71068），47810/47815 监听、`/` 200，`/download/apk` 内嵌包与 release APK 哈希一致。

## 2026-12-25 凌晨 · 全天录音先导版通宵实现与真机验证（D166）

- 背景：用户授权通宵自主实现 Sidekick「全天录音先导版」，预算 ≤ ¥10，只做小额真实 ASR 验证；沿用已采的 6 段本人声音，电脑/手机自动化与真机验证由代理执行。
- 落地：新增原生 `AlwaysOnRecorderService`（microphone FGS、16k mono、能量 VAD、分组追加 ≤30 min chunk、暂停/继续新分片、低电/低存储/来电抢占停止、`.part` 副本/恢复）、`AlwaysOnStorage`、`AlwaysOnRecorderPlugin`、`AlwaysOnVoiceprint`（sherpa-onnx 2.0.4 + CAM++ 中文 16k）；Rust `always_on/{mod,store,asr}.rs`（账本、删除、5 min 分段缓存 ASR、声纹 commands）；手机 React 全屏页「全天录音」（入口 AudioLines、状态/指标、声纹试点卡、按日分片/播放/转写/二次确认删除、影子日记草稿）与 `protocol/always-on.ts` / `tauri.ts` 绑定；`RemoteMicService` 与 mic/memo 前端互斥；`scripts/patch-android-manifest.mjs` 同步 Kotlin/sherpa；`scripts/fetch-sherpa-voiceprint.sh` + `app/src-tauri/mobile/sherpa/README.md` 管理 56 MB 运行库/模型（不入库）；`docs/engineering/always-on-trial.md` 补全并填 §12；pitfalls §29–30。
- 真机证据（realme RMX3370 / Android 13，debug 重签 247 MB）：锁屏 FGS 继续；VAD 首会话 81.1 s 保存 23.36 s 一个分片；暂停/继续两片 15.76 s + 18.12 s 且 gap 闭合；强杀恢复（插件 init 自动执行）；8 s 上限注入 4×8 s 满片 + 活动尾片；低电/低存储注入 0.98 s 内停；`<audio>` 通过 asset 协议真实创建 16 kHz AudioTrack 播放；手机直连百炼对 23.36 s 分片转写成功并显示影子日记草稿（唯一真实上传 23.36 s / 0.39 min）；声纹 6 模板 / 9 分片分析成功，Kotlin 与 Python 同窗口最高分一致（0.411），本轮回放域本人分数 0.35–0.44 → 全部「待确认」，因此先导策略只标疑似我/待确认、不自动判他人。
- 修复：普通封口漏补 WAV 头导致 data size=0（改为 repairPart→rename，历史测试文件手工同算法修复 + afinfo 验证）；debug APK `versionCode 1000` 覆盖安装需同 release 证书重签 + `adb install -r -d`；Gradle zipflinger 产生 140 MB 零填充，zip -d/zipalign 后降至 247 MB；Kotlin KDoc 里的 `/*` 触发嵌套注释编译错误。
- 验证：`cargo test --lib` 350 passed（含 `always_on` 8 项）；前端 `typecheck/lint` + Vitest 1046 passed / 132 files + `pnpm build`、check-docs（3 warnings）/check-boundaries 通过；截屏与 session/analysis JSON 位于 `artifacts/always-on-*`（不入库）。**4 h soak 结果**：01:24:10 开始→05:28:34 通过同 UID 的 ACTION_STOP 干净停止（锁屏+AC+默认 OEM 设置，夜间 4 段环境声 13.46 s、1 文件 430,720 B PCM；122 条记录同一 pid、前台服务全程在；`recordingMs=14,663,800`；停止后封口 WAV 430,764 B，RIFF/data 长度与 `afinfo` 13.46 s 校验通过；结束后无服务/无自动续录）。未完成/未验证矩阵（真实 30 min、>5 min ASR、他人声纹、匿名簇/命名/改判撤销、通知栏按钮、来电、蓝牙 Mic Mini、真实阈值、8 h、未插电耗电）已在技术方案 §12.3 明列。

## 2026-12-25 · 统一「日记」模型：今天 / 备忘录 / 全天录音合并为按天日记（D167）

- 背景：用户提出「日记、备忘录和这部分的逻辑似乎是一件事」，要求从产品角度重新设计并做一次重构。
- 方案：新增 [prd/diary/INDEX.md](./prd/diary/INDEX.md)：**日记 = 一天 = 正文 + 待办 + 记录**；记录来源只有 `voice`（原语音备忘录 = 说一段）与 `ambient`（原全天录音 = 连续记录）。手机顶栏只留一个「日记」入口；桌面「备忘录 ⌘2」改名「日记 ⌘2」，升级为按天页（左日历 + 右正文/待办/镜像记录）；今天页「备忘录」卡改名「今日记录」且只列当天。取舍见 D167。
- 代码：新增 `protocol/diary.ts`、`shared/lib/diary.ts`（DiaryRecord 适配 + 按天合并/计数/正序）与 3 组单测；手机新增 `mobile/features/diary/`（统一页面 + 计数日历 + 连续记录分片卡），删 `memo-page`、`always-on-page`、`memo-calendar-view`；桌面新增 `desktop/pages/diary-page.tsx` + `features/diary/diary-calendar-panel.tsx`，删旧 `memo-page` 与旧日历；`today_todo_list` 增加显式 `carry`，历史日不再迁移待办（pitfalls §31）；手机/桌面文案去「备忘录」；dev mock 补 `always_on_home` 空态；`qa-memo`/`qa-desktop-ios` 标签同步。
- 明确未统一：`memo` SQLite、`always_on` 文件账本、`today.db` 三套存储与既有管道保持不动；`ambient` 只在手机、桌面正文/待办不在手机，没有新增跨端同步；语音日记 Gate 0 / 自动认我 / 第一人称成文未启用。见 [engineering/diary.md](./engineering/diary.md) §6。
- 验证：`pnpm typecheck` / `lint`（369 文件）/ `test`（133 文件、1051 用例）/ `build`；`cargo test --lib` 351 passed（新增 `todo_list_without_carry_never_moves_undone_items`）；`check-docs` / `check-boundaries`；`qa-desktop-ios --no-shots`（72 张截图，无溢出/console error）；`qa-memo` 14 个布局用例通过（390/320、周/月、浅深、无溢出/console error）。`qa-memo` 最后的 C 双模 headless 录音交互在旧提交 `2bd400a` 上同样卡在「正在打开麦克风」，属本机 headless 环境既有问题，非本次回归。**手机不在手边，本轮未做真机回归**；手机 UI 仅 jsdom + 浏览器 mock 验证，真机触摸/手势/原生录音与连续记录联调待设备回来后补验。

## 2026-12-25 晚 · D167 统一日记：真机打包、安装与 UI 回归

- 手机包：`scripts/build-android.sh` 构建 debug APK（381 MB）→ 按 pitfalls §30 `zip -d 'META-INF/*'` → `zipalign` → 用 `~/.sidekick/android-release.jks` 重签为 247 MB → `adb install -r -d`（RMX3370 / Android 13；versionCode 1000 / 0.1.0，保留数据与 11 条历史连续记录分片）。桌面：`scripts/package-desktop.sh`（23 MB DMG）→ 备份旧 `/Applications/Sidekick.app` 后安装启动（0.1.0，47810/47815 正常）→ 手机自动重连「已连接 · 局域网」。
- 镜像配对：发现 LAN 已连接但手机 `memo_key_status.paired=false`、说一段为 `synced=false`（`memo_sync_pending=1`），桌面 `~/.sidekick/sidekick.db` 没有新行；重新建立手机↔桌面的备忘录配对（phone `memo/secure.json` token + deviceId ↔ 桌面 `memo_devices.json` tokenHash）并重启两端后，1:06 说一段同步到桌面，删除墓碑也同步；新增 pitfalls §32。
- 真机 UI 走查（adb + WebView CDP，真实触摸/滑动/Android 返回键）：宠物顶栏只有「日记/用量/英语角」；日记页周/月日历、空日、回到今天、同一天时间线、连续记录 开始→暂停→继续→结束→「上次：手动结束」、说一段（首次隐私告知新文案→轻点锁定→结束保存→整理为「我那个」→详情→删除→后台/前台同步/删除墓碑）、声纹试点区、设置「日记与英语角」「百炼 Key（返回日记与英语角）」、浅/深主题跟随系统；360 dp 无横向溢出，底部录音条不遮内容。
- 发现并修复：连续记录卡在出现「上次：手动结束」后，头部标题/状态在 360 dp 被挤成两行、原因被截断。改为头部三段 nowrap + 上次原因单独一行；重打包/重签/覆盖安装后真机复测单行正常（截图 `artifacts/device-qa/20261225-210723-diary-after-fix.png`）。
- 清理：删除本次测试创建的 1 条说一段（桌面墓碑同步）与 3 个连续记录测试分片（20:39 / 20:41 / 21:05），手机恢复原有 11 条连续记录、0 条说一段；保留百炼 Key 与配对；App 回到宠物页且已连接。
- 证据：`artifacts/device-qa/20261225-203819-diary-scrolled-bottom.png`（底部布局）、`20261225-210723-diary-after-fix.png`（修复后头部）、`20261225-211226-diary-light-theme.png`（浅色）、`20261225-205212-diary-memo-detail.png`（记录详情）等；真机截图不入库。未复测：TalkBack、按住/上滑取消手势、320 实机、转写/声纹按钮实点、桌面窗口目检。

## 2026-12-25 深夜 · 桌面日记导出、48 kHz 高保真原声、手机实时虚拟麦克风（D168 / D169）

- 背景：用户确认按三阶段全做「电脑端加导出功能，把手机声音导出到电脑，相当于给电脑加一个麦克风；并把外置麦克风采集成效果提升一个档次」。原「系统级虚拟麦 P2」按 D169 提前试点；16 kHz ASR/mic 链路保持不变。
- 阶段 1（D168 导出）：新增桌面 Rust `diary_export.rs`（`diary_export_day` / `diary_export_memo` / `diary_export_open_folder`、`DiaryExportHub`、安全命名、时间参数校验、4 单测）、手机 `diary_export_mobile.rs`（只读 `always_on` sealed 分片，base64 48 KB 分块回传）；`desktop_server.rs` / `mobile_client.rs` / `lib.rs` 接线；前端 `protocol/diary.ts`、`shared/lib/tauri.ts` 命令与 `desktop/pages/diary-page.tsx`（日期头「导出声音」、详情「导出音频」、导出结果 Dialog + Finder）；`diary-page.test.tsx` 新增 3 例（共 8 例）。导出固定写 `~/.sidekick/exports/<YYYY-MM-DD>/`；说一段/原声为镜像原文件复制，连续记录按天拉取（广播所有 WS 客户端，手机 Rust 应答）。
- 阶段 2（D169 原声）：新增 Android `HiFiAudioPlugin.kt` / `HiFiMicService.kt`（48 kHz mono PCM16；音源顺序 `UNPROCESSED→CAMCORDER→MIC→VOICE_RECOGNITION`；原声 10 min 临时 PCM 线程；实时 microphone FGS + 通知停止），由 `scripts/patch-android-manifest.mjs` 同步/注册；Rust `hifi_protocol.rs`（`SK03` 帧 + 单测）与 `hifi_audio.rs` 命令（`hifi_prepare`、`hifi_record_*`、`hifi_live_*`）；原声由 Rust 封 48 kHz WAV 写 `memo` row（`aiStatus=hifi`、标题 `原声 · HH:mm`、`status=done`，不进 ASR/LLM），emit + `memo::mobile::sync::kick` 镜像；新增手机 `HifiAudioCard`（日记页卡片，`onSaved` 切到当天并刷新），列表/详情/桌面详情为原声显示「原声 / 高保真原声」及母带说明；新增 `hifi-audio-card.test.tsx` 2 例。
- 阶段 3（D169 实时虚拟麦）：新增桌面 `hifi_mic.rs`（`HiFiHub`：ask/ready/begin/end/abort/stop，优先选 BlackHole 2ch，无则 `no_virtual_mic`，事件 `hifi-live-changed`，`hifi_live_status`/`hifi_live_stop`）与 `desktop_audio.rs` 的 AudioQueue 输出（`AudioQueueNewOutput` + 3×40 ms 缓冲 + 48 kHz stereo；mono 复制双声道；600 ms 上限队列；失败清理）；`desktop_server.rs` 接 `hifi.` 文本与 `SK03` 二进制；桌面 `HiFiMicPanel` 挂在语音页折叠区；手机 `HifiAudioCard` 第二按钮与 800 ms 状态轮询、切后台由 FGS 继续。手机关联：`hifi-live/<session>.pcm` 临时文件，停止后清理。
- 真机证据（realme RMX3370 / Android 13；debug 包按既有流程 `zip -d META-INF/*` + `zipalign` + release 证书重签后 `adb install -r -d` 保数据多次覆盖）：
  - 原声：真机录 37.26 s → 手机 `memo/audio/61780566-…wav` 3,577,004 B；`ffprobe`/Python `wave` = 48 kHz、mono、pcm_s16le、37.26 s、RMS 非零；镜像同步到桌面（`synced=true`，桌面 `~/.sidekick/memos/audio/61780566-…wav` 同字节），手机详情 `<audio>` duration=37.26、readyState=4；桌面 QA 导出原声与镜像 SHA-256 一致（`d0e54a50…`）。临时 `hifi/tmp` 清空。
  - 导出：QA 闸门（`SIDEKICK_QA_EXPORT_DAY=2026-12-25`）触发真实桌面后端 → 手机回传：`files=12`（voice 1 + ambient 11，目录总 12,437,008 B），`phone:{count:11,status:"ok",error:null}`，无 warning；11 个连续记录导出均为 16 kHz mono pcm_s16le、文件名 `HHMMSS_连续记录_<chunkId>.wav`。桌面 UI 的导出结果 Dialog 由 Vitest 覆盖；真机 QA 打开的导出目录/测试原声已在验收后清理。
  - 实时：真机点「给电脑当麦克风」→ 15 s 内 719 帧 / 1,380,480 B（≈96 KB/s，20 ms/帧），`source=UNPROCESSED`、`deviceName="BlackHole 2ch"`；`ffmpeg -f avfoundation -i ':0' -ar 48000 -ac 2` 从 BlackHole 2ch 录回 14.12 s 立体声；播放 660/1320 Hz 测试音后捕获文件在 1320.2 Hz 出现频谱峰（信号弱但可辨，来自手机内置麦拾取电脑扬声器）；服务日志 `live stop reason=user`、状态回 idle，无崩溃。切后台 + 灭屏约 9 s 后点亮回前台：仍 `active=true`、帧数 66→533（1,023,360 B），确认 FGS 在后台/锁屏继续采集；随后用 `hifi_live_stop` 停止。
- 排查并修复：① 桌面 WKWebView 自身也是 `/ws` 客户端（`com.apple.WebKit.Networking` 本地连接），QA `has_clients()` 误判/定向发 `diary.export.request` 选错客户端 → 改广播给所有客户端，QA 等待稳定客户端约 6 s，详见 pitfalls §33；② `startForegroundService` 异步，Rust 刚 `liveStart` 轮询 `liveStatus=idle` 被误判失败 → `idle` 无 error 给约 1 s 宽限，真机后续成功，见 §34；③ 实时结束先删 `.pcm/.stop` 再停服务会留下 `.stop`（真机 `hifi-live/` 见残留）→ 改为 `liveStop` 后轮询 `liveStatus=idle` 再多等 40 ms 再删；新 `hifi_live_start` 先清 `hifi-live/` 旧残留兜底；最终包已验证旧残留被清、失败启动后目录为空；最终包一次成功的实时→停止清理因真机处于锁屏（不能代输 PIN）未复测，见 §35；④ 首轮真机实时命令直接调用失败为 `高保真麦克风没有启动`（实为②），修复后正常。
- 验证门：`pnpm typecheck`、`pnpm lint`（373 文件）、`pnpm test`（134 文件 / 1056 用例）、`pnpm build`；`cargo test --lib` 356 passed；`node scripts/check-docs.mjs` 通过（3 条既有的长文档 warning）；`node scripts/check-boundaries.mjs` 通过。最终 Android debug APK 249 MB（重签后）与最终桌面 `.app`/DMG 已在本机安装；桌面 PID 28147 正常监听 47810、`/` 200，手机已配对保留 Key；本轮结束时因锁屏验证手机停在锁屏界面（系统 PIN/生物识别未绕过），App 进程存活、无实时录音、`hifi-live/` 已清空；清理了本轮测试创建的 `原声 · 23:16`（手机 memo_list=0、`memo/audio` 空；手机已软删，桌面测试行/镜像与 QA 导出目录另按测试 id 清理）、保留原有 2 条旧 tombstone 与 11 条连续记录分片。
- 未验证：桌面窗口按钮实点与目检（本机 CUA 不可用）、会议软件内选 BlackHole 的真实通话、通知栏「停止」按钮实点、实时最终清理修复的成功会话复测、2 h 实时/10 min 原声上限、蓝牙/外置麦 48 kHz 路由质量、Android 首次权限弹窗后自动续跑（当前允许后再点一次）、320 dp 宽与 TalkBack。新文档：协议段已并入 `protocol/README.md`，详细实现/矩阵见 [engineering/audio-pipeline.md](./engineering/audio-pipeline.md) §16、[engineering/diary.md](./engineering/diary.md) §8–9、pitfalls §33–35，决策 D168/D169。
