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
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSColor, NSEvent, NSPanel, NSScreen, NSView, NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
    use serde_json::json;
    use tauri::AppHandle;

    use super::{ScreenRect, panel_origin, pick_screen_index};

    const W: f64 = 300.0;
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

    /// 设计稿 A（胶囊）：与手机端 `voice-waveform.tsx` 同一套逻辑——
    /// 24 根柱子、历史向右滚动、居中伸缩、50ms 采样。
    const HTML: &str = r#"<!doctype html><html><head><meta charset="utf-8"><style>
    html,body{margin:0;padding:0;height:100%;overflow:hidden;background:#0e131b;
      -webkit-user-select:none;user-select:none}
    .pill{height:100%;display:flex;align-items:center;justify-content:center;gap:9px;padding:0 14px;
      box-sizing:border-box;border-radius:20px;
      background:linear-gradient(180deg,rgba(38,45,58,.92) 0%,rgba(27,33,43,.94) 100%);
      border:.5px solid rgba(255,255,255,.07);
      font:12.5px/1 -apple-system,"PingFang SC",sans-serif;color:#e9eef5}
    .dot{width:7px;height:7px;border-radius:50%;background:#5fd6a4;
      box-shadow:0 0 8px rgba(95,214,164,.7);flex:none}
    .t{font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;
      min-width:0;flex:0 1 auto}
    .wave{display:none;align-items:center;gap:2px;height:24px;flex:none}
    .pill[data-state="listening"] .wave{display:flex}
    .wave i{width:3px;height:24px;border-radius:2px;background:#5fd6a4;
      transform-origin:center;transform:scaleY(.12);transition:transform 75ms linear}
    .time{display:none;font:600 12px/1 ui-monospace,monospace;color:#8b99ab;
      min-width:38px;text-align:right;flex:none}
    .pill[data-state="listening"] .time{display:block}
    .pill[data-state="wait"] .dot{background:#fbbf24;box-shadow:0 0 10px rgba(251,191,36,.9)}
    .pill[data-state="error"] .dot{background:#ff5a5f;box-shadow:0 0 10px rgba(255,90,95,.9)}
    </style></head><body>
    <div class="pill" id="pill" data-state="wait">
      <span class="dot"></span><span class="t" id="t">正在准备…</span>
      <span class="wave" id="wave"></span>
      <span class="time" id="time">00:00</span>
    </div>
    <script>
      const BARS = 24;
      const wave = document.getElementById('wave');
      for (let i = 0; i < BARS; i++) wave.appendChild(document.createElement('i'));
      const bars = Array.from(wave.children);

      let started = Date.now();
      let latest = 0.08;
      let lastAt = 0;
      const history = new Array(BARS).fill(0.08);
      let lastSample = 0;

      function paint() {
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
          paint();
        }
        requestAnimationFrame(tick);
      }
      requestAnimationFrame(tick);

      setInterval(() => {
        const s = Math.floor((Date.now() - started) / 1000);
        document.getElementById('time').textContent =
          String(Math.floor(s / 60)).padStart(2,'0') + ':' + String(s % 60).padStart(2,'0');
      }, 250);

      window.hud = {
        level(v) { latest = Math.max(0, Math.min(1, v)); lastAt = Date.now(); },
        status(state, text) {
          const pill = document.getElementById('pill');
          pill.dataset.state = state;
          document.getElementById('t').textContent = text || '';
          if (state === 'listening') started = Date.now();
        }
      };
    </script></body></html>"#;

    thread_local! {
        static PANEL: RefCell<Option<Retained<NSPanel>>> = const { RefCell::new(None) };
        static VIEW: RefCell<Option<Retained<WKWebView>>> = const { RefCell::new(None) };
    }

    fn build(mtm: MainThreadMarker) -> (Retained<NSPanel>, Retained<WKWebView>) {
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(W, H));
        let panel = unsafe { NSPanel::new(mtm) };
        panel.setStyleMask(NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel);
        panel.setFrame_display(rect, true);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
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

        // 圆角裁切交给容器层：WebView 自己是不透明的，靠这里裁出胶囊形状。
        let container = NSView::new(mtm);
        container.setFrame(rect);
        container.setWantsLayer(true);
        if let Some(layer) = container.layer() {
            layer.setCornerRadius(H / 2.0);
            layer.setMasksToBounds(true);
        }

        let config = unsafe { WKWebViewConfiguration::new(mtm) };
        let webview =
            unsafe { WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect, &config) };
        unsafe {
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
        });
    }

    /// 显示一条单行状态。`state`: `listening` / `wait` / `error` / `success`。
    pub fn show_status(app: &AppHandle, state: &str, text: &str) {
        let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        let js = format!(
            "window.hud && window.hud.status({}, {})",
            json!(state),
            json!(text)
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
        show_status(app, "listening", "正在听");
    }

    /// 把真实电平（0–1）推给 HTML 里的波形（不重新定位，避免录音期间随鼠标跳屏）。
    pub fn set_level(app: &AppHandle, level: f32) {
        let level = level.clamp(0.0, 1.0);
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
}

#[cfg(target_os = "macos")]
pub use imp::{hide_later, set_level, show_recording, show_status};

#[cfg(not(target_os = "macos"))]
pub fn show_recording(_app: &tauri::AppHandle) {}
#[cfg(not(target_os = "macos"))]
pub fn show_status(_app: &tauri::AppHandle, _state: &str, _text: &str) {}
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
