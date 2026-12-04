use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::app_paths;

/// 保留条数的默认值 / 上下限；`max_items` 由用户设置，存进 `clipboard.json`（D121）。
const DEFAULT_MAX_ITEMS: usize = 100;
const MIN_MAX_ITEMS: usize = 10;
const MAX_MAX_ITEMS: usize = 200;
const MAX_TEXT_CHARS: usize = 50_000;
const POLL_MS: u64 = 500;
const EVENT_CHANGED: &str = "clipboard-changed";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    pub text: String,
    pub kind: String,
    pub created_at: u64,
    pub last_used_at: u64,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardSnapshot {
    pub enabled: bool,
    pub items: Vec<ClipboardItem>,
    pub path: String,
    pub max_items: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ClipboardFile {
    version: u32,
    enabled: bool,
    /// 旧文件没有这个字段：`#[serde(default)]` 会回落到 `Default` 的 100。
    max_items: usize,
    items: Vec<ClipboardItem>,
}

impl Default for ClipboardFile {
    fn default() -> Self {
        Self {
            version: 1,
            enabled: true,
            max_items: DEFAULT_MAX_ITEMS,
            items: Vec::new(),
        }
    }
}

struct Inner {
    enabled: bool,
    items: Vec<ClipboardItem>,
    max_items: usize,
}

pub struct ClipboardManager {
    app: AppHandle,
    path: PathBuf,
    inner: Mutex<Inner>,
    skip_next: Mutex<Option<String>>,
    counter: AtomicU64,
}

impl ClipboardManager {
    pub fn new(app: AppHandle) -> Self {
        let path = app_paths::clipboard_file();
        let mut file = load_file(&path).unwrap_or_default();
        sort_items(&mut file.items);
        let max_items = clamp_max_items(file.max_items);
        trim_items(&mut file.items, max_items);

        Self {
            app,
            path,
            inner: Mutex::new(Inner {
                enabled: file.enabled,
                items: file.items,
                max_items,
            }),
            skip_next: Mutex::new(None),
            counter: AtomicU64::new(0),
        }
    }

    pub fn start(self: &Arc<Self>) {
        let manager = Arc::clone(self);
        thread::spawn(move || {
            let mut last_count = pasteboard_change_count();
            loop {
                thread::sleep(Duration::from_millis(POLL_MS));
                let count = pasteboard_change_count();
                if count == last_count {
                    continue;
                }
                last_count = count;

                let skipped = manager.skip_next.lock().unwrap().take();
                let Some(text) = read_pasteboard_text() else {
                    continue;
                };
                if skipped.as_deref() == Some(text.as_str()) {
                    continue;
                }
                manager.add_text(text);
            }
        });
    }

    pub fn snapshot(&self) -> ClipboardSnapshot {
        let inner = self.inner.lock().unwrap();
        self.snapshot_locked(&inner)
    }

    fn snapshot_locked(&self, inner: &Inner) -> ClipboardSnapshot {
        ClipboardSnapshot {
            enabled: inner.enabled,
            items: inner.items.clone(),
            path: self.path.to_string_lossy().to_string(),
            max_items: inner.max_items,
        }
    }

    pub fn write_text(&self, text: &str) -> Result<(), String> {
        *self.skip_next.lock().unwrap() = Some(text.to_string());
        let mut clipboard =
            arboard::Clipboard::new().map_err(|error| format!("剪贴板不可用: {error}"))?;
        if let Err(error) = clipboard.set_text(text) {
            *self.skip_next.lock().unwrap() = None;
            return Err(format!("写入剪贴板失败: {error}"));
        }
        Ok(())
    }

    /// 清空系统剪贴板，但**保留历史记录**。
    ///
    /// 用在语音已经自动粘贴进目标窗口之后：文字已经落到输入框，
    /// 没有理由让它继续留在系统剪贴板里（也不该占着下一次 ⌘V）。
    /// 写空串走 `write_text`，它会把空串塞进 `skip_next`，watcher 读到空内容直接跳过。
    pub fn clear_system_text(&self) -> Result<(), String> {
        self.write_text("")
    }

    /// 写入系统剪贴板（供自动粘贴），同时把这条文本按 `kind` 记入历史。
    ///
    /// `write_text` 会设置 `skip_next`，剪贴板 watcher 看到同一段文本会跳过，
    /// 所以这里显式入库：语音转写（`kind = "voice"`）也能在历史里回看/复用。
    /// 尊重「暂停记录」：`enabled = false` 时仍然写系统剪贴板，但不入历史。
    pub fn write_text_and_record(&self, text: &str, kind: &str) -> Result<(), String> {
        self.write_text(text)?;
        self.record_text(text.to_string(), kind);
        Ok(())
    }

    pub fn copy_item(&self, id: &str) -> Result<ClipboardSnapshot, String> {
        let text = {
            let inner = self.inner.lock().unwrap();
            inner
                .items
                .iter()
                .find(|item| item.id == id)
                .map(|item| item.text.clone())
                .ok_or_else(|| "这条剪贴板记录不存在".to_string())?
        };

        self.write_text(&text)?;

        let mut inner = self.inner.lock().unwrap();
        let now = now_ms();
        if let Some(item) = inner.items.iter_mut().find(|item| item.id == id) {
            item.last_used_at = now;
        }
        sort_items(&mut inner.items);
        let snapshot = self.persist_and_snapshot(&mut inner);
        let _ = self.app.emit(EVENT_CHANGED, snapshot.clone());
        Ok(snapshot)
    }

    pub fn toggle_pin(&self, id: &str) -> Result<ClipboardSnapshot, String> {
        let mut inner = self.inner.lock().unwrap();
        let item = inner
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| "这条剪贴板记录不存在".to_string())?;
        item.pinned = !item.pinned;
        sort_items(&mut inner.items);
        let snapshot = self.persist_and_snapshot(&mut inner);
        let _ = self.app.emit(EVENT_CHANGED, snapshot.clone());
        Ok(snapshot)
    }

    pub fn delete(&self, id: &str) -> Result<ClipboardSnapshot, String> {
        let mut inner = self.inner.lock().unwrap();
        inner.items.retain(|item| item.id != id);
        let snapshot = self.persist_and_snapshot(&mut inner);
        let _ = self.app.emit(EVENT_CHANGED, snapshot.clone());
        Ok(snapshot)
    }

    pub fn clear(&self) -> Result<ClipboardSnapshot, String> {
        let mut inner = self.inner.lock().unwrap();
        inner.items.clear();
        let snapshot = self.persist_and_snapshot(&mut inner);
        let _ = self.app.emit(EVENT_CHANGED, snapshot.clone());
        Ok(snapshot)
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<ClipboardSnapshot, String> {
        let mut inner = self.inner.lock().unwrap();
        inner.enabled = enabled;
        let snapshot = self.persist_and_snapshot(&mut inner);
        let _ = self.app.emit(EVENT_CHANGED, snapshot.clone());
        Ok(snapshot)
    }

    /// 改「最多保留 N 条」：夹到 [`MIN_MAX_ITEMS`, `MAX_MAX_ITEMS`] 后**立即裁剪**现有的历史
    /// （置顶优先保留，其余按 `last_used_at` 从新到旧），再落盘并广播。
    pub fn set_max_items(&self, max_items: usize) -> Result<ClipboardSnapshot, String> {
        let mut inner = self.inner.lock().unwrap();
        let value = clamp_max_items(max_items);
        inner.max_items = value;
        trim_items(&mut inner.items, value);
        let snapshot = self.persist_and_snapshot(&mut inner);
        let _ = self.app.emit(EVENT_CHANGED, snapshot.clone());
        Ok(snapshot)
    }

    fn add_text(&self, text: String) {
        let kind = item_kind(text.trim()).to_string();
        self.record_text(text, &kind);
    }

    /// 入库 + 持久化 + 广播。`enabled = false`（暂停记录）时直接跳过。
    fn record_text(&self, text: String, kind: &str) {
        let mut inner = self.inner.lock().unwrap();
        if !inner.enabled {
            return;
        }

        let now = now_ms();
        let max_items = inner.max_items;
        let id = format!("{now}-{}", self.counter.fetch_add(1, Ordering::Relaxed));
        if !record_item(&mut inner.items, &text, kind, &id, now, max_items) {
            return;
        }
        let snapshot = self.persist_and_snapshot(&mut inner);
        let _ = self.app.emit(EVENT_CHANGED, snapshot);
    }

    fn persist_and_snapshot(&self, inner: &mut Inner) -> ClipboardSnapshot {
        if let Err(error) = save_file(&self.path, inner) {
            eprintln!("[clipboard] save failed: {error}");
        }
        self.snapshot_locked(inner)
    }
}

fn item_kind(text: &str) -> &'static str {
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    {
        "url"
    } else {
        "text"
    }
}

