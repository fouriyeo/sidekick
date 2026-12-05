use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;

use crate::clipboard_manager::ClipboardManager;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontApp {
    pub bundle_id: Option<String>,
    pub name: Option<String>,
}

impl FrontApp {
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        match (&self.bundle_id, &other.bundle_id) {
            (Some(left), Some(right)) => left == right,
            _ => matches!((&self.name, &other.name), (Some(left), Some(right)) if left == right),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibilityInfo {
    pub trusted: bool,
    pub app_name: String,
    pub executable_path: String,
    pub is_dev: bool,
}

#[derive(Debug)]
pub struct MicInsertResult {
    pub outcome: &'static str,
    pub reason: Option<&'static str>,
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug)]
pub struct MicFailure {
    pub code: &'static str,
    pub message: String,
}

#[cfg(target_os = "macos")]
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> bool;
}

#[cfg(target_os = "macos")]
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

pub fn front_app() -> Option<FrontApp> {
    parse_front_app(&lsappinfo_front_info()?)
}

/// 原始输出：`lsappinfo front` 取前台 ASN，再问它的 bundleid/name。
///
/// 拆出来是为了能在单测里喂**真实**输出（`parses_real_lsappinfo_output`），
/// macOS 再改格式时能立刻发现。
fn lsappinfo_front_info() -> Option<String> {
    let asn = Command::new("lsappinfo").arg("front").output().ok()?;
    let asn = String::from_utf8_lossy(&asn.stdout).trim().to_string();
    if asn.is_empty() {
        return None;
    }

    let info = Command::new("lsappinfo")
        .args(["info", "-only", "bundleid,name", &asn])
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&info.stdout).to_string())
}

/// 解析 `lsappinfo info -only bundleid,name` 的输出。
///
/// macOS 27（26B131 实测）改了输出格式，同一个 App 有两种写法：
/// - 旧：`    "CFBundleIdentifier"="com.x"` + `    "LSDisplayName"="X"`
/// - 新：首行 `"X" ASN:0x0-…: (in front)` + 缩进 `    bundleID="com.x"`
///
/// 两套都要认。只认旧格式时两个字段全是 `None`，`FrontApp::same_as` 恒为 false，
/// 表现成「每次都提示已复制；焦点已变、从不合成 ⌘V」，跟权限无关。
fn parse_front_app(text: &str) -> Option<FrontApp> {
    let bundle_id = extract_quoted(text, "\"CFBundleIdentifier\"=\"")
        .or_else(|| extract_quoted(text, "bundleID=\""));
    let name = extract_quoted(text, "\"LSDisplayName\"=\"").or_else(|| first_display_name(text));
    if bundle_id.is_none() && name.is_none() {
        return None;
    }
    Some(FrontApp { bundle_id, name })
}

