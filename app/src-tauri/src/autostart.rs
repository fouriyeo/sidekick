//! 开机自动启动（macOS 登录项，D160）。
//!
//! 走 LaunchAgent：写 `~/Library/LaunchAgents/dev.sidekick.app.plist`，登录时 launchd
//! 直接拉起 `.app/Contents/MacOS/Sidekick --hidden`。不用 AppleScript（会弹「控制
//! System Events」授权，还得在两条路径上各维护一份），也不引第三方插件（要加 npm 包
//! 与 capability，且拿不到「默认开启 + 自定义静默参数」的精细控制）。
//!
//! **默认开启**：打包版第一次启动就写入登录项；偏好落 `~/.sidekick/autostart.json`，
//! 用户在设置里关掉后写 `false`，之后不再自动补回。信任偏好而不是「文件在不在」，
//! 否则关掉的下次启动又被默认值打开。
//!
//! dev 模式（`target/debug/desktop`）一律不注册：那是没打包的裸二进制，登录时拉起来
//! 既没有正常的 bundle 身份、路径也会随 `cargo build` 变，只会留一个僵尸进程。
//!
//! `--hidden` 是登录项专用参数：`lib.rs` 见到它就不弹主窗口，直接以 Accessory
//! （只有菜单栏图标）常驻，延续 D88 的「关窗 = 隐藏」。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// LaunchAgent Label：与 `tauri.conf.json › identifier` 保持一致。
pub const LABEL: &str = "dev.sidekick.app";
/// 登录项专用参数：静默启动，不弹主窗口。
pub const HIDDEN_FLAG: &str = "--hidden";
/// 偏好文件名（落在 `~/.sidekick`，与其它桌面配置同目录）。
const PREFERENCE_FILE: &str = "autostart.json";

/// 设置页要的一份状态。
///
/// `enabled` 以登录项文件是否存在为准，不看偏好：偏好只回答「用户想不想」，
/// 设置页要回答「现在到底有没有」。两者不一致时向用户暴露真实情况（比如没权限写）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartState {
    /// 平台能力：目前只有 macOS 桌面端能注册登录项。
    pub supported: bool,
    /// 是否运行在打包后的 `.app` 里；dev 的裸二进制不注册。
    pub bundled: bool,
    /// 登录项当前是否存在。
    pub enabled: bool,
    /// 登录项文件路径（设置页给一句「写到哪」的说明）。
    pub path: String,
}

/// 当前状态（只读，不产生副作用）。
pub fn state() -> AutostartState {
    let path = plist_path();
    AutostartState {
        supported: cfg!(target_os = "macos"),
        bundled: is_bundled(),
        enabled: path.is_file(),
        path: path.display().to_string(),
    }
}

/// 启动时同步一次：把登录项校正到用户偏好（缺省 = 开）。
///
/// 顺带自愈：重装 DMG 换了位置后，旧 plist 里写死的可执行文件路径会被改写；
/// 内容没变则完全不碰文件（改 mtime 会让 launchd 反复重载）。
pub fn sync_on_launch() {
    if !cfg!(target_os = "macos") || !is_bundled() {
        return;
    }
    let desired = load_preference().unwrap_or(true);
    match apply(desired) {
        Ok(()) => eprintln!(
            "[autostart] 登录项 {}",
            if desired { "已启用" } else { "已关闭" }
        ),
        Err(error) => eprintln!("[autostart] 同步登录项失败: {error}"),
    }
}

/// macOS 桌面端的开机启动开关；改偏好 + 落/删登录项，返回落盘后的真实状态。
#[tauri::command]
pub fn autostart_status() -> AutostartState {
    state()
}

#[tauri::command]
pub fn autostart_set(enabled: bool) -> Result<AutostartState, String> {
    if !cfg!(target_os = "macos") {
        return Err("开机启动目前只支持 macOS 桌面端".to_string());
    }
    if !is_bundled() {
        return Err("开发模式（未打包）不能注册登录项，请用打包版验证".to_string());
    }

    save_preference(enabled)?;
    apply(enabled)?;

    // 只信结果：没有写权限时 plist 不会出现，别让开关显示成已打开。
    let next = state();
    if next.enabled != enabled {
        return Err(format!(
            "登录项没写成功，检查 {} 是否可写",
            Path::new(&next.path)
                .parent()
                .map(|parent| parent.display().to_string())
                .unwrap_or_else(|| "~/Library/LaunchAgents".to_string())
        ));
    }
    Ok(next)
}

// ── 登录项文件 ──────────────────────────────────────────────────────────

pub fn plist_path() -> PathBuf {
    home_dir()
        .join("Library/LaunchAgents")
        .join(format!("{LABEL}.plist"))
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// 是否在 `.app` 包里：dev 的可执行文件是 `target/debug/desktop`，没有 `.app` 段。
fn is_bundled() -> bool {
    std::env::current_exe()
        .map(|path| {
            path.to_string_lossy()
                .contains(".app/Contents/MacOS/")
        })
        .unwrap_or(false)
}

fn apply(enabled: bool) -> Result<(), String> {
    let path = plist_path();
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|error| format!("找不到自身可执行文件: {error}"))?;
        write_plist(&path, &exe).map_err(|error| format!("写登录项失败: {error}"))
    } else {
        remove_plist(&path).map_err(|error| format!("删登录项失败: {error}"))
    }
}

