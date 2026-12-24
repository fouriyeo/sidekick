//! 全屏也能看见的顶部状态条：`NSPanel` + 内嵌 `WKWebView` 渲染设计稿 HTML。
//!
//! 为什么这么绕：
//! - 普通 `NSWindow` 在 macOS 上不保证能叠在全屏 App 的 Space，必须 `NSPanel`
//!   （`.nonactivatingPanel` + `fullScreenAuxiliary`），所以窗口只能自己建；
//! - 原生控件做不出设计稿的观感（毛玻璃跟随背景、没有平滑波形、圆角/阴影要手搓），
//!   所以内容交给 `WKWebView` 渲染和 `docs/design/hud-mock.html` 同一套 HTML/CSS。
//!
//! 这一层只负责「怎么画」；「画什么」由 `mic_hud` 根据 `mic-hud` 事件翻译，
//! 避免提示文案散落在状态机里。视觉保持 D133 的 300×40 单行胶囊，错误原因用
//! 标题后的短句承载，放不下就省略——不再为了第二行把条子撑大。

/// 屏幕几何矩形（Cocoa 逻辑坐标系：左下角原点，Y 向上）。
#[derive(Debug, Clone, Copy, PartialEq)]
struct ScreenRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl ScreenRect {
    fn contains_half_open(self, px: f64, py: f64) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && px >= self.x
            && px < self.x + self.w
            && py >= self.y
            && py < self.y + self.h
    }

    fn contains_closed(self, px: f64, py: f64) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && px >= self.x
            && px <= self.x + self.w
            && py >= self.y
            && py <= self.y + self.h
    }
}

/// 根据鼠标全局坐标选中所在屏幕索引：先半开区间防邻接边界重叠，未命中再用闭区间兜底边缘像素。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn pick_screen_index(frames: &[ScreenRect], mouse: (f64, f64)) -> Option<usize> {
    let (mx, my) = mouse;
    frames
        .iter()
        .position(|rect| rect.contains_half_open(mx, my))
        .or_else(|| frames.iter().position(|rect| rect.contains_closed(mx, my)))
}

