//! 桌面端高保真实时麦克风（D169）：手机 48 kHz PCM → CoreAudio 虚拟输入设备。
//!
//! 手机发起 `hifi.live.ask` → 电脑校验并预约虚拟设备（优先 BlackHole 2ch）→
//! `hifi.live.ready` → 手机开始 20 ms `SK03` 帧 → 电脑输出到该设备。
//! 停止可由手机通知/手机页面（`hifi.live.end`）或电脑（`hifi.live.stop`）发起。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::mpsc;

use crate::desktop_audio;
use crate::memo::now_ms;
use crate::mic_protocol::parse_session_id;

struct Pending {
    client_id: u64,
    session: String,
    device_uid: String,
    device_name: String,
}

struct Active {
    client_id: u64,
    session: String,
    device_name: String,
    started_at: i64,
    output: desktop_audio::AudioOutput,
    frames: AtomicU64,
    bytes: AtomicU64,
}

struct Inner {
    pending: Option<Pending>,
    active: Option<Active>,
    last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HiFiLiveStatus {
    pub active: bool,
    pub session: Option<String>,
    pub device_name: Option<String>,
    pub started_at: Option<i64>,
    pub elapsed_ms: i64,
    pub frames: u64,
    pub bytes: u64,
    pub sample_rate: u32,
    pub channels: u8,
    pub error: Option<String>,
}

pub struct HiFiHub {
    app: AppHandle,
    senders: Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<String>>>>,
    inner: Mutex<Inner>,
}

impl HiFiHub {
    pub fn new(
        app: AppHandle,
        senders: Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<String>>>>,
    ) -> Self {
        Self {
            app,
            senders,
            inner: Mutex::new(Inner { pending: None, active: None, last_error: None }),
        }
    }

    fn status_snapshot(&self) -> HiFiLiveStatus {
        let Ok(inner) = self.inner.lock() else {
            return HiFiLiveStatus {
                active: false,
                session: None,
                device_name: None,
                started_at: None,
                elapsed_ms: 0,
                frames: 0,
                bytes: 0,
                sample_rate: 48_000,
                channels: 1,
                error: Some("麦克风状态锁异常".into()),
            };
        };
        if let Some(active) = &inner.active {
            HiFiLiveStatus {
                active: true,
                session: Some(active.session.clone()),
                device_name: Some(active.device_name.clone()),
                started_at: Some(active.started_at),
                elapsed_ms: (now_ms() - active.started_at).max(0),
                frames: active.frames.load(Ordering::Relaxed),
                bytes: active.bytes.load(Ordering::Relaxed),
                sample_rate: 48_000,
                channels: 1,
                error: None,
            }
        } else {
            HiFiLiveStatus {
                active: false,
                session: None,
                device_name: None,
                started_at: None,
                elapsed_ms: 0,
                frames: 0,
                bytes: 0,
                sample_rate: 48_000,
                channels: 1,
                error: inner.last_error.clone(),
            }
        }
    }

    fn emit_status(&self) {
        let status = self.status_snapshot();
        let _ = self.app.emit("hifi-live-changed", status);
    }

    fn send_to(&self, client_id: u64, payload: Value) {
        let Ok(senders) = self.senders.lock() else {
            return;
        };
        if let Some(tx) = senders.get(&client_id) {
            let _ = tx.send(payload.to_string());
        }
    }

    fn prepare(&self, client_id: u64, session: &str) -> Result<String, (String, String)> {
        let Some(device) = desktop_audio::pick_virtual_output() else {
            let message =
                "电脑上没有可用的虚拟麦克风。请先安装 BlackHole 2ch 并把电脑输入设为它。";
            if let Ok(mut inner) = self.inner.lock() {
                inner.last_error = Some(message.into());
            }
            self.emit_status();
            return Err(("no_virtual_mic".into(), message.into()));
        };
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| ("busy".to_string(), "麦克风状态锁异常".to_string()))?;
        if inner.active.is_some() {
            return Err(("busy".into(), "电脑上已经有一路手机麦克风在运行".into()));
        }
        inner.pending = Some(Pending {
            client_id,
            session: session.to_string(),
            device_uid: device.uid,
            device_name: device.name.clone(),
        });
        inner.last_error = None;
        Ok(device.name)
    }

