//! 桌面端统一语音识别会话核。
//!
//! 把「音频来源」（手机 WebSocket 二进制帧 / 本机桌面麦克风采集）与「百炼转写 + 落字 + 记账 + 看门狗」解耦：
//! - 手机端手按胶囊或快捷键遥控手机 → `SessionOwner::Remote(client_id)`
//! - 桌面端快捷键命中本机麦 → `SessionOwner::Local`
//!
//! 两者共享同一把单会话互斥锁：同一时刻只允许一个语音会话进行，互不抢占。

use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio::sync::broadcast;

use crate::asr_cloud::AsrCloudState;
use crate::asr_pricing::{self, Pricing};
use crate::asr_usage::UsageStore;
use crate::bailian_asr::{self, CloudHandle};
use crate::clipboard_manager::ClipboardManager;
use crate::desktop_keys::KeyRegistry;
use crate::desktop_mic::{self, FrontApp};
use crate::mic_protocol::{self, MicStartMessage, MicStopReason};
use crate::voiceprint::{VoiceDecision, VoiceprintService};

const MAX_SESSION_BYTES: usize = 2_200_000;
const MAX_SESSION_SECONDS: u64 = 65;

/// 会话所有权：区分手机远端 WS 会话与桌面本地采集会话。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionOwner {
    Remote(u64),
    Local,
}

/// 会话生命周期观察者（由路由器 / 遥控状态机挂载，避免模块间循环依赖）。
pub trait SessionObserver: Send + Sync {
    fn on_listening(&self, owner: SessionOwner, source_label: Option<&str>);
    fn on_processing(&self, owner: SessionOwner);
    fn on_result(&self, owner: SessionOwner, outcome: &str, reason: Option<&str>);
    fn on_cancelled(&self, owner: SessionOwner, reason: Option<&str>);
}

struct ActiveMic {
    owner: SessionOwner,
    session: String,
    source_label: Option<String>,
    pcm: Vec<u8>,
    frames: u64,
    last_sequence: u32,
    started: Instant,
    front_app: Option<FrontApp>,
    pricing: Pricing,
    cloud: CloudHandle,
}

pub struct MicSessionHub {
    tx: broadcast::Sender<String>,
    clipboard: Arc<ClipboardManager>,
    asr_cloud: Arc<AsrCloudState>,
    usage: Arc<UsageStore>,
    keys: Arc<KeyRegistry>,
    voiceprint: Arc<VoiceprintService>,
    mic: Arc<Mutex<Option<ActiveMic>>>,
    observer: OnceLock<Weak<dyn SessionObserver>>,
}

impl MicSessionHub {
    pub fn new(
        tx: broadcast::Sender<String>,
        clipboard: Arc<ClipboardManager>,
        asr_cloud: Arc<AsrCloudState>,
        usage: Arc<UsageStore>,
        keys: Arc<KeyRegistry>,
        voiceprint: Arc<VoiceprintService>,
    ) -> Arc<Self> {
        Arc::new(Self {
            tx,
            clipboard,
            asr_cloud,
            usage,
            keys,
            voiceprint,
            mic: Arc::new(Mutex::new(None)),
            observer: OnceLock::new(),
        })
    }

    pub fn attach_observer(&self, observer: Weak<dyn SessionObserver>) {
        let _ = self.observer.set(observer);
    }

    /// 检查当前是否已有活跃会话（用于本机开麦前快速判忙）。
    pub fn is_busy(&self) -> bool {
        self.mic.lock().unwrap().is_some()
    }

    fn notify_observer<F>(&self, f: F)
    where
        F: FnOnce(&dyn SessionObserver),
    {
        if let Some(observer) = self.observer.get().and_then(Weak::upgrade) {
            f(observer.as_ref());
        }
    }

    // ---- 手机远端 WS 会话入口 ---------------------------------------------------

