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
            let room = api.get_room_info(room_id).await?;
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
    let room = api.get_room_info(room_id).await?;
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
    let room_info = api.get_room_info(room_id).await?;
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
    let force = force.unwrap_or(false);
    // 使用传入的 account_id，或从发送凭据获取，或 fallback 到主凭据
    let account_id = account_id
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let sending = state.sending_credential.try_lock().ok()?;
            sending.as_ref().and_then(|c| c.dede_user_id.clone())
        })
        .or_else(|| {
            let cred = state.credential.try_lock().ok()?;
            cred.as_ref().and_then(|c| c.dede_user_id.clone())
        })
        .unwrap_or_default();

    // 优先使用缓存（除非强制刷新）
    if !force {
        let cached = crate::emoticon_store::load_room_packages(state.inner(), room_id, &account_id);
        if !cached.is_empty() {
            let mut sorted = cached;
            sorted.sort_by_key(|pkg| emoticon_sort_priority(pkg.pkg_type));
            return Ok(sorted);
        }
    }

    // 缓存为空或强制刷新，从 API 拉取
    let credential = get_sending_credential(state.inner()).await;
    let api = build_api_client(credential, &state);
    let fresh_packages = api.get_emoticons(room_id).await?;

    // 清理旧的非房间专属映射（保留 pkg_type 2/3）
    crate::emoticon_store::clear_non_room_specific_mappings(state.inner(), room_id, &account_id);

    // 批量缓存所有包（单次事务）
    crate::emoticon_store::save_packages(state.inner(), &fresh_packages)?;
    let mut result = fresh_packages;

    // 更新房间-包映射
    crate::emoticon_store::save_room_packages(state.inner(), room_id, &account_id, &result)?;

    // 按类型排序：系统表情/emoji → UP主大表情/房间通用 → 装扮表情
    result.sort_by_key(|pkg| emoticon_sort_priority(pkg.pkg_type));
    Ok(result)
}

/// 表情包排序优先级（数字越小越靠前）
fn emoticon_sort_priority(pkg_type: Option<u64>) -> u8 {
    match pkg_type {
        Some(0) | Some(1) => 0,  // 系统表情、emoji
        Some(2) | Some(3) => 1,  // 房间专属、UP主大表情
        _ => 2,                   // 装扮表情及其他
    }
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
    if route == "/danmaku" {
        let messages = crate::settings_store::load_locale(state.inner()).messages();
        window.set_title(messages.danmaku_window)?;
    } else if let Some(room_id) = route.strip_prefix("/danmaku/").and_then(|id| id.parse().ok()) {
        window.set_title(&danmaku_window_title(state.inner(), room_id))?;
    }
    Ok(())
}

/// 切换当前房间并做全部联动：保存选择、刷新托盘、通知前端原地切路由。
fn apply_room_switch_bookkeeping(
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
        let _ = tray::refresh_tray(app);
    }

    // 从选房页进入上次保存的房间时，选择值虽然未变，弹幕窗口仍需切换路由。
    let _ = app.emit("room-switched", room_id);
    Ok(())
}

