---
doc: engineering/pitfalls
title: 已知坑与硬约束
status: active
updated: 2026-11-14
load: on-demand
owner: engineering
---

# 已知坑与硬约束

> 这篇回答「为什么这样做、为什么不能那样改」。每条都是踩过的坑，带现象与正确做法。
> 按域分节读：只读你正在改的那一节。`AGENTS.md §8` 只保留 Top 12 与本文锚点。

## 1. 前端与平台边界

- **不要给 body 加平台状态类**：桌面/手机是两个独立 entry，各自固定布局；历史上 `.mobile { display:none }` 命中 `<body class="mobile">` 导致整页黑屏。
- **StrictMode 订阅**：Tauri `listen` 是异步的；`shared/lib/tauri.ts` 的 `subscribe*` 已处理 pending/cleanup，组件 effect 必须调用返回的同步退订函数，不要每次渲染重新 listen。
- **广播回显**：发送后不要本地追加，等服务端广播回显；按 `from` 判断 me/them。
- **dev mock**：浏览器验证用 `http://localhost:1420/?role=mobile`；`src/dev/tauri-mock.ts` 只在 `import.meta.env.DEV` 生效。
- **shadcn 不要混 base**：固定 `base-nova`（Base UI），不要再引 Radix 版本；类名合并用 `cn`，不要另装 clsx/tailwind-merge。
- **`--accent` 与 `--whale` 分开**（D71）：`--accent` 是 shadcn hover/选中面（= `--wash` 薄荷薄层），鲸蓝用 `--whale`；改 `--accent` 会让所有组件 hover 变蓝块。

## 2. 主题与桌面令牌

- **主题防闪**：`app/index.html` `<head>` 内联脚本必须在最前——在 CSS/React 之前读 `localStorage["sidekick:theme"]`（`system|light|dark`，缺失/非法一律 `system`），写 `data-theme` + `.dark` + `color-scheme`；localStorage 禁用时静默回退深色。移到 React 会闪错误主题，key 不能改。
- **主题双写**：令牌看 `data-theme`，Tailwind `dark:` 看 `.dark` class；`shared/lib/theme.ts` 的 `applyTheme` 已同时处理，不要只改一个或手写 `className`。系统主题走 `matchMedia`，多窗口同步靠 `storage`；Sonner 用 `useTheme().resolved`。
- **桌面令牌作用域**：颜色/圆角/材质全在 `app/src/desktop/styles/ios.css` 的 `.desktop-ios`（同时挂根 div 与 `<html>`，portal 才吃得到）；用语义类（`bg-card`/`text-muted-foreground`/`text-signal`/`--ios-*`），不要写死颜色、不要拿 `tokens.css` 当桌面色板。
- **弹层要吃到桌面令牌**：Dialog/Sheet portal 到 `body`，所以 `desktop/app.tsx` 把 `.desktop-ios` 也加到 `<html>`；离开该 class 弹层会掉回深海令牌。
- **舞台随主题（D76）**：`--pet-*` 随 `data-theme`——深色深海自发光（`--pet-bg #030e12`），浅色海玻璃（`--pet-bg #dcebe7`、surface `#f7fcfa`/`#edf7f3`、text `#0e2a2b`/`#3f5e5d`、border `#9dbab4`）+ `--pet-coral-foreground`。始终深色的表面（桌面麦克风浮层）用 `.deep-sea-scope` 钉住深色 pet 令牌与 `--signal/--ring/--decide/--destructive/--abyss`；`SignalDot tone="stage"` 只表示「用 pet 令牌」。宠物皮肤不重绘、不加 filter（浅底对比偏低是接受的代价）。
- **body 底色不跟 `.mobile-clean`（D150）**：`globals.css` 的 `body` 用 `var(--background)`，浅色落在 `:root[data-theme=light]` 的 `#e7efed` 上；`.mobile-clean` 只覆盖子树，而手机 chunk 是 `main.tsx` 动态加载的，首屏到挂载之间、回弹时 body 都是青灰。症状：冷启动闪一下青灰，或手机页底色与画布对不上。正确做法：手机入口在首屏脚本打 `data-platform="mobile"`，`index.html` 里 `html[data-platform="mobile"]:not(.dark) body` 同色刷掉，`mobile.tsx` 挂载时补打标记。不要只改 `.mobile-clean` 令牌，也不要给 `<body>` 加平台 class（见 §1）。
- **WebView 103 兼容**：不支持 `oklch`/`dvh`/`color-mix`——颜色用 `tokens.css` 的 hex，`h-dvh` 由 `globals.css` 未分层 `100vh` 覆盖。**也不支持 CSS `translate` 属性**：Tailwind v4 的 `translate-x/y-*` 编译成 `translate:`，真机被忽略（元素偏半个自身宽度）。居中用 `inset-x-0` + flex `items-center` 或 `left-0 right-0 mx-auto`，不要 `left-1/2 -translate-x-1/2`。
- **手机字体（D91，取代 MiSans）**：Android WebView 把 `sans-serif` 解析成 OEM 字体（OPlusSans），宽而厚；随包 `app/src/mobile/assets/fonts/HarmonyOS_SansSC_Regular.ttf`（400，8.1MB），`clean.css` `@font-face` + `.mobile-clean` 首选，**许可禁止转 WOFF2/subset**；标题 15/21、正文 13/19，全手机 400。
- **桌面文案红线**：不写页面说明句、mono 大写装饰、「暂无数据」；每行只有标题 + 一个短值/一句状态；只有危险操作、隐私承诺、必须输入提示可留一句。

## 3. Android 真机与权限

- **手机只支持竖屏**：`use-orientation`/`posture`/`SET_POSTURE` 已删除；`scripts/patch-android-manifest.mjs` 写 `screenOrientation="portrait"`；旧存档 `posture` 被忽略；不写 `landscape:` 断点。
- **Android 返回键**：App 启动注册一次 `subscribeBackButton`；设置页（`SettingsPage`）走 `mobile/system-back.ts` 返回栈，其它二级页由 `MobileApp` 按视图层级处理，根页面「再按一次退出」（2 秒内第二次 `exitApp()`，需 `core:app:allow-exit`）。**新增全屏页面必须 `pushBackHandler`**，否则按返回会被当成退出确认。
- **手机返回层级与录音**：settings/chat/asking/usage → pet，offline → 上一页，scan → offline；录音中所有换页入口由 `ui-store.setView` 拦截（旧 3 档的「录音中 · 松手后再切页」文案已废）。
- **屏幕常亮**：走原生窗口标志（`keep_awake.rs`，`with_webview` + `jni_handle().exec`），不用 `navigator.wakeLock`；`jni` 锁 0.21 且只加 Android 目标；无需 `WAKE_LOCK` 权限；`useKeepAwake(active, maxDurationMs)` 到点释放、回前台重新计时（`keepAwakeHours` 默认 2，0 = 不限）。
- **触感**：WebView 默认长按会由系统发 `LONG_PRESS` 震动，启动时 `disable_webview_haptics` 关掉；App 触感走 `haptic(style)` → `performHapticFeedback`（light/medium/success/error），**不需要 VIBRATE 权限**；`navigator.vibrate` 会被忽略。宠物页用 `user-select:none` + `-webkit-touch-callout:none` + `contextmenu` 阻止选中。
- **麦克风权限**：Android 需 `RECORD_AUDIO`/`MODIFY_AUDIO_SETTINGS`（补丁脚本写入 gen manifest）；Tauri 移动端 `on_permission_request` 允许 `Microphone`；WebView 103 的 `ScriptProcessor` buffer 必须是 2 的幂（已用 2048）。
- **扫码要用相机（D74）**：manifest 声明 `CAMERA` 后，只需 `on_permission_request` 让 `PermissionKind::Camera` 返回 `Allow`，**不用改 MainActivity**；解码用 `jsqr`（动态 import，43KB gzip），**不要换 `BarcodeDetector`**（依赖 GMS，缺 GMS 静默失效）；解析只认 IPv4 与 http/https/ws/wss，忽略 path/query；全屏扫码页要 `pushBackHandler`。
- **Android 16+ 局域网权限**：`targetSdk` 37 下访问局域网要 `ACCESS_LOCAL_NETWORK`（运行时权限，系统默认拒绝）。缺它时发现恒为 0 台、手动连接「连接超时」（`CONNECT_TIMEOUT` 4s），**但同一台手机 shell 里 `curl` 能通**——不要误判成防火墙。排查：`adb shell appops get dev.sidekick.app ACCESS_LOCAL_NETWORK` 出现 `Uid mode: ignore` 即被拒；`adb reverse tcp:47810 tcp:47810` 后连 `127.0.0.1` 能通反证是权限问题；`gen/` 每次 `tauri android init` 后要重跑补丁脚本。
- **企业网只放行单播（D73）**：某些企业 WiFi（如只放行单播的办公网） 广播与组播全丢（实测网段广播/受限广播/mDNS/all-hosts 全丢，手机侧发出计数正常）。**mDNS 不是替代方案**（同走组播）；只能手动输入地址（App 记住并自动重连）或扫码；单播扫 /24 接近端口扫描，可能触发安全告警。
- **无线调试两个端口不同**：配对弹窗里的是「配对端口」（`adb pair`），无线调试主页的是「连接端口」（`adb connect`）；配对码离开弹窗即失效。
- **adb 重复设备**：mDNS 与 IP 两条 transport 并存会报 `more than one device/emulator`；`adb disconnect <mDNS 服务名>` 只留 IP。
- **compileSdk 37**：SDK 包名是 `platforms;android-37.0`，不是 `android-37`。
- **麦克风上滑取消的 pointercancel 坑**：pointerdown 落在子元素（mic SVG）上、recording 开始后子元素卸载，Chrome 会补 `pointercancel`，手指轻微一动（真机 12px）就被当成取消。修法：按钮加 `mic-gesture`，`.mic-gesture > * { pointer-events: none; }`，手势永远落在按钮本身。

## 4. 麦克风录音 UI 与按键

- **录音 UI 锚点（D100）**：底部居中 56px 容器只放按钮本身；实时卡/结果卡放独立绝对定位层（`inset-x-0 mx-auto w-[min(86vw,380px)]`、`pointer-events-none`），`.mic-card-layer` 在 `bottom-[170px]`→`bottom-[110px]` 过渡；动作圆绝对定位在麦克风左右（`calc(50%±120px)`），不参与 flex 宽度——否则容器被撑宽、按钮「按住后跳走」。
- **录音胶囊（D100）**：空闲 56px 薄荷圆钮居中、距底 56；录音展开 `min(90vw,420px)` 深石墨 `#2C2C2E` + 柔和向上阴影；取消提示在胶囊上方 `bottom-[100px]`（80/32 阈值）；**胶囊不再变珊瑚色**；结果卡白卡卡头「百炼 + 右侧 9px 状态」、正文 11.5/2 行，**不要恢复 grabber/复制/时间/卡内动作区**；清空/回车是麦克风左右两个 56px 浅灰圆钮，仅 `inserted` 出现；减少动效时直接切结果态。
- **结果卡片手动按键**：`key.request` 只接受「最近一次 `mic.result(inserted)`」的目标（owner+session），30 秒过期、成功即作废、500ms 限频；按键前重新核对前台应用/密码框/辅助功能，不符只回错误码。「清空」是 `⌘A`+`Delete`（两次确认），不是 ⌘Z；终端等非标准输入框可能不生效，**绝不能回退成回车**；日志不打文本/应用名/按键序列。
- **麦克风会话/中断（D70）**：手势结束看 ref（`heldRef`/`pointerIdRef`）而不是渲染期 `phase`；一次只允许一个 in-flight start（`startingRef` + `lifecycleRef` token），否则出现「手指已抬起但电脑端一直正在听」。服务端同端重复 `mic.start` 以最新会话为准、异端仍 `session_busy`；`mic.stop` 必须 owner+session 匹配；每会话 `maxMs+3s` 看门狗；`mic.cancel` 广播 `reason=desktop|timeout`，手机收到后不校验本地 session 强制停采集。改 `mic.cancel` 同步 `protocol/README.md`、`protocol-audio.md`、Rust `handle_mic_cancel` 与双端解析。

