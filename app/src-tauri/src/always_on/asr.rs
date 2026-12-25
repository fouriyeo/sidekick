//! 全天录音的手机直连转写队列：单飞、分段缓存、断网可重试、只上传人声分片。

use std::path::Path;
use std::sync::Arc;

use tauri::{AppHandle, Emitter};

use super::store;
use super::{AlwaysOnState, MAX_AUDIO_PER_RUN_MS, MODEL, TranscriptFile, TranscriptSegment};

/// 5 分钟 / 16 kHz mono PCM16。
pub const SEGMENT_BYTES: usize = 5 * 60 * 16_000 * 2;

pub fn segment_ranges(len: usize) -> Vec<(usize, usize)> {
  let mut ranges = Vec::new();
  let mut start = 0usize;
  while start < len {
    let end = (start + SEGMENT_BYTES).min(len);
    ranges.push((start, end));
    start = end;
  }
  ranges
}

fn now_ms() -> i64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map(|d| d.as_millis() as i64)
    .unwrap_or(0)
}

fn emit_progress(app: &AppHandle, chunk_id: &str, status: &str, error: Option<&str>) {
  let _ = app.emit(
    "always-on",
    serde_json::json!({
      "kind": "transcript",
      "chunkId": chunk_id,
      "status": status,
      "error": error,
    }),
  );
}

fn fail_transcript(app: &AppHandle, root: &Path, chunk_id: &str, existing: Option<TranscriptFile>, error: String, audio_ms: i64) {
  let mut t = existing.unwrap_or_default();
  t.chunk_id = chunk_id.to_string();
  t.status = "failed".into();
  t.error = Some(error);
  t.updated_at = now_ms();
  t.model = MODEL.into();
  t.audio_ms = audio_ms;
  let _ = store::write_transcript(root, &t);
  emit_progress(app, chunk_id, &t.status, t.error.as_deref());
}

pub fn kick(app: AppHandle, state: Arc<AlwaysOnState>, chunk_ids: Vec<String>) {
  tauri::async_runtime::spawn(async move {
    run_queue(app, state, chunk_ids).await;
  });
}

pub async fn run_queue(app: AppHandle, state: Arc<AlwaysOnState>, chunk_ids: Vec<String>) {
  let _guard = state.processing.lock().await;
  let root = state.root.clone();
  let mut budget_used_ms = 0i64;
  for id in chunk_ids {
    let Some((_session, chunk)) = store::find_chunk_any(&root, &id) else {
      continue;
    };
    if chunk.duration_ms + budget_used_ms > MAX_AUDIO_PER_RUN_MS {
      fail_transcript(
        &app,
        &root,
        &id,
        store::read_transcript(&root, &id),
        format!(
          "单次转写音频超过本地保护上限（{} 分钟），请分批后再试",
          MAX_AUDIO_PER_RUN_MS / 60_000
        ),
        chunk.duration_ms,
      );
      continue;
    }
    budget_used_ms += chunk.duration_ms;
    if let Err(error) = process_one(&app, &root, &id).await {
      eprintln!("[always-on] 转写 {id} 中止: {error}");
    }
  }
}

