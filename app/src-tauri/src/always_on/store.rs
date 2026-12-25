//! 全天录音本地账本：读 sessions/transcripts、组装页面数据、选择转写分片、删除分片。
//! 纯文件逻辑，不依赖 Tauri 运行时，可在 macOS 上做单元测试。

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::{
  ChunkFile, ChunkView, Home, LiveStatus, SessionFile, SessionView, TranscriptFile,
  VoiceprintAnalysis, VoiceprintOverview, VoiceprintThresholds,
};

pub fn sessions_dir(root: &Path) -> PathBuf {
  root.join("sessions")
}

pub fn audio_dir(root: &Path) -> PathBuf {
  root.join("audio")
}

pub fn transcripts_dir(root: &Path) -> PathBuf {
  root.join("transcripts")
}

pub fn validate_id(id: &str) -> Result<(), String> {
  if id.is_empty() || id.len() > 128 {
    return Err("分片标识无效".into());
  }
  if !id
    .chars()
    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
  {
    return Err("分片标识无效".into());
  }
  Ok(())
}

pub fn chunk_audio_path(root: &Path, chunk_id: &str) -> PathBuf {
  audio_dir(root).join(format!("{chunk_id}.wav"))
}

pub fn transcript_path(root: &Path, chunk_id: &str) -> PathBuf {
  transcripts_dir(root).join(format!("{chunk_id}.json"))
}

fn voiceprint_dir(root: &Path) -> PathBuf {
  root.join("voiceprint")
}

fn voiceprint_analysis_path(root: &Path, chunk_id: &str) -> PathBuf {
  voiceprint_dir(root).join("analysis").join(format!("{chunk_id}.json"))
}

/// 读取一个分片的声纹试点分析；文件不存在/损坏时返回 None（不阻塞页面）。
pub fn read_voiceprint_analysis(root: &Path, chunk_id: &str) -> Option<VoiceprintAnalysis> {
  if validate_id(chunk_id).is_err() {
    return None;
  }
  let text = fs::read_to_string(voiceprint_analysis_path(root, chunk_id)).ok()?;
  serde_json::from_str::<VoiceprintAnalysis>(&text).ok()
}

/// 首页声纹试点概览：已注册模板/注册样本/已分析分片的数量；不读取向量内容。
pub fn voiceprint_overview(root: &Path) -> VoiceprintOverview {
  let dir = voiceprint_dir(root);
  let mut overview = VoiceprintOverview::default();
  if let Ok(text) = fs::read_to_string(dir.join("templates.json")) {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
      overview.enrolled = value
        .get("myTemplates")
        .and_then(|v| v.as_array())
        .map(|a| a.len() as i64)
        .unwrap_or(0);
      overview.model = value.get("model").and_then(|v| v.as_str()).unwrap_or("").to_string();
      overview.calibrated = value.get("calibrated").and_then(|v| v.as_bool()).unwrap_or(false);
      if let Some(t) = value.get("thresholds") {
        overview.thresholds = VoiceprintThresholds {
          me: t.get("me").and_then(|v| v.as_f64()).unwrap_or(0.62),
          other: t.get("other").and_then(|v| v.as_f64()).unwrap_or(0.45),
        };
      }
    }
  }
  if overview.thresholds.me == 0.0 && overview.thresholds.other == 0.0 {
    overview.thresholds = VoiceprintThresholds { me: 0.62, other: 0.45 };
  }
  overview.samples = fs::read_dir(dir.join("enroll"))
    .map(|entries| {
      entries
        .flatten()
        .filter(|e| {
          let name = e.file_name().to_string_lossy().to_ascii_lowercase();
          e.path().is_file() && name.ends_with(".wav")
        })
        .count() as i64
    })
    .unwrap_or(0);
  overview.analyzed = fs::read_dir(dir.join("analysis"))
    .map(|entries| {
      entries
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
        .count() as i64
    })
    .unwrap_or(0);
  overview
}

