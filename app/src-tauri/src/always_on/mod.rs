//! 全天录音先导版的 Rust 命令层与账本类型（手机端）。
//!
//! 采集/VAD/分片在 Kotlin `AlwaysOnRecorderService`；这里负责：
//! 1. 通过 Android Tauri 插件读取/控制录音服务；
//! 2. 读取与整理 `always_on/sessions/*.json`、`transcripts/*.json`；
//! 3. 手机直连百炼 ASR（队列在 `asr.rs`）；
//! 4. 给手机前端提供 `always_on_*` 命令。
//!
//! 文件根目录与 Kotlin 一致：`app_data_dir()/always_on`（Android = `/data/user/0/<pkg>/always_on`）。

pub mod asr;
pub mod store;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::plugin::{Builder, TauriPlugin};
#[cfg(target_os = "android")]
use tauri::plugin::PluginHandle;
use tauri::{AppHandle, Manager, State};

pub const MODEL: &str = "qwen-audio-3.1-asr-flash-streaming";
/// 单次转写队列处理的音频总时长保护上限（20 分钟）。不替代用户账单限额，只防误点大文件。
pub const MAX_AUDIO_PER_RUN_MS: i64 = 20 * 60 * 1000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LiveStatus {
  pub state: String,
  pub session_id: String,
  pub started_at: i64,
  pub recording_ms: i64,
  pub speech_ms: i64,
  pub saved_ms: i64,
  pub discarded_ms: i64,
  pub file_count: i64,
  pub total_bytes: i64,
  pub input_device: String,
  pub stop_reason: Option<String>,
  pub error: Option<String>,
}

