//! 桌面端日记导出（D168）：把「说一段」镜像音频与手机连续记录导出到电脑文件夹。
//!
//! - 说一段/原声：桌面已有镜像音频，直接复制；
//! - 连续记录：音频只在手机，经已连接的局域网 WS 按天拉取（`diary.export.*`）。
//!   导出目录固定为 `~/.sidekick/exports/<YYYY-MM-DD>/`，一次导出可重复执行并覆盖同名文件。

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use chrono::{Datelike, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::State;
use tokio::sync::mpsc;

use crate::memo::db::MemoRow;
use crate::memo::desktop::MemoHub;

const MANIFEST_TIMEOUT: Duration = Duration::from_millis(2500);
const STREAM_TIMEOUT: Duration = Duration::from_secs(60);
const PHONE_CHUNK_MAX: usize = 64 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiaryExportFile {
    pub kind: String,
    pub id: String,
    pub file_name: String,
    pub path: String,
    pub bytes: i64,
    pub started_at: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiaryPhoneExport {
    /// ok | empty | notConnected | timeout | error
    pub status: String,
    pub count: usize,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiaryExportReport {
    pub day: String,
    pub dir: String,
    pub files: Vec<DiaryExportFile>,
    pub phone: DiaryPhoneExport,
    pub warnings: Vec<String>,
}

/// 桌面端导出中转：定向发送 `diary.export.request`，按 requestId 收集手机回包。
pub struct DiaryExportHub {
    senders: Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<String>>>>,
    pending: Mutex<HashMap<String, mpsc::UnboundedSender<Value>>>,
}

impl DiaryExportHub {
    pub fn new(senders: Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<String>>>>) -> Self {
        Self { senders, pending: Mutex::new(HashMap::new()) }
    }

    pub fn handle_text(&self, _client_id: u64, text: &str) {
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        if !kind.starts_with("diary.export.") {
            return;
        }
        let Some(request_id) = value.get("requestId").and_then(Value::as_str) else {
            return;
        };
        let tx = self.pending.lock().ok().and_then(|map| map.get(request_id).cloned());
        if let Some(tx) = tx {
            let _ = tx.send(value);
        }
    }

    fn begin_request(&self, request_id: &str) -> mpsc::UnboundedReceiver<Value> {
        let (tx, rx) = mpsc::unbounded_channel();
        if let Ok(mut pending) = self.pending.lock() {
            pending.insert(request_id.to_string(), tx);
        }
        rx
    }

    fn finish_request(&self, request_id: &str) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(request_id);
        }
    }

    /// 广播给所有已连接客户端（手机 + 桌面 WebView 自身）：只有手机内置 Rust 会
    /// 应答 `diary.export.*`，其余客户端忽略；这样不依赖本地/手机 client_id 顺序。
    fn broadcast(&self, payload: &Value) -> bool {
        let Ok(senders) = self.senders.lock() else {
            return false;
        };
        let text = payload.to_string();
        let mut sent = false;
        for tx in senders.values() {
            sent |= tx.send(text.clone()).is_ok();
        }
        sent
    }

    /// 供 QA 自检使用：当前是否有已连接的手机 WS 客户端。
    pub fn has_clients(&self) -> bool {
        self.senders.lock().map(|senders| !senders.is_empty()).unwrap_or(false)
    }
}

fn parse_day(day: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d").map_err(|_| "日期格式应为 YYYY-MM-DD".into())
}

fn day_bounds_ms(day: &str) -> Result<(i64, i64), String> {
    let date = parse_day(day)?;
    let next = date.succ_opt().ok_or_else(|| "日期超出范围".to_string())?;
    let start = Local
        .with_ymd_and_hms(date.year(), date.month(), date.day(), 0, 0, 0)
        .single()
        .ok_or_else(|| "无法解析本地时区的日期".to_string())?;
    let end = Local
        .with_ymd_and_hms(next.year(), next.month(), next.day(), 0, 0, 0)
        .single()
        .ok_or_else(|| "无法解析本地时区的日期".to_string())?;
    Ok((start.timestamp_millis(), end.timestamp_millis()))
}

fn day_of_ms(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string())
}