## 5. 语音识别与数据

- **百炼云端 ASR（唯一）**：本机 whisper 已下线，`whisper-rs`/cmake/libclang 不再是构建前提。未同意/地址或模型无效/无 Key 时 `mic.start` 直接回 `mic.error(cloud_not_configured|cloud_key_unavailable)`，不建会话、不回退。
- **本地 Key 存储**：API Key 只存 `~/.sidekick/asr.json`（0600，明文 `apiKey` + 派生 `keyPresent`/`keyHint`），**整个链路不读写 Keychain**，所以开页/测试/录音都不弹密码；升级前的旧钥匙串 Key 不自动迁移（每次重编译签名都变，读旧条目会弹密码），只能重新粘贴。`asr_keychain.rs` 只保留「清除时顺手删旧条目」，不要加迁移读取。Payoff：明文只靠 0600，不要分享/提交。
- **百炼地址与关键词**：地址必须完整 URL，业务空间直接粘贴并把 `{WorkspaceId}` 换成真实 ID（未替换报「请填写完整服务地址…」），不再发 `X-DashScope-WorkSpace`。`asr.json › bailian.vocabulary` 是关键词唯一事实源（一行一个 ≤2000），中间版本 `dictionaries` 读取时平铺后丢弃；统一按热词权重 4 发送，空列表不传 `parameters.vocabulary`；日志只打数量不打词；英文词在 `language_hints` 只含 `zh` 时可能被官方过滤。改字段同步 `asr_config.rs`/`bailian_asr.rs`/`asr_cloud.rs`/前端 `keywords.ts`。
- **usage 来源**：`task-finished.payload.usage` 可能为空（qwen-audio-3.1 实测只返回 `payload.output={}`），usage 实际出现在部分 `result-generated.payload.usage`（累计值）；`bailian_asr` 累计最近一次并在收尾兜底，不要只读 `task-finished`（D105）。
- **rustls 必须显式 ring provider**：`tokio-tungstenite` 用 rustls 0.23，进程必须先 `rustls::crypto::ring::default_provider().install_default()`；`Cargo.toml` 保留 `rustls`（`default-features=false`，features `ring`/`std`/`tls12`）。删 `reqwest` 后曾因缺 CryptoProvider 在 TLS 握手 panic 并被误报成 `cloud_network`（D59）；改 TLS/依赖后跑 `cargo tree -e features -i rustls` 确认 `ring` 还在。
- **本机数据目录**：`~/.sidekick/`（`asr.json`/`asr_usage.json`/`clipboard.json` 均 0600，另有 `sidekick.db` 备忘录镜像、`android-release.jks`）+ 迁移标记 `.migrated-from-app-support`；首次启动从旧 `~/Library/Application Support/Sidekick/` 复制一次（不覆盖、只一次）。`SIDEKICK_DATA_DIR` 可覆盖给测试。
- **旧 models 目录**：`~/Library/Application Support/Sidekick/models/` 可能还在磁盘，但不迁移、不运行，可手删。
- **自动粘贴 TCC（D75）**：合成 Cmd+V 需要辅助功能勾选；未勾选时 `outcome=copied`、结果卡片不出现按键。桌面自 D143 起只在侧栏「设置」项挂 6px 琥珀点（`useAccessibilityStore`，授权后/`window.focus` 回来重判），内容区不再有提示条；「去开启」走 `accessibility_request()` 弹原生提示，**不要自己拼 `x-apple.systempreferences:` URL**；TCC 不可编程授权。App 是自签名，TCC 按 CDHash 记账，**每次重新打包旧授权失效**（开关看着开着但无效），`codesign -dvv` 对比 CDHash，`tccutil reset Accessibility dev.sidekick.app` 后重新授权可恢复；根治要固定签名。
- **剪贴板**：`NSPasteboard` 每 500ms 查 changeCount；`ConcealedType`/`TransientType`/`GeneratedType` 与密码管理器类型不记录；自身写入用 `skip_next` 防重复；语音转写经 `write_text_and_record` 以 `kind="voice"` 入库（暂停记录时仍写系统剪贴板但不入历史）；上限默认 100、可配 10–200（D121），置顶优先淘汰。
- **语音用量统计**：`asr_usage.json`（0600，原子写，≤400 天）只存每日汇总；按本机时区切天；每次 `task-finished` 有 usage 就记账（插入失败/空结果也计费）；`asr_usage_stats()` 返回今天/7/30/365 + 最近 365 天 `days`；金额人民币微元，北京 ¥6/¥4.5、新加坡 ¥6.781/¥5.104 每百万 Token，自定义地址按北京估算，`priceNote` 明示估算。清空只重置每日汇总。

## 6. 网络、发现与桌面常驻

- **自动发现的三个前提**：同网段、路由器不拦广播/无 AP 隔离、macOS 防火墙允许 Sidekick（TCP 服务端口 + UDP 47820）。第一次弹「允许传入网络连接」必须允许。
- **端口被占用正常**：`47810` 起自动顺延到 `47811`…，日志与窗口显示真实端口，发现回包也带真实端口。
- **桌面 IP 不写死**：`server_info` 每次按网卡实时选 IPv4（`pick_lan_ip`：en* 优先，跳过 utun/bridge/awdl/anpi，防 VPN 地址进二维码）；手机地址来自 UDP **源 IP** + 回包端口。
- **手动输入在连接页**：顶部连接状态 → 连接页 →「手动输入地址」；扫码是主按钮；发现失败空态卡也有入口。
- **桌面端单实例（D60）**：`tauri-plugin-single-instance` 在 `Builder` 最先注册，第二个进程只聚焦已有窗口后退出。多开代价隐蔽：后启动实例会把 `~/.dsh/sidekick/config.json` 的 `endpoint` 改到它的回环端口（47816），退出后 hook 上报打空、桥永远 idle；手机发现只认持有 UDP 47820 的先启动实例。状态不更新时先查 `lsof -nP -iTCP:47815-47819` 与 config.json 的 endpoint 是否指向活着的进程。
- **待机/省电会把 App 网络置为 DOZE（ColorOS 实测）**：手机能 ping 通电脑、`adb shell` 里 `nc` 也通，但 App 内 WS 连接恒超时（4s）。用 `adb shell dumpsys netpolicy | grep UID=<app uid>` 看到 `blocked_state={blocked=DOZE,...}`；修复：`adb shell cmd deviceidle whitelist +<pkg>`、`am set-standby-bucket <pkg> active`，再重启 App。真机排查「只有 App 连不上」时先看这个，不要先怀疑代码或防火墙。
- **重复连接**：手机 `connect_server` 已串行化（abort 旧连接 + generation 守卫），自动连接与手动点击并发不会互相覆盖。
- **自动重连**：`connection-store` 用模块级单一定时器，退避 1s→2s→4s→8s→16s→30s；每次先静默 UDP 重新发现，发现 0 台退回上次地址，多台回上次那台、无地址停止；手动连接/重新搜索取消排期并清零退避；`document.hidden` 暂停、回前台立即重试。
- **无心跳**：协议没有 ping/pong，进程退出/断网靠 FIN/RST（实测 ~0.5s），电脑睡眠/静默丢包可能长时间仍显示「已连接」，待补心跳。
- **在线人数会跳动**：广播的「当前 N 个」是瞬时连接数，测试脚本/网页预览会造成数字变化，不是 bug。
- **关窗 = 隐藏窗口，不是退出（D88/D112）**：`tray.rs` 拦截 `CloseRequested` → `prevent_close` + `hide()`；HTTP（47810+）、UDP 发现（47820）、hook 桥（47815–47819）继续跑。**唯一退出入口是菜单栏右键「退出 Sidekick」**；关窗后 Dock 图标隐藏、⌘Q/Cmd+Tab 不可用。托盘创建失败自动退回「关窗即退出」（`TRAY_READY=false`）。排查「手机连不上」先看菜单栏图标与 `lsof -nP -iTCP:47810`。
- **菜单栏/激活策略随窗口切换（D112）**：`Accessory` 应用没有自己的菜单栏，主窗口聚焦时左上角是上一个 App 的菜单。`tray::show_main_window` 先 `activation::window_shown`（切 `Regular`）再 `set_focus`；`CloseRequested` 隐藏后 `activation::window_hidden`（回 `Accessory`）。不要在 setup 里只设一次，也不要永远 `Regular`（Dock/Cmd+Tab 常驻）。读策略用 `NSRunningApplication.activationPolicy`，不要用 `lsappinfo`（返回 NULL）。
- **窗口拖动区要能力授权**：`data-tauri-drag-region` 会 invoke `plugin:window|start_dragging`，必须在 `capabilities/default.json` 授 `core:window:allow-start-dragging`，否则拖动毫无反应且无报错；用 `data-tauri-drag-region="deep"` 让整块可拖（按钮仍优先）。
- **默认窗口 1180×760**（min 960×640）：改窗口/侧栏宽度时同步检查 960 不溢出、1180 不空。
- **窗口 Overlay 标题栏**：`titleBarStyle: "Overlay"` + `hiddenTitle`，交通灯浮在侧栏顶部 38 区域；拖动区只有两处（侧栏顶部 38、sticky 工具栏），新增页面别把唯一可点元素放进拖动区。
- **窗口材质（D87）**：真实材质在 `tauri.macos.conf.json`（`macOSPrivateApi` + `transparent` + `windowEffects.underWindowBackground`/`followsWindowActiveState`），**不要写进基础 `tauri.conf.json`**（Android 会跟着透明）。`index.html` 内联脚本只在「真实 Tauri（`__TAURI_INTERNALS__.metadata`）+ macOS + 未设 `sidekick:vibrancy=off`」时给 `<html>` 加 `.dsl-vibrancy`；该模式下 html/body 透明、`.dsl-main` 自铺不透明底 + 环境光、侧栏只留 tint 且关 backdrop-filter，`prefers-reduced-transparency` 退实色。真实材质只能 `pnpm tauri dev` 目检。

## 6.5 玻璃材质（D144）

- **`backdrop-filter: url()` 在 WKWebView 里静默失效**：症状是接进来的液态玻璃库在浏览器里好看，进 Tauri 桌面窗口后只剩一层模糊，**没有任何报错**。原因：`url(#svg)` 形式的 `backdrop-filter` 只有 Chromium 实现，WebKit Bug 245510 至今未修；更麻烦的是 Safari/WebKit 会**接受这个声明并静默丢掉 SVG 部分**，所以 `@supports (backdrop-filter: url(#x))` 会误报成「支持」。正确做法：桌面端（WKWebView）一律不做折射，只用 `blur + saturate`；真要做也得靠 UA 判断，不能信 `@supports`。
- **玻璃层整个不渲染**：症状是侧栏/卡片背景和内容区同色、hover 毫无反应、看不出任何材质。原因：材质写在伪元素上（`::before` / `::after`），而定位被更高优先级的规则覆盖——例如配方规则里的 `.g { position: relative }`（0,2,1）盖过了 `.side > .glass { position: absolute; inset: 0 }`（0,1,1），伪元素因此尺寸塌成 0。这类问题**不会报错、不会溢出**，只表现为「看起来没生效」。正确做法：材质类与布局类分离，用选择器权重保证定位优先（把 `position` 和 `inset` 一起写进高优先级的同一组规则里），改完立刻悬停验证边缘有没有亮。
- **嵌套 `backdrop-filter` 会采样到空白**：症状是玻璃工具栏里的玻璃按钮变成一块死色。原因：祖先元素出现 `isolation` / `transform` / `opacity < 1` / `mask` / `filter` / `will-change` 之一时，它会成为新的 backdrop root，子元素只采样到它内部（通常是空的）。正确做法：玻璃只给容器，容器内的按钮用实色或 `.dsl-flat`；真的需要两层通透时，把光学层放到同一个 `::before` 里而不是再套一层元素。
- **hover 要门控 `@media (hover: hover) and (pointer: fine)`**：安卓 WebView 里不包这个，手指点过之后 `:hover` 状态会**卡住不退**，表现为「点过的按钮永远比别的亮」。这条在桌面看不出来，只在真机上暴露。

