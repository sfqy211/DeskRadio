use crate::bili::api::BiliApiClient;
use crate::commands::{build_api_client, get_sending_credential};
use crate::models::room::{Emoticon, EmoticonPackage, Room, RoomInfo, SearchRoomResult};
use crate::models::stream::StreamInfo;
use crate::room_store;
use crate::settings_store;
use crate::tray;
use crate::window_state;
use crate::AppState;
use tauri::{Emitter, Manager, State, WebviewUrl};

/// 常驻弹幕窗口的固定 label。弹幕窗口全应用唯一：切换直播间时窗口不销毁，
/// 仅在窗口内原地切换路由。
pub const DANMAKU_WINDOW_LABEL: &str = "danmaku";

/// 同一弹幕窗内切房或隐藏时沿用打开时的返回目标。
#[derive(Clone, Copy, Default)]
pub(crate) enum DanmakuExitTarget {
    #[default]
    Main,
    Tray,
}

#[tauri::command]
pub async fn search_room(
    query: String,
    mode: String,
    state: State<'_, AppState>,
) -> Result<Vec<SearchRoomResult>, String> {
    let credential = state.credential.lock().await.clone();
    let api = build_api_client(credential, &state);

    match mode.as_str() {
        "roomId" | "link" => {
            let room_id = extract_room_id(&query)?;
            let mut room = api.get_room_info(room_id).await?;
            let _ = room_store::fill_missing_room_fields(state.inner(), &mut room.room);
            Ok(vec![SearchRoomResult::from(room)])
        }
        "uid" => {
            let uid = extract_number(&query, "UID")?;
            Ok(vec![api.resolve_room_by_uid(uid).await?])
        }
        "name" => {
            api.search_rooms_by_name(&query, 1).await
        }
        _ => Err("不支持的搜索模式".to_string()),
    }
}

#[tauri::command]
pub async fn add_room(
    app: tauri::AppHandle,
    room_id: u64,
    state: State<'_, AppState>,
) -> Result<RoomInfo, String> {
    let credential = state.credential.lock().await.clone();
    let api = build_api_client(credential, &state);
    let mut room = api.get_room_info(room_id).await?;
    let _ = room_store::fill_missing_room_fields(state.inner(), &mut room.room);
    room_store::upsert_room(state.inner(), &room.room)?;
    let _ = tray::refresh_tray(&app);
    Ok(room)
}

#[tauri::command]
pub async fn remove_room(app: tauri::AppHandle, room_id: u64, state: State<'_, AppState>) -> Result<(), String> {
    room_store::remove_room(state.inner(), room_id)?;
    crate::emoticon_store::clear_room_emoticons(state.inner(), room_id)?;
    let _ = tray::refresh_tray(&app);
    Ok(())
}

/// 后台刷新所有已存储房间的信息（标题、封面等）
pub async fn refresh_all_rooms(app: tauri::AppHandle) {
    use tauri::Emitter;

    let state = app.state::<AppState>();
    let rooms = room_store::load_rooms(state.inner()).unwrap_or_default();
    if rooms.is_empty() {
        return;
    }

    let credential = state.credential.lock().await.clone();
    let api = BiliApiClient::new(
        state.proxy_client.clone(),
        credential,
        state.wbi_cache.clone(),
    );

    let mut updated = false;
    for (index, room) in rooms.iter().enumerate() {
        // 逐个房间之间稍作间隔：启动瞬间与 WS/关注列表等请求叠加，连发易触发风控
        if index > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        // 库里已有头像与名字时跳过主播信息补取：该接口突发会静默降级返回空 face，
        // 既是头像被清空的来源，也是不必要的请求
        let has_author = room
            .avatar
            .as_deref()
            .is_some_and(|value| !value.is_empty())
            && !room.uname.is_empty();
        if let Ok(info) = api.get_room_info_ex(room.room_id, !has_author).await {
            if room_store::upsert_room(state.inner(), &info.room).is_ok() {
                updated = true;
            }
        }
    }

    if updated {
        let _ = tray::refresh_tray(&app);
        let _ = app.emit("rooms-updated", ());
    }
}

#[tauri::command]
pub async fn get_room_info(app: tauri::AppHandle, room_id: u64, state: State<'_, AppState>) -> Result<RoomInfo, String> {
    let credential = state.credential.lock().await.clone();
    let api = build_api_client(credential, &state);
    let mut room_info = api.get_room_info(room_id).await?;
    // 限频/降级时补充接口可能拿不到新头像或昵称：先回填库内旧值，再返回与落库，
    // 保证已有头像不会被一次失败刷新清空
    let _ = room_store::fill_missing_room_fields(state.inner(), &mut room_info.room);
    // 同步更新存储中的房间信息（标题、封面等）
    if room_store::upsert_room(state.inner(), &room_info.room).is_ok() {
        let _ = tray::refresh_tray(&app);
    }
    Ok(room_info)
}

#[tauri::command]
pub async fn get_rooms(state: State<'_, AppState>) -> Result<Vec<Room>, String> {
    room_store::load_rooms(state.inner())
}

/// 拖拽排序：按前端给定的完整显示顺序重排房间
#[tauri::command]
pub async fn reorder_rooms(room_ids: Vec<u64>, state: State<'_, AppState>) -> Result<(), String> {
    room_store::reorder_rooms(state.inner(), &room_ids)
}

/// 关注列表中正在直播的主播（添加主播子页的默认展示，需登录）
#[tauri::command]
pub async fn get_follow_lives(state: State<'_, AppState>) -> Result<Vec<SearchRoomResult>, String> {
    let credential = state.credential.lock().await.clone();
    if credential.is_none() {
        return Err("未登录，无法获取关注列表".to_string());
    }
    let api = build_api_client(credential, &state);
    api.get_follow_lives().await
}

