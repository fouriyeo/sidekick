//! 桌面端多来源麦克风路由器。
//!
//! 统一接管「电脑全局快捷键」语音输入：
//! - `auto` 模式：按 3 类桶优先级（默认 手机 > 外接耳机/麦 > 电脑内置）0ms 挑选可用麦，
//!   自动跳过未就绪手机与虚拟声卡；若遇极短后台竞态被拒单，瞬时刷新手机就绪态并回退本地麦；
//! - `pinned` 模式：只用锁定目标（手机或指定本地麦，允许选虚拟设备），不可用时明确提示、绝不静默切麦。
//!
//! 手机端手按麦克风胶囊不经本模块，仅与桌面端共享 `MicSessionHub` 的单会话互斥锁。

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::mpsc;

use crate::desktop_audio::{
    self, LocalCapture, LocalDeviceKind, LocalMicDevice, MicCategory, MicPermission,
    pcm16_rms_level, shorten_source_label,
};
use crate::hotkey;
use crate::mic_hud;
use crate::mic_panel;
use crate::mic_remote::{PhoneSnapshot, RemoteAckOutcome, RemoteMic, RemoteTimeoutObserver};
use crate::mic_session::{MicSessionHub, SessionObserver, SessionOwner};

/// 设置页监听的路由状态变更事件。
pub const EVENT_CHANGED: &str = "mic-routing-changed";
/// 单次本地录音最大时长（60 秒，与手机端一致）。
const LOCAL_MAX_MS: u32 = 60_000;
const HUD_LINGER: Duration = Duration::from_millis(2500);
const HUD_ERROR_LINGER: Duration = Duration::from_millis(4500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RoutingMode {
    Auto,
    Pinned,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PinnedTarget {
    Phone,
    #[serde(rename_all = "camelCase")]
    Local {
        device_uid: String,
        last_known_name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicRoutingConfig {
    pub mode: RoutingMode,
    pub priority: Vec<MicCategory>,
    #[serde(default)]
    pub disabled: Vec<MicCategory>,
    #[serde(default)]
    pub pinned: Option<PinnedTarget>,
}

impl Default for MicRoutingConfig {
    fn default() -> Self {
        Self {
            mode: RoutingMode::Auto,
            priority: MicCategory::ALL.to_vec(),
            disabled: Vec::new(),
            pinned: None,
        }
    }
}

impl MicRoutingConfig {
    /// 规整优先级与禁用列表，保证 3 类桶不重复且不缺失。
    pub fn normalized(mut self) -> Self {
        let mut seen = Vec::with_capacity(3);
        for cat in self.priority {
            if !seen.contains(&cat) {
                seen.push(cat);
            }
        }
        for cat in MicCategory::ALL {
            if !seen.contains(&cat) {
                seen.push(cat);
            }
        }
        self.priority = seen;

        let mut disabled = Vec::with_capacity(3);
        for cat in self.disabled {
            if !disabled.contains(&cat) {
                disabled.push(cat);
            }
        }
        self.disabled = disabled;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneUiStatus {
    pub connected: bool,
    pub ready: bool,
    pub standby: bool,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSourceSummary {
    pub label: String,
    pub short_label: String,
    pub category: Option<MicCategory>,
    pub ready: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MicRoutingStatus {
    pub config: MicRoutingConfig,
    pub permission: MicPermission,
    pub platform: String,
    pub phone: PhoneUiStatus,
    pub devices: Vec<LocalMicDevice>,
    pub active_summary: ActiveSourceSummary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteDecision {
    Phone {
        client_id: u64,
    },
    Local {
        uid: String,
        name: String,
        kind: LocalDeviceKind,
    },
    Unavailable {
        code: &'static str,
    },
}

fn permission_error(permission: MicPermission) -> Option<&'static str> {
    match permission {
        MicPermission::Authorized => None,
        MicPermission::NotDetermined => Some("mic_permission_prompt"),
        MicPermission::Denied | MicPermission::Restricted => Some("mic_permission_denied"),
        MicPermission::Unsupported => Some("desktop_capture_unsupported"),
    }
}

fn pick_external(devices: &[LocalMicDevice]) -> Option<&LocalMicDevice> {
    let externals: Vec<&LocalMicDevice> = devices
        .iter()
        .filter(|dev| dev.kind == LocalDeviceKind::External)
        .collect();
    externals
        .iter()
        .copied()
        .find(|dev| dev.is_default)
        .or_else(|| externals.into_iter().max_by_key(|dev| dev.seen_order))
}

fn pick_builtin(devices: &[LocalMicDevice]) -> Option<&LocalMicDevice> {
    let builtins: Vec<&LocalMicDevice> = devices
        .iter()
        .filter(|dev| dev.kind == LocalDeviceKind::Builtin)
        .collect();
    builtins
        .iter()
        .copied()
        .find(|dev| dev.is_default)
        .or_else(|| builtins.into_iter().next())
}

/// 纯路由决策：根据配置、手机快照、本地设备与权限，O(1) 决定录音来源或不可用原因。
pub fn resolve_route(
    config: &MicRoutingConfig,
    phone: &PhoneSnapshot,
    devices: &[LocalMicDevice],
    permission: MicPermission,
) -> RouteDecision {
    match config.mode {
        RoutingMode::Auto => {
            let mut blocked: Option<&'static str> = None;
            for &category in &config.priority {
                if config.disabled.contains(&category) {
                    continue;
                }
                match category {
                    MicCategory::Phone => {
                        if phone.ready_count == 1 {
                            if let Some(client_id) = phone.ready_client_id {
                                return RouteDecision::Phone { client_id };
                            }
                        } else if phone.ready_count > 1 {
                            blocked.get_or_insert("multi_phone");
                        }
                    }
                    MicCategory::External => {
                        if let Some(dev) = pick_external(devices) {
                            if let Some(err) = permission_error(permission) {
                                blocked.get_or_insert(err);
                            } else {
                                return RouteDecision::Local {
                                    uid: dev.uid.clone(),
                                    name: dev.name.clone(),
                                    kind: dev.kind,
                                };
                            }
                        }
                    }
                    MicCategory::Builtin => {
                        if let Some(dev) = pick_builtin(devices) {
                            if let Some(err) = permission_error(permission) {
                                blocked.get_or_insert(err);
                            } else {
                                return RouteDecision::Local {
                                    uid: dev.uid.clone(),
                                    name: dev.name.clone(),
                                    kind: dev.kind,
                                };
                            }
                        }
                    }
                }
            }
            RouteDecision::Unavailable {
                code: blocked.unwrap_or("no_available_mic"),
            }
        }
        RoutingMode::Pinned => match &config.pinned {
            None => RouteDecision::Unavailable {
                code: "no_available_mic",
            },
            Some(PinnedTarget::Phone) => {
                if phone.ready_count == 1 {
                    if let Some(client_id) = phone.ready_client_id {
                        return RouteDecision::Phone { client_id };
                    }
                }
                if phone.ready_count > 1 {
                    RouteDecision::Unavailable {
                        code: "multi_phone",
                    }
                } else if phone.connected_enabled > 0 {
                    RouteDecision::Unavailable {
                        code: "pinned_phone_not_ready",
                    }
                } else {
                    RouteDecision::Unavailable { code: "no_phone" }
                }
            }
            Some(PinnedTarget::Local { device_uid, .. }) => {
                let Some(dev) = devices.iter().find(|item| item.uid == *device_uid) else {
                    return RouteDecision::Unavailable {
                        code: "pinned_device_offline",
                    };
                };
                if let Some(err) = permission_error(permission) {
                    return RouteDecision::Unavailable { code: err };
                }
                RouteDecision::Local {
                    uid: dev.uid.clone(),
                    name: dev.name.clone(),
                    kind: dev.kind,
                }
            }
        },
    }
}

fn build_active_summary(
    config: &MicRoutingConfig,
    phone: &PhoneSnapshot,
    devices: &[LocalMicDevice],
    permission: MicPermission,
) -> ActiveSourceSummary {
    match resolve_route(config, phone, devices, permission) {
        RouteDecision::Phone { .. } => ActiveSourceSummary {
            label: "手机".to_string(),
            short_label: "手机".to_string(),
            category: Some(MicCategory::Phone),
            ready: true,
            reason: None,
        },
        RouteDecision::Local { name, kind, .. } => ActiveSourceSummary {
            short_label: shorten_source_label(&name, Some(kind)),
            label: name,
            category: Some(match kind {
                LocalDeviceKind::Builtin => MicCategory::Builtin,
                LocalDeviceKind::External | LocalDeviceKind::Virtual => MicCategory::External,
            }),
            ready: true,
            reason: None,
        },
        RouteDecision::Unavailable { code } => {
            let label = match (&config.mode, &config.pinned) {
                (RoutingMode::Pinned, Some(PinnedTarget::Phone)) => "手机 · 未就绪".to_string(),
                (
                    RoutingMode::Pinned,
                    Some(PinnedTarget::Local {
                        last_known_name, ..
                    }),
                ) => {
                    if last_known_name.trim().is_empty() {
                        "未连接".to_string()
                    } else {
                        format!("{last_known_name} · 未就绪")
                    }
                }
                _ => match code {
                    "mic_permission_prompt" | "mic_permission_denied" => "需要麦克风权限".to_string(),
                    "multi_phone" => "检测到多台手机".to_string(),
                    _ => "无可用麦克风".to_string(),
                },
            };
            ActiveSourceSummary {
                short_label: label.clone(),
                label,
                category: None,
                ready: false,
                reason: Some(code.to_string()),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Connecting,
    Listening,
    Processing,
}

struct LocalController {
    capture: Option<LocalCapture>,
    forward_handle: Option<tauri::async_runtime::JoinHandle<()>>,
}

enum ActiveRoute {
    Remote {
        client_id: u64,
        allow_fallback: bool,
    },
    Local {
        session: String,
        controller: Option<LocalController>,
    },
}

struct RouterInner {
    config: MicRoutingConfig,
    devices: Vec<LocalMicDevice>,
    phase: Phase,
    route: Option<ActiveRoute>,
}

pub struct MicRouter {
    app: AppHandle,
    remote: Arc<RemoteMic>,
    session_hub: Arc<MicSessionHub>,
    inner: Mutex<RouterInner>,
    self_weak: OnceLock<Weak<MicRouter>>,
}

impl MicRouter {
    pub fn new(
        app: AppHandle,
        remote: Arc<RemoteMic>,
        session_hub: Arc<MicSessionHub>,
    ) -> Arc<Self> {
        let config = load_config();
        let devices = desktop_audio::list_input_devices();
        let router = Arc::new(Self {
            app,
            remote,
            session_hub,
            inner: Mutex::new(RouterInner {
                config,
                devices,
                phase: Phase::Idle,
                route: None,
            }),
            self_weak: OnceLock::new(),
        });
        let _ = router.self_weak.set(Arc::downgrade(&router));
        router
    }

    /// 注册系统音频设备热插拔监听（150ms 防抖刷新本地快照并通知前端）。
    pub fn start_device_watcher(self: &Arc<Self>) {
        let (tx, mut rx) = mpsc::unbounded_channel();
        desktop_audio::start_device_watcher(tx);
        let weak = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            while rx.recv().await.is_some() {
                tokio::time::sleep(Duration::from_millis(150)).await;
                while rx.try_recv().is_ok() {}
                let Some(router) = weak.upgrade() else {
                    break;
                };
                router.refresh_devices_and_emit().await;
            }
        });
    }

    pub async fn refresh_devices_and_emit(&self) {
        let devices = tokio::task::spawn_blocking(desktop_audio::list_input_devices)
            .await
            .unwrap_or_default();
        let changed = {
            let mut inner = self.inner.lock().unwrap();
            if inner.devices == devices {
                false
            } else {
                inner.devices = devices;
                true
            }
        };
        if changed {
            self.emit_changed();
        }
    }

    pub fn status(&self) -> MicRoutingStatus {
        let config = {
            let inner = self.inner.lock().unwrap();
            inner.config.clone()
        };
        // 前端轮询或请求 status 时顺手刷新一次本地列表，确保即使未触发热插拔事件也准确。
        let devices = desktop_audio::list_input_devices();
        {
            let mut inner = self.inner.lock().unwrap();
            inner.devices = devices.clone();
        }
        let permission = desktop_audio::mic_permission_status();
        let phone = self.remote.snapshot();
        let active_summary = build_active_summary(&config, &phone, &devices, permission);

        MicRoutingStatus {
            config,
            permission,
            platform: std::env::consts::OS.to_string(),
            phone: PhoneUiStatus {
                connected: phone.connected_enabled > 0,
                ready: phone.ready_count == 1,
                standby: phone.standby_count > 0,
                count: phone.connected_enabled,
            },
            devices,
            active_summary,
        }
    }

    pub fn save(&self, config: MicRoutingConfig) -> Result<MicRoutingStatus, String> {
        let config = config.normalized();
        save_config(&config)?;
        {
            let mut inner = self.inner.lock().unwrap();
            inner.config = config;
        }
        let status = self.status();
        let _ = self.app.emit(EVENT_CHANGED, status.clone());
        Ok(status)
    }

    pub fn emit_changed(&self) {
        let status = self.status();
        let _ = self.app.emit(EVENT_CHANGED, status);
    }

    // ---- WS 手机状态与遥控事件入口 -----------------------------------------------

    pub fn update_phone_status(&self, client_id: u64, enabled: bool, standby: bool, ready: bool) {
        if self.remote.update_status(client_id, enabled, standby, ready) {
            if !enabled {
                self.reset_if_remote_connecting(client_id);
            }
            self.emit_changed();
        }
    }

    pub fn on_phone_disconnect(&self, client_id: u64) {
        let removed = self.remote.disconnect(client_id);
        let reset = self.reset_if_remote_connecting(client_id);
        if reset {
            hotkey::set_recording(&self.app, false);
        }
        if removed {
            self.emit_changed();
        }
    }

    fn reset_if_remote_connecting(&self, client_id: u64) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let matches = matches!(
            inner.route,
            Some(ActiveRoute::Remote { client_id: cid, .. }) if cid == client_id
        );
        if matches && inner.phase != Phase::Idle {
            inner.phase = Phase::Idle;
            inner.route = None;
            return true;
        }
        false
    }

    pub fn on_remote_level(&self, level8: u8) {
        let listening_remote = {
            let inner = self.inner.lock().unwrap();
            inner.phase == Phase::Listening
                && matches!(inner.route, Some(ActiveRoute::Remote { .. }))
        };
        if listening_remote {
            mic_panel::set_level(&self.app, f32::from(level8) / 100.0);
        }
    }

    pub async fn on_remote_ack(&self, value: &Value) {
        match self.remote.on_ack(value) {
            RemoteAckOutcome::Ignored | RemoteAckOutcome::Accepted { .. } => {}
            RemoteAckOutcome::Rejected {
                client_id,
                action,
                code,
            } => {
                if action != "start" {
                    return;
                }
                let allow_fallback = {
                    let mut inner = self.inner.lock().unwrap();
                    let matches = matches!(
                        inner.route,
                        Some(ActiveRoute::Remote { client_id: cid, .. }) if cid == client_id
                    );
                    if !matches {
                        false
                    } else {
                        let fallback = match inner.route {
                            Some(ActiveRoute::Remote { allow_fallback, .. }) => allow_fallback,
                            _ => false,
                        };
                        inner.phase = Phase::Idle;
                        inner.route = None;
                        fallback
                    }
                };
                let is_race_reject = matches!(
                    code.as_deref(),
                    Some("standby_off" | "not_pet_page")
                );
                if allow_fallback && is_race_reject {
                    if self.remote.mark_not_ready(client_id) {
                        self.emit_changed();
                    }
                    self.start_from_idle(false).await;
                    return;
                }
                mic_hud::show(
                    &self.app,
                    json!({
                        "v": 1,
                        "state": "unavailable",
                        "reason": code.as_deref(),
                        "ts": now_ms(),
                    }),
                );
                mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);
            }
        }
    }

    // ---- 快捷键动作入口 ---------------------------------------------------------

    pub async fn on_trigger(&self) {
        let (phase, action) = {
            let inner = self.inner.lock().unwrap();
            match inner.phase {
                Phase::Idle => (Phase::Idle, None),
                Phase::Connecting => (Phase::Connecting, None),
                Phase::Processing => (Phase::Processing, None),
                Phase::Listening => match &inner.route {
                    Some(ActiveRoute::Remote { client_id, .. }) => {
                        (Phase::Listening, Some(("remote", *client_id, String::new())))
                    }
                    Some(ActiveRoute::Local { session, .. }) => {
                        (Phase::Listening, Some(("local", 0, session.clone())))
                    }
                    None => (Phase::Listening, None),
                },
            }
        };

        match phase {
            Phase::Idle => self.start_from_idle(true).await,
            Phase::Connecting => {
                mic_hud::show(
                    &self.app,
                    json!({ "v": 1, "state": "connecting", "ts": now_ms() }),
                );
                mic_hud::hide_later(&self.app, Duration::from_millis(4000));
            }
            Phase::Processing => {
                mic_hud::show(
                    &self.app,
                    json!({ "v": 1, "state": "processing", "ts": now_ms() }),
                );
                mic_hud::hide_later(&self.app, Duration::from_millis(4000));
            }
            Phase::Listening => {
                if let Some((kind, client_id, session)) = action {
                    if kind == "remote" {
                        self.send_remote_action(client_id, "stop");
                    } else {
                        self.finish_local(&session).await;
                    }
                }
            }
        }
    }

    pub async fn on_release(&self) {
        let target = {
            let inner = self.inner.lock().unwrap();
            if inner.phase != Phase::Listening {
                None
            } else {
                match &inner.route {
                    Some(ActiveRoute::Remote { client_id, .. }) => Some((true, *client_id, String::new())),
                    Some(ActiveRoute::Local { session, .. }) => Some((false, 0, session.clone())),
                    None => None,
                }
            }
        };
        if let Some((is_remote, client_id, session)) = target {
            if is_remote {
                self.send_remote_action(client_id, "stop");
            } else {
                self.finish_local(&session).await;
            }
        }
    }

    pub async fn on_cancel(&self) {
        let target = {
            let inner = self.inner.lock().unwrap();
            if inner.phase != Phase::Listening {
                None
            } else {
                match &inner.route {
                    Some(ActiveRoute::Remote { client_id, .. }) => Some((true, *client_id, String::new())),
                    Some(ActiveRoute::Local { session, .. }) => Some((false, 0, session.clone())),
                    None => None,
                }
            }
        };
        if let Some((is_remote, client_id, session)) = target {
            if is_remote {
                self.send_remote_action(client_id, "cancel");
            } else {
                self.cancel_local(&session, "user_cancel").await;
            }
        }
    }

    async fn start_from_idle(&self, allow_phone_fallback: bool) {
        let devices = tokio::task::spawn_blocking(desktop_audio::list_input_devices)
            .await
            .unwrap_or_default();
        let permission = desktop_audio::mic_permission_status();
        let phone = self.remote.snapshot();

        let (config, already_busy) = {
            let mut inner = self.inner.lock().unwrap();
            inner.devices = devices.clone();
            if inner.phase != Phase::Idle {
                (inner.config.clone(), true)
            } else {
                (inner.config.clone(), false)
            }
        };
        if already_busy {
            return;
        }

        let decision = resolve_route(&config, &phone, &devices, permission);
        match decision {
            RouteDecision::Phone { client_id } => {
                let allow_fallback = allow_phone_fallback && config.mode == RoutingMode::Auto;
                {
                    let mut inner = self.inner.lock().unwrap();
                    if inner.phase != Phase::Idle {
                        return;
                    }
                    inner.phase = Phase::Connecting;
                    inner.route = Some(ActiveRoute::Remote {
                        client_id,
                        allow_fallback,
                    });
                }
                if self.remote.start_for_client(client_id).is_err() {
                    {
                        let mut inner = self.inner.lock().unwrap();
                        inner.phase = Phase::Idle;
                        inner.route = None;
                    }
                    if allow_fallback && self.remote.disconnect(client_id) {
                        self.emit_changed();
                        let next = resolve_route(
                            &config,
                            &self.remote.snapshot(),
                            &devices,
                            permission,
                        );
                        if let RouteDecision::Local { uid, name, kind } = next {
                            self.start_local_capture(uid, name, kind).await;
                            return;
                        }
                    }
                    mic_hud::show(
                        &self.app,
                        json!({ "v": 1, "state": "failed", "reason": "disconnected", "ts": now_ms() }),
                    );
                    mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);
                    return;
                }
                mic_hud::show(
                    &self.app,
                    json!({ "v": 1, "state": "connecting", "ts": now_ms() }),
                );
            }
            RouteDecision::Local { uid, name, kind } => {
                self.start_local_capture(uid, name, kind).await;
            }
            RouteDecision::Unavailable { code } => {
                if code == "mic_permission_prompt" {
                    let weak = self.self_weak.get().cloned();
                    desktop_audio::request_mic_permission(Box::new(move |_| {
                        if let Some(router) = weak.and_then(|w| w.upgrade()) {
                            router.emit_changed();
                        }
                    }));
                }
                mic_hud::show(
                    &self.app,
                    json!({ "v": 1, "state": "unavailable", "reason": code, "ts": now_ms() }),
                );
                mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);
            }
        }
    }

    async fn start_local_capture(&self, uid: String, name: String, kind: LocalDeviceKind) {
        let short_label = shorten_source_label(&name, Some(kind));
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.phase != Phase::Idle {
                return;
            }
            inner.phase = Phase::Connecting;
            inner.route = Some(ActiveRoute::Local {
                session: String::new(),
                controller: None,
            });
        }

        let session = match self.session_hub.start_local(short_label.clone(), LOCAL_MAX_MS) {
            Ok(session) => session,
            Err(code) => {
                {
                    let mut inner = self.inner.lock().unwrap();
                    inner.phase = Phase::Idle;
                    inner.route = None;
                }
                mic_hud::show(
                    &self.app,
                    json!({ "v": 1, "state": "failed", "reason": code, "ts": now_ms() }),
                );
                mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);
                return;
            }
        };

        {
            let mut inner = self.inner.lock().unwrap();
            if let Some(ActiveRoute::Local {
                session: slot, ..
            }) = inner.route.as_mut()
            {
                *slot = session.clone();
            }
        }

        let (frame_tx, mut frame_rx) = mpsc::unbounded_channel();
        let uid_clone = uid.clone();
        let capture = match tokio::task::spawn_blocking(move || {
            desktop_audio::start_capture(&uid_clone, frame_tx)
        })
        .await
        {
            Ok(Ok(capture)) => capture,
            Ok(Err(code)) => {
                self.session_hub.stop_local(&session, false, Some(code));
                mic_hud::show(
                    &self.app,
                    json!({ "v": 1, "state": "failed", "reason": code, "ts": now_ms() }),
                );
                mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);
                return;
            }
            Err(_) => {
                self.session_hub
                    .stop_local(&session, false, Some("mic_open_failed"));
                mic_hud::show(
                    &self.app,
                    json!({ "v": 1, "state": "failed", "reason": "mic_open_failed", "ts": now_ms() }),
                );
                mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);
                return;
            }
        };

        let weak = self.self_weak.get().cloned();
        let hub = self.session_hub.clone();
        let app = self.app.clone();
        let session_for_task = session.clone();
        let forward_handle = tauri::async_runtime::spawn(async move {
            while let Some(pcm) = frame_rx.recv().await {
                let show_wave = weak
                    .as_ref()
                    .and_then(|w| w.upgrade())
                    .map(|router| {
                        let inner = router.inner.lock().unwrap();
                        inner.phase == Phase::Listening
                            && matches!(&inner.route, Some(ActiveRoute::Local { session: s, .. }) if *s == session_for_task)
                    })
                    .unwrap_or(false);
                if show_wave {
                    mic_panel::set_level(&app, pcm16_rms_level(&pcm));
                }
                let _ = hub.push_local_frame(&session_for_task, pcm);
            }
        });

        let should_abort = {
            let mut inner = self.inner.lock().unwrap();
            let is_listening = inner.phase == Phase::Listening;
            match inner.route.as_mut() {
                Some(ActiveRoute::Local {
                    session: current_session,
                    controller,
                    ..
                }) if *current_session == session && is_listening => {
                    *controller = Some(LocalController {
                        capture: Some(capture),
                        forward_handle: Some(forward_handle),
                    });
                    None
                }
                _ => Some((capture, forward_handle)),
            }
        };

        // 如果启动采集这瞬间用户已经按下取消/看门狗已经回收了会话，立即安全释放队列。
        if let Some((capture, forward_handle)) = should_abort {
            forward_handle.abort();
            let _ = tokio::task::spawn_blocking(move || capture.stop(false)).await;
        }
    }

    async fn finish_local(&self, session: &str) {
        let controller = {
            let mut inner = self.inner.lock().unwrap();
            let matches = matches!(
                &inner.route,
                Some(ActiveRoute::Local { session: s, .. }) if s == session
            );
            if !matches {
                return;
            }
            inner.phase = Phase::Processing;
            match inner.route.as_mut() {
                Some(ActiveRoute::Local { controller, .. }) => controller.take(),
                _ => None,
            }
        };

        hotkey::set_recording(&self.app, false);
        mic_hud::show(
            &self.app,
            json!({ "v": 1, "state": "stopping", "ts": now_ms() }),
        );
        mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);

        if let Some(mut ctrl) = controller {
            if let Some(capture) = ctrl.capture.take() {
                let _ = tokio::task::spawn_blocking(move || capture.stop(true)).await;
            }
            if let Some(handle) = ctrl.forward_handle.take() {
                let _ = handle.await;
            }
        }

        self.session_hub.stop_local(session, true, None);
    }

    async fn cancel_local(&self, session: &str, reason: &'static str) {
        let controller = {
            let mut inner = self.inner.lock().unwrap();
            let matches = matches!(
                &inner.route,
                Some(ActiveRoute::Local { session: s, .. }) if s == session
            );
            if !matches {
                return;
            }
            inner.phase = Phase::Idle;
            let taken = match inner.route.as_mut() {
                Some(ActiveRoute::Local { controller, .. }) => controller.take(),
                _ => None,
            };
            inner.route = None;
            taken
        };

        hotkey::set_recording(&self.app, false);
        if let Some(mut ctrl) = controller {
            if let Some(handle) = ctrl.forward_handle.take() {
                handle.abort();
            }
            if let Some(capture) = ctrl.capture.take() {
                let _ = tokio::task::spawn_blocking(move || capture.stop(false)).await;
            }
        }

        self.session_hub.stop_local(session, false, Some(reason));
    }

    fn send_remote_action(&self, client_id: u64, action: &'static str) {
        if !self.remote.send_action_for_client(client_id, action) {
            {
                let mut inner = self.inner.lock().unwrap();
                inner.phase = Phase::Idle;
                inner.route = None;
            }
            hotkey::set_recording(&self.app, false);
            mic_hud::show(
                &self.app,
                json!({ "v": 1, "state": "failed", "reason": "disconnected", "ts": now_ms() }),
            );
            mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);
            return;
        }
        let state = if action == "cancel" {
            "cancelling"
        } else {
            "stopping"
        };
        mic_hud::show(&self.app, json!({ "v": 1, "state": state, "ts": now_ms() }));
        mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);
    }
}