impl LiveStatus {
  pub fn idle() -> Self {
    Self { state: "idle".to_string(), ..Default::default() }
  }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GapFile {
  pub started_at: i64,
  pub ended_at: Option<i64>,
  pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EventFile {
  pub at: i64,
  #[serde(rename = "type")]
  pub kind: String,
  pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SegmentFile {
  pub started_at: i64,
  pub ended_at: i64,
  pub file_offset_ms: i64,
  pub duration_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChunkFile {
  pub id: String,
  pub seq: i64,
  pub file_name: String,
  pub sealed: bool,
  pub started_at: i64,
  pub ended_at: i64,
  pub duration_ms: i64,
  pub bytes: i64,
  pub speech_ms: i64,
  pub segments: Vec<SegmentFile>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionFile {
  pub version: u32,
  pub session_id: String,
  pub started_at: i64,
  pub ended_at: Option<i64>,
  pub state: String,
  pub stop_reason: Option<String>,
  pub input_device: String,
  pub audio_source: String,
  pub recording_ms: i64,
  pub processed_ms: i64,
  pub speech_ms: i64,
  pub saved_ms: i64,
  pub discarded_ms: i64,
  pub file_count: i64,
  pub total_bytes: i64,
  pub gaps: Vec<GapFile>,
  pub events: Vec<EventFile>,
  pub chunks: Vec<ChunkFile>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TranscriptSegment {
  pub idx: usize,
  pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TranscriptFile {
  pub chunk_id: String,
  /// pending | running | done | offline | failed
  pub status: String,
  pub text: String,
  pub error: Option<String>,
  pub updated_at: i64,
  pub model: String,
  pub audio_ms: i64,
  pub done_ms: i64,
  pub segments: Vec<TranscriptSegment>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChunkView {
  pub id: String,
  pub session_id: String,
  pub seq: i64,
  pub sealed: bool,
  pub started_at: i64,
  pub ended_at: i64,
  pub duration_ms: i64,
  pub bytes: i64,
  pub speech_ms: i64,
  pub file_name: String,
  pub file_path: String,
  pub segments: Vec<SegmentFile>,
  pub transcript: Option<TranscriptFile>,
  pub voiceprint: Option<VoiceprintAnalysis>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceprintThresholds {
  pub me: f64,
  pub other: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceprintSpan {
  pub start_ms: i64,
  pub end_ms: i64,
  /// me | other | pending
  pub label: String,
  pub score: Option<f64>,
  pub nearest_template: Option<String>,
  pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceprintSummaryMs {
  pub me_ms: i64,
  pub other_ms: i64,
  pub pending_ms: i64,
  pub window_ms: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceprintAnalysis {
  pub chunk_id: String,
  pub analyzed_at: i64,
  pub model: String,
  pub provisional: bool,
  pub calibrated: bool,
  pub thresholds: VoiceprintThresholds,
  pub duration_ms: i64,
  pub spans: Vec<VoiceprintSpan>,
  pub summary: VoiceprintSummaryMs,
}

/// 给页面的声纹试点状态：只包含数量、模型名与（未校准的）阈值，不含向量。
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceprintOverview {
  pub enrolled: i64,
  pub samples: i64,
  pub analyzed: i64,
  pub model: String,
  pub calibrated: bool,
  pub thresholds: VoiceprintThresholds,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
  pub session_id: String,
  pub started_at: i64,
  pub ended_at: Option<i64>,
  pub state: String,
  pub stop_reason: Option<String>,
  pub input_device: String,
  pub audio_source: String,
  pub recording_ms: i64,
  pub processed_ms: i64,
  pub speech_ms: i64,
  pub saved_ms: i64,
  pub discarded_ms: i64,
  pub file_count: i64,
  pub total_bytes: i64,
  pub gaps: Vec<GapFile>,
  pub events: Vec<EventFile>,
  pub chunks: Vec<ChunkView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Home {
  pub live: LiveStatus,
  pub key_configured: bool,
  pub key_masked: Option<String>,
  pub sessions: Vec<SessionView>,
  pub voiceprint: VoiceprintOverview,
}

pub struct AlwaysOnState {
  pub root: PathBuf,
  /// 转写队列单飞：同一时间只跑一个队列。
  pub processing: tokio::sync::Mutex<()>,
  #[cfg(target_os = "android")]
  pub handle: PluginHandle<tauri::Wry>,
}

impl AlwaysOnState {
  fn dirs(&self) -> Result<(), String> {
    for name in ["sessions", "audio", "transcripts", "voiceprint"] {
      std::fs::create_dir_all(self.root.join(name)).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    Ok(())
  }
}

pub fn init() -> TauriPlugin<tauri::Wry> {
  #[cfg(target_os = "android")]
  {
    Builder::new("always-on")
      .setup(|app, api| {
        let root = app
          .path()
          .app_data_dir()
          .map_err(|e| std::io::Error::other(e.to_string()))?
          .join("always_on");
        let handle = api
          .register_android_plugin("dev.sidekick.app", "AlwaysOnRecorderPlugin")
          .map_err(|e| std::io::Error::other(e.to_string()))?;
        let state = AlwaysOnState { root, processing: tokio::sync::Mutex::new(()), handle };
        state.dirs().map_err(std::io::Error::other)?;
        app.manage(Arc::new(state));
        Ok(())
      })
      .build()
  }
  #[cfg(not(target_os = "android"))]
  {
    // iOS/其他 mobile 目标暂未实现；桌面构建不需要该插件。
    Builder::new("always-on")
      .setup(|app, _api| {
        let root = app
          .path()
          .app_data_dir()
          .map_err(|e| std::io::Error::other(e.to_string()))?
          .join("always_on");
        std::fs::create_dir_all(&root).map_err(std::io::Error::other)?;
        app.manage(Arc::new(AlwaysOnState {
          root,
          processing: tokio::sync::Mutex::new(()),
        }));
        Ok(())
      })
      .build()
  }
}

#[cfg(target_os = "android")]
async fn call_plugin(app: &AppHandle, command: &str) -> Result<Value, String> {
  let state = app.try_state::<Arc<AlwaysOnState>>().ok_or_else(|| "全天录音插件未初始化".to_string())?;
  let handle = state.handle.clone();
  let value = handle
    .run_mobile_plugin_async::<Value>(command, ())
    .await
    .map_err(|e| format!("原生录音服务调用失败：{e}"))?;
  Ok(value)
}

#[cfg(not(target_os = "android"))]
async fn call_plugin(_app: &AppHandle, _command: &str) -> Result<Value, String> {
  Err("仅 Android 支持全天录音".to_string())
}

#[cfg(target_os = "android")]
async fn call_plugin_args(app: &AppHandle, command: &str, args: Value) -> Result<Value, String> {
  let state = app.try_state::<Arc<AlwaysOnState>>().ok_or_else(|| "全天录音插件未初始化".to_string())?;
  let handle = state.handle.clone();
  let value = handle
    .run_mobile_plugin_async::<Value>(command, args)
    .await
    .map_err(|e| format!("原生声纹调用失败：{e}"))?;
  Ok(value)
}

#[cfg(not(target_os = "android"))]
async fn call_plugin_args(_app: &AppHandle, _command: &str, _args: Value) -> Result<Value, String> {
  Err("仅 Android 支持端侧声纹".to_string())
}

fn parse_live(value: &Value) -> LiveStatus {
  let mut live: LiveStatus = serde_json::from_value(value.clone()).unwrap_or_else(|_| LiveStatus::idle());
  if live.state.is_empty() {
    live.state = "idle".into();
  }
  live.stop_reason = live.stop_reason.filter(|s| !s.is_empty());
  live.error = live.error.filter(|s| !s.is_empty());
  live
}

async fn live_status(app: &AppHandle) -> Result<LiveStatus, String> {
  let value = call_plugin(app, "status").await?;
  Ok(parse_live(&value))
}

/// 手机端百炼 Key 沿用备忘录的 `memo/secure.json`（0600）。
fn key_brief(app: &AppHandle) -> (bool, Option<String>) {
  #[cfg(mobile)]
  {
    if let Some(memo) = app.try_state::<Arc<crate::memo::mobile::MemoState>>() {
      if let Ok(secure) = memo.secure.lock() {
        let status = secure.status();
        return (status.has_key, status.key_masked);
      }
    }
  }
  let _ = app;
  (false, None)
}

#[cfg(mobile)]
pub fn memo_api_key(app: &AppHandle) -> Option<String> {
  let memo = app.try_state::<Arc<crate::memo::mobile::MemoState>>()?;
  let guard = memo.secure.lock().ok()?;
  guard.api_key.clone().filter(|key| !key.trim().is_empty())
}

#[cfg(not(mobile))]
pub fn memo_api_key(_app: &AppHandle) -> Option<String> {
  None
}

fn map_plugin_error(code: &str) -> String {
  match code {
    "permission_denied" => "缺少麦克风权限，请在系统设置中允许后重试".into(),
    "notification_denied" => "缺少通知权限：后台录音必须显示常驻通知".into(),
    "other_recorder_active" => "语音输入、备忘录或电脑遥控正在占用麦克风，请先结束它".into(),
    "service_failed" => "无法启动录音服务，请重试".into(),
    _ => "录音服务返回失败，请重试".into(),
  }
}

async fn poll_live<F: Fn(&LiveStatus) -> bool>(app: &AppHandle, want: F, tries: usize) -> LiveStatus {
  let mut last = LiveStatus::idle();
  for _ in 0..tries {
    if let Ok(v) = live_status(app).await {
      if want(&v) {
        return v;
      }
      last = v;
    }
    tokio::time::sleep(Duration::from_millis(80)).await;
  }
  last
}

// ---- Tauri commands ---------------------------------------------------------

#[tauri::command]
pub async fn always_on_prepare(app: AppHandle) -> Result<Value, String> {
  call_plugin(&app, "prepare").await
}

#[tauri::command]
pub async fn always_on_start(app: AppHandle) -> Result<LiveStatus, String> {
  let before = live_status(&app).await?;
  if before.state == "recording" || before.state == "paused" {
    return Ok(before);
  }
  let result = call_plugin(&app, "start").await?;
  if result.get("ok").and_then(Value::as_bool) != Some(true) {
    let code = result.get("code").and_then(Value::as_str).unwrap_or("");
    return Err(map_plugin_error(code));
  }
  let live = poll_live(&app, |s| s.state == "recording" || s.state == "paused", 20).await;
  if live.state != "recording" && live.state != "paused" {
    return Err(if let Some(err) = live.error.clone() {
      err
    } else {
      "录音服务未在预期时间内启动，请查看通知栏或稍后重试".into()
    });
  }
  Ok(live)
}

#[tauri::command]
pub async fn always_on_pause(app: AppHandle) -> Result<LiveStatus, String> {
  let result = call_plugin(&app, "pause").await?;
  if result.get("ok").and_then(Value::as_bool) != Some(true) {
    let code = result.get("code").and_then(Value::as_str).unwrap_or("");
    return Err(map_plugin_error(code));
  }
  let live = poll_live(&app, |s| s.state == "paused" || s.state == "idle", 20).await;
  Ok(live)
}

#[tauri::command]
pub async fn always_on_resume(app: AppHandle) -> Result<LiveStatus, String> {
  let result = call_plugin(&app, "resume").await?;
  if result.get("ok").and_then(Value::as_bool) != Some(true) {
    let code = result.get("code").and_then(Value::as_str).unwrap_or("");
    return Err(map_plugin_error(code));
  }
  let live = poll_live(&app, |s| s.state == "recording" || s.state == "idle", 20).await;
  Ok(live)
}

#[tauri::command]
pub async fn always_on_stop(app: AppHandle) -> Result<LiveStatus, String> {
  let result = call_plugin(&app, "stop").await?;
  if result.get("ok").and_then(Value::as_bool) != Some(true) {
    let code = result.get("code").and_then(Value::as_str).unwrap_or("");
    return Err(map_plugin_error(code));
  }
  let live = poll_live(&app, |s| s.state == "idle", 30).await;
  Ok(live)
}

#[tauri::command]
pub async fn always_on_live(app: AppHandle) -> Result<LiveStatus, String> {
  live_status(&app).await
}

#[tauri::command]
pub async fn always_on_home(app: AppHandle, state: State<'_, Arc<AlwaysOnState>>) -> Result<Home, String> {
  state.dirs()?;
  let live = live_status(&app).await.unwrap_or_else(|_| LiveStatus::idle());
  let (key_configured, key_masked) = key_brief(&app);
  let root = state.root.clone();
  let root_for_voiceprint = root.clone();
  let sessions = tokio::task::spawn_blocking(move || store::build_sessions(&root))
    .await
    .map_err(|e| format!("读取录音列表失败：{e}"))?;
  let voiceprint = tokio::task::spawn_blocking(move || store::voiceprint_overview(&root_for_voiceprint))
    .await
    .unwrap_or_default();
  Ok(Home { live, key_configured, key_masked, sessions, voiceprint })
}

#[tauri::command]
pub async fn always_on_transcribe(
  app: AppHandle,
  state: State<'_, Arc<AlwaysOnState>>,
  chunk_ids: Vec<String>,
  force: Option<bool>,
) -> Result<usize, String> {
  if memo_api_key(&app).is_none() {
    return Err("尚未配置百炼 Key：请到「设置 › 备忘录与英语角 › 百炼 Key」配置".into());
  }
  let root = state.root.clone();
  let ids = chunk_ids.clone();
  let selected: Vec<String> = tokio::task::spawn_blocking(move || {
    store::select_transcribable(&root, &ids, force.unwrap_or(false))
  })
  .await
  .map_err(|e| format!("准备转写失败：{e}"))??;
  if selected.is_empty() {
    return Ok(0);
  }
  asr::kick(app.clone(), state.inner().clone(), selected.clone());
  Ok(selected.len())
}

#[tauri::command]
pub async fn always_on_delete(
  app: AppHandle,
  state: State<'_, Arc<AlwaysOnState>>,
  chunk_ids: Vec<String>,
) -> Result<usize, String> {
  let live = live_status(&app).await.unwrap_or_else(|_| LiveStatus::idle());
  let root = state.root.clone();
  let ids = chunk_ids.clone();
  let active_session = if live.state == "idle" { None } else { Some(live.session_id.clone()) };
  tokio::task::spawn_blocking(move || store::delete_chunks(&root, &ids, active_session.as_deref()))
    .await
    .map_err(|e| format!("删除失败：{e}"))?
}

#[tauri::command]
pub async fn always_on_open_battery_settings(app: AppHandle) -> Result<Value, String> {
  call_plugin(&app, "openBatterySettings").await
}

fn voiceprint_result(result: Value) -> Result<Value, String> {
  if result.get("ok").and_then(Value::as_bool) == Some(true) {
    return Ok(result);
  }
  let code = result.get("code").and_then(Value::as_str).unwrap_or("");
  let message = result
    .get("error")
    .and_then(Value::as_str)
    .filter(|s| !s.trim().is_empty())
    .unwrap_or(match code {
      "voiceprint_no_templates" => "尚未注册我的声纹",
      "voiceprint_no_samples" => "没有找到声纹注册样本",
      "voiceprint_enrollment_failed" => "声纹注册失败：样本过短或无法读取",
      "chunk_not_found" => "找不到已封口的分片音频",
      _ => "端侧声纹处理失败",
    });
  Err(message.to_string())
}

/// 用 App 私有目录 `voiceprint/enroll/*.wav` 注册「我的声纹」模板（本机计算，向量不离开手机）。
#[tauri::command]
pub async fn always_on_voiceprint_enroll(app: AppHandle) -> Result<Value, String> {
  let result = call_plugin(&app, "voiceprintEnroll").await?;
  voiceprint_result(result)
}

/// 对选中的已封口分片做端侧声纹窗口分析；`chunk_ids` 为空表示全部已封口分片。返回实际分析数量。
#[tauri::command]
pub async fn always_on_voiceprint_analyze(
  app: AppHandle,
  state: State<'_, Arc<AlwaysOnState>>,
  chunk_ids: Vec<String>,
) -> Result<usize, String> {
  let root = state.root.clone();
  let ids = chunk_ids.clone();
  let targets = tokio::task::spawn_blocking(move || store::voiceprint_targets(&root, &ids))
    .await
    .map_err(|e| format!("准备声纹分析失败：{e}"))??;
  let mut analyzed = 0usize;
  for id in targets {
    let result = call_plugin_args(&app, "voiceprintAnalyze", json!({ "chunkId": id })).await?;
    voiceprint_result(result)?;
    analyzed += 1;
  }
  Ok(analyzed)
}