- **「材质全改了但看起来什么都没变」**：症状是把 token、边、hover、按下全部改完，`typecheck`/`lint`/`build`/浏览器 QA 全绿，但打开应用觉得和改之前一模一样。两个独立原因，要分别查：① **跑的是旧包**——`/Applications/Sidekick.app` 是上次打包的，源码改动不进去；更坑的是项目有 `tauri_plugin_single_instance`，此时 `pnpm tauri dev` 启动的新实例会被单实例锁**直接拦下退出**（日志只有一行 `Running target/debug/desktop` 就没了，退出码 0，看不出是锁），焦点还会交还给旧 App，于是验证的永远是旧构建。正确做法：验证前先 `pgrep -f "Sidekick.app"` 确认旧实例已退出，或用 `ps` 确认 `target/debug/desktop` 真的在跑。② **窗口不透明，玻璃无物可透**——Tauri 窗口默认不透明，`backdrop-filter` 采样到的是应用自己的画布；画布是纯色时玻璃只会变成「比背景亮一点的一块」，视觉差接近于零。这不是 RGB 调错，是物理上没东西可采。正确做法：**判断玻璃有没有生效要看交互态，不要看静态截图**——悬停时边缘该亮起（`inset 0 0 26px`）、按下该下沉（`translateY(1px)`）、输入框该是凹槽（顶暗底亮）、开关开态该是顶棱亮。这四样在截图里都看不出来，但手一摸就知道。真要看到「透」，只有两条路：给画布加氛围光（D144）或开窗口透明。

- **透明度叠出来的颜色不等于设计稿里的颜色**：症状是「对比度算着够，看着就是灰」。层叠容器的实际前景/背景色是 `over(fg, alpha, bg)` 算出来的，不是 token 里那个值——例如深色侧栏未选中项写 `rgba(242,242,247,.66)`，落在 `#2d2e33` 侧栏上实际是 `#afafb4`，对 7.4:1；但同一个 `.66` 叠在浅色侧栏上就是 `#5e5e60`，对 6.1:1。**改 alpha 之前先算一遍最终色，别只看 token。**正确做法：用 WCAG 相对亮度公式算 `over()` 之后的真实两色，正文按 4.5:1、≥18px 按 3:1 卡；工具脚本不用引依赖，二十行 Python 就够。
- **`--muted-foreground: #8a8a8e` 在白卡上只有 3.44:1**（浅色主题，2026-11-15 修）：这是继承自 `tokens.css` 的老值，正文/分组标题/次要值全用它，浅色下**两处不达标**。改成 `#6c6c70` 后白卡上 5.23:1、画布上 4.69:1。教训：**次要文字不是「可以不计较」的文字**，WCAG 对次要信息没有豁免，除了装饰性文本。
- **`text-shadow` 在玻璃侧栏上是有害的**：设计稿里为了模拟 macOS vibrancy 的「文字描边」加过 `text-shadow: 0 0 10px rgba(0,0,0,.5)`，但在**不透明窗口**里它没有任何正向作用，只会给字缘糊一圈，让 7.4:1 的字看起来「不锐利」。判断依据：vibrancy 的特效用的是窗口真透明 + 原生材质，纯 CSS 的 `text-shadow` 模拟不了，只会降低清晰度。

## 7. 桌面壳与看板

- **壳体结构（D85+D86+D104/D119/D123）**：视图切换是组件状态（桌面 `route.view`、手机 `ui-store.view`），不写 URL、不引路由、不给 `<body>` 加状态类；⌘1–⌘6 在输入框/下拉/contentEditable 里不劫持。一级 = 剪贴板/备忘录/用量/语音/英语角/设置（D143：剪贴板 ⌘1 兼默认页与兜底、语音 ⌘4 单页三段、英语角 ⌘5；快捷键按 `item.shortcut` 反查，别再按下标算）。**会话列表页、系统页、48 状态条、72 图标 rail、「概览」页都已删除，不要恢复**；桌面不再展示 AI 工作态与会话标题，只有 asking 时侧栏出现一行「AI 等你决定」。
- **玻璃只做控件层**（HIG 红线）：侧栏、sticky 工具栏、`dsl-action-group`、`dsl-glass` 提示卡/聊天输入栏可用玻璃；**列表卡/内容区/表单卡一律不透明**，不叠玻璃、不玻璃套玻璃，同屏别超过 3–4 块。
- **桌面列表/分段基元**：列表用 `desktop/shell/list.tsx`（ListGroup/ListRow/ListActionRow/ListEmpty，`iconTone` 出彩色图标块），分段用 `shell/segmented-control.tsx`；旧 `Card`/`MetaRow`/`CardHint` 是无人使用的兼容导出，下一轮删。
- **宽幅数据页（用量，D97）**：用量页是「730 单列」唯一例外——`PageShell size="wide"`（max-w 956）、`tone="usage"`、`bottomGap="compact"`；`PageHeader compact` 不画 34/600 大标题，只留工具栏 17/600 + `sr-only h1`。样式在 `desktop/styles/usage.css`，不要塞回 `ios.css`/`tokens.css`；图表是手写 SVG，不要引图表库。
- **sticky 玻璃工具栏**：`PageShell` 管滚动与 `scrolled`（>6px），`PageHeader` 用 sticky 包装 + `data-scrolled`：未滚动透明、>6px 变玻璃胶囊并淡入 17/600 紧凑标题；顶部 0–86px 用 `--topbar-fade` + mask 做 scroll-edge 渐隐，别让内容贴到玻璃上沿。二级页 `PageShell transition="push"`。
- **动效（D89/D110）**：页面 fade 320 / push 340（不加过冲）/ 滑块 `SPRING_SLIDE`（520/24/0.8，ζ≈0.59、过冲 10%）/ 按压 0.94–0.985 / 弹层 320+220 / 数字 400ms / 柱阵 420ms + 20ms 错峰。**任何新动效都要 `useReducedMotion()` 或 `prefers-reduced-motion` 退化**；`prefers-reduced-transparency: reduce` 时玻璃退实底。WebView 103 只认 `transform`。
- **动效图标（D110）**：加载/提示一律用 `shared/ui/motion` 的 `LoadingOrbit`/`LoadingDots`/`HintCheck`/`HintAsk`/`HintError`，不要再手写 `Loader2 + animate-spin` 或内联 keyframes；颜色只读 `currentColor`、尺寸只走 `size`（行内 20 / 行尾 14）、默认装饰、尊重 reduced-motion；环类描线 3.2–3.4、时长放慢 20–40%、带过冲缓动。
- **菜单栏用量小看板（D108）**：第二窗口 label 固定 `usage-panel`，`capabilities/panel.json` 的 `windows` 必须一致；`main.tsx` 用 `?window=panel` 先于 `app_role` 分支。收起三入口：托盘再点（`is_visible` 就 hide）、`Focused(false)`、Esc 的 `hide_usage_panel`；钉住（D135）只豁免 `Focused(false)` 这一条，另两条照收；`CloseRequested` 必须 prevent+hide，否则 Cmd+W 销毁窗口。创建/显示失败回退 `show_main_window`。**CSS 权重**：面板按钮重置只能用 `:where(.dsl-panel) button`，写成 `.dsl-panel button` 会压掉 `.dsl-panel-tab`/`.dsl-panel-open` 的字号与背景。**面板画布要透明，且必须压过 ios.css 的 `:root.desktop-ios`**：症状是卡片外多出一圈灰（浅色 #f2f2f7）/ 黑（深色 #000）的「边框」，原生玻璃也采不到壁纸、卡片退化成一片平白。原因：D144 给主窗口补的 `:root.desktop-ios { background-color: var(--background) }` 是 0,2,0，压过 `panel.css` 的 `html.desktop-ios`（0,1,1），整个 360×470 窗口被刷成页面底色，20/10/28 的透明留白就成了一层底。正确做法：`entries/panel.tsx` 与 `entries/mic-hud.tsx` 同时挂 `.dsl-transparent-window`，`panel.css` / `hud.css` 用 `html.desktop-ios.dsl-transparent-window`（0,2,1）稳定压过它——别靠两个 CSS 的导入顺序去打平手；`entries/panel.test.tsx` 守 JS 这一半。**两个透明窗口都要检查**：D144 之后麦克风 HUD（`hud.css`）也是同一个写法、同一个症状，只是它一闪而过不容易被发现。**自检**：浏览器开 `?window=panel` / `?window=mic-hud`，`getComputedStyle(document.documentElement).backgroundColor` 必须是 `rgba(0, 0, 0, 0)`；真窗口就看四周留白透不透壁纸。**阴影必须放得下**：留白 左右 20 / 上 10 / 下 28，阴影落在留白内，超出会被裁成「卡片外一圈灰框」。**投影要跟轮廓**：D138 起卡片阴影是外壳的 `filter: drop-shadow()`，别再写回 `.dsl-panel-card` 的 `box-shadow`——它只沿圆角矩形画，顶部三角的两条斜边会没有影子、尖根还会横着一条阴影线。**三角与玻璃必须同形状**：`panel_glass.rs` 的 `CAShapeLayer` 蒙版（圆角矩形 + 三角）和 `panel.css` 的 `.dsl-panel-arrow` 用同一组 `ARROW_W/H`，形状差 1px 就会在尖端露出「磨砂 / 没磨砂」的缝。**焦点会跨 hide/show 保留**：面板窗口只 hide 不销毁，页面 `activeElement` 还留在上次点过的按钮上；再 show 时 WebKit 把焦点还给它、并按键盘焦点重算 `:focus-visible`，顶部「今天 / 7 天」会带一圈焦点环（看着像被选中）。面板要在 `blur` / `visibilitychange(hidden)` 时主动 `activeElement.blur()`，重新获得焦点后再兜一刀（键盘用户按过 Tab 的不动）。
**顶部留白别加大**：窗口顶边保持菜单栏底线（30pt），否则盖住托盘图标下半区、再点关不掉。**`macos-private-api` 不能从 `Cargo.toml` 删**（透明窗口前提，删了 `cargo test` 的 feature allowlist 直接失败）。
- **看板玻璃只铺卡片区（D120）**：`panel_glass.rs` 把 `NSVisualEffectView` 垫在 WebView 之下，frame = 卡片矩形、圆角靠 `layer.setCornerRadius + masksToBounds`。**不要整窗铺**（留白变磨砂、阴影发脏），**不要在 `panel.css` 加 `backdrop-filter`**（透明窗口无可采样像素）；原生 view 插进去后 CSS 关不掉，回退只能走 Rust `SIDEKICK_UI_VIBRANCY=off`；前端必须靠 `panel_glass_ready` 判断。`prefers-reduced-transparency` 在 WKWebView 不匹配，不能当降级开关。玻璃态**不描边、不投影**，`NSGlassEffectView` 必须套同尺寸 `masksToBounds` 容器（它自己会往外蹭 ~5%/20pt 柔光）。改这里用 `SIDEKICK_PANEL_PREVIEW="x,y"` 截图复核。

## 8. 用量看板

