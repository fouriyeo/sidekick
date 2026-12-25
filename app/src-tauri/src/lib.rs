use tauri::Manager;

#[cfg(target_os = "macos")]
mod activation;
mod always_on;
#[cfg(desktop)]
mod app_focus;
#[cfg(desktop)]
mod app_paths;
#[cfg(desktop)]
mod asr_cloud;
#[cfg(desktop)]
mod asr_config;
#[cfg(desktop)]
mod asr_keychain;
#[cfg(desktop)]
mod asr_pricing;
#[cfg(desktop)]
mod asr_usage;
/// 开机自动启动（macOS 登录项，D160）：LaunchAgent plist + 用户偏好。
#[cfg(desktop)]
mod autostart;
#[cfg(desktop)]
mod bailian_asr;
#[cfg(desktop)]
mod clipboard_manager;
#[cfg(desktop)]
mod desktop_keys;
/// 桌面端本地麦克风枚举、热插拔、权限与 16kHz 采集。
#[cfg(desktop)]
mod desktop_audio;
#[cfg(desktop)]
mod desktop_mic;
#[cfg(desktop)]
mod desktop_server;
#[cfg(desktop)]
mod diary_export;
#[cfg(desktop)]
mod hifi_mic;
#[cfg(mobile)]
mod diary_export_mobile;
mod discovery;
/// 关于页版本检查（双端）：查 GitHub 最新 Release + 打开下载链接。
mod update_check;
#[cfg(desktop)]
mod dsh_hook;
#[cfg(desktop)]
mod dsh_hook_install;
/// 全局快捷键（桌面）：裸修饰键双击 / 组合键按住。
#[cfg(desktop)]
mod hotkey;
/// 桌面顶部麦克风状态 HUD：always-on-top、非激活、不抢焦点。
#[cfg(desktop)]
mod mic_hud;
/// 全屏也能看见的状态条：原生 NSPanel（非激活 + fullScreenAuxiliary）。
#[cfg(desktop)]
mod mic_panel;
/// 快捷键 → 手机录音的遥控层（只允许后端发起命令）。
#[cfg(desktop)]
mod mic_remote;
/// 桌面端多来源麦克风路由器（手机 / 外接耳机 / 电脑内置）。
#[cfg(desktop)]
mod mic_router;
/// 桌面端统一语音会话核（手机远端帧与本机采集帧共用）。
#[cfg(desktop)]
mod mic_session;
#[cfg(mobile)]
mod haptics;
#[cfg(mobile)]
mod keep_awake;
/// 手机端麦克风选择 spike（仅 Android；桌面不注册）。
#[cfg(mobile)]
mod mic_probe;
/// 手机端「后台待命」：原生麦克风前台服务 + 键盘遥控（仅 Android；iOS 走空实现）。
#[cfg(mobile)]
mod remote_mic;
#[cfg(target_os = "macos")]
mod menu;
mod memo;
mod memo_protocol;
mod hifi_protocol;
#[cfg(mobile)]
mod hifi_audio;
#[cfg(desktop)]
mod today;
mod word;
mod mic_protocol;
#[cfg(mobile)]
mod mobile_client;
#[cfg(desktop)]
mod tls;
#[cfg(desktop)]
mod token_pricing;
#[cfg(desktop)]
mod token_usage;
#[cfg(desktop)]
mod transcript;
#[cfg(desktop)]
mod tray;
#[cfg(desktop)]
mod usage_panel;
/// 看板卡片区的原生玻璃底衬（D120）。
#[cfg(all(desktop, target_os = "macos"))]
mod panel_glass;

#[cfg(desktop)]
mod pairing;
#[cfg(desktop)]
mod polish;
#[cfg(desktop)]
mod polish_usage;

#[cfg(desktop)]
#[tauri::command]
async fn server_info() -> Result<desktop_server::ServerInfo, String> {
    desktop_server::info().await
}