fn clock_hms(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|date| date.format("%H%M%S").to_string())
        .unwrap_or_else(|| "000000".into())
}

fn exports_root() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".sidekick")
        .join("exports")
}

fn export_dir(day: &str) -> PathBuf {
    exports_root().join(day)
}

/// 文件名片段：去掉路径分隔/控制字符，空白折叠成 `_`，最長 32 字；不能为空。
pub fn sanitize_name(input: &str) -> String {
    let mut out = String::new();
    for ch in input.trim().chars() {
        if out.chars().count() >= 32 {
            break;
        }
        let forbidden = matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '.')
            || ch.is_control();
        out.push(if forbidden || ch.is_whitespace() { '_' } else { ch });
    }
    let trimmed = out.trim_matches('_').trim_matches('.').to_string();
    if trimmed.is_empty() { "未命名".into() } else { trimmed }
}

fn safe_item_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn short_id(id: &str) -> String {
    let out: String = id.chars().filter(|ch| ch.is_ascii_alphanumeric()).take(8).collect();
    if out.is_empty() { "rec".into() } else { out }
}

fn is_hifi_row(row: &MemoRow) -> bool {
    row.title.starts_with("原声") || row.ai_status.as_deref() == Some("hifi")
}

fn voice_file_name(row: &MemoRow) -> String {
    let label = if is_hifi_row(row) { "原声" } else { "说一段" };
    let title = sanitize_name(if row.title.trim().is_empty() { "未命名" } else { &row.title });
    let ext = row
        .audio_path
        .as_deref()
        .and_then(|path| Path::new(path).extension().and_then(|item| item.to_str()))
        .filter(|item| !item.is_empty())
        .unwrap_or("wav");
    format!("{}_{}_{}_{}.{}", clock_hms(row.created_at), label, title, short_id(&row.id), ext)
}

fn ambient_file_name(started_at: i64, chunk_id: &str) -> String {
    format!("{}_连续记录_{}.wav", clock_hms(started_at), sanitize_name(chunk_id))
}

fn copy_voice_row(row: &MemoRow, dir: &Path) -> Result<DiaryExportFile, String> {
    let src = row.audio_path.as_deref().ok_or_else(|| "这条记录没有音频".to_string())?;
    let src = Path::new(src);
    let metadata = fs::metadata(src).map_err(|error| format!("读取音频失败：{error}"))?;
    if metadata.len() == 0 {
        return Err("音频文件为空".into());
    }
    let file_name = voice_file_name(row);
    let dst = dir.join(&file_name);
    fs::copy(src, &dst).map_err(|error| format!("复制音频失败：{error}"))?;
    Ok(DiaryExportFile {
        kind: "voice".into(),
        id: row.id.clone(),
        file_name,
        path: dst.to_string_lossy().to_string(),
        bytes: metadata.len() as i64,
        started_at: row.created_at,
    })
}

fn export_voice_for_day(
    hub: &MemoHub,
    from_ms: i64,
    to_ms: i64,
    dir: &Path,
) -> (Vec<DiaryExportFile>, Vec<String>) {
    let mut files = Vec::new();
    let mut warnings = Vec::new();
    let summaries = match hub.db.list() {
        Ok(list) => list,
        Err(error) => {
            warnings.push(format!("读取说一段记录失败：{error}"));
            return (files, warnings);
        }
    };
    for summary in summaries
        .into_iter()
        .filter(|item| item.created_at >= from_ms && item.created_at < to_ms)
    {
        let row = match hub.db.get(&summary.id) {
            Ok(Some(row)) => row,
            Ok(None) => continue,
            Err(error) => {
                warnings.push(format!("读取「{}」失败：{error}", summary.title));
                continue;
            }
        };
        if row.deleted_at.is_some() || row.audio_path.is_none() {
            continue;
        }
        match copy_voice_row(&row, dir) {
            Ok(file) => files.push(file),
            Err(error) => {
                let title = if summary.title.trim().is_empty() { "未命名" } else { &summary.title };
                warnings.push(format!("「{title}」没有导出：{error}"));
            }
        }
    }
    (files, warnings)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestItem {
    id: String,
    started_at: i64,
    bytes: u64,
}

async fn next_event(
    rx: &mut mpsc::UnboundedReceiver<Value>,
    deadline: Instant,
) -> Result<Value, String> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err("timeout".into());
    }
    match tokio::time::timeout(remaining, rx.recv()).await {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err("response_channel_closed".into()),
        Err(_) => Err("timeout".into()),
    }
}