/// 把一条文本按指定 `kind` 入库，返回是否真的写入。
///
/// 纯函数（不碰文件 / 剪贴板 / 事件），便于单测。语义：
/// - 空白或超长文本不入库；
/// - 与已有记录文本相同时先移除旧记录，并保留旧记录的 `pinned`；
/// - 新记录的 `last_used_at` 刷新为 `now`；
/// - 重新排序（置顶优先 → `last_used_at` 倒序）后裁剪到 `max_items`。
fn record_item(
    items: &mut Vec<ClipboardItem>,
    text: &str,
    kind: &str,
    id: &str,
    now: u64,
    max_items: usize,
) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_TEXT_CHARS {
        return false;
    }

    let existing_pinned = items
        .iter()
        .find(|item| item.text == text)
        .map(|item| item.pinned)
        .unwrap_or(false);
    items.retain(|item| item.text != text);

    items.push(ClipboardItem {
        id: id.to_string(),
        text: text.to_string(),
        kind: kind.to_string(),
        created_at: now,
        last_used_at: now,
        pinned: existing_pinned,
    });
    sort_items(items);
    trim_items(items, clamp_max_items(max_items));
    true
}

fn sort_items(items: &mut [ClipboardItem]) {
    items.sort_by(|left, right| {
        right
            .pinned
            .cmp(&left.pinned)
            .then(right.last_used_at.cmp(&left.last_used_at))
    });
}