/// 校验并选出要分析的已封口分片；`ids` 为空表示全部已封口分片。
pub fn voiceprint_targets(root: &Path, ids: &[String]) -> Result<Vec<String>, String> {
  let sessions = read_sessions(root);
  if ids.is_empty() {
    return Ok(
      sessions
        .iter()
        .flat_map(|s| s.chunks.iter())
        .filter(|c| c.sealed && chunk_audio_path(root, &c.id).is_file())
        .map(|c| c.id.clone())
        .collect(),
    );
  }
  let mut seen = HashSet::new();
  let mut out = Vec::new();
  for id in ids {
    validate_id(id)?;
    if !seen.insert(id.clone()) {
      continue;
    }
    let Some(chunk) = sessions.iter().flat_map(|s| s.chunks.iter()).find(|c| &c.id == id) else {
      return Err(format!("找不到分片 {id}"));
    };
    if !chunk.sealed {
      return Err("还有未封口的分片，请先结束录音或等待封口".into());
    }
    if !chunk_audio_path(root, id).is_file() {
      return Err(format!("音频文件不存在：{id}"));
    }
    out.push(id.clone());
  }
  Ok(out)
}

pub fn read_transcript(root: &Path, chunk_id: &str) -> Option<TranscriptFile> {
  if validate_id(chunk_id).is_err() {
    return None;
  }
  let text = fs::read_to_string(transcript_path(root, chunk_id)).ok()?;
  serde_json::from_str::<TranscriptFile>(&text).ok()
}

pub fn write_transcript(root: &Path, transcript: &TranscriptFile) -> Result<(), String> {
  validate_id(&transcript.chunk_id)?;
  let dir = transcripts_dir(root);
  fs::create_dir_all(&dir).map_err(|e| format!("创建转写目录失败：{e}"))?;
  let path = transcript_path(root, &transcript.chunk_id);
  let tmp = path.with_extension("json.tmp");
  let body = serde_json::to_string_pretty(transcript).map_err(|e| e.to_string())?;
  fs::write(&tmp, body).map_err(|e| format!("写入转写结果失败：{e}"))?;
  if path.exists() {
    let _ = fs::remove_file(&path);
  }
  fs::rename(&tmp, &path).map_err(|e| format!("保存转写结果失败：{e}"))
}

pub fn read_sessions(root: &Path) -> Vec<SessionFile> {
  let dir = sessions_dir(root);
  let Ok(entries) = fs::read_dir(&dir) else {
    return Vec::new();
  };
  let mut sessions = Vec::new();
  for entry in entries.flatten() {
    let path = entry.path();
    if path.extension().and_then(|e| e.to_str()) != Some("json") {
      continue;
    }
    let Ok(text) = fs::read_to_string(&path) else {
      continue;
    };
    match serde_json::from_str::<SessionFile>(&text) {
      Ok(mut session) => {
        if session.session_id.is_empty() {
          session.session_id = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
        }
        sessions.push(session);
      }
      Err(error) => {
        // 不打印音频/正文；只报文件名与错误类型。
        eprintln!("[always-on] 跳过无法解析的 session {}: {error}", path.display());
      }
    }
  }
  sessions.sort_by(|a, b| b.started_at.cmp(&a.started_at));
  sessions
}

fn write_session(root: &Path, session: &SessionFile) -> Result<(), String> {
  let dir = sessions_dir(root);
  fs::create_dir_all(&dir).map_err(|e| format!("创建会话目录失败：{e}"))?;
  let path = dir.join(format!("{}.json", session.session_id));
  let tmp = path.with_extension("json.tmp");
  let body = serde_json::to_string_pretty(session).map_err(|e| e.to_string())?;
  fs::write(&tmp, body).map_err(|e| format!("写入会话失败：{e}"))?;
  if path.exists() {
    let _ = fs::remove_file(&path);
  }
  fs::rename(&tmp, &path).map_err(|e| format!("保存会话失败：{e}"))
}

pub fn build_sessions(root: &Path) -> Vec<SessionView> {
  read_sessions(root)
    .into_iter()
    .map(|session| {
      let chunks = session
        .chunks
        .iter()
        .map(|chunk| chunk_view(root, &session.session_id, chunk))
        .collect();
      SessionView {
        session_id: session.session_id,
        started_at: session.started_at,
        ended_at: session.ended_at,
        state: session.state,
        stop_reason: session.stop_reason,
        input_device: session.input_device,
        audio_source: session.audio_source,
        recording_ms: session.recording_ms,
        processed_ms: session.processed_ms,
        speech_ms: session.speech_ms,
        saved_ms: session.saved_ms,
        discarded_ms: session.discarded_ms,
        file_count: session.file_count,
        total_bytes: session.total_bytes,
        gaps: session.gaps,
        events: session.events,
        chunks,
      }
    })
    .collect()
}

