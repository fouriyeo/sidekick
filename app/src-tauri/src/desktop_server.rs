use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, State};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc};
use tokio_util::io::ReaderStream;

use crate::app_focus::{self, FocusLimiter, FocusRequest, IntervalLimiter};
use crate::asr_cloud::AsrCloudState;
use crate::desktop_keys::{self, KeyAction, KeyRegistry};
use crate::desktop_mic::{self, FrontApp};
use crate::discovery;
use crate::dsh_hook::HookBridge;
use crate::memo::desktop::MemoHub;
use crate::mic_remote::RemoteMic;
use crate::mic_router::MicRouter;
use crate::mic_session::MicSessionHub;
use crate::pairing::PairingStore;
use crate::token_usage::TokenUsageStore;
use crate::diary_export::DiaryExportHub;
use crate::hifi_mic::HiFiHub;

static MOBILE_PAGE: &str = include_str!("../mobile/index.html");
// 编译期嵌入的 Android 安装包（由 build.rs 生成；没打过安卓包时为 None）。
include!(concat!(env!("OUT_DIR"), "/embedded_apk.rs"));
/// 旧环境兜底：仓库里的 debug 构建产物（release 包不可用时才用）。
const DEBUG_APK_REL_PATH: &str =
    "gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk";
const APK_FILE_NAME: &str = "Sidekick-Android.apk";
const SERVER_INFO_TIMEOUT: Duration = Duration::from_secs(3);
const SERVER_NOT_READY: &str = "电脑端服务还没起来，请点重试";

static BOUND_PORT: OnceLock<u16> = OnceLock::new();
static DISCOVERY_PORT_STATE: OnceLock<Option<u16>> = OnceLock::new();
static PORT_READY: tokio::sync::Notify = tokio::sync::Notify::const_new();

#[derive(Clone)]
struct AppState {
    tx: broadcast::Sender<String>,
    clients: Arc<AtomicUsize>,
    next_client: Arc<AtomicU64>,
    mic_hub: Arc<MicSessionHub>,
    hook: Arc<HookBridge>,
    asr_cloud: Arc<AsrCloudState>,
    token_usage: Arc<TokenUsageStore>,
    /// 「一键唤起电脑」的全局 1.5s 限频。
    focus_limiter: Arc<FocusLimiter>,
    /// 结果卡片手动按键：最近一次「插入成功」的目标窗口。
    keys: Arc<KeyRegistry>,
    /// 结果卡片手动按键的 500ms 限频。
    key_limiter: Arc<IntervalLimiter>,
    /// 语音备忘录镜像（D115/D118）。
    memo: Arc<MemoHub>,
    /// 英语角词库（双向同步）。
    word: Arc<crate::word::desktop::WordHub>,
    /// WS 定向发送：Key / token / 音频 ack 只回给发起请求的那台设备。
    senders: Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<String>>>>,
    /// 桌面端多来源麦克风路由器。
    router: Arc<MicRouter>,
    /// 扫码配对 + 长期 token 鉴权（本机回环客户端直通）。
    pairing: Arc<PairingStore>,
    /// 桌面日记导出：连续记录按天向手机拉取（D168）。
    export_hub: Arc<DiaryExportHub>,
    /// 手机高保真实时麦克风 → 虚拟声卡（D169）。
    hifi: Arc<HiFiHub>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub ip: String,
    pub port: u16,
    pub url: String,
    pub discovery_port: Option<u16>,
}

/// 虚拟/隧道网卡前缀：VPN（utun）、桥接、AirDrop 等地址不该出现在二维码里。
const VIRTUAL_INTERFACE_PREFIXES: [&str; 8] =
    ["utun", "gif", "stf", "bridge", "awdl", "llw", "anpi", "ap"];

fn is_virtual_interface(name: &str) -> bool {
    VIRTUAL_INTERFACE_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

/// 从网卡列表里挑一个局域网可用的 IPv4：物理网卡（en*）优先，其次是其他非虚拟
/// 接口；回环/自分配地址/虚拟接口都跳过。这样开了 VPN 时也不会把隧道地址当成本机地址。
fn pick_lan_ip(interfaces: impl IntoIterator<Item = (String, IpAddr)>) -> Option<IpAddr> {
    let mut best: Option<(u8, IpAddr)> = None;
    for (name, ip) in interfaces {
        let IpAddr::V4(ipv4) = ip else {
            continue;
        };
        if ipv4.is_loopback() || ipv4.is_link_local() || ipv4.is_unspecified() {
            continue;
        }
        if is_virtual_interface(&name) {
            continue;
        }
        let score = if name.starts_with("en") { 0 } else { 1 };
        if best.is_none_or(|(best_score, _)| score < best_score) {
            best = Some((score, ip));
        }
    }
    best.map(|(_, ip)| ip)
}

/// 本机对外的局域网 IPv4（IP 不写死，每次启动按网卡实时取）。
fn local_ip() -> String {
    local_ip_address::list_afinet_netifas()
        .ok()
        .and_then(pick_lan_ip)
        .map(|ip| ip.to_string())
        .or_else(|| local_ip_address::local_ip().ok().map(|ip| ip.to_string()))
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

pub async fn info() -> Result<ServerInfo, String> {
    let port = wait_for_bound_port(SERVER_INFO_TIMEOUT)
        .await
        .ok_or_else(|| SERVER_NOT_READY.to_string())?;
    let discovery_port = DISCOVERY_PORT_STATE.get().copied().flatten();
    let ip = local_ip();
    Ok(ServerInfo {
        url: format!("http://{ip}:{port}"),
        ip,
        port,
        discovery_port,
    })
}

async fn wait_for_bound_port(timeout: Duration) -> Option<u16> {
    if let Some(port) = BOUND_PORT.get() {
        return Some(*port);
    }

    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let notified = PORT_READY.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();

        if let Some(port) = BOUND_PORT.get() {
            return Some(*port);
        }

        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return BOUND_PORT.get().copied();
        }

        match tokio::time::timeout(remaining, &mut notified).await {
            Ok(()) => {
                if let Some(port) = BOUND_PORT.get() {
                    return Some(*port);
                }
            }
            Err(_) => return BOUND_PORT.get().copied(),
        }
    }
}

async fn mobile_page() -> Html<&'static str> {
    Html(MOBILE_PAGE)
}

/// app 包里的资源目录（打包后是 `Sidekick.app/Contents/Resources`）；开发态返回 None。
fn bundle_resources_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let macos = exe.parent()?;
    if macos.file_name()? != "MacOS" {
        return None;
    }
    let resources = macos.parent()?.join("Resources");
    resources.is_dir().then_some(resources)
}