#[tauri::command]
pub async fn get_live_time(room_id: u64, state: State<'_, AppState>) -> Result<Option<u64>, String> {
    // 虚拟直播间没有真实场次，用 mock 启动时间充当开播时间
    if room_id == crate::bili::mock::MOCK_ROOM_ID && crate::bili::mock::is_enabled() {
        return Ok(Some(crate::bili::mock::mock_live_start()));
    }
    let credential = state.credential.lock().await.clone();
    let api = build_api_client(credential, &state);
    api.get_live_time(room_id).await
}

#[tauri::command]
pub async fn get_emoticons(
    room_id: u64,
    force: Option<bool>,
    account_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<EmoticonPackage>, String> {
    let (packages, _) = room_emoticons(
        state.inner(),
        room_id,
        account_id.as_deref(),
        force.unwrap_or(false),
    )
    .await?;
    Ok(packages)
}

/// 界面与 MCP 共用同一条路径。发送凭据只取一次，切号期间返回的旧请求
/// 也只会写回原账号。前端传来的账号仅用于检查请求是否已过时。
pub(crate) async fn room_emoticons(
    state: &AppState,
    room_id: u64,
    expected_account: Option<&str>,
    force: bool,
) -> Result<(Vec<EmoticonPackage>, &'static str), String> {
    use crate::bili::emoticons::{emoticon_sort_priority, fetch_room_emoticons};
    use crate::emoticon_store::{load_room_packages, save_room_packages};

    let credential = get_sending_credential(state).await;
    let account_id = super::checked_sender_id(credential.as_ref(), expected_account)?;
    if !force {
        if let Some(id) = &account_id {
            let mut cached = load_room_packages(state, room_id, id);
            if !cached.is_empty() {
                cached.sort_by_key(|pkg| emoticon_sort_priority(pkg.pkg_type));
                return Ok((cached, "cache"));
            }
        }
    }

    let mut packages = fetch_room_emoticons(state, room_id, credential).await?;
    if let Some(id) = &account_id {
        save_room_packages(state, room_id, id, &packages)?;
    }
    packages.sort_by_key(|pkg| emoticon_sort_priority(pkg.pkg_type));
    Ok((packages, "network"))
}

/// 清理所有表情缓存
#[tauri::command]
pub async fn clear_emoticon_cache(state: State<'_, AppState>) -> Result<(), String> {
    crate::emoticon_store::clear_all(state.inner())
}

/// 清理指定房间的表情缓存
#[tauri::command]
pub async fn clear_room_emoticon_cache(room_id: u64, state: State<'_, AppState>) -> Result<(), String> {
    crate::emoticon_store::clear_room_emoticons(state.inner(), room_id)
}

/// 清理所有房间专属表情包
#[tauri::command]
pub async fn clear_room_specific_emoticons(state: State<'_, AppState>) -> Result<(), String> {
    crate::emoticon_store::clear_room_specific_emoticons(state.inner())
}

fn danmaku_window_title(state: &AppState, room_id: u64) -> String {
    let messages = crate::settings_store::load_locale(state).messages();
    room_store::get_room_display_info(state, room_id)
        .map(|(uname, room_title)| format!("{uname} - {room_title}"))
        .unwrap_or_else(|| format!("{} {room_id}", messages.room))
}

pub(crate) fn refresh_danmaku_window_title(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let state = window.state::<AppState>();
    let url = window.url()?;
    let route = url.path().trim_end_matches('/');
    if let Some(room_id) = route.strip_prefix("/danmaku/").and_then(|id| id.parse().ok()) {
        window.set_title(&danmaku_window_title(state.inner(), room_id))?;
    }
    Ok(())
}

/// 切换当前房间并做全部联动：保存选择、刷新托盘、通知前端原地切路由。
async fn apply_room_switch_bookkeeping(
    app: &tauri::AppHandle,
    room_id: u64,
    state: &AppState,
) -> Result<(), String> {
    let previous = crate::selections_store::load_values(state, &["currentRoomId".to_string()])
        .ok()
        .and_then(|mut m| m.remove("currentRoomId"))
        .and_then(|v| v.as_u64());

    if previous != Some(room_id) {
        let mut entries = serde_json::Map::new();
        entries.insert("currentRoomId".to_string(), serde_json::json!(room_id));
        crate::selections_store::save_values(state, &entries).map_err(|e| e.to_string())?;
    }

    // 持久化的选择不一定是正在播放的房间。先作废旧流，通知窗口立即停播、
    // 拉取新流。只让新字幕管线等待旧识别器退出，避免阻塞音频切换。
    let changed = select_audio_room(state, Some(room_id)).await?;
    let mut stt = state.stt_manager.lock().await;
    let _ = app.emit("room-switched", room_id);
    if previous != Some(room_id) {
        let _ = tray::refresh_tray(app);
    }
    if changed {
        if let Some(mut manager) = stt.take() {
            manager.stop().await?;
        }
    }
    Ok(())
}

/// 创建常驻弹幕窗口（只承载具体直播间，路由 /danmaku/{room_id}）。
async fn create_danmaku_window(
    app: &tauri::AppHandle,
    room_id: u64,
    state: &AppState,
) -> Result<(), String> {
    let path = format!("/danmaku/{room_id}")
        .parse()
        .map_err(|error| format!("解析弹幕窗口路由失败: {error}"))?;

    // 恢复上次几何：尺寸为逻辑像素；位置为物理像素（坐标失效时回退系统默认定位）
    // 仅输入框模式按紧凑尺寸与约束创建（高度锁定），其余按常态。
    let saved = window_state::load_geometry(app, DANMAKU_WINDOW_LABEL);
    let input_only = saved.input_only;
    state
        .danmaku_input_only
        .store(input_only, std::sync::atomic::Ordering::Relaxed);
    // 面板展开是临时形态，不随模式持久化：重建窗口一律回到紧凑栏/完整模式
    state
        .danmaku_emote_panel
        .store(false, std::sync::atomic::Ordering::Relaxed);
    *state
        .danmaku_emote_saved
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
    let (w, h, min_w, min_h, max_w, max_h) = if input_only {
        let width = saved
            .input_only_size
            .map(|(width, _)| width)
            .unwrap_or(window_state::INPUT_ONLY_DEFAULT_W);
        (
            width,
            window_state::INPUT_ONLY_H,
            window_state::INPUT_ONLY_MIN_W,
            window_state::INPUT_ONLY_H,
            window_state::INPUT_ONLY_MAX_W,
            window_state::INPUT_ONLY_H,
        )
    } else {
        let (nw, nh) = saved
            .size
            .unwrap_or((window_state::DANMAKU_MIN_W, window_state::DANMAKU_MIN_H));
        (
            nw,
            nh,
            window_state::DANMAKU_MIN_W,
            window_state::DANMAKU_MIN_H,
            window_state::DANMAKU_MAX_W,
            window_state::DANMAKU_MAX_H,
        )
    };

    let title = danmaku_window_title(state, room_id);

    // 窗口壳与视频弹幕窗共用同一模板（无边框/透明/置顶/不进任务栏/后台节流开关）
    let builder =
        crate::window_shell::build_shell_window(app, DANMAKU_WINDOW_LABEL, WebviewUrl::App(path), &title)
            .map_err(|error| error.to_string())?
            .inner_size(w, h)
            .min_inner_size(min_w, min_h)
            .max_inner_size(max_w, max_h);
    // 先隐藏创建：位置在 build 后按保存值以物理坐标设置，再显示。
    // 若不显式定位，Windows 按级联规则摆放新窗口——每次重建都向右下
    // 偏移一点、累积触底后跳回初始位置（即「窗口位移」bug 的来源）。
    let window = builder
        .visible(false)
        .build()
        .map_err(|error| error.to_string())?;
    #[cfg(target_os = "windows")]
    crate::window_shell::install_borderless_frame(&window).map_err(|e| e.to_string())?;
    crate::brand_icon::apply_to_window(app, &window);

    if let Some((x, y)) = saved.position {
        if window_state::position_on_screen(&window, x, y) {
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        }
    }
    let _ = window.show();
    // 恢复几何后再开始监听拖动。
    crate::window_dock::attach(&window, app);
    // 小窗在 Windows 上是不可激活窗口（见 window_shell.rs），show() 不会再把它
    // 带到前台；创建流程本身就是用户要进入/恢复弹幕窗，显式聚焦保留原行为。
    let _ = window.set_focus();
    Ok(())
}

/// 查询弹幕窗口是否处于「仅输入框」紧凑模式
#[tauri::command]
pub fn get_danmaku_input_only(state: State<'_, AppState>) -> bool {
    state
        .danmaku_input_only
        .load(std::sync::atomic::Ordering::Relaxed)
}

/// 仅允许两个弹幕窗采样自己的客户区，不接受前端指定的屏幕坐标。
#[tauri::command]
pub async fn sample_background_grid(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Option<crate::screen_luminance::BackgroundGrid> {
    if !matches!(
        window.label(),
        DANMAKU_WINDOW_LABEL | crate::commands::video_window::LABEL
    ) || !app
        .state::<AppState>()
        .auto_theme_from_background
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        crate::screen_luminance::sample(window.hwnd().ok()?.0 as isize).await
    }
    #[cfg(not(target_os = "windows"))]
    None
}

/// 把目标窗口矩形（物理像素）钳制进其中心所在显示器的工作区，
/// 多屏热插拔/极端贴边场景的防御（借鉴 live-moyu）。找不到匹配显示器时原样返回。
/// 切换弹幕窗口「仅输入框」紧凑模式核心（设置命令与全局快捷键共用）：
/// 进入时先解除吸附（互斥；未吸附时为安全空操作），随后切换尺寸约束与窗口大小，
/// 广播事件通知前端切换渲染，并立即落盘模式与几何。
pub fn apply_input_only(
    app: &tauri::AppHandle,
    state: &AppState,
    enabled: bool,
) -> Result<bool, String> {
    let Some(window) = app.get_webview_window(DANMAKU_WINDOW_LABEL) else {
        return Err("弹幕窗口不存在".into());
    };
    if !enabled {
        // 面板展开时退出仅输入框：先收起面板（恢复高度约束），再走完整模式切换
        let _ = apply_input_only_emotes(app, state, false);
    }

    if enabled {
        crate::window_dock::dock_exit(DANMAKU_WINDOW_LABEL.to_string(), app.clone())?;
    }

    let logical = |v: f64| tauri::PixelUnit::Logical(tauri::LogicalUnit::new(v));
    // 切换前后均以底边为锚：紧凑栏落在完整窗口输入栏（底边）所在的视觉高度，
    // 恢复时完整窗口从紧凑栏位置向上生长。位置为物理像素，目标高度按 DPI 换算后同单位运算。
    let scale = window.scale_factor().unwrap_or(1.0);
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let outer = window.outer_size().map_err(|e| e.to_string())?;
    let (size, constraints) = if enabled {
        // 宽度沿用完整窗口当前宽并夹紧到紧凑范围；高度锁定为输入栏一行
        let current_w = outer.width as f64 / scale;
        let width = current_w
            .clamp(window_state::INPUT_ONLY_MIN_W, window_state::INPUT_ONLY_MAX_W);
        (
            tauri::LogicalSize::new(width, window_state::INPUT_ONLY_H),
            tauri::WindowSizeConstraints {
                min_width: Some(logical(window_state::INPUT_ONLY_MIN_W)),
                min_height: Some(logical(window_state::INPUT_ONLY_H)),
                max_width: Some(logical(window_state::INPUT_ONLY_MAX_W)),
                max_height: Some(logical(window_state::INPUT_ONLY_H)),
            },
        )
    } else {
        // 恢复完整模式：回到上次保存的常规几何（无保存值用默认）
        let saved = window_state::load_geometry(&app, DANMAKU_WINDOW_LABEL);
        let (w, h) = saved
            .size
            .unwrap_or((window_state::DANMAKU_MIN_W, window_state::DANMAKU_MIN_H));
        (
            tauri::LogicalSize::new(w, h),
            tauri::WindowSizeConstraints {
                min_width: Some(logical(window_state::DANMAKU_MIN_W)),
                min_height: Some(logical(window_state::DANMAKU_MIN_H)),
                max_width: Some(logical(window_state::DANMAKU_MAX_W)),
                max_height: Some(logical(window_state::DANMAKU_MAX_H)),
            },
        )
    };

    state
        .danmaku_input_only
        .store(enabled, std::sync::atomic::Ordering::Relaxed);
    // 先约束后调尺寸：避免旧 max_height 限制把目标尺寸再夹回去
    window
        .set_size_constraints(constraints)
        .map_err(|e| e.to_string())?;
    window.set_size(size).map_err(|e| e.to_string())?;
    // 底边锚定：目标顶边 = 原顶边 + 原高 - 目标高（物理像素），再钳制进显示器工作区
    let anchor_y = pos.y + outer.height as i32 - (size.height * scale).round() as i32;
    let w_px = (size.width * scale).round() as i32;
    let h_px = (size.height * scale).round() as i32;
    let (target_x, target_y) = crate::window_state::clamp_into_work_area(&window, pos.x, anchor_y, w_px, h_px);
    window
        .set_position(tauri::PhysicalPosition::new(target_x, target_y))
        .map_err(|e| e.to_string())?;

    {
        use tauri::Emitter;
        let _ = app.emit("danmaku-input-only", enabled);
    }
    // 隐身态下切换模式必须显形：紧凑栏几何变了，若仍处于隐身，
    // 用户看不到窗口已经变形（全局快捷键可在光标不在窗口上时触发）
    crate::window_stealth::force_reveal(app, DANMAKU_WINDOW_LABEL);
    // 模式与几何立即落盘，不等防抖
    window_state::save_now(&app, DANMAKU_WINDOW_LABEL);
    Ok(enabled)
}

/// 仅输入框模式临时展开/收起表情面板（借鉴 live-moyu 的"开面板=窗口变形"方案）：
/// 展开——记住紧凑栏几何、跳过持久化，窗口放宽高度约束后变形为面板尺寸（底边锚定+工作区钳制）；
/// 收起——回算面板期间的拖动位移，恢复紧凑栏原位并重新锁定高度。
pub fn apply_input_only_emotes(
    app: &tauri::AppHandle,
    state: &AppState,
    open: bool,
) -> Result<bool, String> {
    let Some(window) = app.get_webview_window(DANMAKU_WINDOW_LABEL) else {
        return Err("弹幕窗口不存在".into());
    };
    let logical = |v: f64| tauri::PixelUnit::Logical(tauri::LogicalUnit::new(v));
    let scale = window.scale_factor().unwrap_or(1.0);
    let ordering = std::sync::atomic::Ordering::Relaxed;

    if open {
        if !state.danmaku_input_only.load(ordering) {
            return Err("仅输入框模式下才能展开表情面板".into());
        }
        if state.danmaku_emote_panel.load(ordering) {
            return Ok(true);
        }
        let pos = window.outer_position().map_err(|e| e.to_string())?;
        let outer = window.outer_size().map_err(|e| e.to_string())?;
        *state
            .danmaku_emote_saved
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(crate::EmotePanelSaved {
            pos: (pos.x, pos.y),
            size: (outer.width as f64 / scale, outer.height as f64 / scale),
            open_pos: (pos.x, pos.y),
        });
        state.danmaku_emote_panel.store(true, ordering);

        // 放开高度锁定到面板约束，变形为面板尺寸
        window
            .set_size_constraints(tauri::WindowSizeConstraints {
                min_width: Some(logical(window_state::INPUT_ONLY_MIN_W)),
                min_height: Some(logical(window_state::INPUT_ONLY_H)),
                max_width: Some(logical(window_state::INPUT_ONLY_MAX_W)),
                max_height: Some(logical(window_state::INPUT_ONLY_EMOTE_H)),
            })
            .map_err(|e| e.to_string())?;
        window
            .set_size(tauri::LogicalSize::new(
                window_state::INPUT_ONLY_EMOTE_W,
                window_state::INPUT_ONLY_EMOTE_H,
            ))
            .map_err(|e| e.to_string())?;
        // 面板从输入栏位置向上展开：底边锚定 + 工作区钳制
        let anchor_y = pos.y + outer.height as i32
            - (window_state::INPUT_ONLY_EMOTE_H * scale).round() as i32;
        let w_px = (window_state::INPUT_ONLY_EMOTE_W * scale).round() as i32;
        let h_px = (window_state::INPUT_ONLY_EMOTE_H * scale).round() as i32;
        let (tx, ty) = crate::window_state::clamp_into_work_area(&window, pos.x, anchor_y, w_px, h_px);
        window
            .set_position(tauri::PhysicalPosition::new(tx, ty))
            .map_err(|e| e.to_string())?;
    } else {
        if !state.danmaku_emote_panel.load(ordering) {
            return Ok(false);
        }
        let saved = state
            .danmaku_emote_saved
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        state.danmaku_emote_panel.store(false, ordering);

        // 恢复紧凑栏的高度锁定约束
        window
            .set_size_constraints(tauri::WindowSizeConstraints {
                min_width: Some(logical(window_state::INPUT_ONLY_MIN_W)),
                min_height: Some(logical(window_state::INPUT_ONLY_H)),
                max_width: Some(logical(window_state::INPUT_ONLY_MAX_W)),
                max_height: Some(logical(window_state::INPUT_ONLY_H)),
            })
            .map_err(|e| e.to_string())?;
        if let Some(saved) = saved {
            // 回算面板期间的拖动位移，恢复到紧凑栏原位 + 位移
            let cur = window.outer_position().map_err(|e| e.to_string())?;
            let dx = cur.x - saved.open_pos.0;
            let dy = cur.y - saved.open_pos.1;
            window
                .set_size(tauri::LogicalSize::new(saved.size.0, window_state::INPUT_ONLY_H))
                .map_err(|e| e.to_string())?;
            let w_px = (saved.size.0 * scale).round() as i32;
            let h_px = (window_state::INPUT_ONLY_H * scale).round() as i32;
            let (tx, ty) = crate::window_state::clamp_into_work_area(&window, saved.pos.0 + dx, saved.pos.1 + dy, w_px, h_px);
            window
                .set_position(tauri::PhysicalPosition::new(tx, ty))
                .map_err(|e| e.to_string())?;
        }
        window_state::save_now(app, DANMAKU_WINDOW_LABEL);
    }

    {
        use tauri::Emitter;
        let _ = app.emit("danmaku-input-only-emotes", open);
    }
    Ok(open)
}

#[tauri::command]
pub fn set_danmaku_input_only_emotes(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    open: bool,
) -> Result<bool, String> {
    apply_input_only_emotes(&app, state.inner(), open)
}

#[tauri::command]
pub fn set_danmaku_input_only(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    apply_input_only(&app, state.inner(), enabled)
}

#[tauri::command]
pub async fn open_danmaku_window(
    app: tauri::AppHandle,
    room_id: u64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut exit_target = state.danmaku_exit_target.lock().await;

    apply_room_switch_bookkeeping(&app, room_id, state.inner()).await?;

    // 通知主窗口让位：视频播放必须暂停，否则会与直播音轨同时出声。
    // 定向发往 main——两个 webview 共用同一份前端代码，广播会让弹幕窗也收到
    notify_main_window(&app, "danmaku-entered", room_id);

    if let Some(window) = app.get_webview_window(DANMAKU_WINDOW_LABEL) {
        // 常驻窗口已存在：更新标题后显示并聚焦（进入直播间的语义）
        let _ = window.set_title(&danmaku_window_title(state.inner(), room_id));
        let _ = window.set_maximizable(false);
        let _ = window.unminimize();
        let _ = window.show();
        // 隐身态下进入直播间必须显形，否则窗口不可见也不可点
        crate::window_stealth::force_reveal(&app, DANMAKU_WINDOW_LABEL);
        let _ = window.set_focus();
        // 显式进入直播间：窗口若已恢复在贴边位置，无需先拖动也应自动收起
        crate::window_dock::arm_on_enter(&app, DANMAKU_WINDOW_LABEL);
        *exit_target = DanmakuExitTarget::Main;
        hide_main_window(&app);
        return Ok(());
    }

    create_danmaku_window(&app, room_id, state.inner()).await?;
    crate::window_dock::arm_on_enter(&app, DANMAKU_WINDOW_LABEL);
    *exit_target = DanmakuExitTarget::Main;
    hide_main_window(&app);
    Ok(())
}

/// 控制弹幕窗音频播放（AI/MCP 用）。播放器状态在 webview 内，Rust 只发事件，
/// 弹幕窗的 global-shortcut-action 监听器执行真正的播放/停止——
/// 与全局快捷键转发共用同一条事件通道。
pub async fn set_live_audio_playback_inner(
    app: &tauri::AppHandle,
    play: bool,
) -> Result<(), String> {
    if app.get_webview_window(DANMAKU_WINDOW_LABEL).is_none() {
        return Err("弹幕窗口不存在（未进入直播间）".to_string());
    }
    app.emit_to(
        DANMAKU_WINDOW_LABEL,
        "global-shortcut-action",
        if play { "playAudio" } else { "stopAudio" },
    )
    .map_err(|e| format!("发送音频控制事件失败: {e}"))
}

/// 控制弹幕窗音频播放：true 播放、false 停止。
#[tauri::command]
pub async fn set_live_audio_playback(play: bool, app: tauri::AppHandle) -> Result<(), String> {
    set_live_audio_playback_inner(&app, play).await
}

/// 快速切换直播间：常驻弹幕窗口不销毁，仅在窗口内原地切换。
/// 保持窗口可见性：隐藏保持隐藏，可见保持可见且不抢焦点。
#[tauri::command]
pub async fn switch_room(
    app: tauri::AppHandle,
    room_id: u64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    switch_room_with_exit_target(&app, room_id, state.inner(), DanmakuExitTarget::Main).await
}

pub(crate) async fn switch_room_from_tray(app: &tauri::AppHandle, room_id: u64) -> Result<(), String> {
    let state = app.state::<AppState>();
    switch_room_with_exit_target(app, room_id, state.inner(), DanmakuExitTarget::Tray).await
}

async fn switch_room_with_exit_target(
    app: &tauri::AppHandle,
    room_id: u64,
    state: &AppState,
    new_window_target: DanmakuExitTarget,
) -> Result<(), String> {
    let mut exit_target = state.danmaku_exit_target.lock().await;

    apply_room_switch_bookkeeping(app, room_id, state).await?;

    // 与 open_danmaku_window 一致：进入弹幕窗口时通知主窗口暂停视频。
    notify_main_window(app, "danmaku-entered", room_id);

    if let Some(window) = app.get_webview_window(DANMAKU_WINDOW_LABEL) {
        let _ = window.set_title(&danmaku_window_title(state, room_id));
        // 从托盘/切换器选房时光标停在别处，隐身态下窗口可能不可见：
        // 显式唤出（窗口本身被隐藏时不处理，保持"隐藏保持隐藏"的语义）
        crate::window_stealth::force_reveal(app, DANMAKU_WINDOW_LABEL);
        // 显式选房进入：窗口若已在贴边位置，无需先拖动也应自动收起。
        // 窗口隐藏到托盘时保持"隐藏保持隐藏"，不布防，避免之后显示时被误收起。
        if window.is_visible().unwrap_or(false) {
            crate::window_dock::arm_on_enter(app, DANMAKU_WINDOW_LABEL);
        }
        // 可见性与焦点保持不变
        return Ok(());
    }

    create_danmaku_window(app, room_id, state).await?;
    crate::window_dock::arm_on_enter(app, DANMAKU_WINDOW_LABEL);
    *exit_target = new_window_target;
    hide_main_window(app);
    Ok(())
}

/// 进入直播间时隐藏主页面（弹幕与主页面互斥，无条件）
fn hide_main_window(app: &tauri::AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }
}