    fn begin(&self, client_id: u64, session: &str) -> Result<(), &'static str> {
        let pending = {
            let Ok(mut inner) = self.inner.lock() else {
                return Err("lock_failed");
            };
            let matches = inner
                .pending
                .as_ref()
                .is_some_and(|item| item.session == session && item.client_id == client_id);
            if !matches {
                return Err("no_pending");
            }
            inner.pending.take().expect("pending checked")
        };
        match desktop_audio::start_output(&pending.device_uid) {
            Ok(output) => {
                if let Ok(mut inner) = self.inner.lock() {
                    inner.active = Some(Active {
                        client_id: pending.client_id,
                        session: pending.session,
                        device_name: pending.device_name,
                        started_at: now_ms(),
                        output,
                        frames: AtomicU64::new(0),
                        bytes: AtomicU64::new(0),
                    });
                    inner.last_error = None;
                }
                self.emit_status();
                Ok(())
            }
            Err(code) => {
                if let Ok(mut inner) = self.inner.lock() {
                    inner.last_error = Some(format!("虚拟麦克风输出启动失败（{code}）"));
                }
                self.emit_status();
                Err(code)
            }
        }
    }

    pub fn push_frame(&self, session: &str, _sequence: u32, payload: &[u8]) {
        let Ok(inner) = self.inner.lock() else {
            return;
        };
        let Some(active) = &inner.active else {
            return;
        };
        if active.session != session {
            return;
        }
        active.output.push_mono(payload);
        active.frames.fetch_add(1, Ordering::Relaxed);
        active.bytes.fetch_add(payload.len() as u64, Ordering::Relaxed);
    }

    fn end(&self, session: &str, reason: &str) -> bool {
        let (active, pending_cleared) = {
            let Ok(mut inner) = self.inner.lock() else {
                return false;
            };
            let pending_cleared = inner
                .pending
                .as_ref()
                .is_some_and(|item| item.session == session);
            if pending_cleared {
                inner.pending = None;
            }
            let active = if inner
                .active
                .as_ref()
                .is_some_and(|item| item.session == session)
            {
                inner.active.take()
            } else {
                None
            };
            if active.is_some() || pending_cleared {
                inner.last_error = if matches!(reason, "error" | "mic_lost" | "timeout") {
                    Some("手机高保真麦克风意外停止了，请重新开启".into())
                } else {
                    None
                };
            }
            (active, pending_cleared)
        };
        let had_active = active.is_some();
        drop(active);
        if pending_cleared || had_active {
            self.emit_status();
            true
        } else {
            false
        }
    }

    pub fn on_disconnect(&self, client_id: u64) {
        let (active, changed) = {
            let Ok(mut inner) = self.inner.lock() else {
                return;
            };
            let mut changed = false;
            if inner
                .pending
                .as_ref()
                .is_some_and(|item| item.client_id == client_id)
            {
                inner.pending = None;
                changed = true;
            }
            let active = if inner
                .active
                .as_ref()
                .is_some_and(|item| item.client_id == client_id)
            {
                changed = true;
                inner.active.take()
            } else {
                None
            };
            if active.is_some() {
                inner.last_error = Some("手机连接已断开，高保真麦克风已停止".into());
            }
            (active, changed)
        };
        drop(active);
        if changed {
            self.emit_status();
        }
    }

    fn stop_from_desktop(&self) -> HiFiLiveStatus {
        let (active, client_id) = {
            let Ok(mut inner) = self.inner.lock() else {
                return self.status_snapshot();
            };
            let client_id = inner.active.as_ref().map(|item| item.client_id);
            (inner.active.take(), client_id)
        };
        if let Some(client_id) = client_id {
            let session = active.as_ref().map(|item| item.session.clone()).unwrap_or_default();
            self.send_to(
                client_id,
                json!({
                    "v": 1,
                    "type": "hifi.live.stop",
                    "session": session,
                    "reason": "desktop_stop",
                    "ts": now_ms(),
                }),
            );
        }
        drop(active);
        if let Ok(mut inner) = self.inner.lock() {
            inner.last_error = None;
            inner.pending = None;
        }
        self.emit_status();
        self.status_snapshot()
    }

    pub fn handle_text(&self, client_id: u64, text: &str) {
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "hifi.live.ask" => {
                let session = value
                    .get("session")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if parse_session_id(&session).is_none() {
                    return;
                }
                match self.prepare(client_id, &session) {
                    Ok(device_name) => self.send_to(
                        client_id,
                        json!({
                            "v": 1,
                            "type": "hifi.live.ready",
                            "session": session,
                            "ok": true,
                            "deviceName": device_name,
                            "sampleRate": 48_000,
                            "channels": 1,
                            "frameMs": 20,
                            "ts": now_ms(),
                        }),
                    ),
                    Err((code, message)) => self.send_to(
                        client_id,
                        json!({
                            "v": 1,
                            "type": "hifi.live.ready",
                            "session": session,
                            "ok": false,
                            "code": code,
                            "message": message,
                            "ts": now_ms(),
                        }),
                    ),
                }
            }
            "hifi.live.begin" => {
                let session = value
                    .get("session")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if parse_session_id(&session).is_none() {
                    return;
                }
                if self.begin(client_id, &session).is_err() {
                    self.send_to(
                        client_id,
                        json!({
                            "v": 1,
                            "type": "hifi.live.stop",
                            "session": session,
                            "reason": "output_failed",
                            "ts": now_ms(),
                        }),
                    );
                }
            }
            "hifi.live.abort" => {
                let session = value.get("session").and_then(Value::as_str).unwrap_or("");
                if let Ok(mut inner) = self.inner.lock() {
                    if inner
                        .pending
                        .as_ref()
                        .is_some_and(|item| item.session == session && item.client_id == client_id)
                    {
                        inner.pending = None;
                    }
                }
            }
            "hifi.live.end" => {
                let session = value.get("session").and_then(Value::as_str).unwrap_or("");
                let reason = value.get("reason").and_then(Value::as_str).unwrap_or("released");
                self.end(session, reason);
            }
            _ => {}
        }
    }
}

#[tauri::command]
pub fn hifi_live_status(hub: State<'_, Arc<HiFiHub>>) -> HiFiLiveStatus {
    hub.status_snapshot()
}

#[tauri::command]
pub fn hifi_live_stop(hub: State<'_, Arc<HiFiHub>>) -> HiFiLiveStatus {
    hub.stop_from_desktop()
}