#[tauri::command]
fn app_role() -> &'static str {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        "mobile"
    } else {
        "desktop"
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(desktop)]
    let builder = tauri::Builder::default()
        // 单实例插件必须最先注册：再次启动时只把已有窗口叫到前台，然后新进程退出。
        // 两个桌面实例会争抢 UDP 47820 发现端口、互相覆盖 DSH hook 端点，结果手机
        // 连到那个收不到 AI 状态的进程，宠物一直是 idle（D60）。
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // 托盘常驻后窗口可能只是被隐藏，二次启动要把主窗口叫回前台（D88）。
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_store::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            // 开机自启（D160）：把登录项校正到用户偏好（打包版缺省开启）。
            // dev 模式与非打包环境内部直接跳过，不会往 LaunchAgents 里写东西。
            autostart::sync_on_launch();
            // 登录项拉起时带 `--hidden`：只留菜单栏图标，别在登录瞬间把窗口糊到脸上。
            let launched_hidden = std::env::args().any(|arg| arg == autostart::HIDDEN_FLAG);
            // 隐藏必须在**最前面**：窗口是按 `tauri.conf.json` 的 `visible: true` 建好的，
            // 这里抢在它第一次绘制前藏掉，登录时才不会闪一帧。**不能**改用
            // `visible: false` + 稍后 show——那样 macOS 会把 App 当成「启动时没有窗口的
            // 后台应用」，之后 show 也换不回前台 Space（其他 App 全屏时表现为点了没反应），
            // 2026-12-05 实测踩过。
            if launched_hidden {
                if let Some(main) = handle.get_webview_window("main") {
                    let _ = main.hide();
                }
                eprintln!("[autostart] 静默启动：主窗口保持隐藏");
            }
            // ASR 与模型价格抓取共用 ring CryptoProvider，必须在任何 TLS 握手前安装。
            tls::ensure_crypto_provider();

            let asr_cloud = std::sync::Arc::new(asr_cloud::AsrCloudState::new());
            app.manage(asr_cloud.clone());
            app.manage(polish::PolishState::new());

            let usage = std::sync::Arc::new(asr_usage::UsageStore::new());
            app.manage(usage.clone());

            // Token 用量看板：价格表 + 本机账本聚合（只读，不写 DSH）。
            let pricing = std::sync::Arc::new(token_pricing::PricingStore::new());
            app.manage(pricing.clone());
            let token_usage = std::sync::Arc::new(token_usage::TokenUsageStore::new(pricing));
            app.manage(token_usage.clone());

            let clipboard =
                std::sync::Arc::new(clipboard_manager::ClipboardManager::new(handle.clone()));
            app.manage(clipboard.clone());
            clipboard.start();

            // 语音备忘录镜像（D115/D118）：桌面只读，手机单写者。
            let memo = std::sync::Arc::new(
                memo::desktop::MemoHub::new(handle.clone()).map_err(std::io::Error::other)?,
            );
            app.manage(memo.clone());

            // 英语角（生词本）：本地词库 + 百炼解释；WS 广播由 server 注入。
            let word = std::sync::Arc::new(
                word::desktop::WordHub::new(handle.clone()).map_err(std::io::Error::other)?,
            );
            app.manage(word.clone());

            // 「今天」页：桌面本地日记 + 待办；不参与 WS 协议。
            let today = std::sync::Arc::new(
                today::TodayHub::new().map_err(std::io::Error::other)?,
            );
            app.manage(today.clone());

            // DSH AI 联动：回环监听 + 状态广播桥，WS 与设置页共用。
            let hook = dsh_hook::HookBridge::new(handle.clone());
            app.manage(hook.clone());
            hook.start();

            // 桌面快捷键遥控手机录音：命令只由桌面后端发起，绝不接受 WS 输入。
            let remote = mic_remote::RemoteMic::new(handle.clone());
            app.manage(remote.clone());

            let keys = std::sync::Arc::new(desktop_keys::KeyRegistry::new());
            let mic_hub = mic_session::MicSessionHub::new(
                hook.sender(),
                clipboard.clone(),
                asr_cloud.clone(),
                usage.clone(),
                keys.clone(),
            );
            let router =
                mic_router::MicRouter::new(handle.clone(), remote.clone(), mic_hub.clone());
            mic_hub.attach_observer(std::sync::Arc::downgrade(&router)
                as std::sync::Weak<dyn mic_session::SessionObserver>);
            remote.attach_timeout_observer(std::sync::Arc::downgrade(&router)
                as std::sync::Weak<dyn mic_remote::RemoteTimeoutObserver>);
            router.start_device_watcher();
            // 顶部胶囊的实时文字：只订阅广播做展示，不参与丢帧/落字链路。
            mic_hud::watch(&handle, hook.sender());
            app.manage(mic_hub.clone());
            app.manage(router.clone());

            // 配对鉴权：桌面生成一次性码 → 手机换长期 token；LAN WS 必须过这层。
            let pairing = std::sync::Arc::new(
                pairing::PairingStore::new().map_err(std::io::Error::other)?,
            );
            app.manage(pairing.clone());
            // 全局键盘监听：macOS 用 NSEvent 旁听（不吞键），其它平台是空实现。
            hotkey::init(&handle);

            // 自检：SIDEKICK_HUD_PREVIEW=1 启动 3 秒后直接把状态条亮出来，便于截图检查排版。
            if std::env::var_os("SIDEKICK_HUD_PREVIEW").is_some() {
                let preview_handle = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    mic_panel::show_recording(&preview_handle);
                    // 自检：喂一串假电平，确认波形由电平驱动（真机由手机每帧上报）。
                    let level_handle = preview_handle.clone();
                    let text_handle = preview_handle.clone();
                    for step in 0..80 {
                        std::thread::sleep(std::time::Duration::from_millis(120));
                        let wave = ((step as f32) * 0.55).sin().abs() * 0.85 + 0.1;
                        mic_panel::set_level(&level_handle, wave);
                        // 自检：喂一段逐步变长的转写文本，确认"短句左对齐 → 溢出锚右"的排版。
                        let (confirmed, tentative) = match step {
                            8..=23 => ("", "把剪贴板的结论条改成"),
                            24..=47 => ("把剪贴板的结论条改成按最后使用时间排序，", "不要用列表第一项"),
                            48..=63 => ("", "短句也能正常回到左对齐"),
                            _ => ("把剪贴板的结论条改成按最后使用时间排序，", "不要用列表第一项的那条"),
                        };
                        mic_panel::set_text(&text_handle, confirmed, tentative);
                    }
                    mic_panel::set_final_text(&preview_handle, "把剪贴板的结论条改成按最后使用时间排序，不要用列表第一项的那条");
                    mic_panel::show_status(&preview_handle, "success", "已输入到当前窗口", "已输入");
                });
            }

            tauri::async_runtime::spawn(desktop_server::start(
                handle.clone(),
                hook,
                asr_cloud,
                token_usage,
                memo,
                word,
                keys,
                mic_hub,
                remote,
                router,
                pairing,
            ));

            // QA 自检（仅当显式设置环境变量时触发）：等手机重连后导出指定一天，
            // 把报告写到 SIDEKICK_QA_EXPORT_REPORT（默认 /tmp/sidekick-export-report.json）。
            // 与 SIDEKICK_HUD_PREVIEW 同一类无界面验收入口，正常使用不会触发。
            if let Ok(qa_day) = std::env::var("SIDEKICK_QA_EXPORT_DAY") {
                let qa_handle = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let day = qa_day.trim().to_string();
                    let mut waited = 0u32;
                    let mut stable = 0u32;
                    loop {
                        let ready = qa_handle
                            .try_state::<std::sync::Arc<diary_export::DiaryExportHub>>()
                            .is_some_and(|hub| hub.has_clients());
                        // 桌面 WebView 自身也可能占着本地 WS，因此要求持续有客户端约 6 秒，
                        // 给手机重连留足时间；正常 UI 导出不走这个等待。
                        stable = if ready { stable + 1 } else { 0 };
                        if stable >= 24 || waited >= 120 {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                        waited += 1;
                    }
                    let result = match (
                        qa_handle.try_state::<std::sync::Arc<diary_export::DiaryExportHub>>(),
                        qa_handle.try_state::<std::sync::Arc<memo::desktop::MemoHub>>(),
                    ) {
                        (Some(hub), Some(memo)) => {
                            diary_export::export_day_impl(memo.inner().clone(), hub.inner().clone(), day).await
                        }
                        _ => Err("导出模块未就绪".to_string()),
                    };
                    let payload = match result {
                        Ok(report) => serde_json::to_value(report).unwrap_or_default(),
                        Err(error) => serde_json::json!({ "error": error }),
                    };
                    let path = std::env::var("SIDEKICK_QA_EXPORT_REPORT")
                        .unwrap_or_else(|_| "/tmp/sidekick-export-report.json".to_string());
                    let _ = std::fs::write(
                        path,
                        serde_json::to_string_pretty(&payload).unwrap_or_default(),
                    );
                });
            }

            // 菜单栏常驻（D88）：隐藏 Dock 图标，入口只在菜单栏。
            #[cfg(target_os = "macos")]
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            if let Err(err) = tray::init(&handle) {
                // 托盘建不起来就退回「关窗即退出」，不能留下没有退出入口的隐藏窗口。
                eprintln!("[tray] 初始化失败，保持关窗即退出行为: {err}");
            } else if let Err(err) = usage_panel::init(&handle) {
                // 预创建失败不阻断启动：第一次左键 `toggle` 会再建一次。
                eprintln!("[panel] 预创建失败（首次点按再试）: {err}");
            }
            // 菜单栏中文化（D113）：在窗口出现前替换 Tauri 默认英文菜单。
            #[cfg(target_os = "macos")]
            if let Err(err) = menu::install(&handle) {
                eprintln!("[menu] 中文菜单安装失败，保留默认菜单: {err}");
            }
            // QA 预览开关（仅 debug 构建）：没有辅助功能权限时脚本点不到菜单栏图标，
            // 用 SIDEKICK_PANEL_PREVIEW=1 启动即弹面板，便于桌面截图验收。
            // 预览时**不弹主窗口**：面板后面要留桌面壁纸，截图才能看清玻璃糊到了什么。
            #[cfg(all(desktop, debug_assertions))]
            let panel_preview = std::env::var_os("SIDEKICK_PANEL_PREVIEW").is_some();
            #[cfg(not(all(desktop, debug_assertions)))]
            let panel_preview = false;

            // Accessory 应用启动时不会被系统自动带到前台，手动把窗口叫到前面。
            // 登录项静默启动（D160）是唯一的例外：上面已经藏掉窗口，这里不再 show。
            if !launched_hidden {
                tray::show_main_window(&handle);
            }
            #[cfg(all(desktop, debug_assertions))]
            if panel_preview {
                // 主窗口留着但挪到屏幕外：**不能 hide**——Accessory 应用没有激活窗口时，
                // 面板窗口 show() 了也不会被合成到屏幕上（截图就是一片空白）。
                // show() 是给 `--hidden` 与预览同时开的情况兜底（那时窗口已被藏掉），
                // 正常预览下是幂等的。挪走之后面板背后的背景才干净（桌面壁纸/其它 App），
                // 玻璃效果看得清。
                if let Some(main) = handle.get_webview_window("main") {
                    let _ = main.set_position(tauri::PhysicalPosition::new(-20000, -20000));
                    let _ = main.show();
                }
                // SIDEKICK_PANEL_PREVIEW="x,y"（逻辑像素）可把面板放到任意位置，
                // 方便把玻璃挪到深色/彩色窗口前面截图对比；只写 1 用默认右上角。
                let custom = std::env::var("SIDEKICK_PANEL_PREVIEW")
                    .ok()
                    .and_then(|value| {
                        let (x, y) = value.split_once(',')?;
                        Some((x.trim().parse::<f64>().ok()?, y.trim().parse::<f64>().ok()?))
                    });
                let tray_rect = match custom {
                    Some((x, y)) => tauri::Rect {
                        position: tauri::Position::Logical(tauri::LogicalPosition::new(x, y)),
                        size: tauri::Size::Logical(tauri::LogicalSize::new(36.0, 24.0)),
                    },
                    None => tauri::Rect {
                        position: tauri::Position::Physical(tauri::PhysicalPosition::new(2518, 28)),
                        size: tauri::Size::Physical(tauri::PhysicalSize::new(72, 48)),
                    },
                };
                usage_panel::toggle(&handle, tray_rect);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                // 关窗只隐藏（D88）：HTTP 服务、UDP 发现、DSH hook 桥继续跑，
                // 手机连接与 AI 状态不因用户关窗而断掉。退出走菜单栏右键菜单。
                tauri::WindowEvent::CloseRequested { api, .. }
                    if window.label() == "main" && tray::ready() =>
                {
                    api.prevent_close();
                    let _ = window.hide();
                    // 交还菜单栏（D112）：窗口没了就回到「只剩菜单栏图标」的形态。
                    #[cfg(target_os = "macos")]
                    activation::window_hidden(window.app_handle());
                }
                // 用量小看板（D108）：Cmd+W / Esc 一类关闭请求只收起，窗口留着下次秒开。
                tauri::WindowEvent::CloseRequested { api, .. }
                    if window.label() == usage_panel::PANEL_WINDOW =>
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
                // 点其它 App / 桌面：失焦即收起；钉住（D135）或 QA 预览时不收。
                // 右键菜单与托盘点击不会让面板失焦。
                tauri::WindowEvent::Focused(false)
                    if window.label() == usage_panel::PANEL_WINDOW =>
                {
                    // 预览：一启动焦点就被别的 App 拿走，截图脚本又点不回来。
                    // 钉住：用户明确要求它一直挂在那儿，只有 Esc / 再点图标 / Cmd+W 能收。
                    if usage_panel::should_hide_on_blur(
                        usage_panel::preview_holds_open(),
                        usage_panel::pinned(),
                    ) {
                        let _ = window.hide();
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_role,
            server_info,
            pairing::pairing_code_create,
            pairing::pairing_devices,
            pairing::pairing_revoke,
            hotkey::hotkey_status,
            hotkey::hotkey_save,
            hotkey::hotkey_test_arm,
            hotkey::hotkey_test_disarm,
            autostart::autostart_status,
            autostart::autostart_set,
            mic_router::mic_routing_status,
            mic_router::mic_routing_save,
            mic_router::mic_permission_request,
            mic_router::mic_permission_open_settings,
            mic_router::remote_mic_trigger,
            desktop_mic::accessibility_info,
            desktop_mic::accessibility_open_settings,
            desktop_mic::accessibility_request,
            desktop_mic::accessibility_reveal_app,
            asr_cloud::asr_cloud_status,
            asr_cloud::asr_cloud_save,
            asr_cloud::asr_cloud_test,
            asr_cloud::asr_cloud_clear,
            asr_cloud::asr_keywords_save,
            asr_usage::asr_usage_stats,
            asr_usage::asr_usage_clear,
            polish::polish_config,
            polish::polish_save,
            polish::polish_test,
            polish::polish_preview,
            polish_usage::polish_usage_stats,
            polish_usage::polish_usage_clear,
            token_usage::token_usage_stats,
            token_pricing::token_pricing_status,
            token_pricing::token_pricing_refresh,
            token_pricing::token_pricing_set_auto,
            token_pricing::token_pricing_set_mobile_models,
            clipboard_manager::clipboard_list,
            clipboard_manager::clipboard_status,
            clipboard_manager::clipboard_copy,
            clipboard_manager::clipboard_toggle_pin,
            clipboard_manager::clipboard_delete,
            clipboard_manager::clipboard_clear,
            clipboard_manager::clipboard_set_enabled,
            clipboard_manager::clipboard_set_max_items,
            dsh_hook::dsh_hook_status,
            dsh_hook::dsh_hook_install,
            dsh_hook::dsh_hook_set_enabled,
            dsh_hook::dsh_hook_remove,
            dsh_hook::dsh_hook_test,
            usage_panel::hide_usage_panel,
            usage_panel::open_usage_page,
            usage_panel::panel_glass_ready,
            usage_panel::usage_panel_pinned,
            usage_panel::set_usage_panel_pinned,
            usage_panel::usage_panel_arrow_x,
            usage_panel::usage_panel_arrow_enabled,
            memo::desktop::memo_list,
            memo::desktop::memo_get,
            memo::desktop::memo_pair_code_create,
            diary_export::diary_export_day,
            diary_export::diary_export_memo,
            diary_export::diary_export_open_folder,
            hifi_mic::hifi_live_status,
            hifi_mic::hifi_live_stop,
            word::desktop::word_list,
            word::desktop::word_get,
            word::desktop::word_add,
            word::desktop::word_explain,
            word::desktop::word_set_note,
            word::desktop::word_delete,
            word::desktop::word_generate,
            word::desktop::word_usage,
            word::desktop::word_status,
            word::desktop::word_consent,
            word::desktop::word_clipboard_candidates,
            word::desktop::word_tts,
            word::desktop::word_export_markdown,
            today::desktop::today_diary_get,
            today::desktop::today_diary_save,
            today::desktop::today_diary_week,
            today::desktop::today_todo_list,
            today::desktop::today_todo_add,
            today::desktop::today_todo_toggle,
            today::desktop::today_todo_remove,
            today::desktop::today_search,
            update_check::check_update,
            update_check::open_external_url
        ]);

    #[cfg(mobile)]
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .on_permission_request(|_, kind| match kind {
            tauri::webview::PermissionKind::Microphone => tauri::webview::PermissionResponse::Allow,
            // 扫码连接要用后置相机；wry 的 grantPermissionRequest 会自动带出 Android 系统相机授权。
            tauri::webview::PermissionKind::Camera => tauri::webview::PermissionResponse::Allow,
            _ => tauri::webview::PermissionResponse::Default,
        })
        .setup(|app| {
            app.manage(mobile_client::ClientState::new(app.handle()));
            // 语音备忘录（D115/D118）：本地库 + 上次未完成录音恢复。
            let memo_state = std::sync::Arc::new(
                memo::mobile::MemoState::new(app.handle()).map_err(std::io::Error::other)?,
            );
            app.manage(memo_state.clone());
            // 英语角（生词本）：本地词库 + 百炼解释 + 局域网同步。
            let word_state = std::sync::Arc::new(
                word::mobile::WordMobile::new(app.handle().clone()).map_err(std::io::Error::other)?,
            );
            app.manage(word_state);
            // 恢复可能要修 WAV 头/算 sha256，放到阻塞线程，别卡启动。
            let recover_handle = app.handle().clone();
            let recover_state = memo_state.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) =
                    memo::mobile::recording::recover(&recover_handle, &recover_state)
                {
                    eprintln!("[memo] 恢复未完成录音失败: {error}");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_role,
            discovery::discover_servers,
            haptics::haptic,
            haptics::disable_webview_haptics,
            keep_awake::set_keep_screen_on,
            mic_probe::mic_probe_devices,
            mic_probe::mic_probe_record,
            mobile_client::connect_server,
            mobile_client::send_chat,
            mobile_client::mic_start,
            mobile_client::mic_frame,
            mobile_client::mic_stop,
            mobile_client::send_status_request,
            mobile_client::send_usage_request,
            mobile_client::send_focus_request,
            mobile_client::send_key_request,
            mobile_client::send_remote_mic_status,
            mobile_client::send_remote_mic_ack,
            remote_mic::remote_mic_prepare,
            remote_mic::remote_mic_standby_start,
            remote_mic::remote_mic_standby_stop,
            remote_mic::remote_mic_standby_status,
            remote_mic::remote_mic_set_foreground,
            hifi_audio::hifi_prepare,
            hifi_audio::hifi_record_start,
            hifi_audio::hifi_record_stop,
            hifi_audio::hifi_record_status,
            hifi_audio::hifi_live_start,
            hifi_audio::hifi_live_stop,
            hifi_audio::hifi_live_status,
            always_on::always_on_prepare,
            always_on::always_on_start,
            always_on::always_on_pause,
            always_on::always_on_resume,
            always_on::always_on_stop,
            always_on::always_on_live,
            always_on::always_on_home,
            always_on::always_on_transcribe,
            always_on::always_on_delete,
            always_on::always_on_open_battery_settings,
            always_on::always_on_voiceprint_enroll,
            always_on::always_on_voiceprint_analyze,
            memo::mobile::memo_list,
            memo::mobile::memo_get,
            memo::mobile::memo_update,
            memo::mobile::memo_delete,
            memo::mobile::memo_delete_audio,
            memo::mobile::memo_storage_stats,
            memo::mobile::memo_recording_start,
            memo::mobile::memo_recording_append,
            memo::mobile::memo_recording_finish,
            memo::mobile::memo_recording_cancel,
            memo::mobile::memo_recording_status,
            memo::mobile::memo_recover,
            memo::mobile::memo_retry,
            memo::mobile::memo_key_status,
            memo::mobile::memo_key_save,
            memo::mobile::memo_key_clear,
            memo::mobile::memo_pair_request,
            memo::mobile::memo_pair_apply,
            memo::mobile::memo_sync_now,
            memo::mobile::memo_sync_pending,
            word::mobile::word_list,
            word::mobile::word_get,
            word::mobile::word_add,
            word::mobile::word_explain,
            word::mobile::word_set_note,
            word::mobile::word_delete,
            word::mobile::word_generate,
            word::mobile::word_usage,
            word::mobile::word_status,
            word::mobile::word_consent,
            word::mobile::word_sync_now,
            word::mobile::word_tts,
            word::mobile::word_export_markdown,
            update_check::check_update,
            update_check::open_external_url
        ]);

    #[cfg(target_os = "android")]
    let builder = builder.plugin(mic_probe::init());

    #[cfg(mobile)]
    let builder = builder.plugin(remote_mic::init());

    #[cfg(mobile)]
    let builder = builder.plugin(hifi_audio::init());

    #[cfg(target_os = "android")]
    let builder = builder.plugin(always_on::init());

    builder
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
