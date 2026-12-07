//! 关于页的版本检查（双端）：查 GitHub 最新 Release，与本机版本比对，跳转下载。
//!
//! 决策见 docs/decisions.md：只做「检查 + 提示 + 跳转下载」，不做应用内安装与
//! Tauri updater（后者要求更新包签名 + 公证基建，当前未做）。
//! - `check_update`：GET releases/latest，tag 逐段数值比较；失败返回错误给前端重试。
//! - `open_external_url`：只放行 github.com 的 https 链接；桌面 `open`，Android
//!   走 `with_webview` + JNI `ACTION_VIEW`（与 haptics.rs 同一模式）。
//!
//! 版本号来源：`package-release.sh` 打包时把 tag 注入 tauri.conf.json（v2026.12.06
//! → 2026.12.6）；dev 构建保持 0.1.0，前端把它显示为「开发版」。

use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

const RELEASE_API: &str = "https://api.github.com/repos/fouriyeo/sidekick/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/fouriyeo/sidekick/releases";
const CLIENT_TIMEOUT: Duration = Duration::from_secs(10);

/// 检查结果；前端协议见 app/src/protocol/update.ts。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// 本机版本（semver 三段）。
    pub current: String,
    /// 最新 Release 的版本（tag 归一化后）。
    pub latest: String,
    pub has_update: bool,
    /// Release 说明原文（markdown）；前端截断展示。
    pub notes: String,
    /// Release 页面，asset 缺失时的兜底下载入口。
    pub page_url: String,
    pub apk_url: Option<String>,
    pub dmg_url: Option<String>,
    pub published_at: String,
}

/// tag / 版本串 → 三段数值；`v2026.12.06` 与 `2026.12.6` 等价。非法输入返回 None。
fn parse_version(value: &str) -> Option<[u64; 3]> {
    let trimmed = value.trim().trim_start_matches('v');
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    Some([
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
    ])
}

/// 按文件名取 asset 的下载直链。
fn asset_url(release: &Value, name: &str) -> Option<String> {
    release["assets"].as_array()?.iter().find_map(|asset| {
        if asset["name"].as_str() == Some(name) {
            asset["browser_download_url"].as_str().map(str::to_string)
        } else {
            None
        }
    })
}

/// 把 GitHub Release JSON 收成 UpdateInfo；纯函数，便于单测。
fn summarize(release: &Value, current: &str) -> Result<UpdateInfo, String> {
    let tag = release["tag_name"]
        .as_str()
        .ok_or("Release 缺少 tag_name")?;
    let latest = parse_version(tag).ok_or_else(|| format!("无法解析版本 tag：{tag}"))?;
    // 本机版本解析失败按 0.0.0 处理：任何正式 Release 都算新版。
    let current_parts = parse_version(current).unwrap_or([0, 0, 0]);
    Ok(UpdateInfo {
        current: current.to_string(),
        latest: latest.map(|n| n.to_string()).join("."),
        has_update: latest > current_parts,
        notes: release["body"].as_str().unwrap_or("").to_string(),
        page_url: release["html_url"]
            .as_str()
            .unwrap_or(RELEASES_PAGE)
            .to_string(),
        apk_url: asset_url(release, "Sidekick-Android.apk"),
        dmg_url: asset_url(release, "Sidekick-macOS.dmg"),
        published_at: release["published_at"].as_str().unwrap_or("").to_string(),
    })
}

/// rustls 0.23 需要显式 CryptoProvider；与 word/llm.rs 同款幂等安装。
fn ensure_crypto_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            ensure_crypto_provider();
            reqwest::Client::builder()
                .timeout(CLIENT_TIMEOUT)
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|error| format!("网络组件初始化失败：{error}"))
}

/// 查 GitHub 最新 Release 并与本机版本比对。网络失败返回错误，前端提示重试。
#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    let response = client()?
        .get(RELEASE_API)
        .header("User-Agent", "Sidekick-update-check")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "连接 GitHub 超时".to_string()
            } else {
                format!("无法连接 GitHub：{error}")
            }
        })?;
    if !response.status().is_success() {
        return Err(format!("GitHub 返回 {}", response.status().as_u16()));
    }
    let release: Value = response
        .json()
        .await
        .map_err(|error| format!("Release 数据解析失败：{error}"))?;
    summarize(&release, &current)
}