/// 手机安装包候选路径（按优先级）：
/// 1. `SIDEKICK_APK_PATH`：本地调试自定义；
/// 2. app 包 Resources 里的安装包（以后打进去时不用改代码）；
/// 3. 仓库 `release/Sidekick-Android.apk`：开发机上通常比嵌入副本新；
/// 4. 旧的 debug 构建产物：只给没有 release 包的老环境兜底。
fn apk_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("SIDEKICK_APK_PATH") {
        candidates.push(PathBuf::from(path));
    }
    if let Some(resources) = bundle_resources_dir() {
        candidates.push(resources.join(APK_FILE_NAME));
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    candidates.push(repo.join("release").join(APK_FILE_NAME));
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join(DEBUG_APK_REL_PATH));
    candidates
}

fn apk_response(body: Body, length: u64) -> Response {
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/vnd.android.package-archive"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"Sidekick-Android.apk\""),
    );
    // Content-Length 让手机浏览器能显示进度、也便于断点判断（不支持 Range）。
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn apk_not_found() -> Response {
    const PAGE: &str = r#"<!doctype html>
<html lang="zh-CN">
  <head><meta charset="utf-8" /><meta name="viewport" content="width=device-width, initial-scale=1" /><title>安装包还没准备好</title></head>
  <body style="font-family:-apple-system,'PingFang SC',sans-serif;background:#0f1115;color:#e8eaf0;padding:24px;line-height:1.7">
    <h1 style="font-size:18px;margin:0 0 8px">安装包还没准备好</h1>
    <p style="font-size:14px;color:#8a90a0;margin:0">电脑端没找到 Android 安装包。请在项目里执行
      <code style="color:#aab0c0">scripts/package-android.sh</code> 重新打包后再刷新本页。</p>
  </body>
</html>"#;
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        PAGE,
    )
        .into_response()
}

async fn download_apk() -> Response {
    for path in apk_candidates() {
        let Ok(metadata) = tokio::fs::metadata(&path).await else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Ok(file) = tokio::fs::File::open(&path).await else {
            continue;
        };
        println!("[server] 下发 Android 安装包 {}", path.display());
        return apk_response(Body::from_stream(ReaderStream::new(file)), metadata.len());
    }

    // 磁盘上都没有时用编译期嵌入的那份：换电脑 / 源码目录被移走也能下载。
    if let Some(bytes) = EMBEDDED_APK {
        println!(
            "[server] 下发 Android 安装包（编译期嵌入，{} 字节）",
            bytes.len()
        );
        return apk_response(Body::from(bytes), bytes.len() as u64);
    }

    eprintln!("[server] 找不到 Android 安装包，/download/apk 返回 404");
    apk_not_found()
}

async fn ws_handler(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state, peer))
}

async fn handle_socket(mut socket: WebSocket, state: AppState, peer: SocketAddr) {
    let client_id = state.next_client.fetch_add(1, Ordering::Relaxed);
    if !peer.ip().is_loopback() && authenticate(&mut socket, &state.pairing).await.is_err() {
        return;
    }
    serve_authenticated(socket, state, client_id).await;
}

async fn authenticate(socket: &mut WebSocket, pairing: &PairingStore) -> Result<(), ()> {
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let desktop_id = pairing.desktop_id();
    let required = json!({
        "v": 1,
        "type": "auth.required",
        "nonce": nonce,
        "desktopId": desktop_id,
        "ts": now_ms(),
    });
    if socket
        .send(Message::Text(required.to_string().into()))
        .await
        .is_err()
    {
        return Err(());
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut failures = 0u32;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(());
        }
        let message = match tokio::time::timeout(remaining, socket.next()).await {
            Ok(Some(Ok(message))) => message,
            _ => return Err(()),
        };
        let Message::Text(text) = message else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return Err(());
        };
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "auth.pair" => {
                let code = value.get("code").and_then(Value::as_str).unwrap_or("");
                let device_id = value
                    .get("deviceId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let name = value.get("deviceName").and_then(Value::as_str);
                match pairing.pair(code, device_id, name) {
                    Ok((token, desktop_id)) => {
                        let ok = json!({
                            "v": 1,
                            "type": "auth.ok",
                            "deviceId": device_id,
                            "desktopId": desktop_id,
                            "token": token,
                            "ts": now_ms(),
                        });
                        let _ = socket.send(Message::Text(ok.to_string().into())).await;
                        println!("[auth] paired device={device_id}");
                        return Ok(());
                    }
                    Err(error) => {
                        failures += 1;
                        let _ = socket
                            .send(Message::Text(
                                auth_error("pair_failed", &error).to_string().into(),
                            ))
                            .await;
                        if failures >= 5 {
                            return Err(());
                        }
                    }
                }
            }
            "auth.token" => {
                let device_id = value
                    .get("deviceId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let proof = value.get("proof").and_then(Value::as_str).unwrap_or("");
                if !pairing.verify(device_id, &nonce, proof) {
                    failures += 1;
                    let _ = socket
                        .send(Message::Text(
                            auth_error("unauthorized", "配对已失效，请重新扫码")
                                .to_string()
                                .into(),
                        ))
                        .await;
                    if failures >= 3 {
                        return Err(());
                    }
                    continue;
                }
                let ok = json!({
                    "v": 1,
                    "type": "auth.ok",
                    "deviceId": device_id,
                    "desktopId": pairing.desktop_id(),
                    "ts": now_ms(),
                });
                let _ = socket.send(Message::Text(ok.to_string().into())).await;
                return Ok(());
            }
            _ => {
                failures += 1;
                let _ = socket
                    .send(Message::Text(
                        auth_error("bad_request", "先完成配对鉴权").to_string().into(),
                    ))
                    .await;
                if failures >= 3 {
                    return Err(());
                }
            }
        }
    }
}

fn auth_error(code: &str, message: &str) -> Value {
    json!({
        "v": 1,
        "type": "auth.error",
        "code": code,
        "message": message,
        "ts": now_ms(),
    })
}