    pub fn start_remote(self: &Arc<Self>, client_id: u64, value: &Value) {
        let message = match MicStartMessage::from_value(value) {
            Ok(message) => message,
            Err(_) => {
                self.send_json(mic_error(None, "bad_request"));
                return;
            }
        };

        let config = match self.asr_cloud.session_config() {
            Ok(config) => config,
            Err(error) => {
                eprintln!("[mic] cloud not ready: {} ({})", error.code, error.message);
                self.send_json(mic_error(Some(&message.session), error.code));
                return;
            }
        };
        let model = config.model.clone();
        let pricing = asr_pricing::for_endpoint(&config.endpoint);
        let cloud = bailian_asr::spawn(config, message.session.clone(), self.tx.clone());
        let front_app = desktop_mic::front_app();

        let replaced = {
            let mut mic = self.mic.lock().unwrap();
            let action = resolve_mic_start(mic.as_ref().map(|active| active.owner), client_id);
            if action == StartAction::Busy {
                drop(mic);
                cloud.abort();
                self.send_json(mic_error(Some(&message.session), "session_busy"));
                return;
            }

            let old = if action == StartAction::Replace {
                mic.take()
            } else {
                None
            };
            let old_session = old.as_ref().map(|active| active.session.clone());
            if let Some(old) = old {
                old.cloud.abort();
            }

            *mic = Some(ActiveMic {
                owner: SessionOwner::Remote(client_id),
                session: message.session.clone(),
                source_label: None,
                pcm: Vec::new(),
                frames: 0,
                last_sequence: 0,
                started: Instant::now(),
                front_app,
                pricing,
                cloud,
            });
            old_session
        };

        if let Some(old_session) = replaced {
            println!(
                "[mic] replaced stale session old={} new={}",
                short_session(&old_session),
                short_session(&message.session)
            );
            self.send_json(mic_state(&old_session, "cancelled"));
        }

        // 看门狗：正常路径手机会在 60 秒前发 stop；这里兜底「手机卡死/停止消息丢失」。
        spawn_mic_watchdog(self.clone(), message.session.clone(), message.max_ms);

        println!(
            "[mic] start session={} owner=remote({client_id}) engine=bailian model={model}",
            short_session(&message.session)
        );
        self.send_json(json!({
            "v": 1,
            "type": "mic.ready",
            "session": message.session,
            "ts": now_ms(),
        }));
        self.send_json(mic_state(&message.session, "listening"));
        self.notify_observer(|observer| {
            observer.on_listening(SessionOwner::Remote(client_id), None);
        });
    }

    pub fn stop_remote(self: &Arc<Self>, client_id: u64, value: &Value) {
        let Some(session) = value.get("session").and_then(Value::as_str) else {
            return;
        };
        let Some(reason) = value
            .get("reason")
            .and_then(Value::as_str)
            .and_then(MicStopReason::parse)
        else {
            self.send_json(mic_error(Some(session), "bad_request"));
            return;
        };

        let active = {
            let mut mic = self.mic.lock().unwrap();
            match mic.as_ref() {
                Some(active)
                    if active.owner == SessionOwner::Remote(client_id)
                        && active.session == session =>
                {
                    mic.take()
                }
                Some(_) => {
                    self.send_json(mic_error(Some(session), "session_mismatch"));
                    None
                }
                None => None,
            }
        };

        let Some(active) = active else {
            // 取消是安全方向：没有 active 时也广播一次 cancelled，清掉可能残留的浮层。
            if reason == MicStopReason::Cancel {
                self.send_json(mic_state(session, "cancelled"));
            }
            return;
        };

        println!(
            "[mic] stop session={} frames={} bytes={} seq={} transcribe={}",
            short_session(&active.session),
            active.frames,
            active.pcm.len(),
            active.last_sequence,
            reason.should_transcribe()
        );

        if reason.should_transcribe() {
            self.send_json(mic_state(&active.session, "processing"));
            let owner = active.owner;
            self.notify_observer(|observer| observer.on_processing(owner));
            let hub = self.clone();
            tokio::spawn(async move {
                finish_session(hub, active).await;
            });
        } else {
            active.cloud.abort();
            self.send_json(mic_state(&active.session, "cancelled"));
            let owner = active.owner;
            let code = stop_reason_code(reason);
            self.notify_observer(|observer| observer.on_cancelled(owner, Some(code)));
        }
    }

