//! 手机端高保真原声（D169）：48 kHz 原声录制（写入日记）+ 给电脑当实时麦克风。
//!
//! - 录制：原生插件 `HiFiAudioPlugin.recordStart/Stop` 写 48 kHz mono PCM16 临时文件；
//!   停止后 Rust 封装为 48 kHz WAV、写入 `memo` 日记条目（status=done，aiStatus=hifi），
//!   通过既有镜像同步到电脑与导出；**不进入 16 kHz ASR 云端链路**。
//! - 实时：桌面先 `hifi.live.ready` 预约虚拟麦输出；手机启动 [HiFiMicService] 后按
//!   20 ms 帧（`SK03`）发给电脑；通知栏/桌面/手机均可停止。音频只走局域网。

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{Local, TimeZone};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tauri::plugin::{Builder, TauriPlugin};
#[cfg(target_os = "android")]
use tauri::plugin::PluginHandle;
use tauri::{AppHandle, Emitter, Manager};

use crate::memo::db::MemoRow;
use crate::memo::mobile::MemoState;
use crate::memo::now_ms;
use crate::memo::types::{MemoEvent, MemoStatus, MemoSummary, MemoType};

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u8 = 1;
pub const FRAME_BYTES: usize = 1_920;
pub const FRAME_MS: u32 = 20;
const MAX_RECORD_MS: u64 = 10 * 60 * 1000;
const MAX_LIVE_MS: u64 = 2 * 60 * 60 * 1000;
const STOP_SUFFIX: &str = ".stop";

struct PendingRecord {
    session: String,
    path: PathBuf,
    started_at: i64,
    source: String,
}

struct LiveSession {
    session: String,
    path: PathBuf,
    started_at: i64,
    started: Instant,
    device_name: String,
    source: String,
    stop: AtomicBool,
    frames: AtomicU64,
    bytes: AtomicU64,
}

struct PendingAsk {
    session: String,
    tx: tokio::sync::oneshot::Sender<Value>,
}

pub struct HiFiAudioState {
    #[cfg(target_os = "android")]
    handle: PluginHandle<tauri::Wry>,
    pending_record: Mutex<Option<PendingRecord>>,
    live: Mutex<Option<Arc<LiveSession>>>,
    pending_ask: Mutex<Option<PendingAsk>>,
    last_error: Mutex<Option<String>>,
}