async fn process_one(app: &AppHandle, root: &Path, chunk_id: &str) -> Result<(), String> {
  let Some((_session, chunk)) = store::find_chunk_any(root, chunk_id) else {
    return Err("找不到分片".into());
  };
  if !chunk.sealed {
    return Err("分片尚未封口".into());
  }
  let existing = store::read_transcript(root, chunk_id);
  if existing.as_ref().is_some_and(|t| t.status == "done") {
    return Ok(());
  }
  let audio_ms = (chunk.bytes / 32).max(0);
  let Some(key) = super::memo_api_key(app) else {
    fail_transcript(
      app,
      root,
      chunk_id,
      existing,
      "没有可用的百炼 Key，请到「设置 › 备忘录与英语角 › 百炼 Key」配置".into(),
      audio_ms,
    );
    return Ok(());
  };
  let path = store::chunk_audio_path(root, chunk_id);
  let pcm = match crate::memo::wav::read_pcm(&path) {
    Ok(pcm) => pcm,
    Err(error) => {
      fail_transcript(app, root, chunk_id, existing, format!("读取录音失败：{error}"), audio_ms);
      return Ok(());
    }
  };
  if pcm.is_empty() {
    fail_transcript(app, root, chunk_id, existing, "录音是空的".into(), 0);
    return Ok(());
  }
  let ranges = segment_ranges(pcm.len());
  let mut transcript = existing.unwrap_or_default();
  transcript.chunk_id = chunk_id.to_string();
  transcript.status = "running".into();
  transcript.error = None;
  transcript.updated_at = now_ms();
  transcript.model = MODEL.into();
  transcript.audio_ms = (pcm.len() / 32) as i64;
  transcript.segments.sort_by_key(|s| s.idx);
  // 模型/音频变化或强制重试时，仅复用索引仍合法且非空的旧段文本。
  transcript.segments.retain(|s| s.idx < ranges.len() && !s.text.trim().is_empty());
  transcript.done_ms = sum_done_ms(&transcript, &ranges);
  store::write_transcript(root, &transcript)?;
  emit_progress(app, chunk_id, "running", None);

  for (idx, (start, end)) in ranges.iter().enumerate() {
    if transcript.segments.iter().any(|s| s.idx == idx) {
      continue;
    }
    match transcribe_segment(&pcm[*start..*end], &key).await {
      Ok(text) => {
        transcript.segments.push(TranscriptSegment { idx, text: text.trim().to_string() });
        transcript.segments.sort_by_key(|s| s.idx);
        transcript.text = join_segments(&transcript.segments);
        transcript.done_ms = sum_done_ms(&transcript, &ranges);
        transcript.updated_at = now_ms();
        store::write_transcript(root, &transcript)?;
        emit_progress(app, chunk_id, "running", None);
      }
      Err((offline, message)) => {
        transcript.status = if offline { "offline".into() } else { "failed".into() };
        transcript.error = Some(message);
        transcript.updated_at = now_ms();
        transcript.text = join_segments(&transcript.segments);
        store::write_transcript(root, &transcript)?;
        emit_progress(app, chunk_id, &transcript.status, transcript.error.as_deref());
        return Ok(());
      }
    }
  }
  transcript.status = "done".into();
  transcript.error = None;
  transcript.text = join_segments(&transcript.segments);
  transcript.done_ms = sum_done_ms(&transcript, &ranges);
  transcript.updated_at = now_ms();
  store::write_transcript(root, &transcript)?;
  emit_progress(app, chunk_id, "done", None);
  Ok(())
}

fn sum_done_ms(transcript: &TranscriptFile, ranges: &[(usize, usize)]) -> i64 {
  let mut total = 0i64;
  for seg in &transcript.segments {
    if let Some((start, end)) = ranges.get(seg.idx) {
      total += ((end - start) / 32) as i64;
    }
  }
  total
}

fn join_segments(segments: &[TranscriptSegment]) -> String {
  let mut sorted: Vec<&TranscriptSegment> = segments.iter().collect();
  sorted.sort_by_key(|s| s.idx);
  sorted
    .iter()
    .map(|s| s.text.trim())
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("\n")
}

#[cfg(mobile)]
async fn transcribe_segment(pcm: &[u8], key: &str) -> Result<String, (bool, String)> {
  match crate::memo::mobile::cloud::transcribe(pcm, key).await {
    Ok(text) => Ok(text),
    Err(error) => Err((error.is_offline(), error.message)),
  }
}

#[cfg(not(mobile))]
async fn transcribe_segment(_pcm: &[u8], _key: &str) -> Result<String, (bool, String)> {
  Err((false, "当前平台不支持手机直连转写".into()))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn splits_into_five_minute_ranges() {
    let ranges = segment_ranges(SEGMENT_BYTES * 2 + 100);
    assert_eq!(ranges.len(), 3);
    assert_eq!(ranges[0], (0, SEGMENT_BYTES));
    assert_eq!(ranges[1], (SEGMENT_BYTES, SEGMENT_BYTES * 2));
    assert_eq!(ranges[2], (SEGMENT_BYTES * 2, SEGMENT_BYTES * 2 + 100));
    assert!(segment_ranges(0).is_empty());
  }

  #[test]
  fn joins_segments_in_index_order() {
    let segs = vec![
      TranscriptSegment { idx: 1, text: " 第二段 ".into() },
      TranscriptSegment { idx: 0, text: "第一段".into() },
      TranscriptSegment { idx: 2, text: "  ".into() },
    ];
    assert_eq!(join_segments(&segs), "第一段\n第二段");
  }
}