/// 创建常驻弹幕窗口。`room_id` 为 None 时打开「未选择直播间」默认引导页（/danmaku）。
async fn create_danmaku_window(
    app: &tauri::AppHandle,
    room_id: Option<u64>,
    state: &AppState,
) -> Result<(), String> {
    let path = room_id
        .map(|id| format!("/danmaku/{id}"))
        .unwrap_or_else(|| "/danmaku".to_string())
        .parse()
        .map_err(|error| format!("解析弹幕窗口路由失败: {error}"))?;

    // 恢复上次几何：尺寸为逻辑像素；位置为物理像素（坐标失效时回退系统默认定位）
    // 仅输入框模式按紧凑尺寸与约束创建（高度锁定），其余按常态。
    // 无房间默认页强制完整模式：引导页是选择直播间的取景器，紧凑栏放不下；
    // 恢复直播间路径不受影响（保留用户的紧凑模式偏好）
    let saved = window_state::load_geometry(app, DANMAKU_WINDOW_LABEL);
    let input_only = room_id.is_some() && saved.input_only;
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

    let title = room_id
        .map(|id| danmaku_window_title(state, id))
        .unwrap_or_else(|| crate::settings_store::load_locale(state).messages().danmaku_window.into());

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

/// 采样弹幕窗口「背后」的屏幕亮度，返回 0.0~1.0 的平均亮度。
///
/// 采样窗口四周紧邻的几条带（上下左右各一条，避开窗口自身覆盖区），
/// 这样采到的就是真正的桌面/其它程序，而不是弹幕窗自己。
/// 未开启该功能、窗口不可见或采样失败返回 None（前端保持当前主题）。
#[tauri::command]
pub async fn sample_background_luminance(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Option<f32> {
    // 使用 Tauri 注入的调用窗口，直播与视频弹幕窗分别采样各自所在位置。
    // GDI 截屏是同步阻塞调用（约 7ms）：放到阻塞线程池，避免占住 IPC/异步运行时，
    // 否则高频采样会拖慢其它命令响应，整体手感反而更迟钝
    tauri::async_runtime::spawn_blocking(move || sample_background_luminance_sync(&app, &window))
        .await
        .ok()
        .flatten()
}

fn sample_background_luminance_sync(
    app: &tauri::AppHandle,
    window: &tauri::WebviewWindow,
) -> Option<f32> {
    use tauri::Manager;

    // 关闭时直接返回。用内存镜像而非读库：该方法约 120ms 调一次，
    // 每次 SQLite 查询的开销远大于截屏本身，是此前"响应慢"的主因
    let state = app.state::<AppState>();
    if !state
        .auto_theme_from_background
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        return None;
    }

    if !window.is_visible().unwrap_or(false) {
        return None;
    }
    let pos = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    let monitor = window.current_monitor().ok().flatten()?;
    let work = monitor.position();
    let work_size = monitor.size();

    // 采样窗口四周各一条带（宽度为窗口较短边的 10%，最少 24px），避开窗口本身
    let band = ((size.width.min(size.height) / 10) as i32).max(24);
    let (wx, wy) = (pos.x, pos.y);
    let (ww, wh) = (size.width as i32, size.height as i32);

    // 各条带裁进显示器工作区，避免采到屏幕外（那里是黑的，会误导判定）
    let clamp_rect = |x: i32, y: i32, w: i32, h: i32| -> Option<(i32, i32, i32, i32)> {
        let x0 = x.max(work.x);
        let y0 = y.max(work.y);
        let x1 = (x + w).min(work.x + work_size.width as i32);
        let y1 = (y + h).min(work.y + work_size.height as i32);
        if x1 - x0 < 8 || y1 - y0 < 8 {
            return None;
        }
        Some((x0, y0, x1 - x0, y1 - y0))
    };

    // 一次性截取窗口外扩 band 的大矩形，再从像素里跳过窗口自身覆盖区。
    // 之前分四次截四条带：GDI 上下文创建是主要开销（与区域大小几乎无关），
    // 四次约 4 倍耗时，直接拖慢了响应。
    let outer = clamp_rect(wx - band, wy - band, ww + band * 2, wh + band * 2)?;
    let pixels = crate::screen_luminance::grab_region(outer.0, outer.1, outer.2, outer.3)?;

    // 窗口自身在大矩形内的相对位置（用于跳过）
    let inner_x = wx - outer.0;
    let inner_y = wy - outer.1;

    let average = crate::screen_luminance::average_luminance_excluding(
        &pixels,
        outer.2,
        outer.3,
        inner_x,
        inner_y,
        ww,
        wh,
    )?;

    // 极端值视为采样不可靠（锁屏、显示器休眠、远程桌面未连接等会全黑/全白），
    // 返回 None 让前端保持当前主题，避免误判成深色/浅色
    if !(0.02..=0.98).contains(&average) {
        return None;
    }
    Some(average)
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

    apply_room_switch_bookkeeping(&app, room_id, state.inner())?;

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

    create_danmaku_window(&app, Some(room_id), state.inner()).await?;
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

    apply_room_switch_bookkeeping(app, room_id, state)?;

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

    create_danmaku_window(app, Some(room_id), state).await?;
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
    close_danmaku_with_exit_target(&app, state.inner(), false).await?;
    // 告知主窗口已离开直播间：视频保持暂停，由用户经底部播放条手动恢复
    notify_main_window(&app, "room-exited", room_id);
    Ok(())
}

/// 打开「未选择直播间」的弹幕窗口默认页（/danmaku）。
/// 启动即弹幕窗模式与设置切换等入口共用：窗口已存在则仅显示，不重复创建。
#[tauri::command]
pub async fn open_danmaku_home(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut exit_target = state.danmaku_exit_target.lock().await;

    if let Some(window) = app.get_webview_window(DANMAKU_WINDOW_LABEL) {
        // 常驻窗口已存在（可能正在某个直播间里）：仅显示，不打断当前内容
        let _ = window.unminimize();
        let _ = window.show();
        crate::window_stealth::force_reveal(&app, DANMAKU_WINDOW_LABEL);
        let _ = window.set_focus();
        *exit_target = DanmakuExitTarget::Main;
        hide_main_window(&app);
        return Ok(());
    }

    create_danmaku_window(&app, None, state.inner()).await?;
    *exit_target = DanmakuExitTarget::Main;
    hide_main_window(&app);
    Ok(())
}

/// 从弹幕窗口默认页点击「返回主页面」。
/// 与 exit_room 不同：无直播间语义，不动 currentRoomId（下次启动仍可恢复）。
#[tauri::command]
pub async fn close_danmaku_window(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    close_danmaku_with_exit_target(&app, state.inner(), true).await
}

async fn close_danmaku_with_exit_target(
    app: &tauri::AppHandle,
    state: &AppState,
    return_to_main: bool,
) -> Result<(), String> {
    // 与开窗和切房共用同一把锁，避免关闭流程读取到其它窗口的返回目标。
    let exit_target = state.danmaku_exit_target.lock().await;
    let Some(window) = app.get_webview_window(DANMAKU_WINDOW_LABEL) else {
        return Ok(());
    };
    let return_to_main = return_to_main || matches!(*exit_target, DanmakuExitTarget::Main);
    if return_to_main {
        crate::window_shell::ensure_main_window(app).await?;
    }
    destroy_live_window(&window)?;
    if return_to_main {
        show_main_window(app);
    }
    Ok(())
}

fn destroy_live_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    window_state::save_now(window.app_handle(), DANMAKU_WINDOW_LABEL);
    window.destroy().map_err(|error| error.to_string())
}

