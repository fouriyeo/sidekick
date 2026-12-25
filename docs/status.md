# 项目状态

最后更新：2026-12-25

> 当前快照（能跑什么 / 待验收 / 技术债 / 下一步）。逐日变更见 [history.md](./history.md)，关键取舍见 [decisions.md](./decisions.md)，回归测试见 [engineering/quality.md](./engineering/quality.md#8)。

## 1. 现在能跑什么

| 能力 | 状态 | 入口文档 |
| --- | --- | --- |
| 局域网连接：桌面 axum WS 服务 + 手机主动连；UDP 发现 47820，服务端口 47810–47814 / 8848 回退 | ✅ 真机已验证（含端口回退） | [architecture.md](./architecture.md) · [engineering/lan-discovery.md](./engineering/lan-discovery.md) |
| 断连自动重连：1s→30s 退避 + 每次静默重新发现，切后台暂停、回前台重试 | ✅ 真机已验证 | [engineering/lan-discovery.md](./engineering/lan-discovery.md) |
| 扫码配对 / WS 鉴权：桌面一次性码 + 二维码，手机换长期 token，挑战应答后才允许数据；本机回环直通 | ✅ 代码完成；协议联调通过（LAN 首包 auth.required、配对/重连挑战、手机 token 重连），QR 扫码真机待你扫一次 | [engineering/pairing-auth.md](./engineering/pairing-auth.md) · [protocol/README.md](../protocol/README.md) |
| 桌面壳：**今天**（默认首页）+ 工具 5 项 剪贴板 ⌘1 / 日记 ⌘2 / 用量 ⌘3 / 语音 ⌘4 / 英语角 ⌘5 + 设置 ⌘6 + 224 玻璃侧栏 + sticky 玻璃工具栏 + push 式设置（D159；D143 删概览、状态沉默即正常） | ✅ 代码完成、浏览器 QA 通过（真窗口目检待） | [prd/shell/INDEX.md](./prd/shell/INDEX.md) · [engineering/desktop-ios-ui.md](./engineering/desktop-ios-ui.md) |
| 今天（工作台首页）：今日记录 / 待办 / 日记 / 英语四卡（D167 原「备忘」卡更名）；⌘K 本地搜索、⌘⇧H 隐私、侧栏 AI 行、记一条；日记/待办桌面本地 SQLite | ✅ 代码完成、浏览器 QA/CDP 交互通过；真窗口与手机录音触发待目检 | [prd/today/INDEX.md](./prd/today/INDEX.md) · [engineering/today.md](./engineering/today.md) |
| 手机壳：宠物页（顶栏 / 会话卡浮层 / 宠物 / 麦克风）+ 设置三级页（D151）+ 聊天/连接/回答页 + 统一日记全屏页；竖屏单布局 | ✅ 代码完成；设置三级已真机走查（层级、系统返回、重置确认、溢出修复），其余真机走查待补 | [prd/shell/INDEX.md](./prd/shell/INDEX.md) · [frontend-architecture.md](./frontend-architecture.md) |
| 语音整理（后置 LLM，D161）：桌面「语音」页「语音整理」折叠区（开关 / 只纠错 / 通顺 / 成稿 / 分条 / 额外要求 / 发送前预览 / 同意 / 模型候选与价格 / 试一句；专有名词自动注入）；ASR 最终文本后 1.2s 内整理，失败/超时/护栏不过插原文；手机结果卡只多「已整理 / 原文」 | 🚧 S1 代码完成：Rust 330 / 前端 1024 tests、typecheck/lint/build、check-docs/boundaries、浏览器 QA 通过；真实 Key 的 p95/准确率与真机待验；整理用量账本（`polish_usage.json`）与面板已做 | [prd/mic/POLISH.md](./prd/mic/POLISH.md) · [engineering/voice-polish.md](./engineering/voice-polish.md) |
| 语音输入：百炼云端流式 ASR（唯一）→ 写剪贴板 + 合成 Cmd+V（粘贴成功后清空系统剪贴板，D158）；顶部胶囊实时显示转写文字（D157）；结果卡手动「回车 / 清空」；语音页产品重设计（因果主卡 + 专有名词卡[热词 chips + 补充说明可选折叠、空态可一键填入模板 D156] + 折叠连接/次要 + 原始请求披露口；无系统提示词，D153） | ✅ 真机验证（完整矩阵待补）；D153 重设计代码完成（UI 验收待） | [prd/mic/INDEX.md](./prd/mic/INDEX.md) · [engineering/asr-cloud-bailian.md](./engineering/asr-cloud-bailian.md) |
| 键盘快捷键与多源麦克风路由：桌面全局快捷键（默认按一下右 Command）支持「自动优先（手机 > 外接耳机/麦 > 电脑内置）」与「固定设备」，手机实时上报 `ready` 实现 0ms 本地降级，macOS 原生 CoreAudio / AudioQueue 采集，HUD 显示极短来源名 | 🚧 代码完成 + Rust/前端单测通过；macOS 首次麦克风权限、耳机热插拔、打包 `Info.plist` 与手机切后台 0ms 降级待真机验收（D154） | [prd/mic/INDEX.md](./prd/mic/INDEX.md) · [engineering/audio-pipeline.md](./engineering/audio-pipeline.md) |
| 键盘遥控「后台待命」：手机切到别的 App/锁屏后，Mac 快捷键仍能开麦；microphone FGS + 常驻通知 + 原生 PCM 回传 | ✅ 代码完成 + 真机通过：切后台+锁屏、模拟桌面 `mic.remote`、音频非静音、60s timeout、通知停止 marker、F8 热键触发、桌面转写/插入（5s/84 tokens）；断线保活/自动重连与 `start_timeout` 复位已补（D146）；右 Command（合成 flagsChanged）已验；通知按钮实点、OEM 待验 | [engineering/keyboard-remote-mic.md](./engineering/keyboard-remote-mic.md) · [engineering/background-recording.md](./engineering/background-recording.md) |
| 统一日记（D167）：手机/桌面各一个入口，按天聚合「日记正文 + 待办 + 记录」；记录来源为说一段（voice）与连续记录（ambient），共享 DiaryRecord 读模型 | ✅ 自动测试通过；**真机 UI 回归通过（2026-12-25，RMX3370 / Android 13，debug 重签覆盖安装）**：顶栏单入口、日历周/月、空日/回到今天、连续记录 开始/暂停/继续/结束、说一段 隐私告知→保存→整理→详情→删除、镜像同步（重新配对后）与删除墓碑、浅/深主题、返回层级；发现并修复连续记录卡头部 360dp 换行。未复测：TalkBack、按住/上滑取消手势、320 实机、转写/声纹按钮实点。底层 memo/always_on/today.db 管道未合并；**ambient 仍只存手机、桌面正文/待办仍不上手机**（跨端同步未统一） | [prd/diary/INDEX.md](./prd/diary/INDEX.md) · [engineering/diary.md](./engineering/diary.md) · [decisions.md](./decisions.md)（D167） |
| 桌面声音导出（D168）：桌面日记页「导出声音」把当天说一段/原声镜像 + 手机连续记录复制到 `~/.sidekick/exports/<YYYY-MM-DD>/`；详情可单条导出；手机离线仍保留说一段文件并在报告说明 | ✅ 代码完成 + 自动测试 + 真机协议端到端：2026-12-25 真机导出 12 文件（11 连续记录 16 kHz WAV + 1 条 48 kHz 原声），`phone:{status:"ok",count:11}`、原声与镜像 SHA-256 一致；`diary-page.test.tsx` 8 例。桌面窗口按钮实点/Finder 实开/长时导出待目检 | [engineering/diary.md](./engineering/diary.md) §8 · [protocol/README.md](../protocol/README.md) · [decisions.md](./decisions.md)（D168） |
| 高保真原声与实时虚拟麦（D169）：手机 48 kHz mono PCM16 原声（`UNPROCESSED` 优先）→ WAV 存入日记 `aiStatus=hifi`、可镜像/导出；给电脑当麦克风：FGS 实时 20 ms `SK03` 帧 → 桌面 CoreAudio AudioQueue 输出到 BlackHole 2ch 等虚拟输入（不捆绑驱动）；通知/手机页面/桌面均可停 | ✅ 真机：原声 37.26 s（3,577,004 B、48 kHz mono、可播、镜像/导出）、实时 15 s（719 帧≈96 KB/s、设备 `BlackHole 2ch`、ffmpeg 录回检测 1320 Hz 测试音）；切后台+锁屏约 9 s 唤醒仍 live（帧 66→533）；Rust 356 项/前端相关用例通过；`hifi-live` 旧残留清理已验。**未验**：桌面窗口按钮实点/会议软件选麦、实时清理修复的最终真机会话复测（设备锁屏）、通知栏按钮实点、2 h/蓝牙/320 dp；见 [audio-pipeline.md](./engineering/audio-pipeline.md) §16 | [prd/mic/INDEX.md](./prd/mic/INDEX.md) · [engineering/audio-pipeline.md](./engineering/audio-pipeline.md) §16 · [decisions.md](./decisions.md)（D169） |
| 语音备忘录（管道）：手机前台录音 → 分段转写 → LLM 归类 → 本地 rusqlite；电脑只读镜像 + 6 位码配对。现为日记的 `voice` 来源 | 管道沿用；入口并入统一日记页（D167）；2026-12-25 真机说一段→整理完成→详情→删除、镜像同步与删除墓碑通过（**LAN 已连接 ≠ 镜像已配对**，配对失效需重新配对，见 pitfalls §32） |
| 连续记录（D166 先导版，原全天录音）：闲置 Android 手机常驻录音 → 能量 VAD 只存人声 → 30 min 上限分片/恢复 → 手机直连百炼 ASR → 按天时间线；端侧 CAM++ 声纹试点（仅「疑似我/待确认」，阈值未校准）。D167 起为日记的 `ambient` 来源 | 🚧 先导版通宵实现（2026-12-25）：真机已验证启动/锁屏继续/暂停继续/停止/崩溃恢复/本地播放/ASR/声纹注册分析（debug APK，未发布）；**锁屏+AC 4 h 4 min soak 通过本轮场景**（同一 pid/服务全程、1 文件 13.46 s、WAV 头正确），但 8 h/未插电/真实 30 min/他人声纹/通知按钮/来电/蓝牙麦等未验证矩阵见 [技术方案 §12](./engineering/always-on-trial.md)；**不是 PRD 全量验收通过** | [prd/always-on-trial/INDEX.md](./prd/always-on-trial/INDEX.md) · [engineering/always-on-trial.md](./engineering/always-on-trial.md) · [decisions.md](./decisions.md)（D166） |
| 英语角（生词本）：记录 → 百炼 qwen3.8-flash 解释 → 词库造句；桌面 ⌘5 + 手机全屏页 + 局域网双向同步 | ✅ 代码完成（浏览器 QA 通过；真机双向同步已验证；账单对账待补） |
| 英语角语音朗读：qwen-audio-3.1-tts-plus（单词/例句/造句句）→ 本地 mp3 缓存 → 双端播放；桌面失败回退系统 `say` | ✅ 真机验证（首次 1–2s、缓存命中 0 请求、按字符记账） | [prd/english-corner/INDEX.md](./prd/english-corner/INDEX.md) · [engineering/english-corner.md](./engineering/english-corner.md#55-语音合成qwen-audio-31-tts-plus) | [prd/english-corner/INDEX.md](./prd/english-corner/INDEX.md) · [engineering/english-corner.md](./engineering/english-corner.md) | [prd/memo/INDEX.md](./prd/memo/INDEX.md) · [engineering/memo-pipeline.md](./engineering/memo-pipeline.md) |
| Token 用量看板：桌面「用量」页 + 手机顶栏数字/用量页 + 菜单栏小看板 | ✅ 代码完成（对账/真机待） | [prd/usage/INDEX.md](./prd/usage/INDEX.md) · [engineering/token-usage-pricing.md](./engineering/token-usage-pricing.md) |
| 菜单栏常驻：关窗 = 隐藏窗口，HTTP / UDP / hook 继续跑；左键弹出用量小看板（原生玻璃卡片，可钉住） | ✅ 代码完成（人工目检待） | [engineering/desktop-tray.md](./engineering/desktop-tray.md) · [engineering/desktop-usage-panel.md](./engineering/desktop-usage-panel.md) |
| 开机自动启动：macOS LaunchAgent 登录项（默认开、设置里可关），登录时 `--hidden` 静默常驻菜单栏 | 🚧 打包版实测通过（plist 写入/指向正确、`--hidden` 不弹窗、正常启动窗口仍到前台）；**注销后真自启待你重启验收** | [engineering/desktop-tray.md](./engineering/desktop-tray.md) · [decisions.md](./decisions.md)（D160） |
| 剪贴板历史：搜索 / 置顶 / 隐私过滤 / 暂停，最多保留 10–200 可配 | ✅ 真机已验证 | [engineering/clipboard-manager.md](./engineering/clipboard-manager.md) |
| AI 联动（DSH hook v3）：会话状态与粗粒度工具类别推手机、一键唤起 DSH | 🚧 代码完成（真机/隐私验收待） | [prd/hook/INDEX.md](./prd/hook/INDEX.md) · [engineering/dsh-hook.md](./engineering/dsh-hook.md) |
| 宠物：BoopFace 皮肤 201 + 12 个动作（四态 + 录音/连接/会话/问候）+ 状态机/存档 + 屏幕常亮 + 触感 | 🚧 代码完成（真机首轮通过，30 分钟 soak 与动作逐项待补） | [prd/pet/INDEX.md](./prd/pet/INDEX.md) · [engineering/pet-runtime.md](./engineering/pet-runtime.md) |
| 发布打包：固定文件名 dmg + 本地密钥签名 APK；`release/` 不入库（D125），分发走 GitHub Releases；打包时 tag 版本注入构建（D162） | ✅ v2026.12.19 已发布并装本机与手机（桌面 `2026.12.19`、`Sidekick Dev` 签名与启动正常；手机 RMX3370 无线 adb 覆盖升级保留数据，APK `2026.12.19` / `2026012019`、CN=Sidekick 且与云端/本地哈希一致；`/download/apk` 内嵌包与 release APK 一致）；正式签名/公证未做 | [release/README.md](../release/README.md) · [decisions.md](./decisions.md)（D63/D125） |
| 版本与检查更新（D162）：双端关于页真实版本（dev 显示开发版）+ 查 GitHub 最新 Release，有新版给说明摘要与下载跳转（桌面 DMG / 手机 APK） | 🚧 代码完成：Rust 337 / 前端 1035 tests、typecheck/lint/build、check-docs/boundaries 通过；正式包版本显示已验（2026.12.7）；真机检查更新待验 | [engineering/release.md](./engineering/release.md) · [decisions.md](./decisions.md)（D162） |

## 2. 待验收（真机 / 目检 / 回归）

- **备忘录真机**：录音 → 转写 → 配对 → 镜像同步全链路；C 手势阈值（400/600/80/32）、TalkBack、手势条遮挡、320×720 月视角。
- **桌面真窗口目检**：交通灯位置、拖动区、滚动玻璃与紧凑标题过渡、窗口级 vibrancy、深浅主题、1180/960 两档；D159 后确认默认页是今天、四卡 7/5/6/6、⌘K/⌘⇧H、侧栏 asking 一行可点唤起 DSH、自动输入未授权只出琥珀点；剪贴板 ⌘1 仍正常。
- **开机自动启动（D160）**：已在 `/Applications/Sidekick.app`（本次打包版）实测——plist 指向 `Contents/MacOS/desktop` 且带 `--hidden`，`--hidden` 启动无窗口、服务与 47810 正常，正常启动窗口仍到前台。**剩下必须重启一次才能验**：登录后菜单栏出现图标、不弹主窗口、Dock 无图标；设置里关掉 → plist 消失，再重启不自启且不会被默认值改回打开；顺带目检隐藏态下菜单栏右键「显示主窗口」能把窗口叫回来。
- **菜单栏与看板**：左键弹出位置（顶部 16×8 指引尖、尖顶距菜单栏 2pt，D138）与收起（点外部 / Esc / Cmd+W）、钉住后失焦不收起（D135）、尖在贴边时是否指回图标、玻璃态尖端磨砂与卡片是否同一块材质、多屏不越界、D120 玻璃深色观感与 `SIDEKICK_UI_VIBRANCY=off` 回退。
- **扫码配对 / WS 鉴权（D147）**：真机扫电脑二维码 → 手机 token → 杀桌面重连；错误码/过期码/未授权拒绝/撤销设备/本机回环直通。
- **键盘多源路由与快捷键录音（D148 / D149 / D154）**：桌面端「语音 › 麦克风输入」的自动调序/禁用/固定设备/虚拟设备折叠、macOS 首次授权弹窗、蓝牙/USB 耳机热插拔实时切换、手机切后台（未开待命）按快捷键 0ms 切本地麦、HUD 来源名与波形、打包后 `.app/Contents/Info.plist` 权限声明、与真机端到端全失败矩阵回归。设置页「测试键位」10 秒内出「电脑已收到按键」且不触发录音。
- **键盘遥控后台待命（D145/D146）**：右 Command 已用合成 `flagsChanged` 验证（物理键盘可再按一次确认）、通知「停止」按钮实点（marker 路径已验）、来电停止、OEM 白名单与划掉任务存活；断线保活/自动重连已验证；假手机 ack 探针验证 3s `start_timeout` 后第二次按键仍能发起。
- **语音**：真实百炼账号下 60 秒 / 断连 / 密码框矩阵、辅助功能实测、2000 词首包延迟；回车/清空在终端等非标准输入框与焦点切换矩阵。
- **语音整理（D161）**：真实 Key 下 5 句（短句 / 长段 / 中英混说 / 代码 / 密码框）的 p50/p95、超时率、护栏回退、终端不整理、手机角标、桌面保存与 HUD；整理用量与百炼账单对账；`qwen3.8-flash` 1.2s 预算是否够；费用记账 S2 未做。
- **语音整理默认开（D163）**：替换新包后首次语音会话自动生成 `polish.json`（enabled + 继承同意）；带思考停顿的段落重说一遍确认碎片被合并、标点按语义；桌面显式关掉后下次加载不被改回。
- **AI 联动**：真实 DSH 重启与插件加载、四态动作与三音效、杀 DSH 15s 内静态、隐私抓包审计（无工具名原文/参数/路径）。
- **用量看板**：真实账本对账、价格联网 / 断网 / 覆盖文件、空/损坏账本、手机模型分组开关。
- **宠物**：30 分钟 soak（掉帧/发热）、320 宽真机、存档跨重启、TalkBack；12 个动作的真机逐项触发见 PET-AC-52–65。
- **英语角**：真机配对→双向同步→断网重试→删除传播；桌面 1180/960 深浅目检；模型对账单。
- **导出 / 高保真原声 / 实时麦（D168/D169）**：桌面窗口的「导出声音」结果弹窗与「在 Finder 中显示」、语音页「手机当电脑麦克风」折叠区（开启/设备名/停止）待目检；在真实会议/录音软件里把 `BlackHole 2ch` 选为麦克风后的通话/录音质量待验；实时最长 2 小时与蓝牙/外置麦 48 kHz 路由、Android 首次权限弹窗后自动续跑、通知栏「停止」按钮实点仍待补。真机端已验证 48 kHz 原声录制→镜像→详情播放→导出，以及实时出声→BlackHole→录回检测到测试音、切后台/锁屏继续；本轮测试创建的 `原声 · 23:16` 与 QA 导出目录已清理（手机恢复 0 条说一段、11 条连续记录）。
- 浏览器已覆盖：`scripts/qa-desktop-ios.mjs`、`scripts/qa-memo.mjs` 无横向溢出 / console error；真机仍待走查。

## 3. 已知问题 / 技术债

> 坑与硬约束的完整说明在 [engineering/pitfalls.md](./engineering/pitfalls.md)，这里只记状态级债务。

| 项 | 说明 |
| --- | --- |
| 无加密 | WS 仍是明文；同网段嗅探仍可读数据。身份层已加扫码配对 + token 挑战应答（D147），未配对连接只能收到 `auth.required`；TLS/公网仍不做 |
| 无心跳（半开连接） | 进程退出/断网靠 FIN/RST 立刻发现（约 0.5s）；电脑睡眠或路由器静默丢包时可能长时间仍显示「已连接」 |
| 消息不落库 | 广播不持久化，重启清空；发送方也收自己的回显（按 `from` 区分） |
| 企业网只放行单播（D73） | 广播/组播全丢，mDNS 同样不可用；自动发现恒 0 台，只能手动地址或扫码兜底 |
| Android 16+ 局域网权限（D72） | 缺 `ACCESS_LOCAL_NETWORK` 时发现 0 台 / 连接超时，但 shell `curl` 能通，别误判成防火墙 |
| WebView 103 兼容 | 不支持 `oklch`/`dvh`/`color-mix`/CSS `translate`；`dialog`/`sheet`/`tooltip` 仍用 translate 类，真机居中待修 |
| 麦克风云端唯一 | 断网/限流/额度不足直接失败，无本机回退；Key 明文存 `asr.json`（0600）；语音金额按公开价估算、未对账账单 |
| 辅助功能依赖 | 自动粘贴与「回车 / 清空」依赖 macOS TCC 授权，重编译后可能需重勾选；密码框/窗口变化只复制 |
| AI 联动首次需重启 DSH | profile patch 只在 DSH 启动时加载，之后开关热生效 |
| AI 联动边界 | 只认显式提问/审批（`ask_user_question` / `exit_plan_mode` / `approval` / `blocked`），模型普通回复不算；P0 只聚合顶层会话，子代理可能提前完成 |
| 备忘录 MVP 偏差 | Key 存 App 私有文件（0600，Keystore 列 P1）；手机固定官方端点；锁屏/后台录音与 AAC 压缩暂缓；WAV 约 115MB/h（后台录音调研见 [engineering/background-recording.md](./engineering/background-recording.md)） |
| 手机台数为近似 | 「N 台设备」来自 `system.clients - 1`，无角色握手、不显示设备名 |
| 剪贴板限制 | 仅桌面运行时记录、无全局快捷键、仅文本；图片/文件/富文本不支持 |
| 宠物动作未接满 18 个 | angry/refuse/random 等没有触发源，等真实事件再接（D137 §3.4） |
| 端口候选回退 | 47810–47814、8848 全被占用时服务启动失败（`server_info` 报错） |
| 桌面端仍开发模式 | Dev 签名；正式签名/公证待做（分发已改 GitHub Releases，D125）。开机自启已做（D160），但未签名包在别人的 Mac 上可能被 Gatekeeper 拦 |
| 包名遗留 / withGlobalTauri | npm/Cargo 包名仍是 `desktop`；`tauri.conf.json` 的 `withGlobalTauri` 仍为 `true`，收紧时需回归 IPC/事件/QR |
| `gen/` 不入库 | 克隆后先 `pnpm tauri android init`，补丁脚本要重跑 |

## 4. 下一步

### P0（收口本轮）

- 统一日记真机回归：已过 2026-12-25 核心项（日历/切日/空日/回到今天、时间线正序、连续记录控制与删除、说一段全链路、镜像同步/删除、浅深主题、返回键）。仍待补：录音条按住/上滑取消与 TalkBack、320×720 实机、转写/声纹按钮的真机点按（均为原管道既有能力，本轮未重测）。
- 桌面日记页真窗口目检：左日历 + 右（正文编辑/待办/记录）布局、只读详情播放、1180/960 浅深；浏览器 QA 已过，新的桌面包已安装并运行、手机已重连，窗口目检未做（CUA 授权请求超时）。
- AI 联动真机与隐私验收；桌面真窗口与菜单栏人工目检（含 D120 面板玻璃）。
- 用量账本对账与价格降级路径；语音 60s / 断连 / 密码框 / 辅助功能矩阵。
- 英语角：真机双向同步已验（桌面 → 手机快照、手机离线新增 → 联网补推）；剩余：删除传播与断网重试的 UI 级走查、桌面 1180/960 深浅目检、模型账单对账。

### P1

- 语音日记（Gate 0，未实现）：用户已拍板全量环境音、自动认“我”为 P0、批量/手动生成、不录通话/系统音频；Technical Review Team 评审后需重写 Gate 0 预注册（3h 只做 pilot、p 分层指标、生产同链路、唯一采集所有者、加密/删除前移）。当前阻塞：语料/同意、云边界、阈值口径、保留期等用户输入。见 [prd/voice-diary/INDEX.md](./prd/voice-diary/INDEX.md) · [D165](./decisions.md)。
- 手机回答 AI 提问（answer 回传 + hook 结果注入）、文本消息。
- 键盘遥控录音（D132/D133）：代码已完成，补真机与真窗口验收矩阵；裸修饰键若被发现还需要「输入监控」授权，补授权引导。**后台待命（D145）已落地**：手机前台开待命后，切后台/锁屏仍可由电脑快捷键开麦；真机切后台+锁屏 + 模拟 `mic.remote` 已通（音频电平非零；60s 599 帧/1.93MB 自动 timeout；通知停止 marker 回 `release`）；真实热键 F8 临时绑定切后台已触发「正在录音」；同协议探针完成桌面转写/插入（5s/84 tokens，剪贴板有文本）；右 Command 已用合成 flagsChanged 验证；通知按钮实点与 OEM 白名单待验。
- 配对与鉴权（D147）：首次扫码配对 + 长期 token + 挑战应答已实现；待补 QR 真机扫码、撤销设备 UI、TLS/信道加密。
- 精确手机台数（角色握手）。
- 备忘录：Keystore、锁屏/后台录音、AAC 压缩、cursor/心跳；宠物扩展状态行。后台录音调研已完成（[engineering/background-recording.md](./engineering/background-recording.md)），待拍板是否进本轮；键盘遥控录音在手机锁屏后开麦受 Android 后台限制，方案见同文 §6。
- 麦克风选择 spike（2026-11-15）：设置页实验卡片支持「自动（系统默认）/顶部/底部」试听，默认自动；真机 A/B 后再决定是否接入按住说话。

### P2

- Claude Code / Qoder 接入；iOS；蓝牙通道；正式签名与公证。

## 5. 回归清单

平时按 [engineering/quality.md §8](./engineering/quality.md#8) 选节（改哪块跑哪节 + T0 命令门），发版前才跑全量；发版门见同文件 §10，隐私与安全审计见 §11。§2 只记发版门未过的项。