/// 用户可配范围：太小会「刚复制就被挤掉」，太大文件会胖；两端都夹住。
fn clamp_max_items(value: usize) -> usize {
    value.clamp(MIN_MAX_ITEMS, MAX_MAX_ITEMS)
}

/// 排序后从尾部淘汰（置顶在前、其次是新记录），所以先删最旧的未置顶项。
fn trim_items(items: &mut Vec<ClipboardItem>, max_items: usize) {
    let limit = clamp_max_items(max_items);
    while items.len() > limit {
        items.pop();
    }
}

pub fn should_skip_type(kind: &str) -> bool {
    let lower = kind.to_ascii_lowercase();
    lower.starts_with("org.nspasteboard.")
        || lower.contains("concealed")
        || lower.contains("transient")
        || lower.contains("autogenerated")
        || lower.starts_with("com.agilebits.")
        || lower.starts_with("com.1password.")
        || lower.starts_with("com.bitwarden.")
        || lower.starts_with("com.lastpass.")
}

#[cfg(target_os = "macos")]
fn pasteboard_change_count() -> i64 {
    use objc2_app_kit::NSPasteboard;
    NSPasteboard::generalPasteboard().changeCount() as i64
}

#[cfg(target_os = "macos")]
fn read_pasteboard_text() -> Option<String> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};

    let pasteboard = NSPasteboard::generalPasteboard();
    let types = pasteboard.types()?;
    if types.iter().any(|kind| should_skip_type(&kind.to_string())) {
        return None;
    }

    let plain_text_type = unsafe { NSPasteboardTypeString };
    let value = pasteboard.stringForType(plain_text_type)?;
    let text = value.to_string();
    if text.is_empty() { None } else { Some(text) }
}

#[cfg(not(target_os = "macos"))]
fn pasteboard_change_count() -> i64 {
    0
}

#[cfg(not(target_os = "macos"))]
fn read_pasteboard_text() -> Option<String> {
    None
}

fn load_file(path: &Path) -> Option<ClipboardFile> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_file(path: &Path, inner: &Inner) -> Result<(), String> {
    app_paths::ensure_parent(path).map_err(|error| format!("创建目录失败: {error}"))?;
    let payload = ClipboardFile {
        version: 1,
        enabled: inner.enabled,
        max_items: inner.max_items,
        items: inner.items.clone(),
    };
    let bytes = serde_json::to_vec(&payload).map_err(|error| format!("序列化失败: {error}"))?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, bytes).map_err(|error| format!("写入失败: {error}"))?;
    set_private_permissions(&temp);
    fs::rename(&temp, path).map_err(|error| format!("保存失败: {error}"))
}

#[cfg(unix)]
fn set_private_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_private_permissions(_path: &Path) {}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn clipboard_list(manager: State<'_, Arc<ClipboardManager>>) -> ClipboardSnapshot {
    manager.snapshot()
}