- **账本口径**：只读 `$DSH_HOME/storages/cost-meter/ledger.json`（180 天、日粒度、`costCny` 实际记账）；金额人民币微元，总 Token 五桶相加，缓存命中 = `cacheRead/(input+cacheRead+cacheWrite)`；缺 `costCny` 才按价格表估算并标 `≈`，未知模型不编造；百炼 ASR 费用不并入。`usage` 消息带 `data` 包装，不含提示词/路径/cwd；模型 ID 默认上手机（D83），关闭开关后 `groups.models=[] + modelsHidden=true`。价格表 seed 由 `scripts/update-pricing.mjs` 更新，缓存/覆盖在 `~/.sidekick/`；刷新失败保留上次成功，禁止写零价。
- **区间过滤（D97/D98）**：`usage.days` 是「最近最多 180 个真实日期」，**不是当前区间**；两端必须先用 `shared/lib/usage-chart.ts` 的 `daysForRange(days, range, generatedAt)` 过滤再画；真机 00:00 曾出现「今天」配 7 天曲线就是漏了这步。不要改后端 `days`。
- **会话标题回填（D103）**：会话行标签优先账本 `sessions[].title`；没有时**只读** `<DSH_HOME>/storages/session_projcache/sessions/<id>.json` 的 `record.rows.title.val`（≤80 字符，不读 `titleInput`/消息，id 只允许字母数字/`-`/`_`），Top 8 才回填；都没有才「会话 + 8 位短 id」。
- **手机用量页（D98）**：无卡片、hairline 分区，样式在 `mobile/styles/usage.css` 的 `.mobile-usage`，在 `clean.css` 之后引入；**不要改 clean.css**（其它页在用）。图表 `touch-action: pan-y`，水平位移 >8px 才 `setPointerCapture`，不 preventDefault 纵向滚动；手机不做循环呼吸动画；分组 tab 在 `modelsHidden` 时隐藏；价格行只读。
- **图表共享数学**：刻度/路径/日期/环比/五桶百分比/占比/排序都在 `shared/lib/usage-chart.ts`（纯函数，双端共用）；改图表先改这里并跑 `usage-chart.test.ts`。SVG `stop-color` 用 CSS 类给 `<stop>`，别写 `stop-color="var(--x)"`（WebKit 不解析）。
- **手机顶栏今日数字（D93）**：只读独立 `today` 快照（连上/回前台静默 `usage.request(today)`，不改变量页区间）；无快照/账本缺失/缺价退回仪表盘图标，不显示假数字；设置页没有「用量」入口。

## 9. 宠物与手机壳

- **宠物渲染器（BoopFace，D136）**：一行 `<boop-face skin="201" color="#d5e4f5" …>` 在 `boop-pet.tsx`；皮肤 painter 是懒加载 chunk，**兜底色 `color` 不能删**（删了会在浅色页面闪一下默认近黑脸），`loadSkins()` 在模块加载时预热。尺寸用 `.face { --face-size: 100% }` 跟随 `.petSlot`（230 / 62vw），不要再传 `size`。
- **动作总线（D137）**：优先级、最小时长、去抖在 `pet-action.ts` / `pet-reaction*.ts`；首帧与重连整表快照不触发（wiring 里的 `hasBaseline`/`everOnline` 判定）。别改成「状态有变化就放动作」——重连会把整表刷成满屏 `surprise`/`failure`。
- **等待动作只有 `waiting-wave` 能用（D136）**：`waiting-spin` 的两只眼睛会在画面中间相遇、重叠成一个「独眼」帧；`waiting-wrap` 会让眼睛滑出画布、出现整张空白脸；`waiting-wave`（左右眼轮流上下浮动）全程可读。常驻工作态别用 spin。
- **换皮肤 / 升级组件后必须重看 8 个姿态**：材质皮肤会把眼睑移进 SVG mask，而表情是眼睑几何决定的——坏掉时 `data-pet-action` 仍是对的、画面却是错的。回归要看 happy / sad / angry / sleepy / surprise / sleep / input / idle，不能只看 DOM 标记。201 实测正常，但这是每次换皮肤或升级版本的必跑项。
- **`play('idle')` 不会把睡着的宠物叫醒**：组件对非 idle 动作会自动 `leaveSleepForAction`，idle 是例外；从睡眠回落到待机要先 `wake()`。`auto-sleep` 与「无操作变暗」共用 `dimMinutes`，`wake-on="activity"` 负责触摸唤醒，`beginAction` 会清 auto-sleep，所以工作态不会被睡掉。
- **组件手势默认值与产品红线不一致**：`press-squeeze` 只在鼠标/笔上触发（触摸本来就不走），`antenna-drag` 在触摸上会触发——守 D77 必须两个属性都显式写 `false`，不要依赖默认值。
- **宠物资产红线（D69/D77/D132）**：不重绘角色、不改皮肤素材、不加第二套动画方案；BoopFace 的按压/拖天线/视线跟随保持关闭；手机舞台背景声呐环不要加回来；麦克风只驱动动作，不产生 `PetEvent`、不放音效。
- **宠物背景不要加光晕**：OLED 像素自发光，光晕/大面积亮色渐变直接耗电；舞台只用 `--pet-bg` 单一纯色底，装饰只做小面积低亮度（D58）。
- **宠物触摸互动已下线（D69）**：点击/长按/抚摸无任何反应，不再有 `POKE`/`PET_*`/`interacting`/亲密度/触摸爱心；不要再加 pointer 手势。**麦克风反应已下线（D77）**：录音时宠物姿态/气泡/触感不变，只保留 `micListening` 门禁静音 AI 音效/触感。变暗遮罩点击唤醒是屏幕行为，不是宠物互动。
- **首次命名/改名已下线**：宠物固定显示「小跟班」，`first_meet` 文案「你来了。我是小跟班。」；不要再加命名弹层/`NAME_SET`/`celebrating`/`happy`/爱心/`phaseUntil`/`setName`，也不要给 `PetSaveV1` 加 `name`。`onboarded` 只表示「是否已见过面」；旧存档 `name` 忽略。手机设置已按 D151 分三级（首页 → 二级功能页 → 三级小页），不要把开关摊回一页；层级在 `ui-store.settingsRoute`，系统返回由 `SettingsPage` 的返回栈逐级回退（见 §18）。
- **变暗/常亮时长**：`dimMinutes`（默认 5，1–60）与 `keepAwakeHours`（默认 2，0 = 不限）在 `persistence.ts` 归一化；改默认值同步迁移测试与 `docs/prd/pet/SPEC.md` §7。
- **手机会话列表**：`sessionList` 随 `status` 广播（≤50 条、标题 ≤80 字符、`tool` 仅 working 有值）；`session-store` 用本地清除标记过滤（`lastEventAt <= cleared.through`），标记存 `sidekick-sessions.json` 只含 id/at/through（7 天 TTL、≤200 条）；已完成会话 2 小时无新事件自动隐藏（派生过滤，不落盘）。**已归档会话不下发**：桌面桥读 `$DSH_HOME/storages/workspace.json` 的 `global.archivedSessionIds`（2s 缓存）过滤并按可见列表重算聚合态。改 `sessionList` 字段同步 `protocol/README.md`、Rust 桥、手机解析三处。
- **会话卡浮层（D107）**：绝对定位浮层（`absolute inset-x-4 top-2 z-20`），**不要放回文档流**（进流后展开会把宠物往下顶）。舞台 `reserveTop = sessionFeedReserveHeight(rows.length)`，折叠/展开都按折叠高度居中，宠物固定 230（`--pet-session-shift` 已删）；卡片用 inline `max-height` 过渡，`SESSION_FEED_HEADER_H`/`SESSION_ROW_H`/`SESSION_FEED_FOOTER_H` 与 Tailwind `h-10`/`h-[50px]`/`h-8` 必须同步；展开时 z-10 catcher 点空白收起，`pushBackHandler` 先收列表；新完成由 `session-store.apply` 比对上一份快照（首份只做基线），`pendingExpand` + `freshIds`(4s) 驱动自动展开与 1.4s 脉冲。
- **会话行左滑（D95/D96）**：行内容用 `transform: translate3d(...)` 左移 72px；**不要把位移写在 `<li class="ms-row">`**（入场动画最终帧 `transform:none` 会压掉内联 transform），放内层 `data-swipe-content`；拖动期间直接改 style、松手才 setState；`setPointerCapture` 只在水平位移 >8px 后调用（否则 click 被重定向、asking 行点不开）；滑动后吞掉一次 click。自动隐藏是 `visibleSessions({now, autoClearCompletedAfterMs})` 派生过滤，**不要写 `cleared` 标记**。
- **首用清单/设备数/focus**：手机本地判定「连接 + `micReady`」，③百炼 Key / ④辅助功能由桌面 `desktop.status` 上报（只含布尔 + ts）；手机在连接成功、回前台、打开设置页时发 `status.request` 刷新；只有桌面明确 true 才显示「已完成」，未收到显示「在电脑上完成」，不得伪造。改字段同步 `protocol/README.md`、Rust `desktop_server.rs`、手机 `protocol/messages.ts`、`first-use/store.ts` 四处。桌面「已连接 · N 台设备」= `system.clients - 1`。

- **全局快捷键（D133）**：裸修饰键在系统级热键注册里不可靠，只能靠 `NSEvent` monitor 旁听；**本地 monitor 必须原样返回事件**，否则本 App 前台时按键被吞。监听器 token 生命周期 = App，故意不释放，重复安装会双触发。全局监听依赖「辅助功能」；没授权时监听器「装上了但收不到事件」，设置卡必须显式显示授权状态。单键「按一下」要剔除「按住修饰键再按别的键」（记 dirty），普通单键带修饰键时不触发，并过滤 `isARepeat`。
- **顶部 HUD（D133）**：`mic-hud` 窗口**不许自己开 WS**（会让 `system.clients - 1` 多算一台手机），只吃 Rust 的 `mic-hud` 事件；窗口必须非激活（`focused(false)` + `accept_first_mouse(false)`），一抢焦点插入链路就退化成「只复制」。测 HUD 记得看「其它 App 前台」与「全屏 Space」两种情况。

- **Vitest + jsdom 的断言抢跑**：`data-*` 属性在 React commit 时就写进 DOM，而 `element.style.*` 写在 ready 之后的被动 effect 里；`waitFor(() => expect(root).toHaveAttribute("data-sprite-status", "ready"))` 一过就断言样式，会读到空串（CI 慢机上偶发：期望 `4096px 1024px` 实得 `''`，本地重现不了）。做法：等**要断言的那个事实**——`await waitFor(() => expect(sprite.style.backgroundSize).not.toBe(""))`；同一 effect 里写的 width/height/backgroundPosition 在其后同步断言即可，别把 `waitFor` 只挂在相邻属性上。

## 10. 构建、打包与发布

- **`gen/` 不入库**：`app/src-tauri/gen/` 已 gitignore，克隆后先 `pnpm tauri android init`；补丁脚本（manifest 权限/竖屏）每次 init 后必须重跑。
- **Android 构建会剥 feature**：`tauri android build` 会从 `Cargo.toml` 去掉 `macos-private-api`（移动端不兼容），但它是桌面透明窗口的硬前提；`scripts/build-android.sh` 用 trap 在退出时调 `restore-desktop-features.mjs` 补回。绕过脚本直跑后 `cargo test` 报 feature allowlist 时先手动补回。
- **打包顺序不能反**：桌面 `build.rs` 会把 `release/Sidekick-Android.apk` 编译期嵌进二进制，DMG 里的安装包取决于编译那一刻磁盘上的那份；必须**先 `package-android.sh` 再 `package-desktop.sh`**（`package-release.sh` 已按此顺序）。验证：`target/release` 二进制里搜 APK 头 64 字节能命中。
- **release/ 不入库（D125，撤销 D63）**：`release/` 只放本地构建产物（gitignore），分发走 `scripts/publish-release.sh` → GitHub Releases。debug APK 约 120–314MB，任何时候都不要入库。
- **直接跑 debug 二进制会白屏**：`cargo build`（不加 `tauri/custom-protocol`）是 dev 模式，启动加载 `http://localhost:1420`，没有 Vite dev server 就白屏。要独立运行用 `scripts/run-desktop.sh`（先 `pnpm build` 再 `cargo build --features tauri/custom-protocol`）；日常改前端用 `pnpm tauri dev`，两者不要混。
- **图标管线（D99）**：App 图标母版是位图 `brand/appicon.png`，小尺寸（favicon/侧栏 22/托盘 36 单色/Android 自适应前景）由 `scripts/gen-brand-mark.py` 的矢量几何派生；改形状改脚本常量，不要手改 SVG。`pnpm tauri icon` 会把 `ic_launcher_background` 写成 `#FFFFFF`，必须在**之后**跑 `python3 scripts/gen-brand-mark.py` 重写背景色与五档前景层，否则自适应图标外圈露白边。玻璃/内部细节不能当图标（40px 只吃轮廓与明度差）。
- **提交前用独立 worktree 验证「提交本身」**：工作区常混着并行任务的未完成改动，`pnpm build` 过不代表你的提交过。`git worktree add /tmp/verify <commit>` + `ln -s app/node_modules`，在 worktree 里跑 `tsc` / `vitest run` / `vite build` / `check-docs`，过了再 push。共享文档里混着别人的改动时只提交自己那一块：`git show HEAD^:file` 取基线、拼上自己的段落、`git hash-object -w` + `git update-index --cacheinfo` 写进索引，不碰工作区。
- **验证顺序**：改前端 → `pnpm typecheck / lint / test / build`；改桌面 UI → `node scripts/qa-desktop-ios.mjs` 再 `pnpm tauri dev` 目检；改手机 UI → `node scripts/qa-memo.mjs` / 浏览器 320·390 浅深 + 真机；改协议 → `protocol/README.md` + Rust + 双端解析三处同步。

