use crate::{room_store, AppState};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Emitter, Manager,
};
use tokio::sync::{mpsc, watch};

enum WindowRequest {
    Startup,
    Toggle,
    Reveal,
    ShowMain,
    SwitchRoom(u64),
}

#[derive(Default)]
pub(crate) struct WindowActions {
    requests: OnceLock<mpsc::UnboundedSender<WindowRequest>>,
    startup_danmaku: AtomicBool,
    quitting: AtomicBool,
    main_listeners: watch::Sender<HashSet<String>>,
}

// 原生窗口创建成功后，前端仍需加载路由并注册监听。只在操作确实使用
// 指定事件时等待该监听，后台 MCP 查询以及托盘驻留不需要创建 WebView。
#[tauri::command]
pub(crate) fn main_window_events_ready(window: tauri::WebviewWindow, event: String) {
    if window.label() == "main"
        && matches!(event.as_str(), "ai-navigate" | "ai-confirm-request" | "live-frame-request")
    {
        window.state::<WindowActions>().main_listeners.send_modify(
            |listeners| { listeners.insert(event); }
        );
    }
}

pub(crate) async fn main_window_for_event(
    app: &AppHandle,
    event: &str,
) -> Result<tauri::WebviewWindow, String> {
    let main = crate::window_shell::ensure_main_window(app).await?;
    let mut listeners = app.state::<WindowActions>().main_listeners.subscribe();
    let wait = listeners.wait_for(|ready| ready.contains(event));
    drop(tokio::time::timeout(std::time::Duration::from_secs(10), wait)
        .await
        .map_err(|_| format!("等待主窗口注册 {event} 超时"))?
        .map_err(|_| "主窗口已关闭".to_string())?);
    Ok(main)
}

pub(crate) fn is_quitting(app: &AppHandle) -> bool {
    app.state::<WindowActions>().quitting.load(Ordering::Acquire)
}

pub(crate) fn initialize_window(app: &AppHandle, silent: bool, danmaku: bool) {
    app.state::<WindowActions>().startup_danmaku.store(danmaku, Ordering::Release);
    if !silent {
        request_window(app, WindowRequest::Startup);
    }
}

/// 立即收起界面，再停止自动任务、断开连接、销毁窗口并退出进程。
/// 托盘"退出"菜单项与前端 quit_app 命令共用此函数。
pub fn quit_app(app: &AppHandle) {
    if app.state::<WindowActions>().quitting.swap(true, Ordering::AcqRel) {
        return;
    }
    for window in app.webview_windows().values() {
        let _ = window.hide();
    }
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app_clone.state::<AppState>();

        {
            let mut auto_sender = state.auto_sender.lock().await;
            if let Some(shutdown_tx) = auto_sender.shutdown_tx.take() {
                let _ = shutdown_tx.send(());
            }
        }
        {
            let mut auto_like = state.auto_like.lock().await;
            if let Some(shutdown_tx) = auto_like.shutdown_tx.take() {
                let _ = shutdown_tx.send(());
            }
        }
        {
            let mut ws_client = state.ws_client.lock().await;
            if let Some(client) = ws_client.as_mut() {
                client.disconnect().await;
            }
        }
        crate::window_state::save_before_app_exit(&app_clone);
        for (_, window) in app_clone.webview_windows() {
            let _ = window.destroy();
        }
        app_clone.exit(0);
    });
}

pub fn create_tray(app: &App) -> tauri::Result<()> {
    let menu = build_tray_menu(app.handle())?;

    let icon = load_tray_icon(app);

    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .on_menu_event(handle_menu_event)
        .on_tray_icon_event(handle_tray_event)
        .show_menu_on_left_click(false);

    if let Some(icon) = icon {
        builder = builder.icon(icon);
    }

    let tray = builder.build(app)?;
    app.manage(tray);
    Ok(())
}

pub fn refresh_tray(app: &AppHandle) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Some(tray) = handle.try_state::<TrayIcon>() {
            if let Err(error) = build_tray_menu(&handle).and_then(|menu| tray.set_menu(Some(menu))) {
                log::warn!("刷新托盘菜单失败: {error}");
            }
        }
    })
    .map_err(|error| format!("调度托盘刷新失败: {error}"))
}

fn load_tray_icon(app: &App) -> Option<Image<'_>> {
    app.default_window_icon().cloned()
}

fn handle_tray_event(tray: &TrayIcon, event: TrayIconEvent) {
    // 一次物理点击在 Windows 上会触发 Down + Up 两个 Click 事件；
    // 只在抬起(Up)时触发一次，否则 toggle 会执行两次 = 闪烁后回到原状。
    // DoubleClick 是独立变体，不匹配本分支，自然被忽略。
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        toggle_current_window(tray.app_handle());
    }
}

/// 当前窗口 = 连接着直播间时的弹幕窗口，否则为主页面。
/// 是否连接看弹幕窗口是否存在（hide 只是显示问题，窗口仍在即仍连着）。
fn current_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(window) = app.get_webview_window(crate::commands::video_window::LABEL) {
        return Some(window);
    }
    app.webview_windows()
        .into_iter()
        .find(|(label, _)| label.starts_with("danmaku"))
        .map(|(_, win)| win)
        .or_else(|| app.get_webview_window("main"))
}