#[tauri::command]
pub fn clipboard_status(manager: State<'_, Arc<ClipboardManager>>) -> ClipboardSnapshot {
    manager.snapshot()
}

#[tauri::command]
pub fn clipboard_copy(
    manager: State<'_, Arc<ClipboardManager>>,
    id: String,
) -> Result<ClipboardSnapshot, String> {
    manager.copy_item(&id)
}

#[tauri::command]
pub fn clipboard_toggle_pin(
    manager: State<'_, Arc<ClipboardManager>>,
    id: String,
) -> Result<ClipboardSnapshot, String> {
    manager.toggle_pin(&id)
}

#[tauri::command]
pub fn clipboard_delete(
    manager: State<'_, Arc<ClipboardManager>>,
    id: String,
) -> Result<ClipboardSnapshot, String> {
    manager.delete(&id)
}

#[tauri::command]
pub fn clipboard_clear(
    manager: State<'_, Arc<ClipboardManager>>,
) -> Result<ClipboardSnapshot, String> {
    manager.clear()
}

#[tauri::command]
pub fn clipboard_set_enabled(
    manager: State<'_, Arc<ClipboardManager>>,
    enabled: bool,
) -> Result<ClipboardSnapshot, String> {
    manager.set_enabled(enabled)
}

#[tauri::command]
pub fn clipboard_set_max_items(
    manager: State<'_, Arc<ClipboardManager>>,
    max_items: usize,
) -> Result<ClipboardSnapshot, String> {
    manager.set_max_items(max_items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, text: &str, pinned: bool, last_used_at: u64) -> ClipboardItem {
        ClipboardItem {
            id: id.to_string(),
            text: text.to_string(),
            kind: item_kind(text).to_string(),
            created_at: last_used_at,
            last_used_at,
            pinned,
        }
    }

    #[test]
    fn filters_pasteboard_markers() {
        assert!(should_skip_type("org.nspasteboard.ConcealedType"));
        assert!(should_skip_type("org.nspasteboard.TransientType"));
        assert!(should_skip_type("org.nspasteboard.AutoGeneratedType"));
        assert!(should_skip_type("com.agilebits.onepassword"));
        assert!(!should_skip_type("public.utf8-plain-text"));
        assert!(!should_skip_type("public.html"));
    }

    #[test]
    fn sorts_pinned_first() {
        let mut items = vec![
            item("a", "a", false, 10),
            item("b", "b", true, 5),
            item("c", "c", false, 20),
        ];
        sort_items(&mut items);
        assert_eq!(
            items
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "c", "a"]
        );
    }

    #[test]
    fn trims_to_max_items() {
        let mut items: Vec<ClipboardItem> = (0..DEFAULT_MAX_ITEMS + 5)
            .map(|index| item(&index.to_string(), "x", false, index as u64))
            .collect();
        sort_items(&mut items);
        trim_items(&mut items, DEFAULT_MAX_ITEMS);
        assert_eq!(items.len(), DEFAULT_MAX_ITEMS);
    }

    #[test]
    fn clamps_max_items_to_range() {
        assert_eq!(clamp_max_items(0), MIN_MAX_ITEMS);
        assert_eq!(clamp_max_items(9), MIN_MAX_ITEMS);
        assert_eq!(clamp_max_items(10), 10);
        assert_eq!(clamp_max_items(100), 100);
        assert_eq!(clamp_max_items(MAX_MAX_ITEMS), MAX_MAX_ITEMS);
        assert_eq!(clamp_max_items(500), MAX_MAX_ITEMS);
    }

    #[test]
    fn shrinking_max_items_drops_oldest_unpinned_first() {
        // 30 条：最旧那条置顶。缩到 10 条时置顶的必须留下，先淘汰最旧的未置顶项。
        let mut items: Vec<ClipboardItem> = (0..30)
            .map(|index| item(&format!("old-{index}"), "x", false, index as u64))
            .collect();
        items[0].pinned = true;
        items[0].last_used_at = 0;
        sort_items(&mut items);

        trim_items(&mut items, 10);

        assert_eq!(items.len(), 10);
        assert!(items.iter().any(|item| item.id == "old-0" && item.pinned));
        // 未置顶里最旧的几条被淘汰，最新的 9 条留下。
        assert!(!items.iter().any(|item| item.id == "old-1"));
        assert!(!items.iter().any(|item| item.id == "old-20"));
        assert!(items.iter().any(|item| item.id == "old-29"));
    }

    #[test]
    fn files_roundtrip_max_items_and_legacy_file_defaults_to_100() {
        let dir = std::env::temp_dir().join(format!(
            "sidekick-clipboard-test-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let path = dir.join("clipboard.json");

        // 写：max_items = 40 必须落盘。
        let inner = Inner {
            enabled: true,
            items: vec![item("a", "a", false, 1)],
            max_items: 40,
        };
        save_file(&path, &inner).unwrap();
        let loaded = load_file(&path).unwrap();
        assert_eq!(loaded.max_items, 40);
        assert_eq!(loaded.items.len(), 1);

        // 读旧文件（没有 maxItems 字段）→ 默认 100，不能炸。
        fs::write(&path, br#"{"version":1,"enabled":true,"items":[]}"#).unwrap();
        let legacy = load_file(&path).unwrap();
        assert_eq!(legacy.max_items, DEFAULT_MAX_ITEMS);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_urls() {
        assert_eq!(item_kind("https://example.com"), "url");
        assert_eq!(item_kind("hello"), "text");
    }

    #[test]
    fn record_item_keeps_voice_kind() {
        let mut items = Vec::new();
        assert!(record_item(
            &mut items,
            "帮我总结一下会议要点",
            "voice",
            "v1",
            100,
            DEFAULT_MAX_ITEMS
        ));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, "voice");
        assert_eq!(items[0].last_used_at, 100);
    }

    #[test]
    fn record_item_dedupes_and_preserves_pin() {
        // 同文本再次出现：旧记录被替换，但置顶状态保留，last_used_at 刷新。
        let mut items = vec![item("old", "hello", true, 10)];
        assert!(record_item(
            &mut items,
            "hello",
            "text",
            "new",
            50,
            DEFAULT_MAX_ITEMS
        ));

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "new");
        assert_eq!(items[0].text, "hello");
        assert_eq!(items[0].last_used_at, 50);
        assert!(items[0].pinned);
    }

    #[test]
    fn record_item_trims_to_max_items_keeping_pinned() {
        let mut items: Vec<ClipboardItem> = (0..DEFAULT_MAX_ITEMS)
            .map(|index| {
                item(
                    &format!("old-{index}"),
                    &format!("text-{index}"),
                    false,
                    index as u64,
                )
            })
            .collect();
        // 最旧的未置顶项本该被淘汰；把它置顶后必须留下。
        items[0].pinned = true;
        items[0].last_used_at = 0;
        sort_items(&mut items);

        assert!(record_item(
            &mut items,
            "最新一条",
            "voice",
            "newest",
            999,
            DEFAULT_MAX_ITEMS
        ));

        assert_eq!(items.len(), DEFAULT_MAX_ITEMS);
        assert!(items.iter().any(|item| item.id == "old-0" && item.pinned));
        assert!(
            items
                .iter()
                .any(|item| item.id == "newest" && item.kind == "voice")
        );
        // 被淘汰的是最旧的未置顶项。
        assert!(!items.iter().any(|item| item.id == "old-1"));
    }

    #[test]
    fn record_item_respects_custom_max_items() {
        let mut items: Vec<ClipboardItem> = (0..10)
            .map(|index| item(&format!("old-{index}"), "x", false, index as u64))
            .collect();
        sort_items(&mut items);

        assert!(record_item(&mut items, "新的一条", "text", "newest", 99, 10));

        // 上限 10：加一条就得淘汰最旧的一条。
        assert_eq!(items.len(), 10);
        assert!(items.iter().any(|item| item.id == "newest"));
        assert!(!items.iter().any(|item| item.id == "old-0"));
    }

    #[test]
    fn record_item_rejects_blank_and_oversized_text() {
        let mut items = Vec::new();
        assert!(!record_item(
            &mut items,
            "   ",
            "voice",
            "blank",
            1,
            DEFAULT_MAX_ITEMS
        ));
        assert!(items.is_empty());

        let oversized = "x".repeat(MAX_TEXT_CHARS + 1);
        assert!(!record_item(
            &mut items,
            &oversized,
            "text",
            "big",
            2,
            DEFAULT_MAX_ITEMS
        ));
        assert!(items.is_empty());
    }
}