    /// 人工取消当前录音：不限制 owner（桌面 UI 是另一个回环客户端），
    /// 也允许 session 已过期时兜底清理——取消是安全方向。
    pub fn cancel_any(&self, value: &Value) {
        let requested = value.get("session").and_then(Value::as_str).unwrap_or("");

        if let Some(active) = self.take_active(None) {
            println!(
                "[mic] host cancel session={}",
                short_session(&active.session)
            );
            active.cloud.abort();
            self.send_json(mic_state(&active.session, "cancelled"));
            self.send_json(mic_cancel(&active.session, "desktop"));
            let owner = active.owner;
            self.notify_observer(|observer| observer.on_cancelled(owner, Some("desktop_cancel")));
            return;
        }

        if requested.is_empty() {
            return;
        }

        // 没有 active 也回一次：让可能卡住的桌面浮层/手机本地采集自愈。
        self.send_json(mic_state(requested, "cancelled"));
        self.send_json(mic_cancel(requested, "desktop"));
    }

    pub fn push_remote_frame(&self, client_id: u64, data: &[u8]) {
        let frame = match mic_protocol::parse_audio_frame(data) {
            Ok(frame) => frame,
            Err(error) => {
                println!("[mic] rejected frame: {error:?}");
                return;
            }
        };

        let mut mic = self.mic.lock().unwrap();
        let Some(active) = mic.as_mut() else {
            return;
        };
        if active.owner != SessionOwner::Remote(client_id)
            || active.session != frame.session_string()
        {
            return;
        }
        if active.started.elapsed() > Duration::from_secs(MAX_SESSION_SECONDS) {
            return;
        }
        if active.pcm.len() + frame.payload.len() > MAX_SESSION_BYTES {
            return;
        }

        active.pcm.extend_from_slice(frame.payload);
        active.frames += 1;
        active.last_sequence = frame.sequence;
        let _last_flag = frame.flags & 0x01;

        if !active.cloud.send_frame(frame.payload.to_vec()) {
            eprintln!("[mic] cloud session closed while forwarding audio");
        }
    }

    pub fn cleanup_remote_client(&self, client_id: u64) {
        self.keys.clear_owner(client_id);

        let active = {
            let mut mic = self.mic.lock().unwrap();
            match mic.as_ref() {
                Some(active) if active.owner == SessionOwner::Remote(client_id) => mic.take(),
                _ => None,
            }
        };

        if let Some(active) = active {
            println!(
                "[mic] session cancelled on disconnect session={}",
                short_session(&active.session)
            );
            active.cloud.abort();
            self.send_json(mic_state(&active.session, "cancelled"));
            self.notify_observer(|observer| {
                observer.on_cancelled(SessionOwner::Remote(client_id), Some("disconnect"));
            });
        }
    }

    // ---- 本机桌面麦克风会话入口 -------------------------------------------------

    /// 启动本机桌面录音会话：共用单会话锁、百炼流式、看门狗、落字与记账。
    pub fn start_local(
        self: &Arc<Self>,
        source_label: String,
        max_ms: u32,
    ) -> Result<String, &'static str> {
        if self.is_busy() {
            return Err("session_busy");
        }

        let config = match self.asr_cloud.session_config() {
            Ok(config) => config,
            Err(error) => {
                eprintln!("[mic] cloud not ready: {} ({})", error.code, error.message);
                return Err(error.code);
            }
        };

        let session = uuid::Uuid::new_v4().to_string();
        let model = config.model.clone();
        let pricing = asr_pricing::for_endpoint(&config.endpoint);
        let cloud = bailian_asr::spawn(config, session.clone(), self.tx.clone());
        let front_app = desktop_mic::front_app();

        {
            let mut mic = self.mic.lock().unwrap();
            if mic.is_some() {
                drop(mic);
                cloud.abort();
                return Err("session_busy");
            }
            *mic = Some(ActiveMic {
                owner: SessionOwner::Local,
                session: session.clone(),
                source_label: Some(source_label.clone()),
                pcm: Vec::new(),
                frames: 0,
                last_sequence: 0,
                started: Instant::now(),
                front_app,
                pricing,
                cloud,
            });
        }

        spawn_mic_watchdog(self.clone(), session.clone(), max_ms);

        println!(
            "[mic] start session={} owner=local({source_label}) engine=bailian model={model}",
            short_session(&session)
        );
        self.send_json(json!({
            "v": 1,
            "type": "mic.ready",
            "session": session,
            "ts": now_ms(),
        }));
        self.send_json(mic_state(&session, "listening"));
        self.notify_observer(|observer| {
            observer.on_listening(SessionOwner::Local, Some(&source_label));
        });