async fn pull_phone_inner(
    rx: &mut mpsc::UnboundedReceiver<Value>,
    items: &[ManifestItem],
    dir: &Path,
) -> Result<Vec<DiaryExportFile>, String> {
    let mut files = Vec::new();
    let deadline = Instant::now() + STREAM_TIMEOUT;
    for item in items {
        if !safe_item_id(&item.id) {
            return Err("手机返回了无效的分片标识".into());
        }
        if item.bytes > PHONE_CHUNK_MAX as u64 * 2048 {
            return Err("手机返回的音频过大，已停止导出".into());
        }
        let temp = dir.join(format!(".{}.part", item.id));
        let mut file = File::create(&temp).map_err(|error| format!("创建导出文件失败：{error}"))?;
        let mut written: u64 = 0;
        loop {
            let event = match next_event(rx, deadline).await {
                Ok(event) => event,
                Err(error) => {
                    let _ = fs::remove_file(&temp);
                    return Err(error);
                }
            };
            let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
            match kind {
                "diary.export.chunk" => {
                    let item_id = event.get("itemId").and_then(Value::as_str).unwrap_or("");
                    if item_id != item.id {
                        let _ = fs::remove_file(&temp);
                        return Err("手机导出分片顺序不一致".into());
                    }
                    let offset = event.get("offset").and_then(Value::as_u64).unwrap_or(u64::MAX);
                    if offset != written {
                        let _ = fs::remove_file(&temp);
                        return Err("手机导出偏移不连续".into());
                    }
                    let Some(data) = event.get("data").and_then(Value::as_str) else {
                        let _ = fs::remove_file(&temp);
                        return Err("手机导出分块缺少数据".into());
                    };
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(data)
                        .map_err(|_| "手机导出的音频分块编码无效".to_string())?;
                    if bytes.is_empty() || bytes.len() > PHONE_CHUNK_MAX {
                        let _ = fs::remove_file(&temp);
                        return Err("手机导出的音频分块大小无效".into());
                    }
                    written += bytes.len() as u64;
                    if written > item.bytes {
                        let _ = fs::remove_file(&temp);
                        return Err("手机导出字节数与清单不一致".into());
                    }
                    if let Err(error) = file.write_all(&bytes) {
                        let _ = fs::remove_file(&temp);
                        return Err(format!("写入导出文件失败：{error}"));
                    }
                }
                "diary.export.item.end" => {
                    let item_id = event.get("itemId").and_then(Value::as_str).unwrap_or("");
                    if item_id != item.id {
                        let _ = fs::remove_file(&temp);
                        return Err("手机导出结束分片不匹配".into());
                    }
                    if written != item.bytes {
                        let _ = fs::remove_file(&temp);
                        return Err("手机导出的音频长度与清单不一致".into());
                    }
                    file.flush().map_err(|error| format!("刷新导出文件失败：{error}"))?;
                    drop(file);
                    let file_name = ambient_file_name(item.started_at, &item.id);
                    let dst = dir.join(&file_name);
                    fs::rename(&temp, &dst)
                        .map_err(|error| format!("保存导出文件失败：{error}"))?;
                    files.push(DiaryExportFile {
                        kind: "ambient".into(),
                        id: item.id.clone(),
                        file_name,
                        path: dst.to_string_lossy().to_string(),
                        bytes: written as i64,
                        started_at: item.started_at,
                    });
                    break;
                }
                "diary.export.error" => {
                    let _ = fs::remove_file(&temp);
                    let message = event
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("手机导出失败");
                    return Err(message.to_string());
                }
                "diary.export.manifest" => continue,
                _ => continue,
            }
        }
    }
    // 收尾：等 done；若失败就报错（已经写好的文件不回滚，UI 会显示错误）。
    loop {
        let event = next_event(rx, deadline).await?;
        let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "diary.export.done" => return Ok(files),
            "diary.export.error" => {
                let message = event
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("手机导出失败");
                return Err(message.to_string());
            }
            _ => continue,
        }
    }
}