## 11. 第三方 Web Component 接入（以 BoopFace 为例）

- **React 19 不认识第三方自定义元素的 JSX 类型**：React 19 把 JSX 命名空间挪进了 `react` 模块，组件库自带的 `declare global { namespace JSX … }` 不生效。要在自己的 `*.d.ts` 里 `declare module "react" { namespace JSX { interface IntrinsicElements { "boop-face": … } } }`，ref 用 `useRef<HTMLElement & Api>` 取命令式方法。报错是「Property 'boop-face' does not exist」，很容易误判成组件没装上。
- **模块入口必须在渲染前求值**：`import "boopface"` 放组件模块顶部，`customElements.define` 在模块求值时完成，ref 才拿得到已升级的元素；改成异步/按需 import 会出现「ref 有了、方法没有」。兜底用 `customElements.whenDefined()` 补一次动作同步。
- **jsdom 缺 SVG 几何 API，症状是「tests passed + Uncaught Exception」**：`getTotalLength` / `getPointAtLength` / `getBBox` 都没实现，皮肤 painter 一跑就抛 `getTotalLength is not a function`；Vitest 仍报全绿，只在 Errors 行堆几十条（我们这次 36 条）。在 `src/test/setup.ts` 补最小 stub（固定长度 / 包围盒），并养成看 Errors 行、`grep Uncaught` 的习惯。
- **懒加载视觉资源要有首帧兜底**：「底色兜底 + 模块加载时预热」是一对：只预热会在慢盘上闪，只兜底会多闪一下默认样式。兜底色随皮肤走，别删。
- **StrictMode 会让效果跑两次**：动作 effect 用 ref 去重，store 订阅用引用计数（`installPetReactions` 的 `activeInstalls`），否则连接恢复时会连点两次头。

## 12. 真机验收：装包签名与性能测量

- **debug 包和 release 包签名不同**：机器上装的是 `~/.sidekick/android-release.jks` 签的包时，`adb install -r` 直接报 `INSTALL_FAILED_UPDATE_INCOMPATIBLE`。别急着重装（会丢存档/配对）：把 debug APK 用同一把 key 重签——`zip -d META-INF/*` → `zipalign -p -f 4` → `apksigner sign --ks ~/.sidekick/android-release.jks`（密码在 `~/.sidekick/android-signing.properties`）。重签顺带把 305MB 的 debug 包压回 ~187MB（原包大半是重复签名块/padding），装包更快。
- **release 包没有 WebView devtools**：要 CDP 量化性能就得装 debug 包。`Playwright.connect_over_cdp()` 对 Android WebView 不可用（不支持 Browser domain），要直连 `/json` 里的 `webSocketDebuggerUrl` 发裸 CDP：`Runtime.evaluate` 测 rAF 频率、`Performance.getMetrics` 取 `TaskDuration` 差值。
- **基线三件套：包类型 + 动作状态 + WebView 版本**，缺一个数字就没法比。基线必须在改代码前采；同一动作状态下比较才有意义（本次 idle 与 working 的 `TaskDuration` 差 7 个百分点）。
- **结论写回文档**：测量值、对比基线、判定写进 `engineering/pet-runtime.md` §8 或对应 `engineering/*.md`，不要只留在聊天记录里。

## 13. 文档校验与 CI 通知

- **check-docs 扫磁盘，CI 只认提交**：`scripts/check-docs.mjs` 用 `readdirSync` 遍历工作区，链接校验只看文件在不在磁盘上；新建/改名的文档没 `git add` 时本地全绿，CI 只 checkout 已提交内容，直接报 `链接不存在` 并 exit 1。本次「文档与平台边界」自 `b96c6d6` 起连红 10 次，就是 `docs/prd/playground/` 一直躺在工作区没入库。做法：改完文档先看 `git status` 有没有 `??` 的新文档，**判据用「暂存树也能过」**——`tmp=$(mktemp -d) && git checkout-index -a --prefix="$tmp/" && (cd "$tmp" && node scripts/check-docs.mjs)`，别只看工作区。脚本已内置这道检查：目标在磁盘上但不在 `git ls-files` 里直接报「链接指向未入库的文件」，git 不可用（如导出树）时退化为 warning。
- **CI 邮件的 annotation 条数不等于错误数**：Actions 通知会把 Node 20 弃用警告、runner 镜像迁移 notice、步骤 exit code 一起算进 annotation。别把「3 annotations」当三个 bug，排查直接 `gh run view <run-id> --job <job-id> --log-failed` 看真实报错。


## 14. 手机后台待命麦克风（2026-11-15）

- **前台服务必须在前台启动**：`microphone` 类型 FGS 只能由 App 可见时的用户动作拉起；切后台后再 `startForegroundService` 会抛 `ForegroundServiceStartNotAllowedException`（Android 12+），或 `SecurityException`（14+ while-in-use）。正确顺序是「前台开待命 → 切后台 → 收到 `mic.remote` 再开 AudioRecord」，不是「收到命令再建服务」。
- **通知权限是功能前提**：Android 13+ 拒绝 `POST_NOTIFICATIONS` 时 FGS 通知不显示，用户不知道在开麦。`prepare` 必须把麦克风+通知一起申请，任一拒绝就不能开启待命；不要只 catch 异常。
- **后台 WebView 会冻结**：`mic.remote` 处理、`getUserMedia`、PCM 推流都不能留在 JS；待命路径必须由 Rust 读取文件、组 `SK01` 帧、发 `mic.stop`。否则真机表现是「命令收到了但没声音」或「回前台才补发」。
- **停止原因走文件尾标**：通知栏「停止」不经过桌面，服务要在关闭文件后写 `<path>.stop`（release/cancel/timeout/mic_lost）；Rust 读到再发 `mic.stop`。只靠 `mic.remote.stop` 会漏掉通知栏停止，桌面一直停在「正在听」。
- **文件 tail 的 EOF 不是结束**：写入方还在写时 `read` 返回 0 是正常的；用 20–50ms 轮询继续读，并每 100ms 组帧。只有在 `.stop` 出现、stop 标志置位或 60s 超时后才收尾，否则会把一段正常录音提前截断。
- **OEM 会杀 FGS**：标准 FGS 也挡不住所有国产 ROM；被系统杀掉时回 `standby_off`/`service_failed`，不要假设「通知还在就能录」。正式验收至少覆盖 realme/OPPO + 一台 Android 15/16。
- **断线就 stop 待命 = 快捷键“时灵时不灵”**：WS 一断（电脑重启、路由器切换、手机久置省电）就把 FGS 停掉，而 App 在后台又不能再 `startForegroundService`；用户看到的就是「按快捷键没反应，点一下手机录音/打开 App 又好了」。正确做法：断线先保留待命服务，Rust 用最近地址每 2s 重连（最多 3 分钟），重连后补发 `mic.remote.status`；只有超时或用户关开关才停服务。
- **ack 成功 ≠ 开始录音**：桌面 `RemoteMic` 收到 `mic.remote.ack ok` 后要等 `mic.start`/`mic.ready` 才进 `listening`。如果手机答应了却没发 `mic.start`（或 `mic.start` 被拒），状态机会永久卡在 `connecting`，后续快捷键被 `on_trigger` 忽略。必须加 3s `start_timeout` 兜底，并在手机断连/关开关时把 phase 复位 idle。
- **后台 emit 会卡死重连任务**：手机关屏/切后台后 WebView 可能冻结，Rust 里对 `AppHandle::emit` 的调用可能一直不返回。断线清理里先 `emit_offline` 再 `on_disconnect`，或重连循环每次失败都 `emit_offline`，都会让重连任务停在半路；真机表现是「timer 跑了十几 tick 后突然不再重连，点开 App 又好了」。正确做法：后台跳过 `emit`（`is_foreground` 判断），`mic.remote.status` 在 emit 之前发；WebView 回前台后由连接状态 effect 自己补。

## 15. 扫码配对与 WS 鉴权（2026-11-15）

- **鉴权必须在订阅广播之前**：先给 LAN 连接建 broadcast 订阅/发 hook 快照，再验 token，等于把状态漏给未授权客户端。正确顺序：`ConnectInfo(peer)` → 非回环先 `auth.required`/验 proof → 通过后才注册 senders、订阅、发快照。
- **桌面本机 WebView 必须回环直通**：主窗口连 `127.0.0.1/::1`，若也要求 token 会把桌面自己锁死。用 peer IP 判断 loopback，而不是用请求参数/客户端自报。
- **配对码和 token 不要混**：6 位码只用于首次换 token（一次性、5 分钟、错 3 次作废）；长期 token 用 `sha256(token+nonce)` 证明，token 不上线。token 文件 0600；不要把 token 写日志。
- **旧客户端会静默失败**：桌面升级后旧 APK 不会回 `auth.pair`，首包 `auth.required` 会让它当成 chat/未知消息；必须两端同时升级并重扫一次。文档/发布说明要写清楚。
- **验证要连 LAN 地址**：本机连 `ws://127.0.0.1` 会命中 loopback 直通，测不到鉴权。联调用 `ws://<LAN IP>:47810/ws` 才走 `auth.required`。

## 16. 快捷键反馈与键位诊断（2026-11-15）

- **HUD 迁移只迁一半 = 失败全静默**：`mic_hud::show` 被改成 no-op 后，`mic_remote` 里 `no_phone` / `ack_timeout` / `start_timeout` / 手机拒绝等早失败分支仍然只调它，于是「手机断开时按快捷键」日志有 `[hotkey]` 事件、桌面却完全没反应。正确做法：HUD 迁移时把所有 `mic_hud::show` 调用方列出来，用「手机断开 + 按快捷键」逐条验收；文案只写在 `mic_hud::feedback()`，渲染只放在 `mic_panel`，不要再养第二套 WebView HUD。
- **`Connecting`/`Processing` 不能静默忽略按键**：为了避免抖动建第二个会话可以不下发命令，但必须显示「正在连接/识别中」；否则用户看到的就是「时灵时不灵」。
- **测试键位必须只检测、不录音**：测试模式用截止时间（不是裸 bool）抑制下一次 Trigger，并只发 `hotkey-tested`；否则前端崩溃/关闭后测试标记会吞掉真实快捷键，或者用户点「测试」却意外开麦。测试提示不要写「录音测试」。
- **安全输入会吞全局按键**：macOS 密码框/部分密码管理器开启 Secure Input 时，NSEvent 全局 monitor 收不到事件；设置卡必须显示该提示。只能用「测试键位」区分「电脑没收到」与「手机没响应」，不能靠猜。
- **裸修饰键判重入不能盲信 `KeyDown/KeyUp` 配对**：症状是绑定右 Command 等裸修饰键时用着用着突然完全无反应（HUD 也不弹），而在设置里关掉再重开快捷键开关立刻恢复。原因：为了剔除「先按住普通键再按修饰键」，`Detector.others` 只靠 `KeyUp` 删除键码，但 macOS 在锁屏（`⌃⌘Q`）、密码框触发安全输入、切应用或焦点切换时常丢失 `KeyUp`（甚至连同 `FlagsChanged` 抬起一起丢失），导致 `others` 残留幽灵键、`bare_dirty` 恒为 true，只能靠 `hotkey_save -> set_config` 清状态才恢复。正确做法：收到 `FlagsChanged` 时结合 `CGEventSourceKeyState` 剔除系统确认已抬起的键，配合按键时间戳 TTL 与 `mods` 状态自愈。
- **`NSEvent` 全局监听句柄必须 `forget` 且支持补授权重装**：症状是启动后才在系统设置开启「辅助功能」时全局热键仍不生效、必须重启 App，或仅保留 local monitor token 而丢弃 global monitor token。原因：`install_monitors` 包在 `Once` 里且未 `forget` 全局 monitor 返回值。正确做法：用 `LOCAL_MONITOR_INSTALLED` / `GLOBAL_MONITOR_INSTALLED` 分别记录并在主线程按需补装，两个 token 均 `std::mem::forget`。