async fn serve_authenticated(socket: WebSocket, state: AppState, client_id: u64) {
    let (mut sender, mut receiver) = socket.split();
    // 先订阅广播，再直发当前 AI 状态快照：新连接（手机/网页）立刻拿到四态，
    // 不会因为快照和广播的先后顺序丢状态。
    let mut rx = state.tx.subscribe();
    let (direct_tx, mut direct_rx) = mpsc::unbounded_channel::<String>();
    if let Ok(mut senders) = state.senders.lock() {
        senders.insert(client_id, direct_tx);
    }

    let count = state.clients.fetch_add(1, Ordering::SeqCst) + 1;
    println!("[ws] client connected ({count} online)");
    if sender
        .send(Message::Text(state.hook.snapshot_json().into()))
        .await
        .is_err()
    {
        println!("[ws] 发送 AI 状态快照失败，连接即将关闭");
    }
    // 首用清单 ③④：手机拿不到电脑端真实状态，只能固定显示「在电脑上完成」。
    // 这里在 hook 快照之后直发一条 desktop.status（只含布尔与时间戳，不含 Key/掩码/路径）。
    let asr_status = state.asr_cloud.status();
    let desktop_status = desktop_status_message(
        asr_status.configured,
        asr_status.has_key,
        desktop_mic::accessibility_trusted(),
    );
    if sender
        .send(Message::Text(desktop_status.into()))
        .await
        .is_err()
    {
        println!("[ws] 发送桌面状态快照失败，连接即将关闭");
    }
    let _ = state.tx.send(system_message_with_clients(
        format!("客户端已连接，当前 {count} 个"),
        count,
    ));

    let mut send_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                broadcast = rx.recv() => {
                    match broadcast {
                        Ok(text) => {
                            if sender.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
                direct = direct_rx.recv() => {
                    match direct {
                        Some(text) => {
                            if sender.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    }
                }
            }
        }
    });

    let recv_state = state.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(message)) = receiver.next().await {
            match message {
                Message::Text(text) => {
                    let text = text.to_string();
                    if let Some(kind) = message_type(&text) {
                        // 控制类消息最先识别：它们不进聊天广播，也不打印会话内容。
                        if kind == "key.request" {
                            // 结果卡片的手动按键：不进聊天广播，也不打印任何内容。
                            handle_key_request(&recv_state, client_id, &text);
                            continue;
                        }
                        if kind == "focus.request" {
                            if let Some(request) = begin_focus_request(
                                &recv_state.tx,
                                &recv_state.focus_limiter,
                                &text,
                            ) {
                                let focus_state = recv_state.clone();
                                tokio::spawn(async move {
                                    finish_focus_request(focus_state, request).await;
                                });
                            }
                            continue;
                        }
                        if kind.starts_with("mic.") {
                            handle_mic_text(&recv_state, client_id, &text);
                            continue;
                        }
                        if kind.starts_with("memo.") {
                            handle_memo_text(&recv_state, client_id, &text);
                            continue;
                        }
                        if kind.starts_with("diary.export.") {
                            recv_state.export_hub.handle_text(client_id, &text);
                            continue;
                        }
                        if kind.starts_with("hifi.") {
                            recv_state.hifi.handle_text(client_id, &text);
                            continue;
                        }
                        if kind.starts_with("word.") {
                            handle_word_text(&recv_state, client_id, &text);
                            continue;
                        }
                        if kind == "status.request" {
                            // 手机要一次当前 AI 状态快照；广播给所有客户端即可。
                            let _ = recv_state.tx.send(recv_state.hook.snapshot_json());
                            // 同时补一条电脑端真实状态（首用清单 ③④），只含布尔与时间戳。
                            let asr = recv_state.asr_cloud.status();
                            let _ = recv_state.tx.send(desktop_status_message(
                                asr.configured,
                                asr.has_key,
                                desktop_mic::accessibility_trusted(),
                            ));
                            continue;
                        }
                        if kind == "usage.request" {
                            // 手机用量页打开/切区间时请求一次；只广播聚合快照，
                            // 不包含提示词、路径或 cwd。模型名按 D83 开关决定是否下发。
                            let range = serde_json::from_str::<serde_json::Value>(&text)
                                .ok()
                                .and_then(|value| {
                                    value
                                        .get("range")
                                        .and_then(|range| range.as_str())
                                        .map(|range| range.to_string())
                                })
                                .unwrap_or_else(|| "7d".to_string());
                            let store = recv_state.token_usage.clone();
                            let tx = recv_state.tx.clone();
                            tokio::task::spawn_blocking(move || {
                                let snapshot = store.stats(&range).mobile_json();
                                let _ = tx.send(
                                    serde_json::json!({
                                        "type": "usage",
                                        "v": 1,
                                        "ts": now_ms(),
                                        "data": snapshot,
                                    })
                                    .to_string(),
                                );
                            });
                            continue;
                        }
                    }
                    println!("[ws] recv: {text}");
                    let _ = recv_state.tx.send(text);
                }
                Message::Binary(data) => {
                    if data.starts_with(crate::hifi_protocol::MAGIC) {
                        if let Ok(frame) = crate::hifi_protocol::parse_frame(&data) {
                            recv_state
                                .hifi
                                .push_frame(&frame.session_string(), frame.sequence, frame.payload);
                        }
                    } else if data.starts_with(crate::memo_protocol::MAGIC) {
                        handle_memo_frame(&recv_state, client_id, &data);
                    } else {
                        recv_state.mic_hub.push_remote_frame(client_id, &data);
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    });

    tokio::select! {
        _ = (&mut send_task) => recv_task.abort(),
        _ = (&mut recv_task) => send_task.abort(),
    }

    state.mic_hub.cleanup_remote_client(client_id);
    // 手机断连后从路由器注销并同步前端设备快照。
    state.router.on_phone_disconnect(client_id);
    state.memo.disconnect(client_id);
    state.hifi.on_disconnect(client_id);
    if let Ok(mut senders) = state.senders.lock() {
        senders.remove(&client_id);
    }
    let count = state.clients.fetch_sub(1, Ordering::SeqCst) - 1;
    println!("[ws] client disconnected ({count} online)");
    let _ = state.tx.send(system_message_with_clients(
        format!("客户端断开，当前 {count} 个"),
        count,
    ));
}

fn message_type(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text).ok()?;
    value
        .get("type")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// 校验并受理一条 focus.request：非法请求回 bad_request，限频回 rate_limited，
/// 通过则返回待执行请求（真正的 `open` 在 [`finish_focus_request`] 里异步做）。
fn begin_focus_request(
    tx: &broadcast::Sender<String>,
    limiter: &FocusLimiter,
    text: &str,
) -> Option<FocusRequest> {
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return None,
    };
    // requestId 非法时无法回包关联，直接丢弃（不打印任何会话内容）。
    let Some(request_id) = app_focus::request_id_of(&value) else {
        eprintln!("[focus] 丢弃 requestId 非法的请求");
        return None;
    };
    let request = match app_focus::parse_focus_request(&value) {
        Ok(request) => request,
        Err(code) => {
            let _ = tx.send(
                app_focus::focus_result_json(&request_id, "dsh", false, Some(code), now_ms())
                    .to_string(),
            );
            return None;
        }
    };
    if !limiter.try_acquire(Instant::now()) {
        let _ = tx.send(
            app_focus::focus_result_json(
                &request.request_id,
                &request.source,
                false,
                Some("rate_limited"),
                now_ms(),
            )
            .to_string(),
        );
        return None;
    }
    Some(request)
}