        Ok(session)
    }

    pub fn push_local_frame(&self, session: &str, pcm: Vec<u8>) -> bool {
        if pcm.is_empty() || pcm.len() % 2 != 0 {
            return false;
        }
        let mut mic = self.mic.lock().unwrap();
        let Some(active) = mic.as_mut() else {
            return false;
        };
        if active.owner != SessionOwner::Local || active.session != session {
            return false;
        }
        if active.started.elapsed() > Duration::from_secs(MAX_SESSION_SECONDS) {
            return false;
        }
        if active.pcm.len() + pcm.len() > MAX_SESSION_BYTES {
            return false;
        }

        active.pcm.extend_from_slice(&pcm);
        active.frames += 1;
        active.last_sequence = active.last_sequence.saturating_add(1);

        if !active.cloud.send_frame(pcm) {
            eprintln!("[mic] cloud session closed while forwarding local audio");
            return false;
        }
        true
    }

    /// 结束或取消本机桌面录音会话。
    pub fn stop_local(
        self: &Arc<Self>,
        session: &str,
        transcribe: bool,
        cancel_reason: Option<&'static str>,
    ) -> bool {
        let active = {
            let mut mic = self.mic.lock().unwrap();
            match mic.as_ref() {
                Some(active)
                    if active.owner == SessionOwner::Local && active.session == session =>
                {
                    mic.take()
                }
                _ => None,
            }
        };

        let Some(active) = active else {
            return false;
        };

        println!(
            "[mic] stop local session={} source={} frames={} bytes={} transcribe={}",
            short_session(&active.session),
            active.source_label.as_deref().unwrap_or("local"),
            active.frames,
            active.pcm.len(),
            transcribe
        );

        if transcribe {
            self.send_json(mic_state(&active.session, "processing"));
            self.notify_observer(|observer| observer.on_processing(SessionOwner::Local));
            let hub = self.clone();
            tokio::spawn(async move {
                finish_session(hub, active).await;
            });
        } else {
            active.cloud.abort();
            self.send_json(mic_state(&active.session, "cancelled"));
            self.notify_observer(|observer| {
                observer.on_cancelled(SessionOwner::Local, cancel_reason);
            });
        }

        true
    }

    // ---- 内部辅助 ----------------------------------------------------------------

    /// 取走当前 active 会话；`expected` 非空时只在 session 匹配时取走。
    fn take_active(&self, expected: Option<&str>) -> Option<ActiveMic> {
        let mut mic = self.mic.lock().unwrap();
        let matches = mic
            .as_ref()
            .map(|active| expected.is_none_or(|session| active.session == session))
            .unwrap_or(false);
        if matches { mic.take() } else { None }
    }

    fn send_json(&self, value: Value) {
        let _ = self.tx.send(value.to_string());
    }
}

/// 同端重复 `mic.start` 时的处理策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartAction {
    /// 当前没有 active 会话，直接接受。
    Accept,
    /// 同一个远端客户端重新开始：以最新会话为准，旧会话中止。
    Replace,
    /// 另一个客户端或本机正在录音：返回 session_busy，不抢会话。
    Busy,
}

pub(crate) fn resolve_mic_start(active_owner: Option<SessionOwner>, client_id: u64) -> StartAction {
    match active_owner {
        None => StartAction::Accept,
        Some(SessionOwner::Remote(owner)) if owner == client_id => StartAction::Replace,
        Some(_) => StartAction::Busy,
    }
}

/// 手机停止原因 → HUD 用的稳定错误码（只给前端做文案映射，不含内容）。
fn stop_reason_code(reason: MicStopReason) -> &'static str {
    match reason {
        MicStopReason::Cancel => "user_cancel",
        MicStopReason::Timeout => "timeout",
        MicStopReason::Background => "background",
        MicStopReason::Disconnect => "disconnect",
        MicStopReason::MicLost => "mic_lost",
        MicStopReason::Release => "release",
    }
}

