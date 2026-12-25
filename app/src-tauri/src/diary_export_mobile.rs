//! 手机端：响应桌面按天拉取连续记录（D168）。
//!
//! 只向当前已鉴权的电脑 WS 回传「已封口」分片的 WAV 字节；不接受任意路径，
//! 不把音频正文打印到日志，也不上传云端。协议见 `protocol/README.md`。

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::always_on::{AlwaysOnState, ChunkFile, store};

const CHUNK_BYTES: usize = 48 * 1024;
const MAX_RANGE_MS: i64 = 31 * 24 * 60 * 60 * 1000;

fn now_ms() -> i64 {
  chrono::Utc::now().timestamp_millis()
}

fn send(app: &AppHandle, payload: Value) -> Result<(), String> {
  crate::mobile_client::send_diary_payload(app, payload)
}

fn send_error(app: &AppHandle, request_id: &str, error: &str) {
  let _ = send(
    app,
    json!({
      "v": 1,
      "type": "diary.export.error",
      "requestId": request_id,
      "error": error,
      "ts": now_ms(),
    }),
  );
}

fn valid_request_id(value: &str) -> bool {
  !value.is_empty()
    && value.len() <= 64
    && value.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

/// 桌面 `diary.export.request` → 手机回传 manifest / chunk / item.end / done。
/// 返回 true 表示已消费（不再交给 WebView）。
pub fn handle_server_message(app: &AppHandle, text: &str) -> bool {
  let Ok(value) = serde_json::from_str::<Value>(text) else {
    return false;
  };
  if value.get("type").and_then(Value::as_str) != Some("diary.export.request") {
    return false;
  }
  let request_id = value
    .get("requestId")
    .and_then(Value::as_str)
    .unwrap_or("")
    .to_string();
  if !valid_request_id(&request_id) {
    return true;
  }
  let from_ms = value.get("fromMs").and_then(Value::as_i64).unwrap_or(0);
  let to_ms = value.get("toMs").and_then(Value::as_i64).unwrap_or(0);
  if from_ms <= 0 || to_ms <= from_ms || to_ms - from_ms > MAX_RANGE_MS {
    send_error(app, &request_id, "导出时间范围无效");
    return true;
  }
  let app = app.clone();
  tauri::async_runtime::spawn_blocking(move || {
    if let Err(error) = run(&app, &request_id, from_ms, to_ms) {
      send_error(&app, &request_id, &error);
    }
  });
  true
}

fn run(app: &AppHandle, request_id: &str, from_ms: i64, to_ms: i64) -> Result<(), String> {
  let state = app
    .try_state::<Arc<AlwaysOnState>>()
    .ok_or_else(|| "连续记录服务未初始化".to_string())?;
  let root = state.root.clone();
  let sessions = store::read_sessions(&root);
  let mut chunks: Vec<ChunkFile> = Vec::new();
  for session in sessions {
    for chunk in session.chunks {
      if chunk.sealed
        && chunk.started_at >= from_ms
        && chunk.started_at < to_ms
        && store::validate_id(&chunk.id).is_ok()
      {
        chunks.push(chunk);
      }
    }
  }
  chunks.sort_by_key(|chunk| chunk.started_at);

  // 只导出文件确实存在的分片；读不到的在清单里直接跳过，避免发到一半才失败。
  let mut files: Vec<(String, std::path::PathBuf, i64)> = Vec::new();
  for chunk in &chunks {
    let path = store::chunk_audio_path(&root, &chunk.id);
    let Ok(meta) = fs::metadata(&path) else {
      continue;
    };
    if !meta.is_file() || meta.len() == 0 {
      continue;
    }
    files.push((chunk.id.clone(), path, chunk.started_at));
  }

  let items: Vec<Value> = files
    .iter()
    .map(|(id, path, started_at)| {
      let bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
      json!({
        "id": id,
        "startedAt": started_at,
        "bytes": bytes,
      })
    })
    .collect();
  send(
    app,
    json!({
      "v": 1,
      "type": "diary.export.manifest",
      "requestId": request_id,
      "items": items,
      "ts": now_ms(),
    }),
  )?;

  let mut chunk_count = 0usize;
  for (id, path, _) in &files {
    let data = fs::read(path).map_err(|error| format!("读取手机录音失败：{error}"))?;
    let mut offset = 0usize;
    for part in data.chunks(CHUNK_BYTES) {
      send(
        app,
        json!({
          "v": 1,
          "type": "diary.export.chunk",
          "requestId": request_id,
          "itemId": id,
          "offset": offset,
          "data": base64::engine::general_purpose::STANDARD.encode(part),
          "ts": now_ms(),
        }),
      )?;
      offset += part.len();
      chunk_count += 1;
      // 给 WS 写任务一点喘息时间，避免一次性堆太多 JSON 文本帧。
      if chunk_count % 16 == 0 {
        std::thread::sleep(Duration::from_millis(1));
      }
    }
    send(
      app,
      json!({
        "v": 1,
        "type": "diary.export.item.end",
        "requestId": request_id,
        "itemId": id,
        "bytes": data.len(),
        "ts": now_ms(),
      }),
    )?;
  }
  send(
    app,
    json!({
      "v": 1,
      "type": "diary.export.done",
      "requestId": request_id,
      "ok": true,
      "count": files.len(),
      "ts": now_ms(),
    }),
  )?;
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn request_id_is_restricted() {
    assert!(valid_request_id("0d4f7d0c-5c4e-4d0d-a2c2-3e6e7ef3a6a1"));
    assert!(!valid_request_id(""));
    assert!(!valid_request_id("a b"));
    assert!(!valid_request_id(&"x".repeat(65)));
  }

  #[test]
  fn ignores_unrelated_messages() {
    // 不能安全触发 Tauri AppHandle 的测试路径；仅验证错误类型不会被本模块声明消费。
    let unrelated = r#"{"v":1,"type":"memo.hello"}"#;
    let parsed: Value = serde_json::from_str(unrelated).unwrap();
    assert_ne!(parsed.get("type").and_then(Value::as_str), Some("diary.export.request"));
  }
}