## 17. 前台应用识别与「焦点已变」（2026-12-01）

- **`lsappinfo` 输出格式会随 macOS 版本变**：症状是每次按快捷键都提示「已复制；焦点已变」（`reason=target_mismatch`），剪贴板有文本、输入框永远空白，而辅助功能是勾着的。原因：`front_app()` 用 `extract_quoted("\"CFBundleIdentifier\"=\"")` / `extract_quoted("\"LSDisplayName\"=\"")` 解析 `lsappinfo info -only bundleid,name`，macOS 27.2.1（26B131）已改成首行 `"X" ASN:0x0-…: (in front)` + 缩进 `bundleID="com.x"`、`bundle path=[ NULL ]`，两个 marker 全落空 → 前后两次 `FrontApp` 都是 `{None,None}` → `same_as()` 恒 false。正确做法：两套格式都认（`parse_front_app`），并留一个跑真实 `lsappinfo` 的单测当探针（`parses_real_lsappinfo_output`）；**排查时先看 `[mic] insert outcome=… same_app=… trusted=…` 那一行**——`trusted=true` 就说明不是 TCC，别再让人去重勾辅助功能。
- **同一个「不自动粘贴」有三种完全不同的原因**：`trusted=false` → TCC/CDHash（见 §5 自动粘贴 TCC）；`secure=true` → 系统开了安全输入；`same_app=false` → 前台应用识别/焦点问题（本节）。三者都长成「文本在剪贴板里、没进输入框」，只看现象会误判，必须读日志那一行。
- **别用 `lsappinfo front` 的返回串直接比对**：它只给 ASN（`ASN:0x0-0x88d88d:`），两个 ASN 一定不同，必须先解析成 bundle id / 显示名再比；跨格式的同一个 App（旧版解析 vs 新版解析）要判等，否则升级系统后「同一窗口」也会判成「焦点变了」。

## 18. 手机设置分级与 WebView 布局（D151，2026-12-02）

- **入场位移把整页撑宽 16px**：症状是二、三级页进入后整页能横向拖动；浏览器与真机里 `document.documentElement.scrollWidth` 是 406，`body` 仍是 390，而且不会回缩。原因：`translateX(16px)` 的入场动效挂在 `MobilePage` 根节点上，位移被算进文档滚动宽度，WebView 为容纳它放宽布局视口，之后不收回。正确做法：动效挂在页面自身 `overflow-hidden` 之内的包裹层（`SettingsSubPage` 的内层 div），或只动 `opacity`；验证时在加载后 0 / 300 / 900ms 各读一次 `scrollWidth`，要求等于 `innerWidth`，真机（RMX3370，视口 360）用 CDP 读。
- **分段滑块换行后整块拉高**：症状是选项超过一行（6 个变暗档位排成 3×2）时，白色选中块盖住两行。原因：滑块写死 `top: 3px; height: calc(100% - 6px)`，只按选中按钮的 left / width 定位，多行时高度就是整个控件。正确做法：滑块用选中按钮的 `offsetTop` / `offsetHeight` 定位，并把 top / height 放进过渡；能一行放下的（如 5 个常亮时长）直接 `grid-cols-5`，不要靠换行。
- **文案写了但没对照实现**：症状是重置确认写着「外观、反馈与显示设置都会恢复默认」，而 `resetPet` 保留 `settings`，只清心情、精力和见面记录（PRD 写的也是「保留设置」）。原因：文案从旧页面带过来，没有对照代码。正确做法：写危险操作的说明前先对照行为（`resetPet` 与 PRD），并用测试锁住（`settings-page.test.tsx` 断言重置后设置保留）。
- **真机连按返回键会退出应用**：症状是驱动脚本在根页面连按两次返回后，`adb shell pidof` 查不到进程。原因：根页面第一次返回只提示「再按一次退出」，2 秒内第二次返回会 `exitApp`。正确做法：多级返回的真机脚本从设置首页或宠物页开始数，宠物页之后最多再按一次；进程被退出后先 `am start` 再取新 pid，并重建 `adb forward`。

## 19. 桌面本地麦克风采集与多源路由（D154，2026-12-04）

- **CoreAudio `AudioBufferList` 64 位对齐不能按紧凑字节读**：症状是查询 `kAudioDevicePropertyStreamConfiguration` 时多通道设备通道数错乱或被误判为 0 通道输出设备。原因：C 端 `struct AudioBufferList` 为 `mNumberBuffers: UInt32`（4 字节）+ 4 字节对齐填充 + 含指针的 `AudioBuffer` 数组，在 64 位系统上第一个 `AudioBuffer` 从偏移 8 开始而非 4。正确做法：用 `u64` 缓冲区保证 8 字节对齐，从 `align_of::<AudioBuffer>()` 偏移读取 `AudioBuffer` 数组。
- **AudioQueue 同步停机前必须先停掉缓冲重入**：症状是松开快捷键调用 `AudioQueueStop(queue, 0)` 同步冲出尾音时偶发卡住。原因：音频线程在 `AudioQueueStop(..., 0)` 期间仍会触发未消费完的回调，若回调继续调用 `AudioQueueEnqueueBuffer` 就可能重新往正在排空的队列塞缓冲。正确做法：`CaptureCtx` 把 `forward` 与 `enqueue` 拆成两个原子标志，同步停机先置 `enqueue=false`，等 `AudioQueueStop(queue, 0)` 返回再置 `forward=false`，随后在阻塞线程执行 `AudioQueueDispose(queue, 1)` 与释放上下文（绝不从音频回调线程内部调用 Stop/Dispose）。
- **macOS 打包版缺少 `NSMicrophoneUsageDescription` 会触发 TCC 强杀**：症状是 `cargo test` 或命令行启动一切正常，打包成 `.app` 首次打开电脑麦克风直接崩溃退出。原因：macOS TCC 对受保护隐私硬件要求 `.app/Contents/Info.plist` 必须声明用途说明，缺字段会在请求授权/访问时由系统直接发送 `SIGABRT`。正确做法：在 `app/src-tauri/Info.plist` 声明 `NSMicrophoneUsageDescription`，由 Tauri macOS bundler 合并进产物。
- **300×40 顶部 HUD 胶囊只剩约 82px 留给来源文案**：症状是在 `listening` 态拼接「AirPods Pro · 正在听」会被截断成看不出设备的半截词。原因：绿点、24 柱波形与计时器占满约三分之二胶囊宽度。正确做法：录音态有绿点与跳动波形即已表达「正在听」，胶囊文字直接放压缩后的极短来源名（如 `手机` / `AirPods Pro` / `Mac 麦`）。
- **后台常驻 `NSPanel` 多屏定位不能用 `NSScreen::mainScreen`，且波形刷新不得重定位**：症状是鼠标和日常操作都在外接显示器上，按下快捷键后顶部录音胶囊却总弹回笔记本内置主屏。原因：后台常驻应用没有获得前台焦点时，`NSScreen::mainScreen()` 返回的不是指针所在屏幕；且每帧波形电平推送若共用同一 `place()` 路径，说话中途鼠标滑过屏幕边界会导致胶囊瞬移。正确做法：只在面板从隐藏态弹出（或借助 `LINGER_GEN < generation` 判断上一轮滞留期内重按快捷键）时用 `NSEvent::mouseLocation()` 匹配 `NSScreen::screens()`（先半开区间再闭区间兜底）选屏，并基于 `visibleFrame()` 扣掉各屏菜单栏与刘海后下移 `12pt`；电平推送与同轮状态变更锁定在原屏，避免 `show_status` 异步派发主线程与同步 `hide_later` 发生竞态跳屏。

## 20. 剪贴板首页结论条（D155，2026-12-04）

- **置顶排在最前，`items[0]` 不是「最新一条」**：症状是结论条写着「刚刚接住」，内容却是三天前置顶的那条。原因：Rust `clipboard_manager` 的排序是 `pinned` 优先、再按 `last_used_at` 倒序，而前端拿 `items[0]` 当「最近」。正确做法：结论条独立按 `lastUsedAt` 求最大值，列表再把这个 id 排掉；别复用列表第一行。
- **两处空态会变成三遍「没有」**：症状是无记录时首屏同时出现结论条空态、「还没有记录」列表空态和计数 `0 / 100 条`，比没有还空（备忘录页当初就是这样）。原因：默认页把「没东西」当成两件独立的事来渲染。正确做法：无记录时只留一张结论条空态，历史组整组不渲染；搜索无结果才用列表的「没有匹配的内容」。
- **模糊只是视觉，不是安全**：隐私模式只对正文加 `filter: blur(5px)`，DOM 里仍是明文，眼睛看不见但复制、读屏、截图 OCR 都还能拿到。定位只能是「共享屏幕时别露给旁边的人」，不能写成「内容已加密 / 已隐藏」；真要防泄露得在获取时就遮断，而不是在渲染层糊一层。

## 21. 把识别偏置通道当提示词用（D156，2026-12-04）

- 症状：想让转写「简洁书面、去掉口头禅」，第一反应是写进语音页的「补充说明」。写进去后效果不稳定，偶尔还会漏掉真说过的字。
- 原因：这个框的落点是 run-task `input.context`，官方定位是**上下文增强**（业务背景/领域文本、历史对话，用来提升专有名词识别），不是指令通道；ASR 侧没有 system / messages 字段。写在里面的「要求」要么被忽略，要么被当成改写执行。
- 正确做法：该框只写「场景 + 词域 + 专有名词的正确写法」（≤400 字符，空不传）。要真正的整理（去口头禅、转书面）必须另起一层，D152 / D153 已明确本期不做——不要用一段文案假装做了。
- 顺带：这类字段不要预填。默认值会（1）让折叠行的「可选」失真，(2) 让用户在不知情时每次都发出去，(3) 要区分「用户主动清空」和「从未设置」就得加迁移。空态给一个可改可删的「填入常用模板」就够（D156）。

## 22. 顶部胶囊逐字更新别走 show_status（D157，2026-12-04）

- 症状：想给胶囊加实时文字，最顺手的做法是每来一条 `mic.partial` 就调 `mic_panel::show_status`。结果是收尾定时器被反复撞掉——该消失时不消失，或者结束态刚出现就被下一秒的 partial 冲回去。
- 原因：`show_status` 每次都自增 `GENERATION`，而 `hide_later` 靠"generation 没变"判断这一轮还该不该收；逐字更新等于每 200ms 重新开一轮。
- 正确做法：文字走只更新、不自增的通道（`set_text` 复用 `RunMode::Level`），状态才走 `show_status`。另外胶囊是固定窗口：窗口宽度写死 460、可见胶囊在 200–460 之间撑开、溢出靠 `mask` + 锚右，不要按字数 resize 窗口（resize 会让贴顶的胶囊左右蹦）。宽度动画用 rAF 插值而不是 CSS `transition`：逐字更新时过渡永远落后于目标，结果是文字被胶囊右边缘裁掉。