impl RemoteTimeoutObserver for MicRouter {
    fn on_remote_timeout(&self, client_id: u64, reason: &'static str) {
        let matched = {
            let mut inner = self.inner.lock().unwrap();
            let is_remote = matches!(
                inner.route,
                Some(ActiveRoute::Remote { client_id: cid, .. }) if cid == client_id
            );
            if is_remote && inner.phase == Phase::Connecting {
                inner.phase = Phase::Idle;
                inner.route = None;
                true
            } else {
                false
            }
        };
        if !matched {
            return;
        }
        hotkey::set_recording(&self.app, false);
        mic_hud::show(
            &self.app,
            json!({ "v": 1, "state": "failed", "reason": reason, "ts": now_ms() }),
        );
        mic_hud::hide_later(&self.app, HUD_ERROR_LINGER);
    }
}

impl SessionObserver for MicRouter {
    fn on_listening(&self, owner: SessionOwner, source_label: Option<&str>) {
        if matches!(owner, SessionOwner::Remote(_)) {
            self.remote.clear_pending();
        }
        {
            let mut inner = self.inner.lock().unwrap();
            match owner {
                SessionOwner::Remote(client_id) => {
                    // 手机端手动按胶囊说话不经过 on_trigger；此处同步进 Listening，允许桌面 HUD 与 Esc 取消对齐。
                    if inner.route.is_none() || matches!(inner.route, Some(ActiveRoute::Remote { .. }))
                    {
                        inner.phase = Phase::Listening;
                        inner.route = Some(ActiveRoute::Remote {
                            client_id,
                            allow_fallback: false,
                        });
                    }
                }
                SessionOwner::Local => {
                    if matches!(inner.route, Some(ActiveRoute::Local { .. })) {
                        inner.phase = Phase::Listening;
                    }
                }
            }
        }
        hotkey::set_recording(&self.app, true);
        let source = match owner {
            SessionOwner::Remote(_) => "手机",
            SessionOwner::Local => source_label.unwrap_or("Mac 麦"),
        };
        mic_hud::show(
            &self.app,
            json!({
                "v": 1,
                "state": "listening",
                "source": source,
                "startedAt": now_ms(),
                "ts": now_ms(),
            }),
        );
    }

