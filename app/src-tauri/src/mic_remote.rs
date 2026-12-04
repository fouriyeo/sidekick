//! 桌面快捷键遥控手机录音的中间层。
//!
//! 职责收口：
//! - 跟踪每台已连手机的 `enabled / standby / ready` 实时快照；
//! - 由 `MicRouter` 调度发送定向 `mic.remote` 命令（只允许后端发起，绝不接受 WS 外部输入）；
//! - 管理 `request_id` 等待回执（ack_timeout / start_timeout），超时或拒单时回报给 `MicRouter`。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use serde_json::{Value, json};
use tauri::AppHandle;
use tokio::sync::mpsc;

/// 等手机 ack 的上限；超时按「手机没有响应」回退或提示。
pub const ACK_TIMEOUT: Duration = Duration::from_millis(2000);
/// 手机回 ack 后等 `mic.start` 的上限。
pub const LISTEN_TIMEOUT: Duration = Duration::from_secs(3);

type SenderMap = Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<String>>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhoneState {
    pub enabled: bool,
    pub standby: bool,
    pub ready: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PhoneSnapshot {
    pub connected_enabled: usize,
    pub ready_count: usize,
    pub standby_count: usize,
    pub ready_client_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteAckOutcome {
    Ignored,
    Accepted {
        client_id: u64,
        action: &'static str,
    },
    Rejected {
        client_id: u64,
        action: &'static str,
        code: Option<String>,
    },
}

pub trait RemoteTimeoutObserver: Send + Sync {
    fn on_remote_timeout(&self, client_id: u64, reason: &'static str);
}

#[derive(Clone)]
struct Pending {
    request_id: String,
    client_id: u64,
    action: &'static str,
    /// ack 已收到，正等待 `mic.start/mic.ready`（仅用于区分 ack_timeout 与 start_timeout）。
    acked: bool,
}

pub struct RemoteMic {
    _app: AppHandle,
    /// 由 `desktop_server::start` 注入：client_id → 定向发送端。
    senders: Mutex<Option<SenderMap>>,
    /// 已上报遥控状态的手机客户端；断连即清。
    phones: Mutex<HashMap<u64, PhoneState>>,
    pending: Mutex<Option<Pending>>,
    seq: AtomicU64,
    self_weak: OnceLock<Weak<RemoteMic>>,
    timeout_observer: OnceLock<Weak<dyn RemoteTimeoutObserver>>,
}

impl RemoteMic {
    pub fn new(app: AppHandle) -> Arc<Self> {
        let this = Arc::new(Self {
            _app: app,
            senders: Mutex::new(None),
            phones: Mutex::new(HashMap::new()),
            pending: Mutex::new(None),
            seq: AtomicU64::new(0),
            self_weak: OnceLock::new(),
            timeout_observer: OnceLock::new(),
        });
        let _ = this.self_weak.set(Arc::downgrade(&this));
        this
    }

    pub fn attach_senders(&self, senders: SenderMap) {
        if let Ok(mut slot) = self.senders.lock() {
            *slot = Some(senders);
        }
    }

    pub fn attach_timeout_observer(&self, observer: Weak<dyn RemoteTimeoutObserver>) {
        let _ = self.timeout_observer.set(observer);
    }

    /// 手机连上、改设置、切页或前后台切换时上报遥控就绪态；返回快照是否发生变化。
    pub fn update_status(&self, client_id: u64, enabled: bool, standby: bool, ready: bool) -> bool {
        let Ok(mut phones) = self.phones.lock() else {
            return false;
        };
        if !enabled {
            return phones.remove(&client_id).is_some();
        }
        let next = PhoneState {
            enabled: true,
            standby,
            ready,
        };
        let changed = phones.get(&client_id).copied() != Some(next);
        phones.insert(client_id, next);
        changed
    }

    /// 竞态兜底：收到 `standby_off` / `not_pet_page` 拒单时，立即把该手机标为未就绪。
    pub fn mark_not_ready(&self, client_id: u64) -> bool {
        let Ok(mut phones) = self.phones.lock() else {
            return false;
        };
        let Some(phone) = phones.get_mut(&client_id) else {
            return false;
        };
        if !phone.ready && !phone.standby {
            return false;
        }
        phone.ready = false;
        phone.standby = false;
        true
    }

    /// 连接断开：清掉手机状态与该连接上的未决请求；返回是否移除过已开启遥控的手机。
    pub fn disconnect(&self, client_id: u64) -> bool {
        let removed = {
            let Ok(mut phones) = self.phones.lock() else {
                return false;
            };
            phones.remove(&client_id).is_some()
        };
        if let Ok(mut pending) = self.pending.lock() {
            if pending.as_ref().is_some_and(|p| p.client_id == client_id) {
                *pending = None;
            }
        }
        removed
    }

    pub fn snapshot(&self) -> PhoneSnapshot {
        let Ok(phones) = self.phones.lock() else {
            return PhoneSnapshot::default();
        };
        let mut snap = PhoneSnapshot::default();
        for (&client_id, state) in phones.iter() {
            if !state.enabled {
                continue;
            }
            snap.connected_enabled += 1;
            if state.standby {
                snap.standby_count += 1;
            }
            if state.ready {
                snap.ready_count += 1;
                snap.ready_client_id = Some(client_id);
            }
        }
        if snap.ready_count != 1 {
            snap.ready_client_id = None;
        }
        snap
    }

    pub fn start_for_client(&self, client_id: u64) -> Result<(), &'static str> {
        let request_id = self.next_request_id();
        if !self.send(client_id, "start", &request_id) {
            return Err("disconnected");
        }
        if let Ok(mut pending) = self.pending.lock() {
            *pending = Some(Pending {
                request_id: request_id.clone(),
                client_id,
                action: "start",
                acked: false,
            });
        }
        self.arm_ack_timeout(request_id);
        Ok(())
    }

    pub fn send_action_for_client(&self, client_id: u64, action: &'static str) -> bool {
        let request_id = self.next_request_id();
        if !self.send(client_id, action, &request_id) {
            return false;
        }
        if action == "stop" || action == "cancel" {
            if let Ok(mut pending) = self.pending.lock() {
                *pending = Some(Pending {
                    request_id: request_id.clone(),
                    client_id,
                    action,
                    acked: false,
                });
            }
            self.arm_ack_timeout(request_id);
        }
        true
    }

    pub fn clear_pending(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            *pending = None;
        }
    }

    pub fn on_ack(&self, value: &Value) -> RemoteAckOutcome {
        let Some(request_id) = value.get("requestId").and_then(Value::as_str) else {
            return RemoteAckOutcome::Ignored;
        };
        let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(false);
        let code = value
            .get("code")
            .and_then(Value::as_str)
            .map(str::to_string);

        let matched = {
            let Ok(mut pending) = self.pending.lock() else {
                return RemoteAckOutcome::Ignored;
            };
            match pending.as_mut() {
                Some(current) if current.request_id == request_id => {
                    let info = (current.client_id, current.action);
                    if ok && current.action == "start" {
                        current.acked = true;
                    } else {
                        *pending = None;
                    }
                    Some(info)
                }
                _ => None,
            }
        };

        let Some((client_id, action)) = matched else {
            return RemoteAckOutcome::Ignored;
        };

        if ok {
            if action == "start" {
                self.arm_listen_timeout(request_id.to_string());
            }
            RemoteAckOutcome::Accepted { client_id, action }
        } else {
            RemoteAckOutcome::Rejected {
                client_id,
                action,
                code,
            }
        }
    }

    fn send(&self, client_id: u64, action: &'static str, request_id: &str) -> bool {
        let payload = json!({
            "v": 1,
            "type": "mic.remote",
            "requestId": request_id,
            "action": action,
            "ts": now_ms(),
        })
        .to_string();
        let Ok(slot) = self.senders.lock() else {
            return false;
        };
        let Some(senders) = slot.as_ref() else {
            return false;
        };
        let Ok(senders) = senders.lock() else {
            return false;
        };
        let Some(tx) = senders.get(&client_id) else {
            return false;
        };
        tx.send(payload).is_ok()
    }

    fn next_request_id(&self) -> String {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        format!("h{:013x}{:06x}", now_ms(), seq & 0xff_ffff)
    }

    fn arm_ack_timeout(&self, request_id: String) {
        let weak = self.self_weak.get().cloned();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(ACK_TIMEOUT).await;
            let Some(this) = weak.and_then(|weak| weak.upgrade()) else {
                return;
            };
            let timed_out_client = {
                let Ok(mut pending) = this.pending.lock() else {
                    return;
                };
                match pending.as_ref() {
                    Some(current) if current.request_id == request_id && !current.acked => {
                        let cid = current.client_id;
                        *pending = None;
                        Some(cid)
                    }
                    _ => None,
                }
            };
            if let Some(client_id) = timed_out_client {
                this.notify_timeout(client_id, "ack_timeout");
            }
        });
    }

    fn arm_listen_timeout(&self, request_id: String) {
        let weak = self.self_weak.get().cloned();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(LISTEN_TIMEOUT).await;
            let Some(this) = weak.and_then(|weak| weak.upgrade()) else {
                return;
            };
            let timed_out_client = {
                let Ok(mut pending) = this.pending.lock() else {
                    return;
                };
                match pending.as_ref() {
                    Some(current) if current.request_id == request_id && current.acked => {
                        let cid = current.client_id;
                        *pending = None;
                        Some(cid)
                    }
                    _ => None,
                }
            };
            if let Some(client_id) = timed_out_client {
                this.notify_timeout(client_id, "start_timeout");
            }
        });
    }

    fn notify_timeout(&self, client_id: u64, reason: &'static str) {
        if let Some(observer) = self.timeout_observer.get().and_then(Weak::upgrade) {
            observer.on_remote_timeout(client_id, reason);
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(action: &str, request_id: &str) -> Value {
        json!({ "v": 1, "type": "mic.remote", "requestId": request_id, "action": action, "ts": 1 })
    }

    #[test]
    fn remote_payload_has_action_and_request_id() {
        let value = payload("start", "h1");
        assert_eq!(value["action"], "start");
        assert_eq!(value["requestId"], "h1");
    }
}