impl HiFiAudioState {
    #[cfg(target_os = "android")]
    fn new(handle: PluginHandle<tauri::Wry>) -> Self {
        Self {
            handle,
            pending_record: Mutex::new(None),
            live: Mutex::new(None),
            pending_ask: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }

    #[cfg(not(target_os = "android"))]
    fn new() -> Self {
        Self {
            pending_record: Mutex::new(None),
            live: Mutex::new(None),
            pending_ask: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }
}

pub fn init() -> TauriPlugin<tauri::Wry> {
    #[cfg(target_os = "android")]
    {
        Builder::new("hifi-audio")
            .setup(|app, api| {
                let handle = api
                    .register_android_plugin("dev.sidekick.app", "HiFiAudioPlugin")
                    .map_err(|error| std::io::Error::other(error.to_string()))?;
                app.manage(Arc::new(HiFiAudioState::new(handle)));
                Ok(())
            })
            .build()
    }
    #[cfg(not(target_os = "android"))]
    {
        Builder::new("hifi-audio")
            .setup(|app, _api| {
                app.manage(Arc::new(HiFiAudioState::new()));
                Ok(())
            })
            .build()
    }
}

fn state(app: &AppHandle) -> Option<Arc<HiFiAudioState>> {
    app.try_state::<Arc<HiFiAudioState>>().map(|value| value.inner().clone())
}

#[cfg(target_os = "android")]
async fn plugin_call(app: &AppHandle, command: &str, args: Value) -> Result<Value, String> {
    let state = state(app).ok_or_else(|| "高保真音频服务未初始化".to_string())?;
    let handle = state.handle.clone();
    handle
        .run_mobile_plugin_async::<Value>(command, args)
        .await
        .map_err(|error| format!("高保真音频原生调用失败：{error}"))
}

#[cfg(not(target_os = "android"))]
async fn plugin_call(_app: &AppHandle, _command: &str, _args: Value) -> Result<Value, String> {
    Err("高保真原声仅支持 Android".to_string())
}

fn plugin_error(value: &Value) -> String {
    match value.get("code").and_then(Value::as_str).unwrap_or("") {
        "permission_denied" => "缺少麦克风权限，请在系统设置中允许".into(),
        "notification_denied" => "缺少通知权限：给电脑当麦克风需要常驻通知".into(),
        "other_recorder_active" => "语音输入、连续记录或说一段正在占用麦克风，先结束它".into(),
        "already_live" => "已经在当电脑麦克风".into(),
        _ => value
            .get("message")
            .and_then(Value::as_str)
            .filter(|item| !item.is_empty())
            .unwrap_or("高保真麦克风启动失败")
            .to_string(),
    }
}

fn source_cn(source: &str) -> &'static str {
    match source {
        "UNPROCESSED" => "原声音源",
        "CAMCORDER" => "摄像原声",
        "MIC" => "麦克风原声",
        "VOICE_RECOGNITION" => "语音识别音源（系统可能已降噪）",
        _ => "原声",
    }
}

fn header_48k(data_bytes: u32) -> [u8; 44] {
    let mut out = [0u8; 44];
    out[0..4].copy_from_slice(b"RIFF");
    out[4..8].copy_from_slice(&(36u32.saturating_add(data_bytes)).to_le_bytes());
    out[8..12].copy_from_slice(b"WAVE");
    out[12..16].copy_from_slice(b"fmt ");
    out[16..20].copy_from_slice(&16u32.to_le_bytes());
    out[20..22].copy_from_slice(&1u16.to_le_bytes());
    out[22..24].copy_from_slice(&(CHANNELS as u16).to_le_bytes());
    out[24..28].copy_from_slice(&SAMPLE_RATE.to_le_bytes());
    out[28..32].copy_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out[32..34].copy_from_slice(&2u16.to_le_bytes());
    out[34..36].copy_from_slice(&16u16.to_le_bytes());
    out[36..40].copy_from_slice(b"data");
    out[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    out
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| format!("读取 WAV 失败：{error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| format!("校验 WAV 失败：{error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn save_record(
    app: &AppHandle,
    pending: &PendingRecord,
    result: &Value,
) -> Result<MemoSummary, String> {
    let memo_state = app
        .try_state::<Arc<MemoState>>()
        .ok_or_else(|| "备忘录数据库未初始化".to_string())?;
    let raw_path = result
        .get("path")
        .and_then(Value::as_str)
        .filter(|item| !item.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| pending.path.clone());
    let raw_len = fs::metadata(&raw_path).map_err(|error| format!("找不到录音文件：{error}"))?.len();
    let data_len = raw_len - (raw_len % 2);
    if data_len < 2 {
        let _ = fs::remove_file(&raw_path);
        return Err("没有录到有效声音，原声没有保存".into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    fs::create_dir_all(&memo_state.paths.audio).map_err(|error| format!("创建音频目录失败：{error}"))?;
    let audio_path = memo_state.paths.audio.join(format!("{id}.wav"));
    let header = header_48k(data_len.min(u32::MAX as u64) as u32);
    {
        let mut out = File::create(&audio_path).map_err(|error| format!("创建原声 WAV 失败：{error}"))?;
        out.write_all(&header).map_err(|error| format!("写入 WAV 头失败：{error}"))?;
        let mut src = File::open(&raw_path).map_err(|error| format!("打开录音文件失败：{error}"))?;
        let mut remaining = data_len;
        let mut buffer = [0u8; 64 * 1024];
        while remaining > 0 {
            let want = remaining.min(buffer.len() as u64) as usize;
            let read = src.read(&mut buffer[..want]).map_err(|error| format!("读取录音失败：{error}"))?;
            if read == 0 {
                break;
            }
            out.write_all(&buffer[..read]).map_err(|error| format!("写入 WAV 失败：{error}"))?;
            remaining -= read as u64;
        }
        out.flush().map_err(|error| format!("刷新 WAV 失败：{error}"))?;
    }
    let _ = fs::remove_file(&raw_path);
    let file_len = fs::metadata(&audio_path).map_err(|error| format!("读取原声文件失败：{error}"))?.len() as i64;
    let sha256 = sha256_file(&audio_path)?;
    let started_at = pending.started_at;
    let source = result.get("source").and_then(Value::as_str).unwrap_or(&pending.source);
    let clock = Local
        .timestamp_millis_opt(started_at)
        .single()
        .map(|date| date.format("%H:%M").to_string())
        .unwrap_or_else(|| "--:--".into());
    let title = format!("原声 · {clock}");
    let summary = format!("48 kHz 高保真原声 · {} · 仅本机与配对电脑，可导出", source_cn(source));
    let duration_ms = (data_len as i64) * 1000 / (SAMPLE_RATE as i64 * 2);
    let row = MemoRow {
        id: id.clone(),
        created_at: started_at,
        updated_at: now_ms(),
        memo_type: MemoType::Memo,
        title,
        summary: Some(summary),
        todos: Vec::new(),
        tags: Vec::new(),
        transcript: String::new(),
        duration_ms,
        audio_path: Some(audio_path.to_string_lossy().to_string()),
        audio_bytes: file_len,
        audio_sha256: Some(sha256),
        status: MemoStatus::Done,
        ai_status: Some("hifi".into()),
        failed_segment: None,
        last_error: None,
        segment_total: 0,
        deleted_at: None,
        synced_at: None,
        rev: 1,
    };
    memo_state.db.insert(&row)?;
    let _ = app.emit("memo", MemoEvent::changed(&id));
    crate::memo::mobile::sync::kick(app.clone(), memo_state.inner().clone());
    Ok(row.summary())
}

#[tauri::command]
pub async fn hifi_prepare(app: AppHandle) -> Result<Value, String> {
    plugin_call(&app, "prepare", json!({})).await
}

#[tauri::command]
pub async fn hifi_record_start(app: AppHandle) -> Result<Value, String> {
    if let Some(state) = state(&app) {
        if state.pending_record.lock().map(|guard| guard.is_some()).unwrap_or(false) {
            return Err("已经在录一段原声".into());
        }
    }
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("获取数据目录失败：{error}"))?
        .join("hifi")
        .join("tmp");
    fs::create_dir_all(&dir).map_err(|error| format!("创建原声目录失败：{error}"))?;
    let session = uuid::Uuid::new_v4().to_string();
    let path = dir.join(format!("{session}.pcm"));
    let result = plugin_call(
        &app,
        "recordStart",
        json!({
            "session": session,
            "path": path.to_string_lossy(),
            "maxMs": MAX_RECORD_MS,
        }),
    )
    .await?;
    if result.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(plugin_error(&result));
    }
    let started_at = result.get("startedAt").and_then(Value::as_i64).unwrap_or_else(now_ms);
    let source = result.get("source").and_then(Value::as_str).unwrap_or("").to_string();
    {
        let state = state(&app).ok_or_else(|| "高保真音频服务未初始化".to_string())?;
        *state.pending_record.lock().map_err(|_| "原声状态锁异常".to_string())? =
            Some(PendingRecord { session: session.clone(), path, started_at, source: source.clone() });
    }
    Ok(json!({
        "session": session,
        "sampleRate": SAMPLE_RATE,
        "channels": CHANNELS,
        "source": source,
        "startedAt": started_at,
        "maxMs": MAX_RECORD_MS,
    }))
}

#[tauri::command]
pub async fn hifi_record_stop(app: AppHandle) -> Result<MemoSummary, String> {
    let pending = {
        let state = state(&app).ok_or_else(|| "高保真音频服务未初始化".to_string())?;
        state
            .pending_record
            .lock()
            .map_err(|_| "原声状态锁异常".to_string())?
            .take()
            .ok_or_else(|| "当前没有在录原声".to_string())?
    };
    let result = plugin_call(&app, "recordStop", json!({})).await;
    let value = match result {
        Ok(value) => value,
        Err(error) => {
            let _ = fs::remove_file(&pending.path);
            return Err(error);
        }
    };
    let bytes = value.get("bytes").and_then(Value::as_u64).unwrap_or(0);
    if value.get("ok").and_then(Value::as_bool) != Some(true) || bytes == 0 {
        let _ = fs::remove_file(&pending.path);
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .filter(|item| !item.is_empty())
            .unwrap_or("没有录到有效声音，原声没有保存")
            .to_string());
    }
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || save_record(&app2, &pending, &value))
        .await
        .map_err(|error| format!("保存原声失败：{error}"))?
}

#[tauri::command]
pub async fn hifi_record_status(app: AppHandle) -> Result<Value, String> {
    plugin_call(&app, "recordStatus", json!({})).await
}

#[tauri::command]
pub async fn hifi_live_start(app: AppHandle) -> Result<Value, String> {
    let existing = state(&app)
        .and_then(|state| state.live.lock().ok().and_then(|guard| guard.clone()));
    if existing.is_some() {
        return Err("已经在当电脑麦克风".into());
    }
    if !crate::mobile_client::is_connected(&app) {
        return Err("还没连接电脑：先让手机连上同一 Wi-Fi 的电脑".into());
    }
    // 之前异常/快速重启留下的临时 pcm 与 .stop 标记：服务是单例且此刻没有 live 会话。
    clear_stale_live_files(&app);
    let prepared = plugin_call(&app, "prepare", json!({})).await?;
    if prepared.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err("需要麦克风和通知权限：允许后再点一次".into());
    }
    let session = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = tokio::sync::oneshot::channel::<Value>();
    {
        let state = state(&app).ok_or_else(|| "高保真音频服务未初始化".to_string())?;
        *state.pending_ask.lock().map_err(|_| "麦克风状态锁异常".to_string())? =
            Some(PendingAsk { session: session.clone(), tx });
        if let Ok(mut error) = state.last_error.lock() {
            *error = None;
        }
    }
    let ask = json!({
        "v": 1,
        "type": "hifi.live.ask",
        "session": session,
        "sampleRate": SAMPLE_RATE,
        "channels": CHANNELS,
        "frameMs": FRAME_MS,
        "ts": now_ms(),
    });
    if let Err(error) = crate::mobile_client::send_diary_payload(&app, ask) {
        clear_pending_ask(&app, &session);
        return Err(error);
    }
    let reply = match tokio::time::timeout(Duration::from_secs(3), rx).await {
        Ok(Ok(value)) => value,
        Ok(Err(_)) => {
            clear_pending_ask(&app, &session);
            return Err("电脑端没有响应麦克风请求".into());
        }
        Err(_) => {
            clear_pending_ask(&app, &session);
            return Err("电脑端没有响应：请确认电脑端已更新并打开".into());
        }
    };
    if reply.get("ok").and_then(Value::as_bool) != Some(true) {
        let message = match reply.get("code").and_then(Value::as_str).unwrap_or("") {
            "no_virtual_mic" => "电脑上没有可用的虚拟麦克风（例如 BlackHole 2ch），先在电脑上装好并设为输入".to_string(),
            "busy" => "电脑上已经有一路手机麦克风在运行".to_string(),
            _ => reply
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("电脑端不能接收手机麦克风")
                .to_string(),
        };
        return Err(message);
    }
    let device_name = reply
        .get("deviceName")
        .and_then(Value::as_str)
        .filter(|item| !item.is_empty())
        .unwrap_or("虚拟麦克风")
        .to_string();
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("获取数据目录失败：{error}"))?
        .join("hifi-live");
    fs::create_dir_all(&dir).map_err(|error| format!("创建麦克风目录失败：{error}"))?;
    let path = dir.join(format!("{session}.pcm"));
    let started = plugin_call(
        &app,
        "liveStart",
        json!({
            "session": session,
            "path": path.to_string_lossy(),
            "maxMs": MAX_LIVE_MS,
        }),
    )
    .await;
    let started = match started {
        Ok(value) if value.get("ok").and_then(Value::as_bool) == Some(true) => value,
        Ok(value) => {
            abort_live_ask(&app, &session);
            return Err(plugin_error(&value));
        }
        Err(error) => {
            abort_live_ask(&app, &session);
            return Err(error);
        }
    };
    let _ = started;
    // 等原生前台服务真正拿到麦克风并进入 LIVE；失败/被拒则通知电脑释放预约。
    let mut source = String::new();
    let mut live_ok = false;
    let mut live_error = String::new();
    let mut idle_polls = 0u32;
    for _ in 0..40 {
        match plugin_call(&app, "liveStatus", json!({})).await {
            Ok(value) => {
                let platform = value.get("state").and_then(Value::as_str).unwrap_or("idle");
                if platform == "live" {
                    source = value.get("source").and_then(Value::as_str).unwrap_or("").to_string();
                    live_ok = true;
                    break;
                }
                if platform == "idle" {
                    // startForegroundService 是异步的：刚调用后 service 还没进 onStartCommand
                    // 时 status 仍是 idle 且没有 error，给它约 1 秒启动时间；出现明确 error 才立刻失败。
                    let error = value
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if !error.is_empty() {
                        live_error = error;
                        break;
                    }
                    idle_polls += 1;
                    if idle_polls >= 20 {
                        live_error = "高保真麦克风没有启动".into();
                        break;
                    }
                } else {
                    idle_polls = 0;
                }
            }
            Err(error) => {
                live_error = error;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    if !live_ok {
        let _ = plugin_call(&app, "liveStop", json!({"reason": "start_failed"})).await;
        abort_live_ask(&app, &session);
        return Err(if live_error.is_empty() {
            "高保真麦克风启动超时，请重试".into()
        } else {
            live_error
        });
    }
    let live = Arc::new(LiveSession {
        session: session.clone(),
        path: path.clone(),
        started_at: now_ms(),
        started: Instant::now(),
        device_name,
        source,
        stop: AtomicBool::new(false),
        frames: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
    });
    {
        let state = state(&app).ok_or_else(|| "高保真音频服务未初始化".to_string())?;
        *state.live.lock().map_err(|_| "麦克风状态锁异常".to_string())? = Some(live.clone());
    }
    if let Err(error) = crate::mobile_client::send_diary_payload(
        &app,
        json!({
            "v": 1,
            "type": "hifi.live.begin",
            "session": session,
            "sampleRate": SAMPLE_RATE,
            "channels": CHANNELS,
            "frameMs": FRAME_MS,
            "source": live.source,
            "ts": now_ms(),
        }),
    ) {
        clear_live(&app, &session);
        let _ = plugin_call(&app, "liveStop", json!({"reason": "disconnect"})).await;
        return Err(error);
    }
    spawn_live_reader(app.clone(), live.clone());
    Ok(live_status_json(Some(&live)))
}

fn clear_stale_live_files(app: &AppHandle) {
    let Ok(base) = app.path().app_data_dir() else {
        return;
    };
    let Ok(entries) = fs::read_dir(base.join("hifi-live")) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let _ = fs::remove_file(path);
        }
    }
}

fn clear_pending_ask(app: &AppHandle, session: &str) {
    if let Some(state) = state(app) {
        if let Ok(mut guard) = state.pending_ask.lock() {
            if guard.as_ref().map(|ask| ask.session == session).unwrap_or(false) {
                *guard = None;
            }
        }
    }
}

fn abort_live_ask(app: &AppHandle, session: &str) {
    let _ = crate::mobile_client::send_diary_payload(
        app,
        json!({ "v": 1, "type": "hifi.live.abort", "session": session, "ts": now_ms() }),
    );
}

fn clear_live(app: &AppHandle, session: &str) {
    if let Some(state) = state(app) {
        if let Ok(mut guard) = state.live.lock() {
            if guard.as_ref().map(|live| live.session == session).unwrap_or(false) {
                *guard = None;
            }
        }
    }
}

fn busy_state_json() -> Value {
    json!({
        "active": false,
        "state": "idle",
        "session": "",
        "startedAt": 0,
        "elapsedMs": 0,
        "frames": 0,
        "bytes": 0,
        "sampleRate": SAMPLE_RATE,
        "channels": CHANNELS,
        "deviceName": "",
        "source": "",
        "error": Value::Null,
    })
}

fn live_status_json(live: Option<&Arc<LiveSession>>) -> Value {
    let Some(live) = live else {
        return busy_state_json();
    };
    json!({
        "active": true,
        "state": "live",
        "session": live.session,
        "startedAt": live.started_at,
        "elapsedMs": live.started.elapsed().as_millis() as i64,
        "frames": live.frames.load(Ordering::Relaxed),
        "bytes": live.bytes.load(Ordering::Relaxed),
        "sampleRate": SAMPLE_RATE,
        "channels": CHANNELS,
        "deviceName": live.device_name,
        "source": live.source,
        "error": Value::Null,
    })
}

#[tauri::command]
pub async fn hifi_live_status(app: AppHandle) -> Result<Value, String> {
    let live = state(&app).and_then(|state| state.live.lock().ok().and_then(|guard| guard.clone()));
    if let Some(live) = live.as_ref() {
        return Ok(live_status_json(Some(live)));
    }
    let error = state(&app)
        .and_then(|state| state.last_error.lock().ok().and_then(|guard| guard.clone()));
    let mut value = busy_state_json();
    if let Some(error) = error {
        value["error"] = Value::String(error);
    }
    Ok(value)
}

#[tauri::command]
pub async fn hifi_live_stop(app: AppHandle) -> Result<Value, String> {
    let live = state(&app).and_then(|state| state.live.lock().ok().and_then(|guard| guard.clone()));
    let Some(live) = live else {
        return Ok(busy_state_json());
    };
    live.stop.store(true, Ordering::Release);
    let _ = plugin_call(&app, "liveStop", json!({"reason": "user"})).await;
    // 等 reader 把残余帧读完并清掉 live；最多 1.8 秒；即使未清也让调用方看到 active。
    for _ in 0..36 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let still = state(&app).and_then(|state| state.live.lock().ok().and_then(|guard| guard.clone()));
        if still.is_none() {
            break;
        }
    }
    let live_now = state(&app).and_then(|state| state.live.lock().ok().and_then(|guard| guard.clone()));
    Ok(live_status_json(live_now.as_ref()))
}

fn spawn_live_reader(app: AppHandle, live: Arc<LiveSession>) {
    let _ = std::thread::Builder::new()
        .name("sidekick-hifi-live".into())
        .spawn(move || read_live(app, live));
}

fn read_live(app: AppHandle, live: Arc<LiveSession>) {
    let path = live.path.clone();
    let marker = format!("{}{}", path.display(), STOP_SUFFIX);
    let wait_started = Instant::now();
    let mut file: Option<File> = None;
    let mut pending: Vec<u8> = Vec::with_capacity(FRAME_BYTES * 2);
    let mut sequence = 0u32;
    let reason: String;
    let mut marker_stopped = false;

    loop {
        if live.stop.load(Ordering::Acquire) {
            reason = "released".into();
            break;
        }
        if let Ok(text) = fs::read_to_string(&marker) {
            reason = if text.trim().is_empty() { "released".into() } else { text.trim().to_string() };
            marker_stopped = true;
            break;
        }
        if wait_started.elapsed().as_millis() as u64 > MAX_LIVE_MS + 5_000 {
            reason = "timeout".into();
            break;
        }
        if file.is_none() {
            match File::open(&path) {
                Ok(opened) => file = Some(opened),
                Err(_) => {
                    if wait_started.elapsed() > Duration::from_millis(1500) {
                        reason = "mic_lost".into();
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
            }
        }
        let Some(handle) = file.as_mut() else {
            continue;
        };
        let mut buffer = [0u8; 4096];
        match handle.read(&mut buffer) {
            Ok(0) => std::thread::sleep(Duration::from_millis(8)),
            Ok(read) => {
                pending.extend_from_slice(&buffer[..read]);
                if !flush_live_frames(&app, &live, &mut pending, &mut sequence) {
                    reason = "disconnected".into();
                    break;
                }
            }
            Err(_) => {
                reason = "mic_lost".into();
                break;
            }
        }
    }

    // 把服务停止时已经写出的尾音读完（可能不足 20 ms 的部分丢弃，保持 PCM16 对齐）。
    if let Some(handle) = file.as_mut() {
        loop {
            let mut buffer = [0u8; 4096];
            match handle.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    pending.extend_from_slice(&buffer[..read]);
                    if !flush_live_frames(&app, &live, &mut pending, &mut sequence) {
                        break;
                    }
                }
            }
        }
    }
    if pending.len() >= 2 {
        let usable = pending.len() - (pending.len() % 2);
        if let Ok(frame) = crate::hifi_protocol::build_frame(&live.session, sequence, &pending[..usable]) {
            let _ = crate::mobile_client::send_hifi_binary(&app, frame);
            live.frames.fetch_add(1, Ordering::Relaxed);
            live.bytes.fetch_add(usable as u64, Ordering::Relaxed);
        }
    }
    if marker_stopped {
        // 手机服务已自行停止并写完 .stop 标记，直接清理。
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&marker);
    } else {
        // 桌面停止/断连/超时/失败：通知原生服务停麦，**等它真正停完**再清临时文件，
        // 否则服务在 finally 里写出的 .stop 会留在 hifi-live/。
        let app2 = app.clone();
        let path2 = path.clone();
        let marker2 = marker.clone();
        tauri::async_runtime::spawn(async move {
            let _ = plugin_call(&app2, "liveStop", json!({"reason": "desktop_stop"})).await;
            // liveStop 只是 startService(ACTION_STOP)：轮询到原生服务真正 IDLE（finally 已经写完
            // .stop 并关闭文件）后再删，否则会在服务写 marker 前删掉、留下新的 .stop。
            for _ in 0..40 {
                let idle = plugin_call(&app2, "liveStatus", json!({}))
                    .await
                    .ok()
                    .and_then(|value| {
                        value
                            .get("state")
                            .and_then(Value::as_str)
                            .map(|state| state == "idle")
                    })
                    .unwrap_or(true);
                if idle {
                    tokio::time::sleep(Duration::from_millis(40)).await;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let _ = fs::remove_file(&path2);
            let _ = fs::remove_file(&marker2);
        });
    }
    clear_live(&app, &live.session);
    if let Some(state) = state(&app) {
        if let Ok(mut error) = state.last_error.lock() {
            *error = if reason == "error" || reason == "mic_lost" {
                Some("高保真麦克风意外停止了，请重试".into())
            } else {
                None
            };
        }
    }
    let _ = crate::mobile_client::send_diary_payload(
        &app,
        json!({
            "v": 1,
            "type": "hifi.live.end",
            "session": live.session,
            "reason": reason,
            "frames": live.frames.load(Ordering::Relaxed),
            "bytes": live.bytes.load(Ordering::Relaxed),
            "ts": now_ms(),
        }),
    );
}

fn flush_live_frames(
    app: &AppHandle,
    live: &Arc<LiveSession>,
    pending: &mut Vec<u8>,
    sequence: &mut u32,
) -> bool {
    while pending.len() >= FRAME_BYTES {
        let frame: Vec<u8> = pending.drain(..FRAME_BYTES).collect();
        let Ok(packet) = crate::hifi_protocol::build_frame(&live.session, *sequence, &frame) else {
            continue;
        };
        if crate::mobile_client::send_hifi_binary(app, packet).is_err() {
            return false;
        }
        *sequence = sequence.wrapping_add(1);
        live.frames.fetch_add(1, Ordering::Relaxed);
        live.bytes.fetch_add(frame.len() as u64, Ordering::Relaxed);
    }
    true
}

/// 手机 WS 读线程：电脑对 `hifi.live.ask` 的 ready/错误与桌面停止指令。
pub fn handle_server_message(app: &AppHandle, text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
    if !kind.starts_with("hifi.") {
        return false;
    }
    if kind == "hifi.live.ready" {
        let session = value.get("session").and_then(Value::as_str).unwrap_or("").to_string();
        if let Some(state) = state(app) {
            let pending = state
                .pending_ask
                .lock()
                .ok()
                .and_then(|mut guard| {
                    if guard.as_ref().map(|ask| ask.session == session).unwrap_or(false) {
                        guard.take()
                    } else {
                        None
                    }
                });
            if let Some(pending) = pending {
                let _ = pending.tx.send(value);
            }
        }
        return true;
    }
    if kind == "hifi.live.stop" {
        let session = value.get("session").and_then(Value::as_str).unwrap_or("").to_string();
        let reason = value.get("reason").and_then(Value::as_str).unwrap_or("desktop_stop");
        if let Some(state) = state(app) {
            let target = state.live.lock().ok().and_then(|guard| guard.clone());
            if let Some(live) = target {
                if live.session == session {
                    live.stop.store(true, Ordering::Release);
                }
            }
            if matches!(reason, "output_failed" | "device_failed") {
                if let Ok(mut error) = state.last_error.lock() {
                    *error = Some("电脑端虚拟麦克风启动失败，手机录音已停止".into());
                }
            }
        }
        return true;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_is_48k_mono_pcm16() {
        let header = header_48k(960);
        assert_eq!(&header[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(header[24..28].try_into().unwrap()), 48_000);
        assert_eq!(u16::from_le_bytes(header[22..24].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(header[28..32].try_into().unwrap()), 96_000);
        assert_eq!(u32::from_le_bytes(header[40..44].try_into().unwrap()), 960);
    }

    #[test]
    fn source_labels_are_safe() {
        assert!(source_cn("UNPROCESSED").contains("原声"));
        assert!(source_cn("unknown").contains("原声"));
    }
}