    fn on_processing(&self, owner: SessionOwner) {
        if matches!(owner, SessionOwner::Remote(_)) {
            self.remote.clear_pending();
        }
        {
            let mut inner = self.inner.lock().unwrap();
            inner.phase = Phase::Processing;
        }
        hotkey::set_recording(&self.app, false);
        mic_hud::show(
            &self.app,
            json!({ "v": 1, "state": "processing", "ts": now_ms() }),
        );
    }

    fn on_polishing(&self, _owner: SessionOwner) {
        mic_hud::show(
            &self.app,
            json!({ "v": 1, "state": "polishing", "ts": now_ms() }),
        );
    }

    fn on_result(
        &self,
        owner: SessionOwner,
        outcome: &str,
        reason: Option<&str>,
        polished: bool,
    ) {
        if matches!(owner, SessionOwner::Remote(_)) {
            self.remote.clear_pending();
        }
        {
            let mut inner = self.inner.lock().unwrap();
            inner.phase = Phase::Idle;
            inner.route = None;
        }
        hotkey::set_recording(&self.app, false);
        let state = match outcome {
            "inserted" => "delivered",
            "copied" => "copied",
            _ => "failed",
        };
        mic_hud::show(
            &self.app,
            json!({ "v": 1, "state": state, "reason": reason, "polished": polished, "ts": now_ms() }),
        );
        let linger = if state == "failed" {
            HUD_ERROR_LINGER
        } else {
            HUD_LINGER
        };
        mic_hud::hide_later(&self.app, linger);
    }