/// 定向通知主窗口（两个 webview 共用同一份前端代码，广播会被弹幕窗也收到，
/// 导致弹幕窗执行主窗口才该做的事）。事件名与载荷由调用方给定。
fn notify_main_window(app: &tauri::AppHandle, event: &str, room_id: u64) {
    use tauri::Emitter;
    let _ = app.emit_to("main", event, room_id);
}

/// 显示主页面，恢复窗口时沿用原有位置和焦点策略。
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        // 若主页面处于侧边吸附态，show 后恢复收缩几何以保持吸附
        crate::window_dock::restore_if_docked(&main, app);
        let _ = main.set_focus();
    }
}

#[tauri::command]
pub async fn exit_room(
    app: tauri::AppHandle,
    room_id: u64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    close_danmaku_with_exit_target(&app, state.inner()).await?;
    // 告知主窗口已离开直播间：视频保持暂停，由用户经底部播放条手动恢复
    notify_main_window(&app, "room-exited", room_id);
    Ok(())
}

async fn close_danmaku_with_exit_target(
    app: &tauri::AppHandle,
    state: &AppState,
) -> Result<(), String> {
    // 与开窗和切房共用同一把锁，避免关闭流程读取到其它窗口的返回目标。
    let exit_target = state.danmaku_exit_target.lock().await;
    let Some(window) = app.get_webview_window(DANMAKU_WINDOW_LABEL) else {
        return Ok(());
    };
    let return_to_main = matches!(*exit_target, DanmakuExitTarget::Main);
    if return_to_main {
        crate::window_shell::ensure_main_window(app).await?;
    }
    destroy_live_window(&window)?;
    select_audio_room(state, None).await?;
    crate::commands::stt::stop_stt_pipeline(state).await?;
    if return_to_main {
        show_main_window(app);
    }
    Ok(())
}