fn write_plist(path: &Path, exe: &Path) -> std::io::Result<()> {
    let contents = plist_contents(exe);
    if std::fs::read_to_string(path).is_ok_and(|current| current == contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension("plist.tmp");
    std::fs::write(&temp, contents)?;
    std::fs::rename(&temp, path)
}

fn remove_plist(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// LaunchAgent 内容：登录时跑自身可执行文件 + `--hidden`，只在 Aqua 会话里加载。
///
/// `LimitLoadToSessionType=Aqua` 保证 ssh / 单用户模式不会去拉一个 GUI App；
/// `ProcessType=Interactive` 让 launchd 别按低优先级节流（App 要立刻响应手机连接）。
fn plist_contents(exe: &Path) -> String {
    let exe = escape_xml(&exe.display().to_string());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{exe}</string>
		<string>{HIDDEN_FLAG}</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#
    )
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// ── 偏好 ────────────────────────────────────────────────────────────────

#[derive(Debug, Default, Deserialize, Serialize)]
struct Preference {
    #[serde(default)]
    enabled: bool,
}

fn preference_path() -> PathBuf {
    crate::app_paths::data_dir().join(PREFERENCE_FILE)
}

fn load_preference() -> Option<bool> {
    load_preference_at(&preference_path())
}

fn load_preference_at(path: &Path) -> Option<bool> {
    let text = std::fs::read_to_string(path).ok()?;
    let preference: Preference = serde_json::from_str(&text).ok()?;
    Some(preference.enabled)
}

fn save_preference(enabled: bool) -> Result<(), String> {
    save_preference_at(&preference_path(), enabled)
}

fn save_preference_at(path: &Path, enabled: bool) -> Result<(), String> {
    crate::app_paths::ensure_parent(path)
        .map_err(|error| format!("创建配置目录失败: {error}"))?;
    let bytes = serde_json::to_vec_pretty(&Preference { enabled })
        .map_err(|error| format!("序列化失败: {error}"))?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, bytes).map_err(|error| format!("保存失败: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&temp, path).map_err(|error| format!("保存失败: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQUENCE: AtomicU64 = AtomicU64::new(1);

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sidekick-autostart-{label}-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    #[test]
    fn plist_points_at_the_bundle_executable_and_stays_hidden() {
        let plist = plist_contents(Path::new("/Applications/Sidekick.app/Contents/MacOS/Sidekick"));

        assert!(plist.contains("<string>dev.sidekick.app</string>"));
        assert!(plist.contains("<string>/Applications/Sidekick.app/Contents/MacOS/Sidekick</string>"));
        // 静默启动靠这个参数，掉了就等于开机弹窗。
        assert!(plist.contains("<string>--hidden</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
        assert!(plist.contains("<string>Aqua</string>"));
    }

    #[test]
    fn plist_escapes_paths_that_break_xml() {
        let plist = plist_contents(Path::new("/tmp/a&b/Side kick.app/Contents/MacOS/Sidekick"));
        assert!(plist.contains("/tmp/a&amp;b/Side kick.app"));
        assert!(!plist.contains("a&b"));
    }

    #[test]
    fn write_then_remove_round_trips() {
        let dir = temp_dir("round-trip");
        let path = dir.join("LaunchAgents").join("dev.sidekick.app.plist");
        let exe = Path::new("/Applications/Sidekick.app/Contents/MacOS/Sidekick");

        write_plist(&path, exe).expect("写登录项");
        assert!(path.is_file());
        assert_eq!(
            std::fs::read_to_string(&path).expect("读回"),
            plist_contents(exe)
        );

        // 重复写：内容一致就不动文件（避免每次启动刷 mtime 让 launchd 重载）。
        write_plist(&path, exe).expect("再写一次");
        assert!(path.is_file());

        remove_plist(&path).expect("删登录项");
        assert!(!path.exists());
        // 已经没了再删一次也算成功（关两次开关不该报错）。
        remove_plist(&path).expect("重复删除");
    }

    #[test]
    fn preference_survives_round_trip() {
        let dir = temp_dir("preference");
        let path = dir.join("autostart.json");

        save_preference_at(&path, false).expect("保存偏好");
        assert_eq!(load_preference_at(&path), Some(false));

        save_preference_at(&path, true).expect("保存偏好");
        assert_eq!(load_preference_at(&path), Some(true));
        // 没文件 = 没表过态 = 走默认值（开）。
        assert_eq!(load_preference_at(&dir.join("missing.json")), None);
    }

    #[test]
    fn dev_build_reports_unsupported_but_never_lies_about_state() {
        // cargo test 跑的是 target/debug 里的裸二进制：不该被当成 .app。
        let current = state();
        assert!(!current.bundled);
        assert!(current.path.ends_with("Library/LaunchAgents/dev.sidekick.app.plist"));
    }
}