/// 托盘左键单击：对当前窗口做显示/隐藏切换（不在弹幕与主页面之间互换）。
/// 全局快捷键「显示/隐藏应用窗口」复用同一逻辑（shortcuts.rs）。
pub(crate) fn toggle_current_window(app: &AppHandle) {
    request_window(app, WindowRequest::Toggle);
}

/// 单实例二次启动时唤起当前窗口（不切换房间，只显示不聚焦切换语义）
pub(crate) fn reveal_current_window(app: &AppHandle) {
    request_window(app, WindowRequest::Reveal);
}

// 托盘/快捷键回调在原生事件循环中；异步按点击顺序建窗、切换可见性或进房。
// 首次建窗期间的连续点击也要保留顺序，退出优先于待处理操作。
fn request_window(app: &AppHandle, request: WindowRequest) {
    let actions = app.state::<WindowActions>();
    if actions.quitting.load(Ordering::Acquire) {
        return;
    }
    let sender = actions.requests.get_or_init(|| {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(request) = receiver.recv().await {
                if is_quitting(&app) {
                    break;
                }
                if let Err(error) = apply_window_request(&app, request).await {
                    log::warn!("打开应用窗口失败: {error}");
                }
            }
        });
        sender
    });
    let _ = sender.send(request);
}

async fn apply_window_request(app: &AppHandle, request: WindowRequest) -> Result<(), String> {
    use crate::commands::{room, video_window};

    let startup_danmaku = app.state::<WindowActions>().startup_danmaku.swap(false, Ordering::AcqRel);
    match request {
        WindowRequest::SwitchRoom(room_id) => return room::switch_room_from_tray(app, room_id).await,
        WindowRequest::ShowMain => {
            let main = crate::window_shell::ensure_main_window(app).await?;
            crate::focus::capture();
            show_window(&main);
            let live_result = room::close_live_window_from_tray(app).await;
            let video_result = video_window::close_video_danmaku_window(
                app.clone(), Some(false), app.state::<video_window::VideoWindowState>(),
            ).await;
            return live_result.and(video_result);
        }
        _ => {}
    }
    let window = match current_window(app) {
        Some(window) => window,
        None => {
            if startup_danmaku {
                let exit_target = if matches!(request, WindowRequest::Startup) {
                    room::DanmakuExitTarget::Main
                } else {
                    crate::focus::capture();
                    room::DanmakuExitTarget::Tray
                };
                match room::open_startup_danmaku_window(app, exit_target).await {
                    Ok(true) => return Ok(()),
                    Ok(false) => {}
                    Err(error) => log::warn!("启动弹幕窗口失败，回退主窗口: {error}"),
                }
            }
            let main = crate::window_shell::ensure_main_window(app).await?;
            current_window(app).unwrap_or(main)
        }
    };
    if !is_quitting(app) {
        if matches!(request, WindowRequest::Toggle) {
            toggle_window(&window);
        } else {
            crate::focus::capture();
            show_window(&window);
        }
    }
    Ok(())
}

/// 切换窗口显示/隐藏；重新显示时取消最小化并聚焦
fn toggle_window(window: &tauri::WebviewWindow) {
    if window.is_visible().unwrap_or(false) {
        // 隐藏前若前台仍是本窗口，把焦点还给唤起时的工作窗口
        // （hwnd 是 Windows 专属 API；其余平台 focus::restore 本就是空实现）
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = window.hwnd() {
            crate::focus::restore(hwnd.0 as isize);
        }
        let _ = window.hide();
    } else {
        crate::focus::capture();
        show_window(window);
    }
}

/// 显示窗口：取消最小化、显示并聚焦。
/// 弹幕窗口保持 maximizable=false，确保其窗口样式始终不含 WS_MAXIMIZEBOX，
/// 避免拖到屏幕边缘触发 Windows Snap 吸附/分屏。
fn show_window(window: &tauri::WebviewWindow) {
    crate::locale::refresh_native_ui(window.app_handle());
    if window.label().starts_with("danmaku") {
        let _ = window.set_maximizable(false);
    }
    let _ = window.unminimize();
    let _ = window.show();
    // 若窗口处于侧边吸附态，show 后恢复收缩几何以保持吸附
    crate::window_dock::restore_if_docked(window, window.app_handle());
    // 隐身态下手动唤起必须显形，否则用户看不出窗口已被唤出
    // （直播弹幕窗与视频弹幕窗共用，window_stealth 按 label 分别判定）
    crate::window_stealth::force_reveal(window.app_handle(), window.label());
    let _ = window.set_focus();
}