pub(crate) async fn close_live_window_from_tray(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.danmaku_exit_target.lock().await;
    if let Some(window) = app.get_webview_window(DANMAKU_WINDOW_LABEL) {
        destroy_live_window(&window)?;
        crate::commands::websocket::disconnect_danmaku_stream(app.state()).await?;
        crate::commands::stt::stop_stt_pipeline(state.inner()).await?;
    }
    Ok(())
}

/// 首次显示弹幕窗口时，只自动进入确认开播的上次房间。
/// 没有可恢复的房间时显示选房页，没有保存任何房间时由调用方打开主页面。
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
        Some(room) if is_live_on_startup(state.inner(), room).await => Some(room.room_id),
        _ => None,
    };

    let mut exit_target = state.danmaku_exit_target.lock().await;
    if tray::is_quitting(app) || app.get_webview_window(DANMAKU_WINDOW_LABEL).is_some() {
        return Ok(false);
    }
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

#[tauri::command]
pub async fn get_audio_stream_url(
    room_id: u64,
    state: State<'_, AppState>,
) -> Result<StreamInfo, String> {
    let credential = state.credential.lock().await.clone();
    let api = build_api_client(credential, &state);

    let mut stream_info = api.get_room_play_info(room_id, true).await?;

    // 将流 URL 注册到本地代理服务器
    state
        .stream_proxy
        .set_stream_url(stream_info.stream_url.clone())
        .await?;

    // 填充代理 URL
    stream_info.proxy_url = state.stream_proxy.proxy_url().await?;

    Ok(stream_info)
}

#[tauri::command]
pub async fn clear_audio_stream(state: State<'_, AppState>) -> Result<(), String> {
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