/// 在阻塞线程里执行 `open -a`，再把 focus.result 广播给所有客户端。
async fn finish_focus_request(state: AppState, request: FocusRequest) {
    let source = request.source.clone();
    let launched = tokio::task::spawn_blocking(move || app_focus::activate(&source)).await;
    let (ok, error) = match launched {
        Ok(Ok(())) => (true, None),
        Ok(Err(code)) => (false, Some(code)),
        // 阻塞任务 panic/取消：按启动失败处理，手机可以重试。
        Err(_) => (false, Some("launch_failed")),
    };
    if let Some(code) = error {
        eprintln!("[focus] activate failed: {code}");
    }
    send_json(
        &state,
        app_focus::focus_result_json(&request.request_id, &request.source, ok, error, now_ms()),
    );
}

/// 通过校验、等待执行的按键请求。
struct PendingKey {
    request_id: String,
    action: KeyAction,
    session: String,
    expected_app: FrontApp,
}

fn reply_key_error(
    tx: &broadcast::Sender<String>,
    request_id: &str,
    action: KeyAction,
    code: &str,
) {
    let _ = tx.send(
        desktop_keys::key_result_json(request_id, action, false, Some(code), now_ms()).to_string(),
    );
}

/// 回包里的 action：解析不到就用 enter 占位（只影响错误回包字段）。
fn action_hint(value: &Value) -> KeyAction {
    value
        .get("action")
        .and_then(Value::as_str)
        .and_then(KeyAction::parse)
        .unwrap_or(KeyAction::Enter)
}

/// 校验并受理一条 key.request：非法请求回 bad_request，限频回 rate_limited，
/// 没有可操作目标回 no_target / session_mismatch；通过则返回待执行请求。
///
/// 真正的按键合成在 [`handle_key_request`] 的阻塞线程里做，单测只覆盖到这里。
fn begin_key_request(
    tx: &broadcast::Sender<String>,
    limiter: &IntervalLimiter,
    registry: &KeyRegistry,
    client_id: u64,
    text: &str,
) -> Option<PendingKey> {
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return None,
    };
    // requestId 非法时无法回包关联，直接丢弃（不打印任何内容）。
    let Some(request_id) = app_focus::request_id_of(&value) else {
        eprintln!("[key] 丢弃 requestId 非法的请求");
        return None;
    };
    // 出错时 action 只用于回包字段，取不到就按 enter 占位。
    let action_hint = action_hint(&value);

    let request = match desktop_keys::parse_key_request(&value) {
        Ok(request) => request,
        Err(code) => {
            reply_key_error(tx, &request_id, action_hint, code);
            return None;
        }
    };
    if !limiter.try_acquire(Instant::now()) {
        reply_key_error(tx, &request.request_id, request.action, "rate_limited");
        return None;
    }
    let expected_app = match registry.authorize(client_id, &request.session, Instant::now()) {
        Ok(app) => app,
        Err(code) => {
            reply_key_error(tx, &request.request_id, request.action, code);
            return None;
        }
    };
    Some(PendingKey {
        request_id: request.request_id,
        action: request.action,
        session: request.session,
        expected_app,
    })
}

/// 在阻塞线程里合成按键，再把 key.result 广播给所有客户端。
fn handle_key_request(state: &AppState, client_id: u64, text: &str) {
    if !desktop_keys::supported() {
        // 目前只有 macOS 桌面支持合成按键；仍要用 requestId 回包。
        if let Ok(value) = serde_json::from_str::<Value>(text) {
            if let Some(request_id) = app_focus::request_id_of(&value) {
                reply_key_error(
                    &state.tx,
                    &request_id,
                    action_hint(&value),
                    "unsupported_platform",
                );
            }
        }
        return;
    }

    let Some(pending) =
        begin_key_request(&state.tx, &state.key_limiter, &state.keys, client_id, text)
    else {
        return;
    };

    let tx = state.tx.clone();
    let registry = state.keys.clone();
    tokio::task::spawn_blocking(move || {
        let PendingKey {
            request_id,
            action,
            session,
            expected_app,
        } = pending;
        let gates = desktop_keys::KeyGates {
            current_app: desktop_mic::front_app(),
            secure_input: desktop_mic::secure_input_enabled(),
            accessibility: desktop_mic::accessibility_trusted(),
        };
        let same_app = gates
            .current_app
            .as_ref()
            .is_some_and(|current| expected_app.same_as(current));
        let result = desktop_keys::execute(action, &expected_app, &gates, &|strokes| {
            desktop_keys::post_sequence(strokes)
        });

        match &result {
            Ok(()) => {
                // 成功一次即作废，避免重复事件/重复回车。
                registry.consume(client_id, &session);
                println!(
                    "[key] action={} outcome=ok same_app={same_app}",
                    action.as_str()
                );
            }
            Err(code) => {
                eprintln!(
                    "[key] action={} outcome={code} same_app={same_app} secure={} trusted={}",
                    action.as_str(),
                    gates.secure_input,
                    gates.accessibility
                );
            }
        }

        let _ = tx.send(
            desktop_keys::key_result_json(
                &request_id,
                action,
                result.is_ok(),
                result.err(),
                now_ms(),
            )
            .to_string(),
        );
    });
}


fn send_to(state: &AppState, client_id: u64, value: Value) {
    if let Ok(senders) = state.senders.lock() {
        if let Some(tx) = senders.get(&client_id) {
            let _ = tx.send(value.to_string());
        }
    }
}

fn memo_error(state: &AppState, client_id: u64, code: &str, message: &str) {
    send_to(
        state,
        client_id,
        json!({
            "v": 1,
            "type": "memo.error",
            "code": code,
            "message": message,
            "ts": now_ms(),
        }),
    );
}