/// 看门狗：`maxMs + 3s` 内没等到 stop 就中止会话并广播权威取消。
fn spawn_mic_watchdog(hub: Arc<MicSessionHub>, session: String, max_ms: u32) {
    let delay = Duration::from_millis(u64::from(max_ms) + 3_000);
    tokio::spawn(async move {
        tokio::time::sleep(delay).await;
        let Some(active) = hub.take_active(Some(&session)) else {
            return;
        };
        println!(
            "[mic] watchdog cancel session={}",
            short_session(&active.session)
        );
        active.cloud.abort();
        hub.send_json(mic_state(&active.session, "cancelled"));
        hub.send_json(mic_cancel(&active.session, "timeout"));
        let owner = active.owner;
        hub.notify_observer(|observer| observer.on_cancelled(owner, Some("timeout")));
    });
}

struct SessionOutcome {
    outcome: &'static str,
    reason: Option<&'static str>,
    text: Option<String>,
    truncated: bool,
    usage: Option<bailian_asr::CloudUsage>,
    speaker: Option<Value>,
}

impl SessionOutcome {
    fn failed(code: &'static str, usage: Option<bailian_asr::CloudUsage>) -> Self {
        Self {
            outcome: "failed",
            reason: Some(code),
            text: None,
            truncated: false,
            usage,
            speaker: None,
        }
    }
}

async fn finish_session(hub: Arc<MicSessionHub>, mut active: ActiveMic) {
    let owner = active.owner;
    let session = active.session.clone();
    let started = Instant::now();
    let expected = active.front_app;
    let pricing = active.pricing;

    // 注册模式：不转写、不插入；直接把整段 PCM 算 embedding。
    if hub.voiceprint.is_enrolling() {
        active.cloud.abort();
        let pcm = std::mem::take(&mut active.pcm);
        let outcome = match hub.voiceprint.enroll(&pcm) {
            Ok(progress) => {
                let text = if progress.saved {
                    "声纹已录好".to_string()
                } else {
                    format!("声纹已录入（{}/{}）", progress.samples, progress.required)
                };
                SessionOutcome {
                    outcome: "copied",
                    reason: Some(if progress.saved {
                        "voiceprint_ready"
                    } else {
                        "voiceprint_enrolled"
                    }),
                    text: Some(text),
                    truncated: false,
                    usage: None,
                    speaker: Some(json!({
                        "decision": "enroll",
                        "count": progress.samples,
                        "required": progress.required,
                    })),
                }
            }
            Err(code) => {
                let code = match code.as_str() {
                    "voiceprint_too_short" => "voiceprint_too_short",
                    "voiceprint_too_quiet" => "voiceprint_too_quiet",
                    "voiceprint_clipping" => "voiceprint_clipping",
                    "voiceprint_model_missing" => "voiceprint_model_missing",
                    "voiceprint_model_failed" => "voiceprint_model_failed",
                    _ => "voiceprint_failed",
                };
                SessionOutcome::failed(code, None)
            }
        };
        deliver_outcome(&hub, owner, session, started, outcome);
        return;
    }

    // wait() 会移走 cloud，但 pcm 还要用来打分，先拷一份（上限 2.2MB）。
    let pcm = active.pcm.clone();
    active.cloud.stop();
    let outcome = match active.cloud.wait().await {
        Ok(transcript) => {
            if let Some(usage) = transcript.usage.as_ref() {
                // 只要百炼返回了 usage 就计费入账，即使后续插入失败/空结果。
                hub.usage.record(usage, pricing);
            }
            if transcript.text.trim().is_empty() {
                SessionOutcome::failed("empty_transcript", transcript.usage)
            } else {
                let voice = hub.voiceprint.evaluate(&pcm);
                if let Some(score) = voice.as_ref() {
                    eprintln!(
                        "[mic] voiceprint score={:.3} decision={:?}",
                        score.score, score.decision
                    );
                }
                let speaker = voice.as_ref().map(|score| {
                    json!({
                        "decision": match score.decision {
                            VoiceDecision::Owner => "owner",
                            VoiceDecision::Other => "other",
                            VoiceDecision::Unknown => "unknown",
                        },
                        "score": score.score,
                    })
                });
                // 只有明确“不是机主”才只复制；Unknown（太短/模型缺失）按正常插入。
                let allow_paste = !matches!(
                    voice.as_ref().map(|score| score.decision),
                    Some(VoiceDecision::Other)
                );
                match desktop_mic::insert_transcript(
                    &hub.clipboard,
                    &transcript.text,
                    transcript.truncated,
                    expected.as_ref(),
                    allow_paste,
                ) {
                    Ok(insert) => {
                        // 只有手机端触发且真正插入成功才有结果卡片操作目标；
                        // 结果卡片上的「回车/清空」会校验 owner、会话与 30 秒时效。
                        if insert.outcome == "inserted" {
                            if let SessionOwner::Remote(client_id) = owner {
                                if let Some(app) = expected.clone() {
                                    hub.keys.record(client_id, &session, app, Instant::now());
                                }
                            }
                        }
                        SessionOutcome {
                            outcome: insert.outcome,
                            reason: insert.reason,
                            text: Some(insert.text),
                            truncated: insert.truncated,
                            usage: transcript.usage,
                            speaker,
                        }
                    }
                    Err(failure) => {
                        eprintln!(
                            "[mic] insert failed: {} ({})",
                            failure.code, failure.message
                        );
                        SessionOutcome::failed(failure.code, transcript.usage)
                    }
                }
            }
        }
        Err(error) => {
            eprintln!("[mic] cloud failed: {} ({})", error.code, error.detail);
            SessionOutcome::failed(error.code, None)
        }
    };

    deliver_outcome(&hub, owner, session, started, outcome);
}

