//! 机主声纹：本地 CAM++ 注册与打分。
//!
//! 最小闭环：
//! - 设置页点「录 3 段」后，接下来 3 次正常语音输入不落字，只把整段 PCM 算成
//!   embedding 存进本机模板；
//! - 之后每次语音收尾，用整段 PCM 和模板算 cosine；低于阈值只复制、不粘贴。
//!
//! 只做桌面。模型和模板都在本机，不上传；Android 编译成 `unsupported` 空实现。
//! 不建独立的录音页：注册复用手机/电脑现有的 `mic.start` 采集链路，保证注册与
//! 使用是同一个麦克风。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::app_paths;

const MODEL_FILE: &str = "campplus.onnx";
const PROFILE_FILE: &str = "voiceprint.json";
const MODEL_DIR: &str = "models";
const SAMPLE_RATE: u32 = 16_000;
const REQUIRED_SAMPLES: usize = 3;
const MIN_ENROLL_MS: u64 = 1_500;
const MIN_SCORE_MS: u64 = 500;
const DEFAULT_THRESHOLD: f32 = 0.75;
const MIN_THRESHOLD: f32 = 0.50;
const MAX_THRESHOLD: f32 = 0.95;

#[cfg(target_os = "macos")]
type Engine = Arc<sherpa_onnx::SpeakerEmbeddingExtractor>;
#[cfg(not(target_os = "macos"))]
type Engine = ();

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VoiceprintProfile {
    version: u32,
    dim: usize,
    threshold: f32,
    enabled: bool,
    samples: usize,
    centroid: Vec<f32>,
    updated_at: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceprintStatus {
    pub supported: bool,
    pub model_present: bool,
    pub enrolled: bool,
    pub enabled: bool,
    pub threshold: f32,
    pub samples: usize,
    pub required: usize,
    pub enrolling: bool,
    pub enroll_remaining: usize,
    pub model_path: String,
    pub updated_at: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceDecision {
    Owner,
    Other,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct VoiceScore {
    pub score: f32,
    pub decision: VoiceDecision,
}

#[derive(Clone, Debug)]
pub struct EnrollProgress {
    pub saved: bool,
    pub samples: usize,
    pub required: usize,
}

pub struct VoiceprintService {
    app: AppHandle,
    model_path: PathBuf,
    profile_path: PathBuf,
    profile: Mutex<Option<VoiceprintProfile>>,
    engine: Mutex<Option<Engine>>,
    enroll_remaining: AtomicUsize,
    enroll_samples: Mutex<Vec<Vec<f32>>>,
}

impl VoiceprintService {
    pub fn new(app: AppHandle) -> Arc<Self> {
        let data = app_paths::data_dir();
        let model_path = data.join(MODEL_DIR).join(MODEL_FILE);
        let profile_path = data.join(PROFILE_FILE);
        let profile = load_profile(&profile_path);
        Arc::new(Self {
            app,
            model_path,
            profile_path,
            profile: Mutex::new(profile),
            engine: Mutex::new(None),
            enroll_remaining: AtomicUsize::new(0),
            enroll_samples: Mutex::new(Vec::new()),
        })
    }

    pub fn status(&self) -> VoiceprintStatus {
        let profile = self.profile.lock().unwrap();
        let enrolled = profile.is_some();
        let enabled = profile.as_ref().map(|item| item.enabled).unwrap_or(false);
        let threshold = profile
            .as_ref()
            .map(|item| item.threshold)
            .unwrap_or(DEFAULT_THRESHOLD);
        let samples = profile.as_ref().map(|item| item.samples).unwrap_or(0);
        let updated_at = profile.as_ref().map(|item| item.updated_at);
        let remaining = self.enroll_remaining.load(Ordering::Relaxed);
        VoiceprintStatus {
            supported: cfg!(target_os = "macos"),
            model_present: self.model_path.is_file(),
            enrolled,
            enabled,
            threshold,
            samples,
            required: REQUIRED_SAMPLES,
            enrolling: remaining > 0,
            enroll_remaining: remaining,
            model_path: self.model_path.to_string_lossy().to_string(),
            updated_at,
        }
    }

    pub fn is_enrolling(&self) -> bool {
        self.enroll_remaining.load(Ordering::Relaxed) > 0
    }

    pub fn arm_enroll(&self, count: usize) -> Result<VoiceprintStatus, String> {
        if !cfg!(target_os = "macos") {
            return Err("voiceprint_unsupported".to_string());
        }
        if !self.model_path.is_file() {
            return Err("voiceprint_model_missing".to_string());
        }
        let count = count.clamp(1, 10);
        self.enroll_samples.lock().unwrap().clear();
        self.enroll_remaining.store(count, Ordering::Relaxed);
        self.emit();
        Ok(self.status())
    }

    pub fn cancel_enroll(&self) -> VoiceprintStatus {
        self.enroll_remaining.store(0, Ordering::Relaxed);
        self.enroll_samples.lock().unwrap().clear();
        self.emit();
        self.status()
    }

    /// 注册一段：不落字、不进剪贴板，只存 embedding。第三段成功后写模板。
    pub fn enroll(&self, pcm: &[u8]) -> Result<EnrollProgress, String> {
        let remaining = self.enroll_remaining.load(Ordering::Relaxed);
        if remaining == 0 {
            return Err("voiceprint_not_enrolling".to_string());
        }

        let (duration_ms, rms, peak) = audio_metrics(pcm);
        if duration_ms < MIN_ENROLL_MS {
            return Err("voiceprint_too_short".to_string());
        }
        if rms < 0.004 {
            return Err("voiceprint_too_quiet".to_string());
        }
        if peak >= 0.99 {
            return Err("voiceprint_clipping".to_string());
        }

        let embedding = self.extract(pcm)?;
        let mut samples = self.enroll_samples.lock().unwrap();
        samples.push(embedding);
        let collected = samples.len();
        let next = remaining.saturating_sub(1);
        self.enroll_remaining.store(next, Ordering::Relaxed);

        if next > 0 {
            drop(samples);
            self.emit();
            return Ok(EnrollProgress {
                saved: false,
                samples: collected,
                required: REQUIRED_SAMPLES,
            });
        }

        let centroid = centroid(&samples);
        let threshold = self
            .profile
            .lock()
            .unwrap()
            .as_ref()
            .map(|item| item.threshold)
            .unwrap_or(DEFAULT_THRESHOLD);
        let profile = VoiceprintProfile {
            version: 1,
            dim: centroid.len(),
            threshold,
            enabled: true,
            samples: collected,
            centroid,
            updated_at: now_ms(),
        };
        save_profile(&self.profile_path, &profile)?;
        *self.profile.lock().unwrap() = Some(profile);
        samples.clear();
        drop(samples);
        self.emit();
        Ok(EnrollProgress {
            saved: true,
            samples: collected,
            required: REQUIRED_SAMPLES,
        })
    }

    /// 返回 `None` 表示没启用/没注册；`Some(Unknown)` 表示这段不参与门控（太短、
    /// 模型缺失等），调用方按正常插入处理。
    pub fn evaluate(&self, pcm: &[u8]) -> Option<VoiceScore> {
        let profile = self.profile.lock().unwrap().clone()?;
        if !profile.enabled {
            return None;
        }
        let (duration_ms, _, _) = audio_metrics(pcm);
        if duration_ms < MIN_SCORE_MS {
            return Some(VoiceScore {
                score: 0.0,
                decision: VoiceDecision::Unknown,
            });
        }
        let embedding = match self.extract(pcm) {
            Ok(embedding) => embedding,
            Err(code) => {
                eprintln!("[voiceprint] extract failed: {code}");
                return Some(VoiceScore {
                    score: 0.0,
                    decision: VoiceDecision::Unknown,
                });
            }
        };
        let score = cosine_similarity(&embedding, &profile.centroid);
        Some(VoiceScore {
            score,
            decision: decide(score, profile.threshold),
        })
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<VoiceprintStatus, String> {
        let mut guard = self.profile.lock().unwrap();
        let Some(profile) = guard.as_mut() else {
            return Err("voiceprint_not_enrolled".to_string());
        };
        profile.enabled = enabled;
        profile.updated_at = now_ms();
        let next = profile.clone();
        save_profile(&self.profile_path, &next)?;
        drop(guard);
        self.emit();
        Ok(self.status())
    }

    pub fn set_threshold(&self, threshold: f32) -> Result<VoiceprintStatus, String> {
        if !threshold.is_finite() {
            return Err("invalid_threshold".to_string());
        }
        let threshold = threshold.clamp(MIN_THRESHOLD, MAX_THRESHOLD);
        let mut guard = self.profile.lock().unwrap();
        let Some(profile) = guard.as_mut() else {
            return Err("voiceprint_not_enrolled".to_string());
        };
        profile.threshold = threshold;
        profile.updated_at = now_ms();
        let next = profile.clone();
        save_profile(&self.profile_path, &next)?;
        drop(guard);
        self.emit();
        Ok(self.status())
    }

    pub fn delete(&self) -> Result<VoiceprintStatus, String> {
        if self.profile_path.exists() {
            fs::remove_file(&self.profile_path).map_err(|error| error.to_string())?;
        }
        *self.profile.lock().unwrap() = None;
        self.enroll_remaining.store(0, Ordering::Relaxed);
        self.enroll_samples.lock().unwrap().clear();
        self.emit();
        Ok(self.status())
    }

    fn emit(&self) {
        let _ = self.app.emit("voiceprint-changed", self.status());
    }

    fn extract(&self, pcm: &[u8]) -> Result<Vec<f32>, String> {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = pcm;
            return Err("voiceprint_unsupported".to_string());
        }
        #[cfg(target_os = "macos")]
        {
            let samples = pcm16_to_f32(pcm);
            let engine = self.ensure_engine()?;
            let stream = engine
                .create_stream()
                .ok_or_else(|| "voiceprint_stream_failed".to_string())?;
            stream.accept_waveform(SAMPLE_RATE as i32, &samples);
            stream.input_finished();
            if !engine.is_ready(&stream) {
                return Err("voiceprint_too_short".to_string());
            }
            let mut embedding = engine
                .compute(&stream)
                .ok_or_else(|| "voiceprint_embedding_failed".to_string())?;
            normalize(&mut embedding);
            Ok(embedding)
        }
    }

    #[cfg(target_os = "macos")]
    fn ensure_engine(&self) -> Result<Engine, String> {
        let mut guard = self.engine.lock().unwrap();
        if let Some(engine) = guard.as_ref() {
            return Ok(engine.clone());
        }
        if !self.model_path.is_file() {
            return Err("voiceprint_model_missing".to_string());
        }
        let config = sherpa_onnx::SpeakerEmbeddingExtractorConfig {
            model: Some(self.model_path.to_string_lossy().to_string()),
            num_threads: 2,
            debug: false,
            provider: Some("cpu".to_string()),
        };
        let extractor = sherpa_onnx::SpeakerEmbeddingExtractor::create(&config)
            .ok_or_else(|| "voiceprint_model_failed".to_string())?;
        if extractor.dim() != 192 {
            return Err(format!("voiceprint_unexpected_dim:{}", extractor.dim()));
        }
        let engine = Arc::new(extractor);
        *guard = Some(engine.clone());
        Ok(engine)
    }

    #[cfg(not(target_os = "macos"))]
    fn ensure_engine(&self) -> Result<Engine, String> {
        Err("voiceprint_unsupported".to_string())
    }
}

#[tauri::command]
pub fn voiceprint_status(state: State<'_, Arc<VoiceprintService>>) -> VoiceprintStatus {
    state.status()
}

#[tauri::command]
pub fn voiceprint_arm_enroll(
    state: State<'_, Arc<VoiceprintService>>,
    samples: Option<usize>,
) -> Result<VoiceprintStatus, String> {
    state.arm_enroll(samples.unwrap_or(REQUIRED_SAMPLES))
}

#[tauri::command]
pub fn voiceprint_cancel_enroll(
    state: State<'_, Arc<VoiceprintService>>,
) -> Result<VoiceprintStatus, String> {
    Ok(state.cancel_enroll())
}

#[tauri::command]
pub fn voiceprint_set_enabled(
    state: State<'_, Arc<VoiceprintService>>,
    enabled: bool,
) -> Result<VoiceprintStatus, String> {
    state.set_enabled(enabled)
}

#[tauri::command]
pub fn voiceprint_set_threshold(
    state: State<'_, Arc<VoiceprintService>>,
    threshold: f32,
) -> Result<VoiceprintStatus, String> {
    state.set_threshold(threshold)
}

#[tauri::command]
pub fn voiceprint_delete(
    state: State<'_, Arc<VoiceprintService>>,
) -> Result<VoiceprintStatus, String> {
    state.delete()
}

fn decide(score: f32, threshold: f32) -> VoiceDecision {
    if score >= threshold {
        VoiceDecision::Owner
    } else {
        VoiceDecision::Other
    }
}

fn load_profile(path: &Path) -> Option<VoiceprintProfile> {
    let text = fs::read_to_string(path).ok()?;
    let profile: VoiceprintProfile = serde_json::from_str(&text).ok()?;
    if profile.version != 1
        || profile.dim == 0
        || profile.centroid.len() != profile.dim
        || profile.centroid.iter().any(|value| !value.is_finite())
    {
        return None;
    }
    Some(profile)
}

fn save_profile(path: &Path, profile: &VoiceprintProfile) -> Result<(), String> {
    app_paths::ensure_parent(path).map_err(|error| error.to_string())?;
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(profile).map_err(|error| error.to_string())?;
    fs::write(&tmp, text).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|error| error.to_string())?;
    Ok(())
}

fn pcm16_to_f32(pcm: &[u8]) -> Vec<f32> {
    pcm.chunks_exact(2)
        .map(|chunk| i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0)
        .collect()
}

fn audio_metrics(pcm: &[u8]) -> (u64, f32, f32) {
    let samples = pcm16_to_f32(pcm);
    if samples.is_empty() {
        return (0, 0.0, 0.0);
    }
    let mut sum = 0.0_f32;
    let mut peak = 0.0_f32;
    for sample in &samples {
        sum += sample * sample;
        let absolute = sample.abs();
        if absolute > peak {
            peak = absolute;
        }
    }
    let rms = (sum / samples.len() as f32).sqrt();
    let duration_ms = (samples.len() as u64 * 1000) / SAMPLE_RATE as u64;
    (duration_ms, rms, peak)
}

fn centroid(samples: &[Vec<f32>]) -> Vec<f32> {
    let dim = samples.first().map(Vec::len).unwrap_or(0);
    let mut result = vec![0.0_f32; dim];
    if samples.is_empty() {
        return result;
    }
    for sample in samples {
        for (index, value) in sample.iter().enumerate().take(dim) {
            result[index] += value;
        }
    }
    let count = samples.len() as f32;
    for value in &mut result {
        *value /= count;
    }
    normalize(&mut result);
    result
}

fn normalize(vector: &mut [f32]) {
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > 1e-9 {
        for value in vector.iter_mut() {
            *value /= norm;
        }
    }
}

fn cosine_similarity(left: &[f32], right: &[f32]) -> f32 {
    let len = left.len().min(right.len());
    if len == 0 {
        return 0.0;
    }
    let mut dot = 0.0_f32;
    let mut left_norm = 0.0_f32;
    let mut right_norm = 0.0_f32;
    for index in 0..len {
        dot += left[index] * right[index];
        left_norm += left[index] * left[index];
        right_norm += right[index] * right[index];
    }
    if left_norm <= 1e-9 || right_norm <= 1e-9 {
        return 0.0;
    }
    dot / (left_norm.sqrt() * right_norm.sqrt())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_of_same_and_orthogonal_vectors() {
        let left = [1.0, 0.0, 0.0];
        let right = [0.0, 1.0, 0.0];
        assert!((cosine_similarity(&left, &left) - 1.0).abs() < 1e-6);
        assert!(cosine_similarity(&left, &right).abs() < 1e-6);
        assert_eq!(cosine_similarity(&[], &left), 0.0);
    }

    #[test]
    fn normalize_makes_unit_length_and_handles_zero() {
        let mut vector = [3.0, 4.0];
        normalize(&mut vector);
        assert!((vector[0] - 0.6).abs() < 1e-6);
        assert!((vector[1] - 0.8).abs() < 1e-6);

        let mut zero = [0.0, 0.0];
        normalize(&mut zero);
        assert_eq!(zero, [0.0, 0.0]);
    }

    #[test]
    fn centroid_of_identical_vectors_is_that_vector() {
        let sample = vec![0.6, 0.8];
        let center = centroid(&[sample.clone(), sample.clone()]);
        assert!((center[0] - 0.6).abs() < 1e-6);
        assert!((center[1] - 0.8).abs() < 1e-6);
    }

    #[test]
    fn audio_metrics_reads_pcm16_duration() {
        // 1 秒 16k 单声道 = 32000 字节。
        let pcm = vec![0_u8; 32_000];
        let (duration_ms, rms, peak) = audio_metrics(&pcm);
        assert_eq!(duration_ms, 1000);
        assert_eq!(rms, 0.0);
        assert_eq!(peak, 0.0);
    }

    #[test]
    fn profile_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "sidekick-voiceprint-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let path = dir.join(PROFILE_FILE);
        let profile = VoiceprintProfile {
            version: 1,
            dim: 2,
            threshold: 0.75,
            enabled: true,
            samples: 3,
            centroid: vec![0.6, 0.8],
            updated_at: 1,
        };
        save_profile(&path, &profile).unwrap();
        let loaded = load_profile(&path).unwrap();
        assert_eq!(loaded.dim, 2);
        assert_eq!(loaded.samples, 3);
        assert!((loaded.centroid[0] - 0.6).abs() < 1e-6);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn decision_uses_threshold() {
        assert_eq!(decide(0.80, 0.75), VoiceDecision::Owner);
        assert_eq!(decide(0.70, 0.75), VoiceDecision::Other);
    }

    /// 手动 smoke：模型已放到 `~/.sidekick/models/`，且设置
    /// `SIDEKICK_VP_SMOKE_DIR` 指向含同人/异人 WAV 的目录时跑一次真实推理。
    /// 没模型/没目录时直接跳过，不阻塞 CI。
    #[test]
    fn model_smoke_if_present() {
        #[cfg(target_os = "macos")]
        {
            let Some(dir) = std::env::var_os("SIDEKICK_VP_SMOKE_DIR").map(PathBuf::from) else {
                return;
            };
            let model = app_paths::data_dir().join(MODEL_DIR).join(MODEL_FILE);
            if !model.is_file() {
                return;
            }
            let config = sherpa_onnx::SpeakerEmbeddingExtractorConfig {
                model: Some(model.to_string_lossy().to_string()),
                num_threads: 2,
                debug: false,
                provider: Some("cpu".to_string()),
            };
            let extractor =
                sherpa_onnx::SpeakerEmbeddingExtractor::create(&config).expect("create extractor");

            let first = wave_embedding(&extractor, &dir.join("ting1.wav"));
            let second = wave_embedding(&extractor, &dir.join("ting2.wav"));
            let other = wave_embedding(&extractor, &dir.join("mei1.wav"));
            let same = cosine_similarity(&first, &second);
            let different = cosine_similarity(&first, &other);
            eprintln!("same={same:.3} different={different:.3}");
            assert!(same > different, "same={same} different={different}");
        }
    }

    #[cfg(target_os = "macos")]
    fn wave_embedding(extractor: &sherpa_onnx::SpeakerEmbeddingExtractor, path: &Path) -> Vec<f32> {
        let wave = sherpa_onnx::Wave::read(&path.to_string_lossy()).expect("read wav");
        let stream = extractor.create_stream().expect("create stream");
        stream.accept_waveform(wave.sample_rate(), wave.samples());
        stream.input_finished();
        assert!(
            extractor.is_ready(&stream),
            "wave too short: {}",
            path.display()
        );
        let mut embedding = extractor.compute(&stream).expect("compute embedding");
        normalize(&mut embedding);
        embedding
    }
}