fn handle_memo_text(state: &AppState, client_id: u64, text: &str) {
    let Ok(value) = serde_json::from_str::<Value>(text) else { return };
    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "memo.pair.request" => {
            let code = value.get("code").and_then(Value::as_str).unwrap_or("");
            let device_id = value.get("deviceId").and_then(Value::as_str).unwrap_or("");
            let name = value.get("deviceName").and_then(Value::as_str);
            match state.memo.pair(client_id, code, device_id, name) {
                Ok((token, key)) => send_to(
                    state,
                    client_id,
                    json!({
                        "v": 1,
                        "type": "memo.pair.result",
                        "ok": true,
                        "token": token,
                        "key": key,
                        "ts": now_ms(),
                    }),
                ),
                Err(error) => send_to(
                    state,
                    client_id,
                    json!({
                        "v": 1,
                        "type": "memo.pair.result",
                        "ok": false,
                        "error": error,
                        "ts": now_ms(),
                    }),
                ),
            }
        }
        "memo.hello" => {
            let device_id = value.get("deviceId").and_then(Value::as_str).unwrap_or("");
            let token = value.get("token").and_then(Value::as_str).unwrap_or("");
            match state.memo.hello(client_id, device_id, token) {
                Ok(()) => send_to(
                    state,
                    client_id,
                    json!({ "v": 1, "type": "memo.hello.ack", "ok": true, "ts": now_ms() }),
                ),
                Err(error) => send_to(
                    state,
                    client_id,
                    json!({
                        "v": 1,
                        "type": "memo.hello.ack",
                        "ok": false,
                        "error": error,
                        "ts": now_ms(),
                    }),
                ),
            }
        }
        "memo.push" => {
            let memos = value
                .get("memos")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            match state.memo.upsert(client_id, &memos) {
                Ok(ids) => send_to(
                    state,
                    client_id,
                    json!({ "v": 1, "type": "memo.push.ack", "ids": ids, "ts": now_ms() }),
                ),
                Err(error) => memo_error(state, client_id, "sync_failed", &error),
            }
        }
        "memo.audio.begin" => {
            let memo_id = value.get("memoId").and_then(Value::as_str).unwrap_or("");
            let bytes = value.get("bytes").and_then(Value::as_i64).unwrap_or(0);
            let sha256 = value.get("sha256").and_then(Value::as_str).unwrap_or("");
            match state.memo.begin_audio(client_id, memo_id, bytes, sha256) {
                Ok(offset) => send_to(
                    state,
                    client_id,
                    json!({
                        "v": 1,
                        "type": "memo.audio.begin.ack",
                        "memoId": memo_id,
                        "offset": offset,
                        "ts": now_ms(),
                    }),
                ),
                Err(error) => memo_error(state, client_id, "audio_begin_failed", &error),
            }
        }
        "memo.audio.commit" => {
            let memo_id = value
                .get("memoId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            // 长录音的 sha256 校验会读几十~几百 MB，不能卡在 WS 事件循环里。
            let hub = state.memo.clone();
            let reply_state = state.clone();
            tokio::task::spawn_blocking(move || {
                let result = hub.commit_audio(client_id, &memo_id);
                let reply = match result {
                    Ok(()) => json!({
                        "v": 1,
                        "type": "memo.audio.committed",
                        "memoId": memo_id,
                        "ok": true,
                        "ts": now_ms(),
                    }),
                    Err(error) => json!({
                        "v": 1,
                        "type": "memo.audio.committed",
                        "memoId": memo_id,
                        "ok": false,
                        "error": error,
                        "ts": now_ms(),
                    }),
                };
                send_to(&reply_state, client_id, reply);
            });
        }
        "memo.delete" => {
            let memo_id = value.get("memoId").and_then(Value::as_str).unwrap_or("");
            match state.memo.delete(client_id, memo_id) {
                Ok(()) => send_to(
                    state,
                    client_id,
                    json!({
                        "v": 1,
                        "type": "memo.delete.ack",
                        "memoId": memo_id,
                        "ok": true,
                        "ts": now_ms(),
                    }),
                ),
                Err(error) => memo_error(state, client_id, "delete_failed", &error),
            }
        }
        _ => {}
    }
}

fn handle_memo_frame(state: &AppState, client_id: u64, data: &[u8]) {
    let Some((memo_id, offset, payload)) = crate::memo_protocol::parse(data) else {
        return;
    };
    match state.memo.append_audio(client_id, &memo_id, offset, payload) {
        Ok(next) => send_to(
            state,
            client_id,
            json!({
                "v": 1,
                "type": "memo.audio.ack",
                "memoId": memo_id,
                "offset": next,
                "ts": now_ms(),
            }),
        ),
        Err(error) => memo_error(state, client_id, "audio_frame_failed", &error),
    }
}

/// 英语角同步：握手 / 快照下行 / 变更上行。
///
/// 鉴权复用备忘录配对令牌（`MemoHub::hello` / `is_trusted`），未配对一律拒绝、不落库。
fn handle_word_text(state: &AppState, client_id: u64, text: &str) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let kind = value.get("type").and_then(|item| item.as_str()).unwrap_or("");
    println!("[word] recv {kind} from client {client_id}");
    match kind {
        "word.hello" => {
            let device_id = value.get("deviceId").and_then(|item| item.as_str()).unwrap_or("");
            let token = value.get("token").and_then(|item| item.as_str()).unwrap_or("");
            match state.memo.hello(client_id, device_id, token) {
                Ok(()) => {
                    send_to(
                        state,
                        client_id,
                        serde_json::json!({
                            "v": 1,
                            "type": "word.hello.ack",
                            "ok": true,
                            "ts": crate::word::now_ms(),
                        }),
                    );
                    let since = value.get("since").and_then(|item| item.as_i64()).unwrap_or(0);
                    send_word_snapshot(state, client_id, since);
                }
                Err(error) => {
                    eprintln!("[word] 握手失败: {error}");
                    send_to(
                        state,
                        client_id,
                        serde_json::json!({
                            "v": 1,
                            "type": "word.error",
                            "code": "sync_failed",
                            "ts": crate::word::now_ms(),
                        }),
                    );
                }
            }
        }
        "word.push" => {
            if !state.memo.is_trusted(client_id) {
                send_to(
                    state,
                    client_id,
                    serde_json::json!({
                        "v": 1,
                        "type": "word.error",
                        "code": "sync_failed",
                        "ts": crate::word::now_ms(),
                    }),
                );
                return;
            }
            let words = value
                .get("words")
                .and_then(|item| item.as_array())
                .cloned()
                .unwrap_or_default();
            let mut rows = Vec::new();
            for word in &words {
                if let Ok(row) = crate::word::types::row_from_sync_json(word) {
                    rows.push(row);
                }
            }
            match state.word.merge_incoming(rows) {
                Ok(ids) => send_to(
                    state,
                    client_id,
                    serde_json::json!({
                        "v": 1,
                        "type": "word.push.ack",
                        "ids": ids,
                        "cursor": crate::word::now_ms(),
                        "ts": crate::word::now_ms(),
                    }),
                ),
                Err(error) => {
                    eprintln!("[word] 合并失败: {error}");
                    send_to(
                        state,
                        client_id,
                        serde_json::json!({
                            "v": 1,
                            "type": "word.error",
                            "code": "sync_failed",
                            "ts": crate::word::now_ms(),
                        }),
                    );
                }
            }
        }
        _ => {
            send_to(
                state,
                client_id,
                serde_json::json!({
                    "v": 1,
                    "type": "word.error",
                    "code": "bad_request",
                    "ts": crate::word::now_ms(),
                }),
            );
        }
    }
}