/// 基于屏幕 `visibleFrame`（已扣掉菜单栏与刘海）计算顶部居中悬浮窗左下角坐标。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn panel_origin(visible: ScreenRect, width: f64, height: f64, top_gap: f64) -> (f64, f64) {
    let max_x = (visible.x + visible.w - width).max(visible.x);
    let max_y = (visible.y + visible.h - height).max(visible.y);
    let x = (visible.x + (visible.w - width) / 2.0).clamp(visible.x, max_x);
    let y = (visible.y + visible.h - height - top_gap).clamp(visible.y, max_y);
    (x, y)
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSColor, NSEvent, NSPanel, NSScreen, NSView, NSWindowCollectionBehavior,
        NSWindowOcclusionState, NSWindowStyleMask,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
    use serde_json::json;
    use tauri::AppHandle;

    use super::{panel_origin, pick_screen_index, ScreenRect};

    /// 窗口按**最大宽度**固定，胶囊在 200–460 之间自己撑开（透明背景，撑开是纯 CSS 过渡）。
    /// 窗口宽度就等于胶囊上限，不再额外留透明边。
    const W: f64 = 460.0;
    const H: f64 = 40.0;
    /// 距屏幕 `visibleFrame` 上沿的逻辑像素（`visibleFrame` 已自动避开各屏菜单栏与刘海）。
    const VISIBLE_TOP_GAP: f64 = 12.0;

    /// 每次状态变化自增；延迟收起只收自己那一代，避免新状态被旧定时器收走。
    static GENERATION: AtomicU64 = AtomicU64::new(0);
    /// 记录进入 `hide_later` 收尾滞留时的代号；滞留期内再次触发新语音时据此重算所在屏幕。
    static LINGER_GEN: AtomicU64 = AtomicU64::new(0);

    enum RunMode {
        Show { generation: u64 },
        Retry,
        Level,
    }

    /// 最近一次要显示的内容；窗口重建后用它把状态补回新的 WebView。
    #[derive(Clone, Default)]
    struct HudState {
        state: String,
        text: String,
        chip: String,
        confirmed: String,
        tentative: String,
        level: f32,
    }

    static HUD_STATE: Mutex<HudState> = Mutex::new(HudState {
        state: String::new(),
        text: String::new(),
        chip: String::new(),
        confirmed: String::new(),
        tentative: String::new(),
        level: 0.0,
    });

    /// 顶部胶囊被 WindowServer 判定为「被遮挡」时，`isVisible()` 仍为 true，
    /// `orderFrontRegardless()` 也叫不回来（长期睡眠唤醒/显示器重配后的旧 NSPanel
    /// 会进入这个状态）。只有重建窗口才能恢复，所以显示后要核对 occlusionState。
    fn needs_rebuild(is_visible: bool, occlusion_visible: bool) -> bool {
        is_visible && !occlusion_visible
    }

    fn occluded_but_visible(panel: &NSPanel) -> bool {
        needs_rebuild(
            panel.isVisible(),
            panel
                .occlusionState()
                .contains(NSWindowOcclusionState::Visible),
        )
    }

    /// 设计稿 A（胶囊）：与手机端 `voice-waveform.tsx` 同一套逻辑——
    /// 24 根柱子、历史向右滚动、居中伸缩、50ms 采样。
    const HTML: &str = r#"<!doctype html><html><head><meta charset="utf-8"><style>
    html,body{margin:0;padding:0;height:100%;overflow:hidden;background:transparent;
      -webkit-user-select:none;user-select:none;
      display:flex;align-items:center;justify-content:center}
    /* 窗口是固定最大宽 + 透明；真正可见的胶囊自己从 300 撑到 540。
       宽度用 CSS 过渡，逐字更新只是不断改目标值，所以看起来是"慢慢撑开"。 */
    .pill{height:40px;width:300px;display:flex;align-items:center;justify-content:center;
      gap:9px;padding:0 14px;box-sizing:border-box;border-radius:20px;
      background:linear-gradient(180deg,rgba(38,45,58,.94) 0%,rgba(27,33,43,.96) 100%);
      border:.5px solid rgba(255,255,255,.08);
      box-shadow:inset 0 1px 0 rgba(255,255,255,.05);
      font:12.5px/1 -apple-system,"PingFang SC",sans-serif;color:#e9eef5;
      white-space:nowrap;overflow:hidden}
    .dot{width:7px;height:7px;border-radius:50%;background:#5fd6a4;
      box-shadow:0 0 8px rgba(95,214,164,.7);flex:none}
    .t{font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;
      min-width:0;flex:0 1 auto;max-width:150px}
    /* 文字区：不溢出左对齐；溢出锚右 + 行首渐隐 */
    .txt{display:none;flex:0 1 auto;min-width:0;overflow:hidden;white-space:nowrap;
      justify-content:flex-start}
    .txt.tail{justify-content:flex-end;
      -webkit-mask-image:linear-gradient(90deg,transparent 0,rgba(0,0,0,1) 12%);
      mask-image:linear-gradient(90deg,transparent 0,rgba(0,0,0,1) 12%)}
    .inner{flex:none;white-space:nowrap}
    .inner .u{color:#7f8da0}
    .wave{display:none;align-items:center;gap:2px;height:24px;flex:none;width:38px;overflow:hidden}
    .pill[data-state="listening"] .wave{display:flex}
    .wave i{width:3px;height:24px;border-radius:2px;background:#5fd6a4;flex:none;
      transform-origin:center;transform:scaleY(.12);transition:transform 75ms linear}
    .time{display:none;font:600 12px/1 ui-monospace,monospace;color:#8b99ab;
      min-width:38px;text-align:right;flex:none}
    .chip{display:none;flex:none;font:600 10.5px/1 -apple-system,"PingFang SC",sans-serif;
      color:#8ff0c4;background:rgba(95,214,164,.14);border:.5px solid rgba(95,214,164,.32);
      padding:4px 7px;border-radius:9px;white-space:nowrap}
    .chip.on{display:block}
    .pill[data-state="wait"] .dot{background:#fbbf24;box-shadow:0 0 10px rgba(251,191,36,.9)}
    .pill[data-state="error"] .dot{background:#ff5a5f;box-shadow:0 0 10px rgba(255,90,95,.9)}
    </style></head><body>
    <div class="pill" id="pill" data-state="wait">
      <span class="dot"></span>
      <span class="wave" id="wave"></span>
      <span class="t" id="t">正在准备…</span>
      <span class="txt" id="txt"><span class="inner" id="inner"></span></span>
      <span class="time" id="time">00:00</span>
      <span class="chip" id="chip"></span>
    </div>
    <script>
      const BARS = 8;
      const wave = document.getElementById('wave');
      for (let i = 0; i < BARS; i++) wave.appendChild(document.createElement('i'));
      const bars = Array.from(wave.children);
      const pill = document.getElementById('pill');
      const labelEl = document.getElementById('t');
      const txtEl = document.getElementById('txt');
      const innerEl = document.getElementById('inner');
      const timeEl = document.getElementById('time');
      const chipEl = document.getElementById('chip');

      const MIN_W = 200;
      const MAX_W = 460;
      const GAP = 9;
      const PAD = 14;

      // 宽度用 rAF 插值而不是 CSS transition：逐字更新时过渡会一直落后，
      // 文字就被胶囊右边缘裁掉；插值每帧追 35%，几十毫秒内贴住目标。
      let curW = MIN_W;
      let targetW = MIN_W;
      let widthAnimating = false;

      function animateWidth() {
        const delta = targetW - curW;
        if (Math.abs(delta) < 0.5) {
          curW = targetW;
          pill.style.width = curW.toFixed(1) + 'px';
          widthAnimating = false;
          return;
        }
        curW += delta * 0.35;
        pill.style.width = curW.toFixed(1) + 'px';
        requestAnimationFrame(animateWidth);
      }

      function setWidth(px) {
        targetW = px;
        if (!widthAnimating) {
          widthAnimating = true;
          requestAnimationFrame(animateWidth);
        }
      }

      let started = Date.now();
      let latest = 0.08;
      let lastAt = 0;
      const history = new Array(BARS).fill(0.08);
      let lastSample = 0;

      // 渲染状态：hasText 决定"文字模式"还是"文案模式"，其余全部由这两个值推出。
      let hasText = false;
      let state = 'wait';
      let text = '正在准备…';
      let chip = '';

      function paintWave() {
        bars.forEach((el, i) => {
          const value = history[i] || 0;
          // 与手机端同款：每根柱子有一点固定的形状差异，不会整块一起跳。
          const variation = 0.62 + ((i * 7) % 10) / 24;
          el.style.transform = 'scaleY(' + Math.max(0.08, Math.min(1, value * variation)).toFixed(3) + ')';
        });
      }

      function tick(now) {
        if (now - lastSample >= 50) {
          lastSample = now;
          const idle = Date.now() - lastAt > 700;
          const value = idle ? 0.08 : latest;
          history.push(value);
          history.shift();
          paintWave();
        }
        requestAnimationFrame(tick);
      }
      requestAnimationFrame(tick);

      setInterval(() => {
        const s = Math.floor((Date.now() - started) / 1000);
        timeEl.textContent =
          String(Math.floor(s / 60)).padStart(2,'0') + ':' + String(s % 60).padStart(2,'0');
      }, 250);

      // 波形固定 8 根、宽度和右边计时一致（38），左右对称重心才稳。
      const WAVE_W = 38;

      // 除文字以外的固定占位（含它们与文字之间的 gap）。
      function fixedWidth() {
        const showChip = state === 'success' && hasText && !!chip;
        let items = 1;
        let w = 7;
        if (state === 'listening') {
          w += WAVE_W;
          w += 38;
          items += 2;
        }
        if (showChip) {
          w += chipEl.offsetWidth;
          items += 1;
        }
        return PAD * 2 + w + GAP * items;
      }

      function textWidth() {
        return hasText ? innerEl.scrollWidth + 2 : Math.min(150, labelEl.scrollWidth);
      }

      function render() {
        pill.dataset.state = state;
        labelEl.style.display = hasText ? 'none' : 'block';
        txtEl.style.display = hasText ? 'flex' : 'none';
        timeEl.style.display = state === 'listening' ? 'block' : 'none';
        chipEl.textContent = chip;
        chipEl.classList.toggle('on', state === 'success' && hasText && !!chip);
        if (!hasText) labelEl.textContent = text;

        const fixed = fixedWidth();
        const target = Math.max(MIN_W, Math.min(MAX_W, Math.ceil(fixed + textWidth())));
        setWidth(target);

        // 到顶且文字仍放不下才锚右。按目标宽度判断，避免过渡过程中来回翻。
        if (hasText) {
          const room = target - fixed;
          txtEl.classList.toggle('tail', target >= MAX_W && innerEl.scrollWidth > room + 1);
        } else {
          txtEl.classList.remove('tail');
        }
      }

      function paintText(confirmed, tentative) {
        hasText = !!(confirmed || tentative);
        innerEl.textContent = '';
        if (hasText) {
          if (confirmed) {
            const span = document.createElement('span');
            span.className = 'c';
            span.textContent = confirmed;
            innerEl.appendChild(span);
          }
          if (tentative) {
            const span = document.createElement('span');
            span.className = 'u';
            span.textContent = tentative;
            innerEl.appendChild(span);
          }
        }
        render();
      }

      window.hud = {
        level(v) { latest = Math.max(0, Math.min(1, v)); lastAt = Date.now(); },
        text(confirmed, tentative) {
          paintText(confirmed || '', tentative || '');
        },
        status(next, nextText, nextChip) {
          state = next || 'wait';
          text = nextText || '';
          chip = nextChip || '';
          // 新一轮录音、以及报错时清掉文字；processing 这类"等待"保留已识别到的字。
          if (state === 'listening' || state === 'error') {
            hasText = false;
            innerEl.textContent = '';
          }
          if (state === 'listening') started = Date.now();
          render();
        }
      };
    </script></body></html>"#;

    thread_local! {
        static PANEL: RefCell<Option<Retained<NSPanel>>> = const { RefCell::new(None) };
        static VIEW: RefCell<Option<Retained<WKWebView>>> = const { RefCell::new(None) };
        /// 已经为本代状态重建过窗口的代号，避免对同一个遮挡态反复重建。
        static HEALED_GEN: Cell<u64> = const { Cell::new(0) };
    }

    fn build(mtm: MainThreadMarker) -> (Retained<NSPanel>, Retained<WKWebView>) {
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(W, H));
        let panel = unsafe { NSPanel::new(mtm) };
        panel.setStyleMask(NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel);
        panel.setFrame_display(rect, true);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        // 窗口比胶囊宽，透明区域不能吃鼠标点击（它盖在屏幕最上层）。
        panel.setIgnoresMouseEvents(true);
        panel.setFloatingPanel(true);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setHidesOnDeactivate(false);
        panel.setCanHide(false);
        panel.setLevel(unsafe { objc2_app_kit::NSScreenSaverWindowLevel });
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );

        // 窗口整块透明，胶囊形状完全由 HTML 里的圆角 div 决定；不再裁容器。
        let container = NSView::new(mtm);
        container.setFrame(rect);
        container.setWantsLayer(true);

        let config = unsafe { WKWebViewConfiguration::new(mtm) };
        let webview =
            unsafe { WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect, &config) };
        unsafe {
            // 让 WebView 的兜底底色透明，否则胶囊外面会多一圈实心方块。
            webview.setUnderPageBackgroundColor(Some(&NSColor::clearColor()));
            // WKWebView 自己还画一层不透明底（underPageBackgroundColor 只影响页面底色），
            // 透明面板必须把私有的 drawsBackground 关掉——wry/tauri 的透明窗口同款做法。
            // KVC 的 value 必须是对象，直接传 BOOL 会让 AppKit 抛异常。
            let key = NSString::from_str("drawsBackground");
            let no = objc2_foundation::NSNumber::numberWithBool(false);
            let _: () = msg_send![&*webview, setValue: &*no, forKey: &*key];
            webview.loadHTMLString_baseURL(&NSString::from_str(HTML), None);
        }
        container.addSubview(&webview);
        panel.setContentView(Some(&container));
        (panel, webview)
    }

    fn target_screen(mtm: MainThreadMarker) -> Option<Retained<NSScreen>> {
        let screens = NSScreen::screens(mtm).to_vec();
        let frames: Vec<ScreenRect> = screens
            .iter()
            .map(|screen| {
                let frame = screen.frame();
                ScreenRect {
                    x: frame.origin.x,
                    y: frame.origin.y,
                    w: frame.size.width,
                    h: frame.size.height,
                }
            })
            .collect();
        let mouse = NSEvent::mouseLocation();
        if let Some(index) = pick_screen_index(&frames, (mouse.x, mouse.y)) {
            return screens.into_iter().nth(index);
        }
        NSScreen::mainScreen(mtm).or_else(|| screens.into_iter().next())
    }

    fn place(panel: &NSPanel, mtm: MainThreadMarker) {
        let origin = target_screen(mtm).map_or(NSPoint::new(0.0, 0.0), |screen| {
            let vf = screen.visibleFrame();
            let (x, y) = panel_origin(
                ScreenRect {
                    x: vf.origin.x,
                    y: vf.origin.y,
                    w: vf.size.width,
                    h: vf.size.height,
                },
                W,
                H,
                VISIBLE_TOP_GAP,
            );
            NSPoint::new(x, y)
        });
        panel.setFrame_display(NSRect::new(origin, NSSize::new(W, H)), true);
        panel.orderFrontRegardless();
    }

    fn run(app: &AppHandle, mode: RunMode, js: String) {
        let app = app.clone();
        let show_generation = match &mode {
            RunMode::Show { generation } => Some(*generation),
            RunMode::Retry | RunMode::Level => None,
        };
        let _ = app.clone().run_on_main_thread(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            PANEL.with(|slot| {
                let mut guard = slot.borrow_mut();
                match mode {
                    RunMode::Show { generation } => {
                        if guard.is_none() {
                            let (panel, view) = build(mtm);
                            VIEW.with(|v| *v.borrow_mut() = Some(view));
                            *guard = Some(panel);
                        }
                        if let Some(panel) = guard.as_ref() {
                            let prev_linger = LINGER_GEN.load(Ordering::SeqCst);
                            let starting_after_linger =
                                prev_linger != 0 && prev_linger < generation;
                            // 仅在隐藏态弹出或上一轮收尾滞留期重新触发时按鼠标重算屏幕，同一轮过程不挪屏。
                            if !panel.isVisible() || starting_after_linger {
                                if starting_after_linger {
                                    let _ = LINGER_GEN.compare_exchange(
                                        prev_linger,
                                        0,
                                        Ordering::SeqCst,
                                        Ordering::SeqCst,
                                    );
                                }
                                place(panel, mtm);
                            } else {
                                panel.orderFrontRegardless();
                            }
                        }
                    }
                    RunMode::Retry | RunMode::Level => {
                        let visible = guard.as_ref().is_some_and(|panel| panel.isVisible());
                        if !visible {
                            return;
                        }
                    }
                }
                VIEW.with(|v| {
                    if let Some(view) = v.borrow().as_ref() {
                        unsafe {
                            view.evaluateJavaScript_completionHandler(
                                &NSString::from_str(&js),
                                None,
                            );
                        }
                    }
                });
            });
            if let Some(generation) = show_generation {
                verify_visibility(&app, generation);
            }
        });
    }

    fn with_hud_state<R>(f: impl FnOnce(&mut HudState) -> R) -> R {
        let mut guard = HUD_STATE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        f(&mut guard)
    }

    /// 把最近一次状态合成一次 JS 调用，用来给重建后的新 WebView 补内容。
    fn replay_js_for(state: &HudState) -> String {
        format!(
            "window.hud && (window.hud.status({}, {}, {}), window.hud.text({}, {}), window.hud.level({:.3}))",
            json!(state.state),
            json!(state.text),
            json!(state.chip),
            json!(state.confirmed),
            json!(state.tentative),
            state.level
        )
    }

    fn replay_js() -> String {
        let state = HUD_STATE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        replay_js_for(&state)
    }

    /// 显示后等窗口状态落定，核对 WindowServer 是否真的让它上屏。
    /// `isVisible()` 为 true 但 `occlusionState` 不含 Visible 时，重建窗口并补上最近状态；
    /// 同一代状态只重建一次，避免真被别的窗口/锁屏遮挡时反复重建。
    fn verify_visibility(app: &AppHandle, generation: u64) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let main_app = app.clone();
            let _ = app.run_on_main_thread(move || {
                let Some(mtm) = MainThreadMarker::new() else {
                    return;
                };
                if GENERATION.load(Ordering::SeqCst) != generation
                    || HEALED_GEN.with(|g| g.get()) == generation
                {
                    return;
                }
                let occluded = PANEL.with(|slot| {
                    slot.borrow()
                        .as_ref()
                        .is_some_and(|panel| occluded_but_visible(panel))
                });
                if !occluded {
                    return;
                }
                HEALED_GEN.with(|g| g.set(generation));
                PANEL.with(|slot| {
                    if let Some(old) = slot.borrow_mut().take() {
                        old.orderOut(None);
                    }
                });
                let (panel, view) = build(mtm);
                place(&panel, mtm);
                VIEW.with(|v| *v.borrow_mut() = Some(view));
                PANEL.with(|slot| *slot.borrow_mut() = Some(panel));
                // 新 WebView 的 loadHTMLString 是异步的，页面未必马上有 window.hud；
                // 多次补发，每次都读最新状态（期间可能有新的 partial / 电平）。
                tauri::async_runtime::spawn(async move {
                    for wait_ms in [60u64, 120, 180, 300, 450] {
                        tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                        let js = replay_js();
                        let _ = main_app.run_on_main_thread(move || {
                            VIEW.with(|v| {
                                if let Some(view) = v.borrow().as_ref() {
                                    unsafe {
                                        view.evaluateJavaScript_completionHandler(
                                            &NSString::from_str(&js),
                                            None,
                                        );
                                    }
                                }
                            });
                        });
                    }
                });
            });
        });
    }

    /// 显示一条单行状态。`state`: `listening` / `wait` / `error` / `success`。
    /// `chip` 只在 `success` 且已有转写文字时显示（「已输入」/「已复制」）。
    pub fn show_status(app: &AppHandle, state: &str, text: &str, chip: &str) {
        with_hud_state(|s| {
            s.state = state.to_string();
            s.text = text.to_string();
            s.chip = chip.to_string();
            // 与 HTML 里的 status() 保持一致：录音开始 / 报错清掉上一轮文字。
            if state == "listening" || state == "error" {
                s.confirmed.clear();
                s.tentative.clear();
                s.level = 0.0;
            }
        });
        let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        let js = format!(
            "window.hud && window.hud.status({}, {}, {})",
            json!(state),
            json!(text),
            json!(chip)
        );
        run(app, RunMode::Show { generation }, js.clone());

        // 首次创建 WKWebView 时 loadHTMLString 是异步的，紧接着 evaluateJavaScript
        // 可能跑在旧文档上，导致面板停在内置初始文案。150ms 后补一次同一状态；
        // generation 变了（用户又按了/状态已更新）就放弃，避免旧状态覆盖新状态。
        let retry_app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            if GENERATION.load(Ordering::SeqCst) == generation {
                run(&retry_app, RunMode::Retry, js);
            }
        });
    }

    pub fn show_recording(app: &AppHandle) {
        show_status(app, "listening", "正在听", "");
    }

    /// 实时转写文字：`confirmed` 是已定稿句（实色），`tentative` 是还在变的那句（浅色）。
    ///
    /// 走 `RunMode::Level`：只更新已可见的窗口，不自增 generation——否则每条 partial
    /// 都会把收尾定时器撞掉。面板没显示时直接丢弃（手机自己录音的场景）。
    pub fn set_text(app: &AppHandle, confirmed: &str, tentative: &str) {
        with_hud_state(|s| {
            s.confirmed = confirmed.to_string();
            s.tentative = tentative.to_string();
        });
        run(
            app,
            RunMode::Level,
            format!(
                "window.hud && window.hud.text({}, {})",
                json!(confirmed),
                json!(tentative)
            ),
        );
    }

    /// 落字后把最终文本钉在胶囊上，直到 `hide_later` 收起。
    pub fn set_final_text(app: &AppHandle, text: &str) {
        set_text(app, text, "");
    }

    /// 把真实电平（0–1）推给 HTML 里的波形（不重新定位，避免录音期间随鼠标跳屏）。
    pub fn set_level(app: &AppHandle, level: f32) {
        let level = level.clamp(0.0, 1.0);
        with_hud_state(|s| s.level = level);
        run(
            app,
            RunMode::Level,
            format!("window.hud && window.hud.level({level:.3})"),
        );
    }

    fn hide_now(app: &AppHandle) {
        let app = app.clone();
        let _ = app.clone().run_on_main_thread(move || {
            PANEL.with(|slot| {
                if let Some(panel) = slot.borrow().as_ref() {
                    panel.orderOut(None);
                }
            });
        });
    }

    /// 延迟收起；期间若有新状态（generation 变化）就不收。
    pub fn hide_later(app: &AppHandle, delay: Duration) {
        let generation = GENERATION.load(Ordering::SeqCst);
        LINGER_GEN.store(generation, Ordering::SeqCst);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(delay).await;
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            hide_now(&app);
        });
    }

    #[cfg(test)]
    mod heal_tests {
        use super::{needs_rebuild, replay_js_for, HudState};

        #[test]
        fn rebuilds_only_when_visible_but_occluded() {
            // 旧窗口：isVisible() 仍为 true，但 WindowServer 判定完全被遮挡。
            assert!(needs_rebuild(true, false));
            // 正常显示 / 尚未显示都不重建。
            assert!(!needs_rebuild(true, true));
            assert!(!needs_rebuild(false, false));
            assert!(!needs_rebuild(false, true));
        }

        #[test]
        fn replay_restores_status_text_and_level() {
            let state = HudState {
                state: "listening".into(),
                text: "正在听".into(),
                chip: String::new(),
                confirmed: "已定稿".into(),
                tentative: "还在改".into(),
                level: 0.75,
            };
            let js = replay_js_for(&state);
            assert!(js.contains("window.hud.status(\"listening\", \"正在听\", \"\")"));
            assert!(js.contains("window.hud.text(\"已定稿\", \"还在改\")"));
            assert!(js.contains("window.hud.level(0.750)"));
        }
    }
}