## 23. 扫码相机的异步启动与释放（2026-12-05）

- 症状：扫码页扫完/点「关闭」后，手机状态栏的摄像头绿点一直亮着，重开一次扫码页再关才灭；期间 rAF 解码循环还在空转，白耗电。
- 原因：`startScan` 是异步的（`jsqr` 动态 chunk + `getUserMedia` + `play()`，真机冷启动约 100–500ms）。`stopCamera()` 只能停「已经 resolve 的会话」，在途启动晚到的 `MediaStream` 没人持有 → 视频轨从没 `track.stop()`，摄像头一直开着。
- 原来那条兜底为什么不生效：`.then` 里写的是 `if (!open) session.stop()`，`open` 是 effect 创建回调时闭包里的旧值（此刻仍是 `true`），所以永远测不出「页面已经关了」。
- 正确做法：启动加单调递增 token（`startTokenRef`），`stopCamera()` 里 `+1` 作废在途启动；`startScan().then` 里 token 不匹配就 `session.stop()` 并丢弃。`stopCamera()` 要放在读 `videoRef` 之前调用，否则元素已卸载时提前 return，连作废都做不到。同一套模式见 `mic-button.tsx` 的 `lifecycleRef`。
- 顺带：父级如果把 `onClose` 写成内联箭头，根组件每次重渲染都会换 identity → effect 重跑 → 相机莫名重启（黑闪一下）。调用处用 `useCallback` 固定，泄漏交给 token 兜住。
- 验证：`scan-view.test.tsx` 覆盖「启动未完成就关闭」「重复启动时旧会话晚到」两条；真机验收看关闭后 1s 内绿点是否消失（无真机时只能靠断言，不必截图）。

## 23. 合成 ⌘V 之后立刻清剪贴板会粘出空（D158，2026-12-05）

- 症状：为了让语音转写不在系统剪贴板里留底，在 `paste_cmd_v()` 返回成功后马上 `set_text("")`。结果是偶尔粘出来是空的，或者半截。
- 原因：`CGEvent` 只是把按键事件投递出去，目标应用**之后**才去读 `NSPasteboard`；同步清空等于和粘贴抢时序，应用读到的已经是被清掉的内容。投递成功 ≠ 粘贴完成。
- 正确做法：延迟清，留足应用读剪贴板的时间（现用 250ms，后台线程 sleep 后再清），并且只在 `outcome = inserted` 时清；`copied`（密码框/焦点变了/辅助功能没开/粘贴失败）必须保留——那是用户唯一能拿到字的入口。

## 24. 开机自动启动：dev 别注册、窗口别闪、偏好别用「文件在不在」（D160，2026-12-05）

- 症状一：想给桌面端加开机启动，第一反应是「启动时检查 plist 存不存在，不存在就写一个」。默认开启的产品里这样写，用户关掉后**下次启动又被打开**，设置页开关像假的。
- 原因：把「用户想不想」和「现在生效没有」当成了一件事。plist 只是结果，不能当意图。
- 正确做法：意图单独存（`~/.sidekick/autostart.json` → `{enabled}`），缺文件 = 没表过态 = 走默认值；每次启动把登录项**校正到意图**。设置页展示的 `enabled` 仍然以 plist 是否存在为准（没写权限时用户看得见真实状态，开关别假装成功）。
- 症状二：dev 模式下点了开关，`~/Library/LaunchAgents` 里写进一条指向 `target/debug/desktop` 的登录项；登录时拉起一个裸二进制——没有正确的 bundle 身份、路径随 `cargo build` 变，还会和真正的 `.app` 抢 47810/47820。
- 正确做法：`is_bundled()` 用 `current_exe()` 是否包含 `.app/Contents/MacOS/` 判定；dev / 未打包一律不注册，命令直接返回错误，设置页开关禁用并写明「开发模式（未打包）不注册登录项」。
- 症状三：加了登录项之后，开机登录会看到主窗口闪一下再消失（`lib.rs` 里 Accessory 策略设完才 hide，中间已经绘了一帧）。
- 第一反应会是「窗口 `visible: false`，需要时再 show」。**这条在 macOS 上不行**：起点没有可见窗口的 App 会被当成后台启动，之后 `show()` + `set_focus()` 也换不回前台 Space——别的 App 全屏时表现为「双击图标毫无反应」，打包版实测主窗口一直 `onscreen=false`（`CGWindowListCopyWindowInfo` 可查）。顺带一个坑：`visible` 也不能写进 `tauri.conf.json` 的 `app.windows`，手机端按它建窗口，安卓会直接白屏；而 macOS 平台覆盖（`tauri.macos.conf.json`）对数组是**整段替换**（RFC 7386 merge patch），基础配置里写它在桌面端本来也不生效。
- 正确做法：窗口照旧「可见创建」，`--hidden` 时在 **setup 最前面**（`tls`/数据库/服务都还没起）就 `hide()`，抢在第一次绘制前藏掉；正常启动仍走 `tray::show_main_window()`。验证用 `CGWindowListCopyWindowInfo` 看主窗口 `onscreen` 是 true/false，别只看进程和端口——服务起着但窗口没上屏，肉眼在别的 Space 是看不出来的。
- 顺带记一条既有行为（两个包都一样，不是本次引入）：`open -a` 二次启动**不会**把「已隐藏」的窗口带回前台（单实例回调里的 `show_main_window` 只 show，不切 Space）；要窗口仍得走菜单栏右键「显示主窗口」（这条路径本身待目检，见 status.md 待验收）。
- 症状四：重装 DMG 换了位置后，重启不自启。
- 原因：plist 里的 `ProgramArguments` 是绝对路径，写死的是旧位置。
- 正确做法：每次启动都做一次「校正」（内容变了才重写文件；内容一致不要碰 mtime，否则 launchd 会反复重载）。开（`write plist`）与关（`remove plist`，`NotFound` 当成功）都要幂等。
- 顺带：plist 是 XML，路径里有 `&` / `<` 必须转义（用户名或目录名带这些字符时才会炸，测试里直接断言）。`LimitLoadToSessionType=Aqua` 防止 ssh/单用户模式去拉 GUI App。
- 补一条部署相关的：**从 DMG 里直接运行**（或触发 App Translocation）时，`current_exe()` 是 `/Volumes/…` 或随机隔离路径，登录项会写进一个卸载后就消失的路径——登录时静默失败。判据是「下一次从 `/Applications` 正常启动会自愈」：每次启动都按当前真实路径重写 plist，所以只要用户是用 DMG 拖进去再打开，就不用特意处理；排障时先看 plist 里的路径是不是还在。

## 25. Dock 里宽 0 的「幽灵小圆点」（2026-12-05）

- 症状：Dock 的「最近使用」区（两根竖线之间）多出一格**宽 0** 的条目——图标没有，底下只有一个 12px 的运行小圆点，紧挨分隔线；`com.apple.dock.plist` 的 `recent-apps` 里甚至查不到它。用户视角是「是不是有软件挤进来了、图标没显示出来」。
- 怎么确诊（别靠截图猜）：直接读 Dock 的无障碍树，`scripts/fix-dock-ghost.sh --dry-run` 会逐条打印。`AXDockItem` 的 `size` 是「宽高」拼在一起的字符串：`3951` = 39×51 正常卡片，`012` = 0×12 幽灵条目，`1751` = 17×51 的分隔线（`AXSeparatorDockItem`）；`AXFolderDockItem` / `AXTrashDockItem` 是下载和废纸篓。命中 `size=0×12` 且 `AXIsApplicationRunning=true` 即确诊。
- 别急着下「图标丢了」或「切 Accessory 就没 Dock 图标」的结论。实测：把 App 切回 Regular（显示窗口），那格**不会自愈**；`killall Dock` 之后条目直接消失，而且同一个 App 在 Accessory（窗口隐藏）状态下也能是完整的 39×51 卡片。所以是 Dock 侧的记录坏了，不是 App 少画图标、也不是图标资源问题（`icon.icns` 各档尺寸齐全、`NSWorkspace` 渲染正常）。
- 最可能的生产路径：`Info.plist` 没写 `LSUIElement`，App 以**普通 App 身份**出生（窗口 `visible: true` 先建好），setup 里才切 `Accessory`。那几十毫秒的 Regular 窗口期足够让 Dock 先记一条最近使用，随后图标不再填充，留下 0 宽残影。这条没做到稳定复现（窗口太窄），按「最可能」记。
- 正确做法：`app/src-tauri/Info.plist` 加 `LSUIElement = true`（Tauri 自动合并），App 从启动那一刻就是菜单栏 agent；窗口显示时照旧走 `activation::window_shown` 切 Regular，D112 的行为不变。附带收益：启动/登录时 Dock 和 Cmd+Tab 不再闪一下 Sidekick。
- 已经撞上的急救：`scripts/fix-dock-ghost.sh`（核心就一句 `killall Dock`）。Dock 重建，App 与后台服务都不用重启。

## 26. 日期依赖测试写死日期，跨周就挂（2026-12-07）

- 症状：`today-store.test.ts` 在 2026-12-07（周一）突然 2 条失败，代码没人动过；`week.find(cell => cell.day === DAY)` 返回 undefined。
- 原因：测试写死 `DAY = "2026-12-05"`，而 store 的周点阵用 `currentWeek()`（真实 `Date.now()` 所在周）构建。12-05 属于上一周（11-30 → 12-06），跨周后写死日期不在 7 个格子里，断言必挂。合并当天（12-06）跑是绿的，纯靠运气。
- 正确做法：日期依赖的测试要么 `const DAY = todayKey()` 跟着真实今天走（断言只相对比较时），要么 `vi.setSystemTime` 钉死时钟（断言绝对日期时）。别把「今天的日期」硬编码进用例。

## 27. 分段控件写死宽度，加选项就溢出（2026-12-09）

- 症状：语音整理加第五个方案 Prompt 后，选中滑块和标签冲出灰色轨道右缘，轨道看起来只包得住前四个选项。
- 原因：调用方给 `SegmentedControl` 传了 `w-[250px]`（四选项时代的宽度）；组件是 `repeat(n, minmax(0,1fr))` 等分网格 + `text-nowrap`，宽度写死后每格被压到约 47px，装不下更宽的拉丁标签，内容溢出格子。
- 正确做法：宽度保证放在组件里——等分网格用 `minmax(max-content, 1fr)`（格子不低于自身标签宽）、容器加 `min-w-max`（不低于全部标签之和），调用方传任何宽度都压不溢；调用方一律不传固定宽度，加选项只改 options 数组。组件单测钉死这两条 sizing 契约。

## 28. 顶部胶囊「没有小弹窗」：旧 NSPanel 被 WindowServer 判为 occluded（2026-12-24）

- 症状：语音输入正常（剪贴板有字、自动粘贴也成功），但屏幕顶部不再出现胶囊提示。进程里 HUD 窗口还在：`CGWindowListCopyWindowInfo` 能看到 460×40、layer 1000、位置正确，但 `kCGWindowIsOnscreen=false`；重启 App 才恢复。同一台机器上新建同配置的 `NSPanel`（含 WKWebView 玻璃/透明、`screenSaver` 层级、`CanJoinAllSpaces`）立刻 `occlusionVisible=true`、`cgOnscreen=true`，排除层级或系统遮挡。
- 原因：长期运行、复用同一个 NSPanel 跨过睡眠唤醒/显示器重配后，macOS 会把它摘出可见集合，但 `NSWindow.isVisible` 仍返回 true，`orderFrontRegardless()` 不报错却无效。WebKit 日志直接给出证据：`PageClientImpl isViewVisible(): viewWindow …, window visible 1, view hidden 0, window occluded 1`。原代码显示分支只看 `panel.isVisible()`，于是永远不重建，只对 occluded 的旧窗口反复 orderFront。注意 `isVisible()` 不能替代 `occlusionState`。
- 正确做法：`show_status` 后延迟约 300ms 在主线程核对 `panel.occlusionState().contains(NSWindowOcclusionState::Visible)`；若「可见却 occluded」，把旧 panel `orderOut` 丢弃，重建 NSPanel + WKWebView，并用保存的最近 `HudState`（status / 文字 / 电平）在新 WebView 上多次补发（`loadHTMLString` 异步，一次补发可能撞上 `window.hud` 尚未定义）。每个 generation 只重建一次，避免真被锁屏或别的窗口遮挡时死循环。验证：`log show --predicate 'processID == <pid> AND eventMessage CONTAINS "isViewVisible(): viewWindow"'` 不再出现 `window visible 1 … window occluded 1`，或按快捷键时用 `CGWindowListCopyWindowInfo` 看 `onscreen=true`。