    fn on_cancelled(&self, owner: SessionOwner, reason: Option<&str>) {
        if matches!(owner, SessionOwner::Remote(_)) {
            self.remote.clear_pending();
        }
        let local_cleanup = {
            let mut inner = self.inner.lock().unwrap();
            inner.phase = Phase::Idle;
            let ctrl = match inner.route.as_mut() {
                Some(ActiveRoute::Local { controller, .. }) => controller.take(),
                _ => None,
            };
            inner.route = None;
            ctrl
        };
        if let Some(mut ctrl) = local_cleanup {
            if let Some(handle) = ctrl.forward_handle.take() {
                handle.abort();
            }
            if let Some(capture) = ctrl.capture.take() {
                tauri::async_runtime::spawn_blocking(move || capture.stop(false));
            }
        }
        hotkey::set_recording(&self.app, false);
        mic_hud::show(
            &self.app,
            json!({ "v": 1, "state": "cancelled", "reason": reason, "ts": now_ms() }),
        );
        mic_hud::hide_later(&self.app, HUD_LINGER);
    }
}

pub fn config_path() -> PathBuf {
    crate::app_paths::data_dir().join("mic-routing.json")
}

pub fn load_config() -> MicRoutingConfig {
    let path = config_path();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return MicRoutingConfig::default();
    };
    match serde_json::from_str::<MicRoutingConfig>(&text) {
        Ok(config) => config.normalized(),
        Err(error) => {
            eprintln!("[mic-router] 读取 {path:?} 失败，使用默认配置: {error}");
            MicRoutingConfig::default()
        }
    }
}