fn chunk_view(root: &Path, session_id: &str, chunk: &ChunkFile) -> ChunkView {
  let transcript = read_transcript(root, &chunk.id);
  let voiceprint = read_voiceprint_analysis(root, &chunk.id);
  ChunkView {
    id: chunk.id.clone(),
    session_id: session_id.to_string(),
    seq: chunk.seq,
    sealed: chunk.sealed,
    started_at: chunk.started_at,
    ended_at: chunk.ended_at,
    duration_ms: chunk.duration_ms,
    bytes: chunk.bytes,
    speech_ms: chunk.speech_ms,
    file_name: chunk.file_name.clone(),
    file_path: chunk_audio_path(root, &chunk.id).to_string_lossy().into_owned(),
    segments: chunk.segments.clone(),
    transcript,
    voiceprint,
  }
}

pub fn build_home(root: &Path, live: LiveStatus, key_configured: bool, key_masked: Option<String>) -> Home {
  Home {
    live,
    key_configured,
    key_masked,
    sessions: build_sessions(root),
    voiceprint: voiceprint_overview(root),
  }
}

fn find_chunk(session: &SessionFile, chunk_id: &str) -> Option<ChunkFile> {
  session.chunks.iter().find(|chunk| chunk.id == chunk_id).cloned()
}

pub fn find_chunk_any(root: &Path, chunk_id: &str) -> Option<(SessionFile, ChunkFile)> {
  if validate_id(chunk_id).is_err() {
    return None;
  }
  for session in read_sessions(root) {
    if let Some(chunk) = find_chunk(&session, chunk_id) {
      return Some((session, chunk));
    }
  }
  None
}

/// 选出本次可以转写的分片：必须封口、音频文件存在、id 去重且合法。
/// `force=false` 时跳过已经 `done` 的分片；`force=true` 重新转写。
pub fn select_transcribable(root: &Path, chunk_ids: &[String], force: bool) -> Result<Vec<String>, String> {
  let mut seen = HashSet::new();
  let mut selected = Vec::new();
  let sessions = read_sessions(root);
  for id in chunk_ids {
    validate_id(id)?;
    if !seen.insert(id.clone()) {
      continue;
    }
    let Some(session) = sessions.iter().find(|s| s.chunks.iter().any(|c| &c.id == id)) else {
      return Err(format!("找不到分片 {id}"));
    };
    let Some(chunk) = session.chunks.iter().find(|c| &c.id == id) else {
      continue;
    };
    if !chunk.sealed {
      return Err("还有未封口的录音分片，请先停止录音或等待封口".into());
    }
    if !chunk_audio_path(root, id).is_file() {
      return Err(format!("音频文件不存在：{id}"));
    }
    if !force {
      if let Some(t) = read_transcript(root, id) {
        if t.status == "done" || t.status == "running" {
          continue;
        }
      }
    }
    selected.push(id.clone());
  }
  Ok(selected)
}