fn destroy_live_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    let state = window.state::<AppState>();
    if let Ok(mut singing) = state.singing_state.lock() {
        singing.reset_for_room(None);
    }
    window_state::save_now(window.app_handle(), DANMAKU_WINDOW_LABEL);
    window.destroy().map_err(|error| error.to_string())
}

pub(crate) async fn close_live_window_from_tray(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.danmaku_exit_target.lock().await;
    if let Some(window) = app.get_webview_window(DANMAKU_WINDOW_LABEL) {
        destroy_live_window(&window)?;
        select_audio_room(state.inner(), None).await?;
        crate::commands::websocket::disconnect_danmaku_stream(app.state()).await?;
        crate::commands::stt::stop_stt_pipeline(state.inner()).await?;
    }
    Ok(())
}

/// 首次显示弹幕窗口时，只自动进入确认开播的上次房间。
/// 没有保存任何房间、上次房间已移除或未开播时返回 false，由调用方回退打开主页面。
pub(crate) async fn open_startup_danmaku_window(
    app: &tauri::AppHandle,
    target: DanmakuExitTarget,
) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let rooms = room_store::load_rooms(state.inner()).unwrap_or_default();
    if rooms.is_empty() {
        return Ok(false);
    }

    let last_room = crate::selections_store::load_values(state.inner(), &["currentRoomId".to_string()])
        .ok()
        .and_then(|mut m| m.remove("currentRoomId"))
        .and_then(|v| v.as_u64());

    let room_id = match rooms.iter().find(|room| Some(room.room_id) == last_room) {
        Some(room) if is_live_on_startup(state.inner(), room).await => room.room_id,
        _ => return Ok(false),
    };

    let mut exit_target = state.danmaku_exit_target.lock().await;
    if tray::is_quitting(app) || app.get_webview_window(DANMAKU_WINDOW_LABEL).is_some() {
        return Ok(false);
    }
    select_audio_room(state.inner(), Some(room_id)).await?;
    create_danmaku_window(app, room_id, state.inner()).await?;
    *exit_target = target;
    hide_main_window(app);
    Ok(true)
}