pub fn save_config(config: &MicRoutingConfig) -> Result<(), String> {
    let path = config_path();
    crate::app_paths::ensure_parent(&path)
        .map_err(|error| format!("创建配置目录失败: {error}"))?;
    let bytes =
        serde_json::to_vec_pretty(config).map_err(|error| format!("序列化失败: {error}"))?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, bytes).map_err(|error| format!("保存失败: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&temp, &path).map_err(|error| format!("保存失败: {error}"))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn mic_routing_status(state: State<'_, Arc<MicRouter>>) -> MicRoutingStatus {
    state.status()
}

#[tauri::command]
pub fn mic_routing_save(
    state: State<'_, Arc<MicRouter>>,
    config: MicRoutingConfig,
) -> Result<MicRoutingStatus, String> {
    state.save(config)
}

#[tauri::command]
pub fn mic_permission_request(state: State<'_, Arc<MicRouter>>) {
    let router = state.inner().clone();
    desktop_audio::request_mic_permission(Box::new(move |_| {
        router.emit_changed();
    }));
}

/// 今天页「记一条」/ 备忘卡 capture：与全局快捷键走同一条 Trigger 路径。
/// 手机没连/未就绪时由 HUD 与现有路由给出失败提示，不伪造成功。
#[tauri::command]
pub async fn remote_mic_trigger(state: State<'_, Arc<MicRouter>>) -> Result<(), String> {
    let router = state.inner().clone();
    router.on_trigger().await;
    Ok(())
}

#[tauri::command]
pub fn mic_permission_open_settings() -> Result<(), String> {
    desktop_audio::open_mic_settings()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone(ready: bool, enabled_count: usize, client_id: Option<u64>) -> PhoneSnapshot {
        PhoneSnapshot {
            connected_enabled: enabled_count,
            ready_count: usize::from(ready),
            standby_count: usize::from(ready),
            ready_client_id: if ready { client_id } else { None },
        }
    }

    fn device(
        uid: &str,
        name: &str,
        kind: LocalDeviceKind,
        is_default: bool,
        seen_order: u64,
    ) -> LocalMicDevice {
        LocalMicDevice {
            uid: uid.to_string(),
            name: name.to_string(),
            kind,
            is_default,
            seen_order,
        }
    }

    #[test]
    fn normalizes_priority_to_complete_unique_three_buckets() {
        let cfg = MicRoutingConfig {
            mode: RoutingMode::Auto,
            priority: vec![MicCategory::External, MicCategory::External],
            disabled: vec![MicCategory::Builtin, MicCategory::Builtin],
            pinned: None,
        }
        .normalized();
        assert_eq!(
            cfg.priority,
            vec![MicCategory::External, MicCategory::Phone, MicCategory::Builtin]
        );
        assert_eq!(cfg.disabled, vec![MicCategory::Builtin]);
    }

    #[test]
    fn auto_follows_default_priority_and_falls_back_on_not_ready_phone() {
        let cfg = MicRoutingConfig::default();
        let devices = vec![
            device("airpods", "AirPods Pro", LocalDeviceKind::External, false, 2),
            device("builtin", "MacBook Pro 麦克风", LocalDeviceKind::Builtin, true, 1),
        ];

        // 1. 手机就绪 → 优先手机
        assert_eq!(
            resolve_route(&cfg, &phone(true, 1, Some(10)), &devices, MicPermission::Authorized),
            RouteDecision::Phone { client_id: 10 }
        );

        // 2. 手机连着但未就绪（锁屏未开待命）→ 0ms 切外接耳机
        assert_eq!(
            resolve_route(&cfg, &phone(false, 1, None), &devices, MicPermission::Authorized),
            RouteDecision::Local {
                uid: "airpods".to_string(),
                name: "AirPods Pro".to_string(),
                kind: LocalDeviceKind::External,
            }
        );

        // 3. 拔掉外接 → 回退电脑内置
        let only_builtin = vec![devices[1].clone()];
        assert_eq!(
            resolve_route(&cfg, &phone(false, 0, None), &only_builtin, MicPermission::Authorized),
            RouteDecision::Local {
                uid: "builtin".to_string(),
                name: "MacBook Pro 麦克风".to_string(),
                kind: LocalDeviceKind::Builtin,
            }
        );
    }

    #[test]
    fn auto_prefers_system_default_within_external_else_latest_seen() {
        let cfg = MicRoutingConfig::default();
        let no_phone = phone(false, 0, None);

        let devices = vec![
            device("usb-1", "USB Mic", LocalDeviceKind::External, true, 1),
            device("bt-2", "AirPods", LocalDeviceKind::External, false, 5),
        ];
        assert_eq!(
            resolve_route(&cfg, &no_phone, &devices, MicPermission::Authorized),
            RouteDecision::Local {
                uid: "usb-1".to_string(),
                name: "USB Mic".to_string(),
                kind: LocalDeviceKind::External,
            }
        );

        // 都不在系统默认上时，选最近接入的（seen_order 最大）
        let devices_no_default = vec![
            device("usb-1", "USB Mic", LocalDeviceKind::External, false, 1),
            device("bt-2", "AirPods", LocalDeviceKind::External, false, 5),
            device("builtin", "Mac 麦", LocalDeviceKind::Builtin, true, 2),
        ];
        assert_eq!(
            resolve_route(&cfg, &no_phone, &devices_no_default, MicPermission::Authorized),
            RouteDecision::Local {
                uid: "bt-2".to_string(),
                name: "AirPods".to_string(),
                kind: LocalDeviceKind::External,
            }
        );
    }

    #[test]
    fn auto_skips_virtual_devices_and_disabled_categories() {
        let mut cfg = MicRoutingConfig::default();
        cfg.disabled = vec![MicCategory::External];
        let devices = vec![
            device("blackhole", "BlackHole 2ch", LocalDeviceKind::Virtual, true, 10),
            device("airpods", "AirPods Pro", LocalDeviceKind::External, false, 5),
            device("builtin", "MacBook 麦克风", LocalDeviceKind::Builtin, false, 1),
        ];
        assert_eq!(
            resolve_route(&cfg, &phone(false, 0, None), &devices, MicPermission::Authorized),
            RouteDecision::Local {
                uid: "builtin".to_string(),
                name: "MacBook 麦克风".to_string(),
                kind: LocalDeviceKind::Builtin,
            }
        );

        // 只剩虚拟设备时，自动模式报错而非选中静音虚拟声卡
        let only_virtual = vec![devices[0].clone()];
        assert_eq!(
            resolve_route(&cfg, &phone(false, 0, None), &only_virtual, MicPermission::Authorized),
            RouteDecision::Unavailable {
                code: "no_available_mic",
            }
        );
    }

    #[test]
    fn auto_reports_permission_when_local_would_be_used_but_still_prefers_phone_if_later() {
        let mut cfg = MicRoutingConfig::default();
        cfg.priority = vec![MicCategory::External, MicCategory::Phone, MicCategory::Builtin];
        let devices = vec![device(
            "airpods",
            "AirPods",
            LocalDeviceKind::External,
            true,
            2,
        )];

        // 外接排在手机前，但本地缺权限、手机在线就绪 → 顺延命中手机
        assert_eq!(
            resolve_route(&cfg, &phone(true, 1, Some(3)), &devices, MicPermission::Denied),
            RouteDecision::Phone { client_id: 3 }
        );

        // 手机离线且本地缺权限 → 返回权限错误码
        assert_eq!(
            resolve_route(&cfg, &phone(false, 0, None), &devices, MicPermission::Denied),
            RouteDecision::Unavailable {
                code: "mic_permission_denied",
            }
        );
        assert_eq!(
            resolve_route(
                &cfg,
                &phone(false, 0, None),
                &devices,
                MicPermission::NotDetermined
            ),
            RouteDecision::Unavailable {
                code: "mic_permission_prompt",
            }
        );
    }

    #[test]
    fn pinned_never_silently_switches_and_allows_virtual_device() {
        let devices = vec![
            device("blackhole", "BlackHole 2ch", LocalDeviceKind::Virtual, false, 9),
            device("builtin", "MacBook 麦克风", LocalDeviceKind::Builtin, true, 1),
        ];

        // 1. 锁定手机：连着但未就绪时不切电脑麦
        let pin_phone = MicRoutingConfig {
            mode: RoutingMode::Pinned,
            priority: MicCategory::ALL.to_vec(),
            disabled: vec![],
            pinned: Some(PinnedTarget::Phone),
        };
        assert_eq!(
            resolve_route(&pin_phone, &phone(false, 1, None), &devices, MicPermission::Authorized),
            RouteDecision::Unavailable {
                code: "pinned_phone_not_ready",
            }
        );
        assert_eq!(
            resolve_route(&pin_phone, &phone(false, 0, None), &devices, MicPermission::Authorized),
            RouteDecision::Unavailable { code: "no_phone" }
        );

        // 2. 锁定离线设备：绝不静默切回内置麦
        let pin_missing = MicRoutingConfig {
            mode: RoutingMode::Pinned,
            priority: MicCategory::ALL.to_vec(),
            disabled: vec![],
            pinned: Some(PinnedTarget::Local {
                device_uid: "airpods-gone".to_string(),
                last_known_name: "AirPods Pro".to_string(),
            }),
        };
        assert_eq!(
            resolve_route(&pin_missing, &phone(true, 1, Some(1)), &devices, MicPermission::Authorized),
            RouteDecision::Unavailable {
                code: "pinned_device_offline",
            }
        );

        // 3. 固定模式下允许选中虚拟设备
        let pin_virtual = MicRoutingConfig {
            mode: RoutingMode::Pinned,
            priority: MicCategory::ALL.to_vec(),
            disabled: vec![],
            pinned: Some(PinnedTarget::Local {
                device_uid: "blackhole".to_string(),
                last_known_name: "BlackHole 2ch".to_string(),
            }),
        };
        assert_eq!(
            resolve_route(&pin_virtual, &phone(false, 0, None), &devices, MicPermission::Authorized),
            RouteDecision::Local {
                uid: "blackhole".to_string(),
                name: "BlackHole 2ch".to_string(),
                kind: LocalDeviceKind::Virtual,
            }
        );
    }
}