/// 删除指定分片（单条/当天/全部由前端传入 id 列表）。正在录音会话中的分片拒绝删除。
/// 删除音频、转写结果并从 session 账本移除；空会话整份删除。
pub fn delete_chunks(root: &Path, chunk_ids: &[String], active_session: Option<&str>) -> Result<usize, String> {
  let mut targets = HashSet::new();
  for id in chunk_ids {
    validate_id(id)?;
    targets.insert(id.clone());
  }
  if targets.is_empty() {
    return Ok(0);
  }
  let mut removed = 0usize;
  for mut session in read_sessions(root) {
    let hit: Vec<&String> = targets
      .iter()
      .filter(|id| session.chunks.iter().any(|chunk| &chunk.id == *id))
      .collect();
    if hit.is_empty() {
      continue;
    }
    if session.state == "recording" || session.state == "paused" {
      return Err("正在录音的会话不能删除，请先结束录音".into());
    }
    if active_session.is_some_and(|id| id == session.session_id) {
      return Err("正在录音的会话不能删除，请先结束录音".into());
    }
    for id in &hit {
      let wav = chunk_audio_path(root, id);
      if wav.exists() {
        fs::remove_file(&wav).map_err(|e| format!("删除音频失败：{e}"))?;
      }
      let transcript = transcript_path(root, id);
      if transcript.exists() {
        let _ = fs::remove_file(&transcript);
      }
      let analysis = voiceprint_analysis_path(root, id);
      if analysis.exists() {
        let _ = fs::remove_file(&analysis);
      }
    }
    session.chunks.retain(|chunk| !targets.contains(&chunk.id));
    removed += hit.len();

    let total_bytes: i64 = session.chunks.iter().map(|c| c.bytes).sum();
    let speech_ms: i64 = session.chunks.iter().map(|c| c.speech_ms).sum();
    session.total_bytes = total_bytes;
    session.saved_ms = total_bytes / 32;
    session.speech_ms = speech_ms;
    session.file_count = session.chunks.len() as i64;
    session.discarded_ms = (session.processed_ms - session.saved_ms).max(0);

    let path = sessions_dir(root).join(format!("{}.json", session.session_id));
    if session.chunks.is_empty() {
      if path.exists() {
        let _ = fs::remove_file(&path);
      }
    } else {
      write_session(root, &session)?;
    }
  }
  Ok(removed)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::always_on::{TranscriptSegment, store};
  use std::time::{SystemTime, UNIX_EPOCH};

  fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("sidekick-always-on-{tag}-{}-{nanos}", std::process::id()));
    for d in ["sessions", "audio", "transcripts"] {
      fs::create_dir_all(root.join(d)).unwrap();
    }
    root
  }

  fn sample_session() -> SessionFile {
    let chunk = ChunkFile {
      id: "20261225-010000-001-c0001".into(),
      seq: 1,
      file_name: "audio/20261225-010000-001-c0001.wav".into(),
      sealed: true,
      started_at: 1000,
      ended_at: 4000,
      duration_ms: 3000,
      bytes: 96000,
      speech_ms: 2000,
      segments: vec![crate::always_on::SegmentFile {
        started_at: 1000,
        ended_at: 3500,
        file_offset_ms: 0,
        duration_ms: 3000,
      }],
    };
    SessionFile {
      version: 1,
      session_id: "20261225-010000-001".into(),
      started_at: 1000,
      ended_at: Some(5000),
      state: "ended".into(),
      stop_reason: Some("user_stop".into()),
      input_device: "内置麦克风".into(),
      audio_source: "VOICE_RECOGNITION".into(),
      recording_ms: 3000,
      processed_ms: 4000,
      speech_ms: 2000,
      saved_ms: 3000,
      discarded_ms: 1000,
      file_count: 1,
      total_bytes: 96000,
      gaps: vec![],
      events: vec![],
      chunks: vec![chunk],
    }
  }

  #[test]
  fn id_validation_rejects_traversal() {
    assert!(validate_id("20261225-010000-001-c0001").is_ok());
    assert!(validate_id("../../etc/passwd").is_err());
    assert!(validate_id("").is_err());
    assert!(validate_id("a/b").is_err());
  }

  #[test]
  fn reads_sessions_and_builds_home() {
    let root = temp_root("home");
    let session = sample_session();
    write_session(&root, &session).unwrap();
    fs::write(chunk_audio_path(&root, &session.chunks[0].id), b"RIFF").unwrap();
    let home = build_home(&root, LiveStatus::idle(), true, Some("sk-…1234".into()));
    assert_eq!(home.sessions.len(), 1);
    assert_eq!(home.sessions[0].chunks.len(), 1);
    assert!(home.sessions[0].chunks[0].transcript.is_none());
    assert!(home.sessions[0].chunks[0].file_path.ends_with(".wav"));
    let _ = fs::remove_dir_all(root);
  }

  #[test]
  fn transcript_roundtrip() {
    let root = temp_root("transcript");
    let t = TranscriptFile {
      chunk_id: "20261225-010000-001-c0001".into(),
      status: "done".into(),
      text: "今天天气不错".into(),
      segments: vec![TranscriptSegment { idx: 0, text: "今天天气不错".into() }],
      ..Default::default()
    };
    write_transcript(&root, &t).unwrap();
    let got = read_transcript(&root, &t.chunk_id).unwrap();
    assert_eq!(got.text, "今天天气不错");
    assert_eq!(got.status, "done");
    let _ = fs::remove_dir_all(root);
  }

  #[test]
  fn selects_only_sealed_not_done_chunks() {
    let root = temp_root("select");
    let mut session = sample_session();
    let chunk_id = session.chunks[0].id.clone();
    write_session(&root, &session).unwrap();
    fs::write(chunk_audio_path(&root, &chunk_id), b"RIFF").unwrap();
    assert_eq!(select_transcribable(&root, &[chunk_id.clone()], false).unwrap(), vec![chunk_id.clone()]);
    let mut t = TranscriptFile { chunk_id: chunk_id.clone(), status: "done".into(), ..Default::default() };
    write_transcript(&root, &t).unwrap();
    assert!(select_transcribable(&root, &[chunk_id.clone()], false).unwrap().is_empty());
    assert_eq!(select_transcribable(&root, &[chunk_id.clone()], true).unwrap(), vec![chunk_id.clone()]);
    session.chunks[0].sealed = false;
    write_session(&root, &session).unwrap();
    t.status = "failed".into();
    write_transcript(&root, &t).unwrap();
    assert!(select_transcribable(&root, &[chunk_id], true).is_err());
    let _ = fs::remove_dir_all(root);
  }

  #[test]
  fn deletes_chunk_and_empty_session() {
    let root = temp_root("delete");
    let session = sample_session();
    let id = session.chunks[0].id.clone();
    write_session(&root, &session).unwrap();
    fs::write(chunk_audio_path(&root, &id), b"RIFF").unwrap();
    let t = TranscriptFile { chunk_id: id.clone(), status: "done".into(), ..Default::default() };
    write_transcript(&root, &t).unwrap();
    assert!(delete_chunks(&root, &[id.clone()], Some(&session.session_id)).is_err());
    assert_eq!(delete_chunks(&root, &[id.clone()], None).unwrap(), 1);
    assert!(!chunk_audio_path(&root, &id).exists());
    assert!(!transcript_path(&root, &id).exists());
    assert!(store::read_sessions(&root).is_empty());
    let _ = fs::remove_dir_all(root);
  }

  #[test]
  fn voiceprint_overview_analysis_targets_and_delete() {
    let root = temp_root("voiceprint");
    let session = sample_session();
    let id = session.chunks[0].id.clone();
    write_session(&root, &session).unwrap();
    fs::write(chunk_audio_path(&root, &id), b"RIFF").unwrap();
    fs::create_dir_all(root.join("voiceprint/enroll")).unwrap();
    fs::write(root.join("voiceprint/enroll/01.wav"), b"RIFF").unwrap();
    fs::write(root.join("voiceprint/enroll/02.wav"), b"RIFF").unwrap();
    fs::write(root.join("voiceprint/enroll/readme.txt"), b"not audio").unwrap();
    fs::create_dir_all(root.join("voiceprint/analysis")).unwrap();
    fs::write(
      root.join("voiceprint/templates.json"),
      r#"{
        "model":"campplus_zh_16k_common",
        "calibrated":false,
        "thresholds":{"me":0.62,"other":0.45},
        "myTemplates":[{"embedding":[0.1,0.2]},{"embedding":[0.3,0.4]}]
      }"#,
    )
    .unwrap();
    fs::write(
      root.join(format!("voiceprint/analysis/{id}.json")),
      format!(
        r#"{{
          "chunkId":"{id}",
          "analyzedAt":123,
          "model":"campplus_zh_16k_common",
          "provisional":true,
          "calibrated":false,
          "thresholds":{{"me":0.62,"other":0.45}},
          "durationMs":3000,
          "spans":[{{"startMs":0,"endMs":3000,"label":"me","score":0.83,"nearestTemplate":"01"}}],
          "summary":{{"meMs":3000,"otherMs":0,"pendingMs":0,"windowMs":5000}}
        }}"#
      ),
    )
    .unwrap();

    let home = build_home(&root, LiveStatus::idle(), true, None);
    assert_eq!(home.voiceprint.enrolled, 2);
    assert_eq!(home.voiceprint.samples, 2, "只数 .wav 样本");
    assert_eq!(home.voiceprint.analyzed, 1);
    assert!(!home.voiceprint.calibrated);
    assert_eq!(home.voiceprint.thresholds.me, 0.62);
    let analysis = home.sessions[0].chunks[0].voiceprint.as_ref().expect("voiceprint analysis");
    assert_eq!(analysis.spans.len(), 1);
    assert_eq!(analysis.spans[0].label, "me");
    assert_eq!(analysis.spans[0].score, Some(0.83));
    assert_eq!(analysis.summary.me_ms, 3000);

    assert_eq!(voiceprint_targets(&root, &[]).unwrap(), vec![id.clone()]);
    assert_eq!(voiceprint_targets(&root, &[id.clone(), id.clone()]).unwrap(), vec![id.clone()]);
    assert!(voiceprint_targets(&root, &["missing".into()]).is_err());
    assert_eq!(delete_chunks(&root, &[id.clone()], None).unwrap(), 1);
    assert!(!voiceprint_analysis_path(&root, &id).exists(), "删除分片同步清理声纹分析");
    let _ = fs::remove_dir_all(root);
  }
}