async fn pull_phone_day(
    hub: &DiaryExportHub,
    request_id: &str,
    day: &str,
    from_ms: i64,
    to_ms: i64,
    dir: &Path,
) -> Result<Vec<DiaryExportFile>, String> {
    let mut rx = hub.begin_request(request_id);
    let sent = hub.broadcast(&json!({
        "v": 1,
        "type": "diary.export.request",
        "requestId": request_id,
        "day": day,
        "fromMs": from_ms,
        "toMs": to_ms,
    }));
    if !sent {
        hub.finish_request(request_id);
        return Err("not_connected".into());
    }
    let result = async {
        let first = match next_event(&mut rx, Instant::now() + MANIFEST_TIMEOUT).await {
            Ok(value) => value,
            Err(error) if error == "timeout" => {
                return Err("手机没有响应导出请求：请确认手机端已更新并保持连接".into());
            }
            Err(_) => return Err("手机连接已断开".into()),
        };
        let kind = first.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "diary.export.error" {
            let message =
                first.get("error").and_then(Value::as_str).unwrap_or("手机导出失败");
            return Err(message.to_string());
        }
        if kind != "diary.export.manifest" {
            return Err("手机导出响应格式不对".into());
        }
        let items: Vec<ManifestItem> = first
            .get("items")
            .cloned()
            .and_then(|value| serde_json::from_value::<Vec<ManifestItem>>(value).ok())
            .unwrap_or_default();
        pull_phone_inner(&mut rx, &items, dir).await
    }
    .await;
    hub.finish_request(request_id);
    result
}

/// 导出一天：桌面命令与 `SIDEKICK_QA_EXPORT_DAY` 自检共用。
pub async fn export_day_impl(
    memo: Arc<MemoHub>,
    hub: Arc<DiaryExportHub>,
    day: String,
) -> Result<DiaryExportReport, String> {
    let (from_ms, to_ms) = day_bounds_ms(&day)?;
    let day = day.trim().to_string();
    let dir = export_dir(&day);
    fs::create_dir_all(&dir).map_err(|error| format!("创建导出文件夹失败：{error}"))?;
    let dir_for_voice = dir.clone();
    let (voice_files, warnings) = tauri::async_runtime::spawn_blocking(move || {
        export_voice_for_day(&memo, from_ms, to_ms, &dir_for_voice)
    })
    .await
    .map_err(|error| format!("导出任务失败：{error}"))?;

    let request_id = uuid::Uuid::new_v4().to_string();
    let phone_result =
        pull_phone_day(&hub, &request_id, &day, from_ms, to_ms, &dir).await;
    let mut all_files = voice_files;
    let phone = match phone_result {
        Ok(ambient) => {
            let count = ambient.len();
            all_files.extend(ambient);
            let status = if count == 0 { "empty" } else { "ok" };
            DiaryPhoneExport { status: status.into(), count, error: None }
        }
        Err(error) => {
            let (status, message) = if error == "not_connected" {
                (
                    "notConnected",
                    "手机未连接，连续记录这次没导出。请让手机连上同一 Wi-Fi 并打开 Sidekick 后再试。",
                )
            } else if error == "timeout" {
                (
                    "timeout",
                    "手机导出超时，连续记录没有完整导出。请确认手机端保持连接后再试。",
                )
            } else {
                ("error", error.as_str())
            };
            DiaryPhoneExport {
                status: status.into(),
                count: 0,
                error: Some(message.to_string()),
            }
        }
    };
    Ok(DiaryExportReport {
        day,
        dir: dir.to_string_lossy().to_string(),
        files: all_files,
        phone,
        warnings,
    })
}