fn handle_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    let id = event.id.as_ref();

    match id {
        "show-main" => request_window(app, WindowRequest::ShowMain),
        "quit" => {
            quit_app(app);
        }
        _ if id.starts_with("room:") => {
            let room_id_str = &id["room:".len()..];
            if let Ok(room_id) = room_id_str.parse::<u64>() {
                // switch_room 负责保存选择、刷新托盘、关闭旧房间抽屉窗，
                // 并保持弹幕窗口可见性不变（隐藏不弹出、可见不抢焦点）
                request_window(app, WindowRequest::SwitchRoom(room_id));
            }
        }
        _ if id.starts_with("acct:") => {
            let account_id = &id["acct:".len()..];
            let account_id = account_id.to_string();
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app_clone.state::<AppState>();
                let uid = account_id.clone();
                match crate::commands::auth::switch_account(
                    app_clone.clone(),
                    account_id,
                    state,
                ).await {
                    Ok(credential) => {
                        let _ = app_clone.emit("account-switched", serde_json::json!({
                            "accountId": uid,
                            "credential": credential,
                        }));
                    }
                    Err(e) => {
                        let _ = app_clone.emit("account-switch-error", e);
                    }
                }
            });
        }
        _ => {}
    }
}

/// 按字符数截断文本（中文按 1 计），超出补省略号；避免超长标题撑爆托盘菜单
fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    let state = app.state::<AppState>();
    let messages = crate::settings_store::load_locale(state.inner()).messages();

    let title = MenuItem::with_id(app, "title", crate::APP_NAME, false, None::<&str>)?;
    menu.append(&title)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    // 账号子菜单（显示所有已登录账号）
    // 从 AppState 读取（已由 setup 或 restore_login 填充）
    let credentials = state.credentials.lock().unwrap();
    let active_id = state.active_account_id.lock().unwrap();
    let metas = state.account_metas.lock().unwrap();

    if credentials.is_empty() {
        let empty = MenuItem::with_id(app, "account-empty", messages.account_empty, false, None::<&str>)?;
        menu.append(&empty)?;
    } else {
        let account_submenu = Submenu::with_id(app, "accounts", messages.accounts, true)?;

        for (uid, _cred) in credentials.iter() {
            let is_active = active_id.as_deref() == Some(uid.as_str());

            // 优先使用保存的用户名，否则 fallback 到 UID
            let display_name = metas
                .get(uid)
                .map(|m| m.username.as_str())
                .unwrap_or(uid);

            let label = display_name.to_string();

            let item = CheckMenuItem::with_id(
                app,
                format!("acct:{uid}"),
                &label,
                true,
                is_active,
                None::<&str>,
            )?;
            account_submenu.append(&item)?;
        }

        menu.append(&account_submenu)?;
    }
    drop(credentials);
    drop(active_id);
    drop(metas);

    // 直播间子菜单：仅显示开播中的房间（状态来自 60s 轮询缓存；
    // 缓存尚未建立时退回显示全部，避免启动期空列表）。
    // 注意状态映射按 UID 键控（get_status_info_by_uids），不是房间号。
    let rooms = room_store::load_rooms(state.inner()).unwrap_or_default();
    let live_status = state.live_status.borrow().clone();
    let visible_rooms: Vec<_> = match &live_status {
        Some(map) => rooms
            .iter()
            .filter(|room| {
                room.uid
                    .map(|uid| map.get(&uid).map(|info| info.is_live).unwrap_or(false))
                    .unwrap_or(false)
            })
            .collect(),
        None => rooms.iter().collect(),
    };
    let current_room_id = crate::selections_store::load_values(
        state.inner(),
        &["currentRoomId".to_string()],
    )
    .ok()
    .and_then(|mut m| m.remove("currentRoomId"))
    .and_then(|v| v.as_u64());

    if visible_rooms.is_empty() {
        let label = if live_status.is_some() {
            messages.rooms_offline
        } else {
            messages.rooms_empty
        };
        let empty = MenuItem::with_id(app, "rooms-empty", label, false, None::<&str>)?;
        menu.append(&empty)?;
    } else {
        let room_submenu = Submenu::with_id(app, "rooms", messages.rooms, true)?;
        for room in visible_rooms.into_iter().take(10) {
            let is_current = current_room_id == Some(room.room_id);
            // 菜单项带上直播间标题：优先轮询缓存的实时标题，退回本地保存的标题
            let title = room
                .uid
                .and_then(|uid| live_status.as_ref().and_then(|map| map.get(&uid)))
                .map(|info| info.title.clone())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| room.title.clone());
            let label = if title.is_empty() {
                room.uname.clone()
            } else {
                format!("{} · {}", room.uname, truncate_chars(&title, 20))
            };
            let item = CheckMenuItem::with_id(
                app,
                format!("room:{}", room.room_id),
                &label,
                true,
                is_current,
                None::<&str>,
            )?;
            room_submenu.append(&item)?;
        }
        menu.append(&room_submenu)?;
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let show_main = MenuItem::with_id(app, "show-main", messages.return_to_main, true, None::<&str>)?;
    menu.append(&show_main)?;
    let quit = MenuItem::with_id(app, "quit", messages.quit, true, None::<&str>)?;
    menu.append(&quit)?;

    Ok(menu)
}

/// 前端可调用的退出命令，执行完整清理后退出进程。
#[tauri::command]
pub fn quit_app_cmd(app: AppHandle) {
    quit_app(&app);
}