#[cfg(target_os = "macos")]
pub use imp::{hide_later, set_final_text, set_level, set_text, show_recording, show_status};

#[cfg(not(target_os = "macos"))]
pub fn show_recording(_app: &tauri::AppHandle) {}
#[cfg(not(target_os = "macos"))]
pub fn show_status(_app: &tauri::AppHandle, _state: &str, _text: &str, _chip: &str) {}
#[cfg(not(target_os = "macos"))]
pub fn set_text(_app: &tauri::AppHandle, _confirmed: &str, _tentative: &str) {}
#[cfg(not(target_os = "macos"))]
pub fn set_final_text(_app: &tauri::AppHandle, _text: &str) {}
#[cfg(not(target_os = "macos"))]
pub fn set_level(_app: &tauri::AppHandle, _level: f32) {}
#[cfg(not(target_os = "macos"))]
pub fn hide_later(_app: &tauri::AppHandle, _delay: std::time::Duration) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_screen_selects_monitor_under_mouse() {
        let primary = ScreenRect {
            x: 0.0,
            y: 0.0,
            w: 1512.0,
            h: 982.0,
        };
        let right = ScreenRect {
            x: 1512.0,
            y: -100.0,
            w: 2560.0,
            h: 1440.0,
        };
        let left = ScreenRect {
            x: -1920.0,
            y: 0.0,
            w: 1920.0,
            h: 1080.0,
        };
        let top = ScreenRect {
            x: 0.0,
            y: 982.0,
            w: 1920.0,
            h: 1080.0,
        };
        let frames = [primary, right, left, top];

        assert_eq!(pick_screen_index(&frames, (500.0, 400.0)), Some(0));
        assert_eq!(pick_screen_index(&frames, (2000.0, 300.0)), Some(1));
        assert_eq!(pick_screen_index(&frames, (-500.0, 500.0)), Some(2));
        assert_eq!(pick_screen_index(&frames, (600.0, 1200.0)), Some(3));
    }

    #[test]
    fn pick_screen_handles_shared_and_outer_edges() {
        let primary = ScreenRect {
            x: 0.0,
            y: 0.0,
            w: 1512.0,
            h: 982.0,
        };
        let right = ScreenRect {
            x: 1512.0,
            y: 0.0,
            w: 2560.0,
            h: 1440.0,
        };
        let frames = [primary, right];

        // 拼接线 x = 1512.0 优先归入右侧屏（半开区间不含主屏右边缘）。
        assert_eq!(pick_screen_index(&frames, (1512.0, 200.0)), Some(1));
        // 最右极值边缘像素通过闭区间兜底命中。
        assert_eq!(pick_screen_index(&frames, (4072.0, 1440.0)), Some(1));
        // 落在所有屏幕外返回 None。
        assert_eq!(pick_screen_index(&frames, (5000.0, 200.0)), None);
    }

    #[test]
    fn panel_origin_centers_below_visible_top_and_clamps() {
        let external_visible = ScreenRect {
            x: -1920.0,
            y: 0.0,
            w: 1920.0,
            h: 1055.0,
        };
        let (x, y) = panel_origin(external_visible, 300.0, 40.0, 12.0);
        assert_eq!(x, -1920.0 + (1920.0 - 300.0) / 2.0);
        assert_eq!(y, 1055.0 - 40.0 - 12.0);

        let notch_visible = ScreenRect {
            x: 0.0,
            y: 0.0,
            w: 1512.0,
            h: 944.0,
        };
        let (nx, ny) = panel_origin(notch_visible, 300.0, 40.0, 12.0);
        assert_eq!(nx, (1512.0 - 300.0) / 2.0);
        assert_eq!(ny, 944.0 - 40.0 - 12.0);

        // 极端小屏安全钳位不越界。
        let tiny = ScreenRect {
            x: 100.0,
            y: 200.0,
            w: 200.0,
            h: 30.0,
        };
        assert_eq!(panel_origin(tiny, 300.0, 40.0, 12.0), (100.0, 200.0));
    }
}