async fn is_live_on_startup(state: &AppState, room: &Room) -> bool {
    use crate::bili::mock;
    use std::time::Duration;

    if room.room_id == mock::MOCK_ROOM_ID && mock::is_enabled() {
        return mock::state().lock().unwrap().live;
    }
    let Some(uid) = room.uid else { return false };
    let mut status = state.live_status.subscribe();
    // 短暂等待已在后台执行的首轮查询，避免网络不可用时挡住界面。
    tokio::time::timeout(Duration::from_millis(350), status.wait_for(Option::is_some))
        .await
        .ok()
        .and_then(Result::ok)
        .is_some_and(|snapshot| {
            snapshot.as_ref().and_then(|rooms| rooms.get(&uid)).is_some_and(|room| room.is_live)
        })
}

fn extract_number(input: &str, label: &str) -> Result<u64, String> {
    input
        .chars()
        .filter(|char| char.is_ascii_digit())
        .collect::<String>()
        .parse::<u64>()
        .map_err(|_| format!("无法从输入中解析{label}"))
}

fn extract_room_id(input: &str) -> Result<u64, String> {
    extract_number(input, "房间号")
}

/// 进入直播间上报（设置 receive.entryAction 开启时由弹幕窗前端在进入直播间时调用）。
/// 观看时长/粉丝团亲密度等统计以 B 站服务端收到该上报为准；失败不阻塞进入流程。
#[tauri::command]
pub async fn room_entry_action(
    state: State<'_, AppState>,
    room_id: u64,
) -> Result<(), String> {
    // 开关关闭时直接跳过（前端每次进入都调用，这里保持幂等）
    let enabled = settings_store::load_settings(state.inner())
        .map(|settings| settings.receive.entry_action)
        .unwrap_or(false);
    if !enabled {
        return Ok(());
    }

    // 虚拟直播间（房间号 0）不触碰真实接口
    if room_id == 0 {
        return Ok(());
    }

    let credential = state.credential.lock().await.clone();
    let api = build_api_client(credential, &state);
    match api.room_entry_action(room_id).await {
        Ok(_) => Ok(()),
        Err(error) => {
            log::warn!("进入直播间上报失败（房间 {room_id}）: {error}");
            Err(error)
        }
    }
}