#[tauri::command]
pub async fn diary_export_day(
    day: String,
    memo: State<'_, Arc<MemoHub>>,
    hub: State<'_, Arc<DiaryExportHub>>,
) -> Result<DiaryExportReport, String> {
    export_day_impl(memo.inner().clone(), hub.inner().clone(), day).await
}

#[tauri::command]
pub async fn diary_export_memo(
    memo_id: String,
    memo: State<'_, Arc<MemoHub>>,
) -> Result<DiaryExportFile, String> {
    let memo = memo.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let row = memo
            .db
            .get(&memo_id)
            .map_err(|error| format!("读取记录失败：{error}"))?
            .ok_or_else(|| "这条记录不存在或已删除".to_string())?;
        if row.deleted_at.is_some() {
            return Err("这条记录已删除".into());
        }
        let day = day_of_ms(row.created_at);
        let dir = export_dir(&day);
        fs::create_dir_all(&dir).map_err(|error| format!("创建导出文件夹失败：{error}"))?;
        copy_voice_row(&row, &dir)
    })
    .await
    .map_err(|error| format!("导出任务失败：{error}"))?
}

#[tauri::command]
pub fn diary_export_open_folder(day: String) -> Result<(), String> {
    parse_day(&day)?;
    let dir = export_dir(day.trim());
    if !dir.is_dir() {
        return Err("还没有导出过这一天的声音".into());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .status()
            .map_err(|error| format!("打开导出文件夹失败：{error}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = dir;
        Err("当前系统暂不支持打开导出文件夹".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_bounds_cover_whole_local_day() {
        let (from, to) = day_bounds_ms("2026-12-25").unwrap();
        assert_eq!(day_of_ms(from), "2026-12-25");
        assert_eq!(day_of_ms(to - 1), "2026-12-25");
        assert_eq!(day_of_ms(to), "2026-12-26");
        assert!(to > from);
        assert_eq!(day_bounds_ms("2026-13-01").unwrap_err(), "日期格式应为 YYYY-MM-DD");
    }

    #[test]
    fn sanitize_never_produces_traversal_or_separator() {
        assert_eq!(sanitize_name("  a/b:c*d?e\"f<g>h|i\\j  "), "a_b_c_d_e_f_g_h_i_j");
        assert_eq!(sanitize_name("../../"), "未命名");
        assert_eq!(sanitize_name("我那个"), "我那个");
        assert!(sanitize_name(&"长".repeat(80)).chars().count() <= 32);
    }

    #[test]
    fn filename_contains_source_time_and_safe_title() {
        let base = MemoRow {
            id: "59717c2f-78b0-4e1f-8417-5e6906ae128e".into(),
            created_at: Local.with_ymd_and_hms(2026, 12, 25, 20, 45, 0).single().unwrap().timestamp_millis(),
            updated_at: 0,
            memo_type: crate::memo::types::MemoType::Memo,
            title: "我/那个".into(),
            summary: None,
            todos: Vec::new(),
            tags: Vec::new(),
            transcript: String::new(),
            duration_ms: 1000,
            audio_path: Some("/tmp/a.wav".into()),
            audio_bytes: 10,
            audio_sha256: None,
            status: crate::memo::types::MemoStatus::Done,
            ai_status: None,
            failed_segment: None,
            last_error: None,
            segment_total: 0,
            deleted_at: None,
            synced_at: None,
            rev: 1,
        };
        let name = voice_file_name(&base);
        assert!(name.starts_with("204500_说一段_我_那个_59717c2f.wav"), "{name}");
        let hifi = MemoRow { title: "原声 · 20:45".into(), ai_status: Some("hifi".into()), ..base };
        assert!(voice_file_name(&hifi).starts_with("204500_原声_原声_·_20_45_59717c2f.wav"));
        assert_eq!(ambient_file_name(0, "abc-123"), format!("{}_连续记录_abc-123.wav", clock_hms(0)));
    }

    #[test]
    fn item_ids_cannot_escape_export_dir() {
        assert!(safe_item_id("20261225-203937-501-c0001"));
        assert!(!safe_item_id("../evil"));
        assert!(!safe_item_id(""));
        assert!(!safe_item_id("a/b"));
    }
}