## 29. 全天录音先导：普通封口的 WAV 头 data size 为 0，播放器却「能播」（2026-12-25）

- 症状：停止录音后的 `.wav` 在手机 `<audio controls>` 里能播放、时长也显示 0:23，但用 `afinfo` / 严格解析器检查发现 `data` 块长度是 0；声纹分析读到 `durationMs=0`、全部窗口无结果。用 16 进制看 WAV 头：`RIFF` size = `0x24`（36）、`data` size = 0，但文件尾部实际还有 747,520 B PCM。
- 原因：`openChunkLocked` 先写了 44 B **占位头**（长度 0），封口路径只有 `flush/fsync/close/rename`，只在崩溃恢复的 `AlwaysOnStorage.repairPart()` 里补长度，**正常停止/切分/暂停路径漏了 repair**。WebKit/Android 播放器可能根据文件大小推断时长，掩盖了头损坏；声纹引擎的严格解析器与 `repairPart` 都按头里的 data size 读，读到 0 帧。大文件在普通停止时尤其危险：崩溃路径有修复，正常路径反而没有。
- 正确做法：把补头收进唯一的封口函数，顺序固定为 `flush → fd.sync → close → repairPart(part)（重写 RIFF/data 长度并 fsync） → rename(.wav)`；测试要读头/用 `afinfo`/`ffprobe` 验真实长度，不要只靠应用内播放器能否播。先导版已把 `repairPart` 加进 `sealChunkLocked`，历史测试文件另用同算法修复后 `afinfo` 验证为 16k/Int16/mono/23.36 s。
- 附带（同一轮踩到）：Kotlin **块注释可嵌套**。KDoc 里写 `always_on/voiceprint/enroll/*.wav` 中的 `/*` 会再开一层注释，编译器报 `Syntax error: Unclosed comment`。注释里不要写 `/*`，改成「`enroll 目录下的 WAV 文件`」。

## 30. 真机覆盖 debug 包：versionCode 降级、release 证书重签、zipflinger 占位膨胀（2026-12-25）

- 症状一：`adb install -r` 报 `INSTALL_FAILED_VERSION_DOWNGRADE: Update version code 1000 is older than current 2026012019`。debug 包的 `AndroidManifest` 使用 Gradle 默认 `versionCode=1000` / `versionName=0.1.0`，而手机上装的是 release 2026.12.19（`2026012019`）；即使版本更高，普通 debug 签名（Android Debug）与 release 证书不同也会 `INSTALL_FAILED_UPDATE_INCOMPATIBLE`。
- 正确做法：保数据调试时把 debug APK 当作 release 签：复制 APK → `zip -d xxx.apk 'META-INF/*'` → `zipalign -p -f 4` → `apksigner sign --v4-signing-enabled false --ks ~/.sidekick/android-release.jks ...`（JDK 21 的 `JAVA_HOME/PATH` 要设，`apksigner` 只认 `java`）；证书 SHA-256 与已安装 release 一致。随后 `adb install -r -d`（允许 debug 包降级）可成功并保留 App 数据。别忘了 `apksigner verify --print-certs` 与 `dumpsys package` 检查版本；debug 包 versionName 仍会显示 0.1.0，不能当成发布版本。
- 症状二：加入 sherpa 运行库与 28 MB 模型后，Gradle 原始 debug APK 从约 194 MB 变成 381–399 MB（新增内容只约 56 MB）；`unzip -l` 中央目录只有约 258 MB 压缩数据，文件里却有 140 MB 的零填充（位于模型条目之后、`PK\x03\x04` 占位头，额外字段 65,445 B 重复）。看起来像「模型怎么大了 5 倍」。
- 正确做法：这是 debug 增量/对齐打包留下的 padding，不是资产重复；按上面流程 `zip -d META-INF/*` 重写归档 + `zipalign` 后 APK 回落到约 247 MB，再 `apksigner`。排查用 Python `zipfile` 对比 `sum(file_size)/sum(compress_size)` 与 `os.path.getsize`，别只凭 `ls` 猜。模型/运行库的大文件不入库，用 `scripts/fetch-sherpa-voiceprint.sh`（带 SHA-256）拉取。
- 附带：Android 13 首次点「开始录音」时 `POST_NOTIFICATIONS` 会弹系统对话框；`alwaysOnPrepare()` 必须在回调 resolve 后由页面自动继续走 `alwaysOnStart()`，否则用户点「允许」后还得多点一次。拒绝/不弹时给出中文原因，且不要静默降级为无通知启动（microphone FGS 需要通知）。

## 31. 统一日记页看历史日期，会悄悄迁移待办 / 把前一天内容挂到新日期（2026-12-25）

- 症状：在按天的日记页点开昨天，昨天突然多出前几天的未完成待办（`carriedFrom` 指向更早日期），或切换日期瞬间把上一日的日记正文、待办显示在新日期标题下。
- 原因：`today_todo_list(day)` 原来把「把 `day` 之前的未完成待办迁到 `day`」当作默认副作用；旧调用方（今天页）永远只请求今天，所以从未暴露。新加的按天页面把同一个命令用于任意历史日，读操作变成了写操作。另 `useTodayStore.load(day)` 在 fetch 返回前只改 `day`，不清旧 `diary/todos/week`。
- 正确做法：把迁移做成**显式** `carry: bool`；前端默认 `carry = day === todayKey()`，只有今天页/回到今天才为 true；历史日永远 false。store 换日时先清空旧日内容，再加载；后端单测覆盖「历史日只读不迁移」+ Tauri 签名显式传参。产品上：日记正文、待办、记录都是按天读，**浏览日期不得产生任何写入**。

## 32. 手机「已连接电脑」但说一段不同步：LAN 连接 ≠ 日记镜像配对（2026-12-25 真机）

- 症状：宠物页顶栏显示「已连接 · 局域网」；说一段保存并整理完成，但条目一直带「还没同步到电脑」小圆点，`memo_sync_pending` 为 1，桌面 `~/.sidekick/sidekick.db` 没有新行。
- 原因：备忘录镜像另有一套配对凭据：手机 `memo/secure.json` 的 `deviceId` + `token`，与桌面 `~/.sidekick/memo_devices.json` 中 `deviceId` 对应的 `tokenHash`。它和 LAN WS 的 `pairing.json`/设备 token 是两套东西；覆盖安装、清数据、换机/重置后可能 LAN 能连但 `memo_key_status.paired=false`，`memo_sync_now` 未配对时静默返回不报错。本轮真机就遇到旧手机 deviceId 与桌面设备表不一致（phone 的 token 为 null）。
- 正确做法：真机验收先查 `memo_key_status.paired`；未配对在手机 设置→日记与英语角→百炼 Key→「从电脑配对」，桌面 语音→手机日记 生成 6 位码完成配对。配对后再「说一段」→切后台/回前台触发同步→确认手机 `synced=true` 且桌面 DB 有该行（删除时看墓碑）。不要把「已连接 · 局域网」当作镜像同步已通的证据。

## 33. 桌面 WKWebView 自身也是 `/ws` 客户端：按「最新连接」定向发导出会发给本机页面（2026-12-25）

- 症状：手机「已连接 · 局域网」，桌面点「导出声音」或无界面 QA 触发后，手机明明装着新包却报「手机没有响应导出请求」；`lsof -nP -iTCP:47810` 里除了手机 LAN 连接，还有一条 `127.0.0.1:xxxxx -> 127.0.0.1:47810`，对端进程是 `com.apple.WebKit.Networking`（桌面自己的 WKWebView）。QA 钩子也会在手机刚重连前的空档看到 `senders` 非空而提前触发。
- 原因：桌面提供服务的同一个 `/ws` 也承载桌面 WebView 自己的连接，它和手机会一起进入 `senders`；仅按 `max(client_id)` 定向会选到 WebView（或 QA 的 `has_clients()` 被本地连接骗到），`diary.export.request` 不是手机发出的 → 永远等不到 manifest。`auth.*` 后的同源本地 WebView 直通是既有设计，不能假设 `senders` 只有手机。
- 正确做法：导出请求**广播给所有已连接 WS 客户端**（桌面 WebView 忽略未知 `diary.export.*`，只有手机 Rust 应答），pending 用 `requestId` 隔离；无界面 QA 需等「连续约 6 s 都有客户端」而不是首次 `has_clients()`，给手机重连留时间。若以后要定向，先让手机在 WS 上发带身份的 hello 并按身份选，不要按 client_id 猜。

## 34. Android `startForegroundService` 是异步的：刚 `liveStart` 就轮询 `liveStatus` 见 `idle` 不是失败（2026-12-25）

- 症状：真机点「给电脑当麦克风」立即失败，logcat 里 Rust 先调了 `liveStop`（reason=`start_failed`），随后 `HiFiMicService` 才真正跑起来打开 `AudioRecord`（source=UNPROCESSED）又收到停止，留下 0 B 文件与 `.stop`。
- 原因：插件 `liveStart` 用 `ContextCompat.startForegroundService` 投递 `onStartCommand` 后立即 resolve；服务的 `state` 在此之前还是 `IDLE`（无 error）。Rust 的轮询把第一次 `state == "idle"` 当成启动失败并中止，纯属竞态；我们在 `state` 未变 `STARTING` 前就停了它。
- 正确做法：把 `idle` 且 `error` 为空视为「服务还没跑起来」给约 1 s 宽限（例如 20×50 ms 的 idle 计数，见到 `live` 成功 / 见到 `starting` 重置 / 只有明确 `error` 或累计超时才失败），并且不要在失败前就删临时文件；清理交给停稳后的同一套流程（§35）。

## 35. 手机实时麦清理：先删临时文件再停原生服务，会留下 `.stop` / 0 B `.pcm`（2026-12-25）

- 症状：每次「给电脑当麦克风」结束后 `hifi-live/` 都残留 `<session>.pcm.stop`（4 B 或空的）甚至 0 B `.pcm`；虽然下一次成功会话用新 UUID 不受影响，但目录越积越多，看起来像没停干净。
- 原因：两层异步：① Rust reader 在 `stop` 标志/断连时先 `remove_file(path/marker)`，然后才异步 `plugin liveStop`；原生 `HiFiMicService` 在 finally 里**先** `writeStopMarker(path, reason)` 再设 `state=IDLE`，所以 marker 是在删除之后才写出来的。② `plugin liveStop` 只是 `startService(ACTION_STOP)` 立即 resolve，不等于服务已退出；必须等 `liveStatus` 回到 `idle`（服务在写 marker、关文件、设 IDLE 之后才如此）再删。
- 正确做法：marker_stopped 分支（服务自己写的）可直接删；否则异步流程先 `liveStop`，轮询插件 `liveStatus.state == "idle"`（最多约 2 s，再多等 40 ms 让 finally 收尾）后删除 `<path>` 与 `.stop`。另外每次 `hifi_live_start` 开始前 `clear_stale_live_files()` 清空 `hifi-live/` 旧文件兜底（服务单例且此刻无 live，安全）。真机停止后 `ls -la hifi-live` 应为空。