/// /live-audio 只有一个上游槽位。房间号防止旧窗口请求，序号区分折返切房和重连。
#[derive(Default)]
pub(crate) struct LiveAudioSlot {
    room: Option<u64>,
    revision: u64,
}

impl LiveAudioSlot {
    fn select(&mut self, room: Option<u64>) -> bool {
        if self.room == room {
            return false;
        }
        self.room = room;
        self.invalidate();
        true
    }

    fn invalidate(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    fn begin(&mut self, room_id: u64) -> Result<u64, String> {
        if self.room != Some(room_id) {
            return Err("直播间已切换".into());
        }
        self.invalidate();
        Ok(self.revision)
    }

    async fn publish(
        &self,
        request: u64,
        proxy: &crate::proxy::stream_proxy::StreamProxyServer,
        url: String,
    ) -> Result<String, String> {
        if self.revision != request {
            return Err("音频请求已过期".into());
        }
        proxy.set_stream_url(url).await?;
        Ok(format!("{}?session={request}", proxy.proxy_url().await?))
    }
}

async fn select_audio_room(state: &AppState, room: Option<u64>) -> Result<bool, String> {
    let mut slot = state.live_audio.lock().await;
    if !slot.select(room) {
        return Ok(false);
    }
    state.stream_proxy.clear_stream_url().await?;
    Ok(true)
}

#[tauri::command]
pub async fn get_audio_stream_url(
    room_id: u64,
    state: State<'_, AppState>,
) -> Result<StreamInfo, String> {
    let request = {
        let mut slot = state.live_audio.lock().await;
        let request = slot.begin(room_id)?;
        state.stream_proxy.clear_stream_url().await?;
        request
    };
    let credential = state.credential.lock().await.clone();
    let api = build_api_client(credential, &state);

    let mut stream_info = api.get_room_play_info(room_id, true).await?;

    // 网络请求不持锁。验证与写入共用同一把锁，防止旧响应覆盖新流。
    let slot = state.live_audio.lock().await;
    stream_info.proxy_url = slot
        .publish(request, &state.stream_proxy, stream_info.stream_url.clone())
        .await?;

    Ok(stream_info)
}

#[tauri::command]
pub async fn clear_audio_stream(state: State<'_, AppState>) -> Result<(), String> {
    let mut slot = state.live_audio.lock().await;
    slot.invalidate();
    state.stream_proxy.clear_stream_url().await
}

#[tauri::command]
pub async fn get_rooms_live_status(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<std::collections::HashMap<u64, crate::models::room::LiveStatusInfo>, String> {
    let rooms = room_store::load_rooms(state.inner())?;
    let uids: Vec<u64> = rooms.iter().filter_map(|r| r.uid).collect();

    if uids.is_empty() {
        return Ok(std::collections::HashMap::new());
    }

    let credential = state.credential.lock().await.clone();
    let api = build_api_client(credential, &state);
    // 带上实时直播间标题：托盘菜单与快速切换 Popover 共用此结果
    let fresh = api.get_rooms_live_status(&uids).await?;
    if persist_live_snapshot(state.inner(), &fresh) {
        // 标题变了：两个窗口的房间列表与弹幕窗标题栏都要跟上
        use tauri::Emitter;
        let _ = app.emit("rooms-updated", ());
    }
    Ok(fresh)
}

/// 把批量状态结果里可持久化的部分写回 rooms：开播时间（"上次直播"）与实时标题。
/// 返回标题是否发生变化，供调用方决定要不要通知前端刷新列表。
fn persist_live_snapshot(
    state: &AppState,
    fresh: &std::collections::HashMap<u64, crate::models::room::LiveStatusInfo>,
) -> bool {
    let starts: std::collections::HashMap<u64, i64> = fresh
        .iter()
        .filter_map(|(uid, info)| info.live_start_time.map(|t| (*uid, t)))
        .collect();
    room_store::update_last_live_starts(state, &starts);

    let titles: std::collections::HashMap<u64, String> = fresh
        .iter()
        .map(|(uid, info)| (*uid, info.title.clone()))
        .collect();
    room_store::update_room_titles(state, &titles)
}

/// 拉取全部已保存房间的开播状态并写入 AppState 缓存，返回缓存是否发生变化。
/// 供托盘菜单构建使用（有缓存时仅显示开播中的房间）；拉取失败保留旧缓存。
pub(crate) async fn refresh_live_status_cache(app: &tauri::AppHandle) -> bool {
    let state = app.state::<AppState>();
    let rooms = room_store::load_rooms(state.inner()).unwrap_or_default();
    let uids: Vec<u64> = rooms.iter().filter_map(|r| r.uid).collect();
    if uids.is_empty() {
        return false;
    }

    let credential = state.credential.lock().await.clone();
    let api = build_api_client(credential, &state);
    let Ok(fresh) = api.get_rooms_live_status(&uids).await else {
        return false;
    };

    // 观察到新场次时回填上次开播时间、并用实时标题覆盖旧标题（未开播房间保留最近一场，供列表展示）
    let titles_changed = persist_live_snapshot(state.inner(), &fresh);

    let changed = state.live_status.send_if_modified(|cache| {
        if cache.as_ref() == Some(&fresh) {
            return false;
        }
        *cache = Some(fresh);
        true
    });
    changed || titles_changed
}

/// 获取收藏表情列表
#[tauri::command]
pub async fn get_favorite_emoticons(
    account_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<Emoticon>, String> {
    Ok(crate::emoticon_store::load_favorites(state.inner(), &account_id))
}

/// 添加收藏表情
#[tauri::command]
pub async fn add_favorite_emoticon(
    account_id: String,
    emoticon: Emoticon,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::emoticon_store::add_favorite(state.inner(), &account_id, &emoticon)
}

/// 移除收藏表情
#[tauri::command]
pub async fn remove_favorite_emoticon(
    account_id: String,
    emoticon_unique: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::emoticon_store::remove_favorite(state.inner(), &account_id, &emoticon_unique)
}

/// 更新收藏排序
#[tauri::command]
pub async fn update_favorite_order(
    account_id: String,
    emoticon_unique: String,
    sort_order: i32,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::emoticon_store::update_favorite_order(state.inner(), &account_id, &emoticon_unique, sort_order)
}

/// 虚拟直播间是否启用（环境变量 BILIDANMU_MOCK=1）
#[tauri::command]
pub fn is_mock_enabled() -> bool {
    crate::bili::mock::is_enabled()
}

#[cfg(test)]
mod audio_tests {
    use super::LiveAudioSlot;
    use crate::proxy::stream_proxy::StreamProxyServer;

    #[tokio::test]
    async fn only_latest_room_can_publish_even_after_switching_back() {
        let proxy = StreamProxyServer::new(reqwest::Client::new());
        let mut slot = LiveAudioSlot::default();
        slot.select(Some(1));
        let first = slot.begin(1).unwrap();
        slot.select(Some(2));
        let second = slot.begin(2).unwrap();
        assert!(slot.begin(1).is_err());
        let url = slot.publish(second, &proxy, "room2".into()).await.unwrap();
        assert!(slot.publish(first, &proxy, "late".into()).await.is_err());

        slot.select(Some(1));
        let latest = slot.begin(1).unwrap();
        assert!(!slot.select(Some(1)));
        let new_url = slot.publish(latest, &proxy, "room1".into()).await.unwrap();
        assert_ne!(url, new_url);
        for old in [first, second] {
            assert!(slot.publish(old, &proxy, "late".into()).await.is_err());
        }
    }

    #[tokio::test]
    async fn reconnect_stop_and_exit_invalidate_pending_audio() {
        let proxy = StreamProxyServer::new(reqwest::Client::new());
        let mut slot = LiveAudioSlot::default();
        slot.select(Some(1));
        let first = slot.begin(1).unwrap();
        let retry = slot.begin(1).unwrap();
        assert!(slot.publish(first, &proxy, "late".into()).await.is_err());
        slot.invalidate();
        assert!(slot.publish(retry, &proxy, "stopped".into()).await.is_err());
        let last = slot.begin(1).unwrap();
        slot.select(None);
        assert!(slot.publish(last, &proxy, "closed".into()).await.is_err());
        assert!(slot.begin(1).is_err());
    }
}