fn deliver_outcome(
    hub: &MicSessionHub,
    owner: SessionOwner,
    session: String,
    started: Instant,
    outcome: SessionOutcome,
) {
    let latency = started.elapsed().as_millis() as u64;
    println!(
        "[mic] result session={} engine=bailian outcome={} reason={} latency={}ms",
        short_session(&session),
        outcome.outcome,
        outcome.reason.unwrap_or("ok"),
        latency
    );

    let SessionOutcome {
        outcome,
        reason,
        text,
        truncated,
        usage,
        speaker,
    } = outcome;
    let usage = usage
        .as_ref()
        .and_then(|usage| serde_json::to_value(usage).ok());

    hub.send_json(json!({
        "v": 1,
        "type": "mic.result",
        "session": session,
        "outcome": outcome,
        "reason": reason,
        "text": text,
        "truncated": truncated,
        "latencyMs": latency,
        "usage": usage,
        "speaker": speaker,
        "ts": now_ms(),
    }));
    hub.send_json(mic_state(
        &session,
        if outcome == "failed" {
            "error"
        } else {
            "delivered"
        },
    ));
    hub.notify_observer(|observer| observer.on_result(owner, outcome, reason));
}

fn mic_state(session: &str, state: &str) -> Value {
    json!({
        "v": 1,
        "type": "mic.state",
        "session": session,
        "state": state,
        "ts": now_ms(),
    })
}

fn mic_error(session: Option<&str>, code: &str) -> Value {
    json!({
        "v": 1,
        "type": "mic.error",
        "session": session,
        "code": code,
        "ts": now_ms(),
    })
}

/// 桌面端权威取消：手机/UI 收到后停止采集并清空录音状态。
pub(crate) fn mic_cancel(session: &str, reason: &str) -> Value {
    json!({
        "v": 1,
        "type": "mic.cancel",
        "session": session,
        "reason": reason,
        "ts": now_ms(),
    })
}

fn short_session(session: &str) -> &str {
    session.get(0..8).unwrap_or("?")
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
    fn mic_start_replaces_same_owner_and_rejects_other_clients_or_local() {
        assert_eq!(resolve_mic_start(None, 7), StartAction::Accept);
        assert_eq!(
            resolve_mic_start(Some(SessionOwner::Remote(7)), 7),
            StartAction::Replace
        );
        assert_eq!(
            resolve_mic_start(Some(SessionOwner::Remote(7)), 8),
            StartAction::Busy
        );
        assert_eq!(
            resolve_mic_start(Some(SessionOwner::Remote(8)), 7),
            StartAction::Busy
        );
        assert_eq!(
            resolve_mic_start(Some(SessionOwner::Local), 7),
            StartAction::Busy
        );
    }

    #[test]
    fn mic_cancel_payload_carries_session_and_reason() {
        let payload = mic_cancel("session-1", "timeout");
        assert_eq!(payload["v"], 1);
        assert_eq!(payload["type"], "mic.cancel");
        assert_eq!(payload["session"], "session-1");
        assert_eq!(payload["reason"], "timeout");
        assert!(payload["ts"].as_u64().unwrap() > 0);
    }
}