fn extract_quoted(text: &str, marker: &str) -> Option<String> {
    let start = text.find(marker)? + marker.len();
    let rest = &text[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// 新版首行：`"Google Chrome" ASN:0x0-0x123: (in front)` —— 取第一个引号串。
fn first_display_name(text: &str) -> Option<String> {
    let line = text.lines().next()?;
    let start = line.find('"')? + 1;
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

pub(crate) fn secure_input_enabled() -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe { IsSecureEventInputEnabled() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn accessibility_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe { AXIsProcessTrusted() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// 合成一次「按下 + 抬起」；`command` 为 true 时同时按住 Command。
///
/// 自动粘贴（⌘V）与结果卡片的手动按键（Return / ⌘A+Delete）共用这一条底层路径；
/// 非 macOS 返回 false，由调用方降级成错误码。
pub fn post_key(keycode: u16, command: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
        use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

        let Ok(source) = CGEventSource::new(CGEventSourceStateID::HIDSystemState) else {
            return false;
        };
        let Ok(down) = CGEvent::new_keyboard_event(source.clone(), keycode, true) else {
            return false;
        };
        if command {
            down.set_flags(CGEventFlags::CGEventFlagCommand);
        }
        down.post(CGEventTapLocation::HID);

        std::thread::sleep(Duration::from_millis(12));

        let Ok(up) = CGEvent::new_keyboard_event(source, keycode, false) else {
            return false;
        };
        if command {
            up.set_flags(CGEventFlags::CGEventFlagCommand);
        }
        up.post(CGEventTapLocation::HID);
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (keycode, command);
        false
    }
}

/// 只有"真的粘贴进了目标窗口"才清剪贴板。
pub fn clears_clipboard(outcome: &str) -> bool {
    outcome == "inserted"
}

fn paste_cmd_v() -> bool {
    post_key(9, true)
}

/// 把已经拿到的文本落到目标应用：写剪贴板 + 安全校验 + 可选 Cmd+V。
///
/// 本机转写与云端转写共用这一条路径，保证“云端失败回退本机”时不会出现两套插入逻辑。
pub fn insert_transcript(
    clipboard: &Arc<ClipboardManager>,
    text: &str,
    truncated: bool,
    expected_app: Option<&FrontApp>,
    allow_paste: bool,
) -> Result<MicInsertResult, MicFailure> {
    clipboard
        .write_text_and_record(text, "voice")
        .map_err(|error| MicFailure {
            code: "insert_failed",
            message: error,
        })?;

    // 声纹判定不是机主：只把文字放进剪贴板，绝不合成 ⌘V。
    if !allow_paste {
        return Ok(MicInsertResult {
            outcome: "copied",
            reason: Some("speaker_mismatch"),
            text: text.to_string(),
            truncated,
        });
    }

    let current_app = front_app();
    let same_app = expected_app
        .zip(current_app.as_ref())
        .map(|(expected, current)| expected.same_as(current))
        .unwrap_or(false);
    let secure = secure_input_enabled();
    let trusted = accessibility_trusted();

    let (outcome, reason) = if !same_app {
        ("copied", Some("target_mismatch"))
    } else if secure {
        ("copied", Some("secure_input"))
    } else if !trusted {
        ("copied", Some("accessibility_off"))
    } else if paste_cmd_v() {
        ("inserted", None)
    } else {
        ("copied", Some("paste_failed"))
    };

    eprintln!(
        "[mic] insert outcome={outcome} reason={} same_app={same_app} secure={secure} trusted={trusted}",
        reason.unwrap_or("ok")
    );

    // 真正粘贴进目标窗口之后，把系统剪贴板清掉；只复制没粘贴（密码框/焦点变了/
    // 辅助功能没开/粘贴失败）时保留，那是用户唯一能拿到文字的地方。
    if clears_clipboard(outcome) {
        // 目标应用是异步读剪贴板的，合成 Cmd+V 之后立刻清会和粘贴抢时序，
        // 表现就是"偶尔粘出空"。等 250ms 再清，粘贴早就读完了。
        let clipboard = clipboard.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            if let Err(error) = clipboard.clear_system_text() {
                eprintln!("[mic] clear clipboard failed: {error}");
            }
        });
    }

    Ok(MicInsertResult {
        outcome,
        reason,
        text: text.to_string(),
        truncated,
    })
}

#[tauri::command]
pub fn accessibility_info() -> AccessibilityInfo {
    let executable = std::env::current_exe().unwrap_or_default();
    let executable_path = executable.to_string_lossy().to_string();
    let app_name = executable
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "Sidekick".to_string());
    let is_dev = executable_path.contains("/target/debug/");

    AccessibilityInfo {
        trusted: accessibility_trusted(),
        app_name,
        executable_path,
        is_dev,
    }
}

#[tauri::command]
pub fn accessibility_open_settings() -> Result<(), String> {
    Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .status()
        .map_err(|error| format!("打开系统设置失败: {error}"))?;
    Ok(())
}

#[tauri::command]
pub fn accessibility_request() -> AccessibilityInfo {
    #[cfg(target_os = "macos")]
    {
        let _ = macos_accessibility_client::accessibility::application_is_trusted_with_prompt();
    }
    accessibility_info()
}

#[tauri::command]
pub fn accessibility_reveal_app() -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|error| format!("找不到当前程序: {error}"))?;
    Command::new("open")
        .arg("-R")
        .arg(&executable)
        .status()
        .map_err(|error| format!("打开 Finder 失败: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// macOS ≤26 的 `lsappinfo info -only bundleid,name` 输出。
    const LEGACY: &str = "\"Google Chrome\" ASN:0x0-0x123123: (in front) \n    \"CFBundleIdentifier\"=\"com.google.Chrome\"\n    \"LSDisplayName\"=\"Google Chrome\"\n";

    /// macOS 27.2.1（26B131）实测输出，字段名与排版都变了。
    const CURRENT: &str = "\"DeepSeek Harness\" ASN:0x0-0x88d88d: (in front) \n    bundleID=\"com.deepseek.dsh\"\n    bundle path=[ NULL ] \n    executable path=[ NULL ] \n !cgsConnection !signalled type=[ NULL ]  flavor=[ NULL ]  Version=[ NULL ]  Arch=!!none\n";

    #[test]
    fn parses_legacy_lsappinfo_output() {
        let app = parse_front_app(LEGACY).expect("旧格式要能解析");
        assert_eq!(app.bundle_id.as_deref(), Some("com.google.Chrome"));
        assert_eq!(app.name.as_deref(), Some("Google Chrome"));
    }

    #[test]
    fn parses_macos27_lsappinfo_output() {
        let app = parse_front_app(CURRENT).expect("macOS 27 格式要能解析");
        assert_eq!(app.bundle_id.as_deref(), Some("com.deepseek.dsh"));
        assert_eq!(app.name.as_deref(), Some("DeepSeek Harness"));
    }

    /// 同一个 App 在新旧两种输出格式下解析出来的 `FrontApp` 必须判等，
    /// 否则「按下快捷键」和「插入」跨越格式差异时会误判成「焦点已变」。
    #[test]
    fn same_app_across_output_formats() {
        // 同一个 Chrome，两种格式。
        let legacy = parse_front_app(LEGACY).expect("旧格式");
        let current = parse_front_app(
            "\"Google Chrome\" ASN:0x0-0x123123: (in front) \n    bundleID=\"com.google.Chrome\"\n    bundle path=[ NULL ] \n",
        )
        .expect("新格式");
        assert!(legacy.same_as(&current));
        assert!(current.same_as(&legacy));

        // 不同 App 不能因为格式相同就判等。
        let other = parse_front_app(CURRENT).expect("新格式");
        assert!(!legacy.same_as(&other));
        assert!(!other.same_as(&legacy));
    }

    #[test]
    fn different_apps_are_not_same() {
        let chrome = parse_front_app(LEGACY).expect("旧格式");
        let other = FrontApp {
            bundle_id: Some("com.apple.TextEdit".to_string()),
            name: Some("TextEdit".to_string()),
        };
        assert!(!chrome.same_as(&other));
        assert!(!other.same_as(&chrome));
    }

    /// 同 bundle id 但显示名不同（本地化/改了名）仍算同一个 App。
    #[test]
    fn bundle_id_wins_over_display_name() {
        let left = FrontApp {
            bundle_id: Some("com.google.Chrome".to_string()),
            name: Some("Chrome".to_string()),
        };
        let right = FrontApp {
            bundle_id: Some("com.google.Chrome".to_string()),
            name: Some("谷歌浏览器".to_string()),
        };
        assert!(left.same_as(&right));
    }

    #[test]
    fn empty_output_is_none_instead_of_empty_app() {
        assert!(parse_front_app("").is_none());
        assert!(parse_front_app("\n  \n").is_none());
    }

    /// 真机探针：跑一次真正的 `lsappinfo`，保证解析器跟当前系统对得上。
    /// 没有图形会话（CI/无头）时 `lsappinfo front` 为空，直接跳过。
    #[test]
    fn parses_real_lsappinfo_output() {
        let Some(text) = lsappinfo_front_info() else {
            return;
        };
        let app = parse_front_app(&text)
            .unwrap_or_else(|| panic!("真实 lsappinfo 输出解析不出任何字段: {text:?}"));
        assert!(
            app.name.is_some() || app.bundle_id.is_some(),
            "解析结果两个字段都空: {text:?}"
        );
    }

    #[test]
    fn clears_clipboard_only_after_real_paste() {
        // 粘贴真的落进去了，才清剪贴板。
        assert!(clears_clipboard("inserted"));
        // 只复制没粘贴的几种情况都要保留——那是用户唯一能拿到文字的入口。
        assert!(!clears_clipboard("copied"));
        assert!(!clears_clipboard("failed"));
        assert!(!clears_clipboard(""));
    }
}