/// 分页下发词条快照；最后一批 `done: true`，并带上桌面时钟供手机设游标。
fn send_word_snapshot(state: &AppState, client_id: u64, since: i64) {
    const BATCH: usize = 100;
    let mut offset = 0usize;
    loop {
        let rows = match state.word.snapshot(since, offset, BATCH) {
            Ok(rows) => rows,
            Err(error) => {
                eprintln!("[word] 读取快照失败: {error}");
                send_to(
                    state,
                    client_id,
                    serde_json::json!({
                        "v": 1,
                        "type": "word.error",
                        "code": "sync_failed",
                        "ts": crate::word::now_ms(),
                    }),
                );
                return;
            }
        };
        let done = rows.len() < BATCH;
        let words: Vec<serde_json::Value> = rows
            .iter()
            .map(crate::word::types::row_to_sync_json)
            .collect();
        send_to(
            state,
            client_id,
            serde_json::json!({
                "v": 1,
                "type": "word.snapshot",
                "words": words,
                "done": done,
                "serverNow": crate::word::now_ms(),
                "ts": crate::word::now_ms(),
            }),
        );
        if done {
            return;
        }
        offset += rows.len();
    }
}

fn handle_mic_text(state: &AppState, client_id: u64, text: &str) {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let Some(kind) = value.get("type").and_then(Value::as_str) else {
        return;
    };

    match kind {
        "mic.start" => state.mic_hub.start_remote(client_id, &value),
        "mic.stop" => state.mic_hub.stop_remote(client_id, &value),
        "mic.cancel" => state.mic_hub.cancel_any(&value),
        // 手机上报「是否允许电脑遥控」与就绪态；桌面→手机方向由路由器发起。
        "mic.remote.status" => {
            let enabled = value.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            let standby = value.get("standby").and_then(Value::as_bool).unwrap_or(false);
            let ready = value.get("ready").and_then(Value::as_bool).unwrap_or(enabled);
            state
                .router
                .update_phone_status(client_id, enabled, standby, ready);
        }
        "mic.remote.ack" => {
            let router = state.router.clone();
            tokio::spawn(async move {
                router.on_remote_ack(&value).await;
            });
        }
        // 录音电平：只用于顶部状态条的波形，不进广播、不落库。
        "mic.level" => {
            if let Some(level) = value.get("level").and_then(Value::as_u64) {
                state.router.on_remote_level(level.min(100) as u8);
            }
        }
        _ => {}
    }
}

fn send_json(state: &AppState, value: Value) {
    let _ = state.tx.send(value.to_string());
}

/// 连接/断开用：附带在线客户端数（可选字段，旧客户端忽略）。
fn system_message_with_clients(text: String, clients: usize) -> String {
    serde_json::json!({ "type": "system", "text": text, "clients": clients }).to_string()
}