/// 打开系统浏览器下载新版；只放行 github.com 的 https 链接。
#[tauri::command]
pub fn open_external_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    let parsed = reqwest::Url::parse(&url).map_err(|_| "链接无效".to_string())?;
    if parsed.scheme() != "https" || parsed.host_str() != Some("github.com") {
        return Err("只允许打开 github.com 的 https 链接".to_string());
    }

    #[cfg(desktop)]
    {
        let _ = &app;
        std::process::Command::new("open")
            .arg(parsed.as_str())
            .spawn()
            .map_err(|error| format!("打开浏览器失败：{error}"))?;
        Ok(())
    }

    #[cfg(all(mobile, target_os = "android"))]
    {
        android_open(&app, parsed.as_str().to_string())
    }

    #[cfg(all(mobile, not(target_os = "android")))]
    {
        let _ = &app;
        Err("此平台暂不支持打开链接".to_string())
    }
}

/// Android：ACTION_VIEW intent 交给系统浏览器（haptics.rs 同款主线程 JNI 模式）。
#[cfg(all(mobile, target_os = "android"))]
fn android_open(app: &tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri::Manager;

    let window = app
        .get_webview_window("main")
        .or_else(|| app.webview_windows().into_values().next())
        .ok_or_else(|| "找不到主窗口".to_string())?;

    window
        .with_webview(move |webview| {
            webview.jni_handle().exec(move |env, activity, _webview| {
                let result = (|| -> jni::errors::Result<()> {
                    let uri_class = env.find_class("android/net/Uri")?;
                    let url_j = env.new_string(&url)?;
                    let uri = env
                        .call_static_method(
                            uri_class,
                            "parse",
                            "(Ljava/lang/String;)Landroid/net/Uri;",
                            &[jni::objects::JValue::Object(&url_j)],
                        )?
                        .l()?;
                    let intent_class = env.find_class("android/content/Intent")?;
                    let action = env.new_string("android.intent.action.VIEW")?;
                    let intent = env.new_object(
                        intent_class,
                        "(Ljava/lang/String;Landroid/net/Uri;)V",
                        &[
                            jni::objects::JValue::Object(&action),
                            jni::objects::JValue::Object(&uri),
                        ],
                    )?;
                    env.call_method(
                        activity,
                        "startActivity",
                        "(Landroid/content/Intent;)V",
                        &[jni::objects::JValue::Object(&intent)],
                    )?;
                    Ok(())
                })();
                if let Err(error) = result {
                    eprintln!("[update] 打开下载链接失败: {error}");
                }
            });
        })
        .map_err(|error| format!("打开链接失败：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_date_tags_without_leading_zeros() {
        assert_eq!(parse_version("v2026.12.06"), Some([2026, 12, 6]));
        assert_eq!(parse_version("2026.12.6"), Some([2026, 12, 6]));
        assert_eq!(parse_version("v0.1.0"), Some([0, 1, 0]));
    }

    #[test]
    fn rejects_malformed_versions() {
        assert_eq!(parse_version("v2026.12"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("abc"), None);
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("v2026..06"), None);
    }

    fn release(tag: &str) -> Value {
        json!({
            "tag_name": tag,
            "body": "## 更新\n- 修复若干问题",
            "html_url": "https://github.com/fouriyeo/sidekick/releases/tag/v2026.12.06",
            "published_at": "2026-12-06T08:00:00Z",
            "assets": [
                { "name": "Sidekick-Android.apk", "browser_download_url": "https://github.com/fouriyeo/sidekick/releases/download/v2026.12.06/Sidekick-Android.apk" },
                { "name": "Sidekick-macOS.dmg", "browser_download_url": "https://github.com/fouriyeo/sidekick/releases/download/v2026.12.06/Sidekick-macOS.dmg" }
            ]
        })
    }

    #[test]
    fn dev_build_sees_release_as_newer() {
        let info = summarize(&release("v2026.12.06"), "0.1.0").unwrap();
        assert!(info.has_update);
        assert_eq!(info.latest, "2026.12.6");
        assert!(info.apk_url.is_some());
        assert!(info.dmg_url.is_some());
    }

    #[test]
    fn same_tag_is_not_newer() {
        // 同日覆盖重发不换 tag：检查不出新版，这是「tag 是唯一版本号」的既有限制。
        let info = summarize(&release("v2026.12.06"), "2026.12.6").unwrap();
        assert!(!info.has_update);
    }

    #[test]
    fn older_release_is_not_newer() {
        let info = summarize(&release("v2026.12.05"), "2026.12.6").unwrap();
        assert!(!info.has_update);
    }

    #[test]
    fn missing_assets_fall_back_to_page_url() {
        let mut value = release("v2026.12.06");
        value["assets"] = json!([]);
        let info = summarize(&value, "0.1.0").unwrap();
        assert!(info.apk_url.is_none());
        assert!(info.dmg_url.is_none());
        assert!(info.page_url.starts_with("https://github.com/"));
    }

    #[test]
    fn bad_tag_is_an_error() {
        assert!(summarize(&release("nightly"), "0.1.0").is_err());
        assert!(summarize(&json!({}), "0.1.0").is_err());
    }
}