/// 桌面 → 手机：首用清单 ③（百炼 Key）与 ④（辅助功能）的真实状态。
///
/// 只下发布尔值与时间戳，**绝不包含 API Key、掩码、文件路径、提示词**；
/// 字段名按协议固定为 camelCase 字面量，便于单测与旧客户端忽略未知消息。
fn desktop_status_message(
    asr_configured: bool,
    asr_has_key: bool,
    accessibility_trusted: bool,
) -> String {
    serde_json::json!({
        "type": "desktop.status",
        "v": 1,
        "asrConfigured": asr_configured,
        "asrHasKey": asr_has_key,
        "accessibilityTrusted": accessibility_trusted,
        "ts": now_ms(),
    })
    .to_string()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub async fn start(
    app: AppHandle,
    hook: Arc<HookBridge>,
    asr_cloud: Arc<AsrCloudState>,
    token_usage: Arc<TokenUsageStore>,
    memo: Arc<MemoHub>,
    word: Arc<crate::word::desktop::WordHub>,
    keys: Arc<KeyRegistry>,
    mic_hub: Arc<MicSessionHub>,
    remote: Arc<RemoteMic>,
    router: Arc<MicRouter>,
    pairing: Arc<PairingStore>,
) {
    let senders: Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<String>>>> =
        Arc::new(Mutex::new(HashMap::new()));
    remote.attach_senders(senders.clone());
    let export_hub = Arc::new(DiaryExportHub::new(senders.clone()));
    app.manage(export_hub.clone());
    let hifi = Arc::new(HiFiHub::new(app.clone(), senders.clone()));
    app.manage(hifi.clone());
    let state = AppState {
        tx: hook.sender(),
        clients: Arc::new(AtomicUsize::new(0)),
        next_client: Arc::new(AtomicU64::new(1)),
        mic_hub,
        hook,
        asr_cloud,
        token_usage,
        focus_limiter: Arc::new(FocusLimiter::focus()),
        keys,
        key_limiter: Arc::new(IntervalLimiter::with_interval(
            desktop_keys::KEY_MIN_INTERVAL,
        )),
        memo,
        word,
        senders,
        router,
        pairing,
        export_hub,
        hifi,
    };
    // 英语角的本地/对端变更要广播给其他已连接客户端。
    state.word.set_broadcaster(state.tx.clone());
    let app = Router::new()
        .route("/", get(mobile_page))
        .route("/ws", get(ws_handler))
        .route("/download/apk", get(download_apk))
        .with_state(state);

    for port in discovery::SERVICE_PORTS {
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("[server] 端口 {port} 绑定失败: {error}，尝试下一个候选端口");
                continue;
            }
        };

        let discovery_ready = discovery::spawn_responder(port).await;
        let _ = DISCOVERY_PORT_STATE.set(if discovery_ready {
            Some(discovery::DISCOVERY_PORT)
        } else {
            None
        });
        let _ = BOUND_PORT.set(port);
        PORT_READY.notify_waiters();

        println!("[server] listening on http://0.0.0.0:{port}");
        if discovery_ready {
            println!(
                "[discovery] UDP 响应器已启动，监听 0.0.0.0:{}",
                discovery::DISCOVERY_PORT
            );
        } else {
            eprintln!("[discovery] UDP 响应器未启动，手机将无法自动发现（discoveryPort = null）");
        }

        if let Err(error) = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        {
            eprintln!("[server] error: {error}");
        }
        return;
    }

    eprintln!(
        "[server] 所有候选端口都绑定失败（{:?}），无法启动服务",
        discovery::SERVICE_PORTS
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
        IpAddr::V4(std::net::Ipv4Addr::new(a, b, c, d))
    }

    #[test]
    fn pick_lan_ip_prefers_physical_interface_over_vpn() {
        let interfaces = vec![
            ("utun3".to_string(), v4(10, 8, 0, 2)),
            ("bridge0".to_string(), v4(192, 168, 64, 1)),
            ("awdl0".to_string(), v4(169, 254, 10, 2)),
            ("anpi0".to_string(), v4(169, 254, 20, 2)),
            ("en1".to_string(), v4(192, 168, 3, 14)),
        ];
        assert_eq!(pick_lan_ip(interfaces), Some(v4(192, 168, 3, 14)));
    }

    #[test]
    fn pick_lan_ip_skips_unusable_addresses() {
        let interfaces = vec![
            ("lo0".to_string(), v4(127, 0, 0, 1)),
            ("en0".to_string(), v4(169, 254, 3, 9)),
            ("utun0".to_string(), v4(10, 0, 0, 1)),
        ];
        assert_eq!(pick_lan_ip(interfaces), None);
    }

    #[test]
    fn pick_lan_ip_accepts_non_en_physical_interface() {
        let interfaces = vec![
            ("utun0".to_string(), v4(10, 8, 0, 6)),
            ("eth0".to_string(), v4(192, 168, 1, 20)),
        ];
        assert_eq!(pick_lan_ip(interfaces), Some(v4(192, 168, 1, 20)));
    }

    #[test]
    fn apk_response_sets_download_headers() {
        let response = apk_response(Body::empty(), 7_379_538);
        let headers = response.headers();
        assert_eq!(
            headers.get(header::CONTENT_TYPE).unwrap(),
            "application/vnd.android.package-archive"
        );
        assert_eq!(
            headers.get(header::CONTENT_DISPOSITION).unwrap(),
            "attachment; filename=\"Sidekick-Android.apk\""
        );
        assert_eq!(headers.get(header::CONTENT_LENGTH).unwrap(), "7379538");
    }

    fn focus_channel() -> broadcast::Sender<String> {
        let (tx, _rx) = broadcast::channel(8);
        tx
    }

    fn focus_request_json(request_id: &str, source: &str, session_id: &str) -> String {
        serde_json::json!({
            "type": "focus.request",
            "v": 1,
            "requestId": request_id,
            "source": source,
            "sessionId": session_id,
            "ts": 1,
        })
        .to_string()
    }

    fn next_result(receiver: &mut broadcast::Receiver<String>) -> Value {
        serde_json::from_str(&receiver.try_recv().expect("应有 focus.result 广播")).unwrap()
    }

    #[test]
    fn focus_request_validates_fields_without_launching() {
        let tx = focus_channel();
        let limiter = FocusLimiter::focus();
        let mut receiver = tx.subscribe();

        // 非 JSON / 缺 requestId：无法关联回包，直接丢弃。
        assert!(begin_focus_request(&tx, &limiter, "not-json").is_none());
        assert!(receiver.try_recv().is_err());
        assert!(begin_focus_request(&tx, &limiter, r#"{"type":"focus.request","v":1}"#).is_none());
        assert!(receiver.try_recv().is_err());

        // sessionId 超长：回 bad_request（带 requestId/source，不启动 App）。
        let long_session = "x".repeat(app_focus::MAX_SESSION_ID_CHARS + 1);
        assert!(
            begin_focus_request(
                &tx,
                &limiter,
                &focus_request_json("f-1", "dsh", &long_session)
            )
            .is_none()
        );
        let result = next_result(&mut receiver);
        assert_eq!(result["type"], "focus.result");
        assert_eq!(result["v"], 1);
        assert_eq!(result["requestId"], "f-1");
        assert_eq!(result["source"], "dsh");
        assert_eq!(result["ok"], false);
        assert_eq!(result["error"], "bad_request");
        assert!(result["ts"].as_u64().unwrap() > 0);

        // 协议版本不对也是 bad_request。
        let wrong_version = serde_json::json!({
            "type": "focus.request",
            "v": 2,
            "requestId": "f-2",
            "source": "dsh",
            "sessionId": "s-1",
            "ts": 1,
        })
        .to_string();
        assert!(begin_focus_request(&tx, &limiter, &wrong_version).is_none());
        let result = next_result(&mut receiver);
        assert_eq!(result["requestId"], "f-2");
        assert_eq!(result["error"], "bad_request");

        // 合法请求：校验通过并返回待执行请求（不会真的 open）。
        let request = begin_focus_request(
            &tx,
            &limiter,
            &focus_request_json("f-3", "dsh", "session-1"),
        )
        .expect("合法请求应受理");
        assert_eq!(request.request_id, "f-3");
        assert_eq!(request.source, "dsh");
        assert_eq!(request.session_id, "session-1");
    }

    #[test]
    fn focus_requests_are_rate_limited_globally() {
        let tx = focus_channel();
        let limiter = FocusLimiter::focus();
        let mut receiver = tx.subscribe();

        assert!(
            begin_focus_request(&tx, &limiter, &focus_request_json("f-1", "dsh", "s-1")).is_some()
        );
        // 1.5s 内第二次：回 rate_limited，不再执行。
        assert!(
            begin_focus_request(&tx, &limiter, &focus_request_json("f-2", "dsh", "s-2")).is_none()
        );
        let result = next_result(&mut receiver);
        assert_eq!(result["requestId"], "f-2");
        assert_eq!(result["ok"], false);
        assert_eq!(result["error"], "rate_limited");
    }

    #[test]
    fn unknown_sources_are_accepted_here_and_rejected_by_activate() {
        // 长度合法但未知的 source 由 app_focus::activate 回 unsupported_source，
        // 这里只做字段校验，不应提前变成 bad_request。
        let tx = focus_channel();
        let limiter = FocusLimiter::focus();
        let request = begin_focus_request(
            &tx,
            &limiter,
            &focus_request_json("f-1", "claude-code", "s-1"),
        )
        .expect("已知长度合法的 source 应受理");
        assert_eq!(request.source, "claude-code");
        assert_eq!(
            app_focus::activate_with(&request.source, &|_| Ok(())),
            Err("unsupported_source")
        );
    }

    fn key_request_json(request_id: &str, session: &str, action: &str) -> String {
        serde_json::json!({
            "type": "key.request",
            "v": 1,
            "requestId": request_id,
            "session": session,
            "action": action,
            "ts": 1,
        })
        .to_string()
    }

    fn key_limiter() -> IntervalLimiter {
        IntervalLimiter::with_interval(desktop_keys::KEY_MIN_INTERVAL)
    }

    fn target_app() -> FrontApp {
        FrontApp {
            bundle_id: Some("com.other".to_string()),
            name: Some("Other".to_string()),
        }
    }

    fn key_registry(owner: u64, session: &str) -> KeyRegistry {
        let registry = KeyRegistry::new();
        registry.record(owner, session, target_app(), Instant::now());
        registry
    }

    #[test]
    fn key_request_requires_a_recent_insert_target() {
        let tx = focus_channel();
        let registry = KeyRegistry::new();
        let mut receiver = tx.subscribe();

        assert!(
            begin_key_request(
                &tx,
                &key_limiter(),
                &registry,
                7,
                &key_request_json("k-1", "session-1", "enter")
            )
            .is_none()
        );
        let result = next_result(&mut receiver);
        assert_eq!(result["type"], "key.result");
        assert_eq!(result["v"], 1);
        assert_eq!(result["requestId"], "k-1");
        assert_eq!(result["action"], "enter");
        assert_eq!(result["ok"], false);
        assert_eq!(result["error"], "no_target");
        assert!(result["ts"].as_u64().unwrap() > 0);
    }

    #[test]
    fn key_request_rejects_other_clients_sessions_and_bad_actions() {
        let tx = focus_channel();
        let registry = key_registry(7, "session-1");
        let mut receiver = tx.subscribe();

        // 别的连接（owner 不符）。
        assert!(
            begin_key_request(
                &tx,
                &key_limiter(),
                &registry,
                8,
                &key_request_json("k-1", "session-1", "enter")
            )
            .is_none()
        );
        assert_eq!(next_result(&mut receiver)["error"], "session_mismatch");

        // 会话不符。
        assert!(
            begin_key_request(
                &tx,
                &key_limiter(),
                &registry,
                7,
                &key_request_json("k-2", "session-2", "clear")
            )
            .is_none()
        );
        assert_eq!(next_result(&mut receiver)["error"], "session_mismatch");

        // action 非法：bad_request，不查 registry。
        assert!(
            begin_key_request(
                &tx,
                &key_limiter(),
                &registry,
                7,
                &key_request_json("k-3", "session-1", "submit")
            )
            .is_none()
        );
        let result = next_result(&mut receiver);
        assert_eq!(result["requestId"], "k-3");
        assert_eq!(result["error"], "bad_request");

        // 合法请求：返回待执行请求，目标应用就是插入时记录的那个。
        let pending = begin_key_request(
            &tx,
            &key_limiter(),
            &registry,
            7,
            &key_request_json("k-4", "session-1", "clear"),
        )
        .expect("合法请求应受理");
        assert_eq!(pending.request_id, "k-4");
        assert_eq!(pending.action, KeyAction::Clear);
        assert_eq!(pending.session, "session-1");
        assert_eq!(pending.expected_app, target_app());
    }

    #[test]
    fn key_requests_are_rate_limited() {
        let tx = focus_channel();
        let limiter = key_limiter();
        let registry = key_registry(7, "session-1");
        let mut receiver = tx.subscribe();

        assert!(
            begin_key_request(
                &tx,
                &limiter,
                &registry,
                7,
                &key_request_json("k-1", "session-1", "enter")
            )
            .is_some()
        );
        assert!(
            begin_key_request(
                &tx,
                &limiter,
                &registry,
                7,
                &key_request_json("k-2", "session-1", "enter")
            )
            .is_none()
        );
        let result = next_result(&mut receiver);
        assert_eq!(result["requestId"], "k-2");
        assert_eq!(result["error"], "rate_limited");
    }

    #[test]
    fn key_request_without_request_id_is_dropped_silently() {
        let tx = focus_channel();
        let registry = KeyRegistry::new();
        let mut receiver = tx.subscribe();

        assert!(begin_key_request(&tx, &key_limiter(), &registry, 7, "not-json").is_none());
        assert!(
            begin_key_request(
                &tx,
                &key_limiter(),
                &registry,
                7,
                r#"{"type":"key.request","v":1}"#
            )
            .is_none()
        );
        assert!(receiver.try_recv().is_err());
    }
}

#[cfg(test)]
mod clients_message_tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn client_count_system_message_has_structured_clients() {
        let raw = system_message_with_clients("客户端已连接，当前 2 个".to_string(), 2);
        let value: Value = serde_json::from_str(&raw).expect("应是合法 JSON");
        assert_eq!(value["type"], "system");
        assert_eq!(value["text"], "客户端已连接，当前 2 个");
        assert_eq!(value["clients"], 2);
    }

    #[test]
    fn desktop_status_message_has_expected_shape() {
        let raw = desktop_status_message(true, true, false);
        let value: Value = serde_json::from_str(&raw).expect("应是合法 JSON");
        assert_eq!(value["type"], "desktop.status");
        assert_eq!(value["v"], 1);
        assert_eq!(value["asrConfigured"], true);
        assert_eq!(value["asrHasKey"], true);
        assert_eq!(value["accessibilityTrusted"], false);
        assert!(value["ts"].as_u64().unwrap() > 0);
    }

    #[test]
    fn desktop_status_message_reflects_false_state() {
        let raw = desktop_status_message(false, false, false);
        let value: Value = serde_json::from_str(&raw).expect("应是合法 JSON");
        assert_eq!(value["asrConfigured"], false);
        assert_eq!(value["asrHasKey"], false);
        assert_eq!(value["accessibilityTrusted"], false);
    }

    #[test]
    fn desktop_status_message_has_no_secret_material() {
        let raw = desktop_status_message(true, true, true);
        let value: Value = serde_json::from_str(&raw).expect("应是合法 JSON");
        let object = value.as_object().expect("应是 JSON 对象");
        let mut keys: Vec<&str> = object.keys().map(|key| key.as_str()).collect();
        keys.sort_unstable();
        // 字段集合精确匹配：只有 type/v/asrConfigured/asrHasKey/accessibilityTrusted/ts。
        assert_eq!(
            keys,
            [
                "accessibilityTrusted",
                "asrConfigured",
                "asrHasKey",
                "ts",
                "type",
                "v",
            ]
        );
        for forbidden in [
            "apiKey",
            "api_key",
            "keyMasked",
            "keyHint",
            "path",
            "endpoint",
            "model",
            "prompt",
        ] {
            assert!(
                !object.contains_key(forbidden),
                "desktop.status 不应包含字段 {forbidden}"
            );
        }
        assert!(!raw.contains("apiKey"));
        assert!(!raw.contains("keyMasked"));
        assert!(!raw.contains("keyHint"));
    }
}
