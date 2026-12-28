//! AI 层对前端的命令：权限模式、MCP 开关、token 管理、确认应答。
//!
//! 这些命令只服务 AIPage 的管理界面；外部 AI 客户端走的是 MCP HTTP 通道，
//! 最终进 [`crate::ai::dispatch::call_tool`]。工具清单与调用记录不再走前端，
//! 记在 AI 专用日志里（见 [`crate::ai::audit`]）。

use crate::AppState;
use tauri::{Manager, State};

/// 读取权限模式
#[tauri::command]
pub async fn ai_get_permission_mode(state: State<'_, AppState>) -> Result<String, String> {
    Ok(crate::ai::policy::load_mode(state.inner()).as_str().to_string())
}

/// 切换权限模式
#[tauri::command]
pub async fn ai_set_permission_mode(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
    mode: String,
) -> Result<(), String> {
    let parsed = crate::ai::policy::PermissionMode::parse(&mode);
    crate::ai::policy::save_mode(state.inner(), parsed)?;

    // 让界面上的按钮状态跟着变（设置被其它入口改动时也一致）
    use tauri::Emitter;
    let _ = app.emit("ai-permission-changed", parsed.as_str());
    Ok(())
}

/// 长会话保底时长（分钟，0 = 不限）
#[tauri::command]
pub async fn ai_get_watch_max_minutes(state: State<'_, AppState>) -> Result<u64, String> {
    Ok(crate::ai::policy::load_watch_max_minutes(state.inner()))
}

#[tauri::command]
pub async fn ai_set_watch_max_minutes(
    state: State<'_, AppState>,
    minutes: u64,
) -> Result<(), String> {
    // 界面上只提供固定档位，这里再兜一次底，避免异常值写库
    let clamped = minutes.min(24 * 60);
    crate::ai::policy::save_watch_max_minutes(state.inner(), clamped)
}

/// 读取某个范围的记忆（AI 接入页编辑用）
#[tauri::command]
pub async fn ai_memory_get(
    state: State<'_, AppState>,
    scope: String,
    room_id: Option<u64>,
) -> Result<Option<crate::ai::memory::MemoryEntry>, String> {
    let guard = state
        .db
        .lock()
        .map_err(|_| "数据库锁获取失败".to_string())?;
    let connection = guard.as_ref().ok_or("数据库尚未初始化")?;
    crate::ai::memory::get(connection, &scope, room_id.unwrap_or(0))
}

/// 覆盖写入记忆
#[tauri::command]
pub async fn ai_memory_set(
    state: State<'_, AppState>,
    scope: String,
    room_id: Option<u64>,
    content: String,
) -> Result<crate::ai::memory::MemoryEntry, String> {
    let guard = state
        .db
        .lock()
        .map_err(|_| "数据库锁获取失败".to_string())?;
    let connection = guard.as_ref().ok_or("数据库尚未初始化")?;
    crate::ai::memory::set(connection, &scope, room_id.unwrap_or(0), &content)
}

/// 删除记忆
#[tauri::command]
pub async fn ai_memory_delete(
    state: State<'_, AppState>,
    scope: String,
    room_id: Option<u64>,
) -> Result<bool, String> {
    let guard = state
        .db
        .lock()
        .map_err(|_| "数据库锁获取失败".to_string())?;
    let connection = guard.as_ref().ok_or("数据库尚未初始化")?;
    crate::ai::memory::delete(connection, &scope, room_id.unwrap_or(0))
}

/// 前端回传实时抓帧结果（隐藏 video 解码出的 JPEG）。
///
/// 校验失败也会以错误结果唤醒工具层，避免等待方只能等到超时。
#[tauri::command]
pub async fn ai_submit_live_frame(
    state: State<'_, AppState>,
    request_id: String,
    image_base64: String,
    width: u32,
    height: u32,
) -> Result<bool, String> {
    let outcome = crate::ai::frame::validate_captured_frame(&image_base64, width, height);
    let mut registry = state
        .ai_frame_requests
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    Ok(registry.resolve(&request_id, outcome))
}

/// 前端抓帧失败（mpegts 错误/超时/窗口不可用），唤醒工具层走关键帧回退。
#[tauri::command]
pub async fn ai_live_frame_failed(
    state: State<'_, AppState>,
    request_id: String,
    error: String,
) -> Result<bool, String> {
    let message = if error.trim().is_empty() {
        "前端抓帧失败（未提供原因）".to_string()
    } else {
        error.chars().take(500).collect()
    };
    let mut registry = state
        .ai_frame_requests
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    Ok(registry.resolve(&request_id, Err(message)))
}

/// 用户对确认请求的应答
#[tauri::command]
pub async fn ai_confirm_response(
    state: State<'_, AppState>,
    id: String,
    approved: bool,
) -> Result<bool, String> {
    let mut registry = state
        .ai_pending_confirm
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    Ok(registry.resolve(&id, approved))
}

/// MCP 服务状态（地址、端口、是否运行）
#[tauri::command]
pub async fn ai_mcp_status(app: tauri::AppHandle) -> Result<crate::mcp::McpStatus, String> {
    Ok(crate::mcp::server::status(&app))
}

/// 启动 MCP 服务
#[tauri::command]
pub async fn ai_mcp_start(app: tauri::AppHandle) -> Result<crate::mcp::McpStatus, String> {
    let status = crate::mcp::server::spawn_server(app.clone()).await?;
    crate::ai::policy::save_mcp_enabled(&app.state::<AppState>(), true)?;
    Ok(status)
}

/// 停止 MCP 服务（只置标志位，端口由进程退出时释放）
#[tauri::command]
pub async fn ai_mcp_stop(app: tauri::AppHandle) -> Result<crate::mcp::McpStatus, String> {
    let state = app.state::<AppState>();
    crate::ai::policy::save_mcp_enabled(state.inner(), false)?;
    Ok(crate::mcp::server::status(&app))
}

/// 读取 MCP token（仅本地界面使用；AIPage 提供复制按钮）
#[tauri::command]
pub async fn ai_mcp_token(app: tauri::AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    crate::mcp::token::ensure_token(state.inner())
}

/// 重新生成 token，旧 token 立即失效
#[tauri::command]
pub async fn ai_mcp_regenerate_token(app: tauri::AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    crate::mcp::token::regenerate(state.inner())
}

/// AI Tab 解读列表（最新在前）
#[tauri::command]
pub async fn ai_insights_list(
    state: State<'_, AppState>,
    room_id: u64,
) -> Result<Vec<crate::ai::insights::AiInsight>, String> {
    let store = state
        .ai_insights
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    Ok(store.list(room_id))
}

/// 清空某个直播间的解读记录
#[tauri::command]
pub async fn ai_insights_clear(state: State<'_, AppState>, room_id: u64) -> Result<(), String> {
    let mut store = state
        .ai_insights
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    store.clear(room_id);
    Ok(())
}

/// 弹幕窗口主动提问，直接返回回答，独立于自动解读调度。
#[tauri::command]
pub async fn ai_ask(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    room_id: u64,
    question: String,
    history: Vec<crate::ai::internal::question::Turn>,
) -> Result<String, String> {
    crate::ai::internal::question::ask(&app, state.inner(), room_id, &question, &history).await
}

/// 内置解读配置（含 API Key；仅本地界面读取）
#[tauri::command]
pub async fn ai_internal_config_get(
    state: State<'_, AppState>,
) -> Result<crate::ai::internal::InternalAiConfig, String> {
    Ok(crate::ai::internal::load_config(state.inner()))
}

/// 保存内置解读配置，返回规整后的配置
#[tauri::command]
pub async fn ai_internal_config_set(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    config: crate::ai::internal::InternalAiConfig,
) -> Result<crate::ai::internal::InternalAiConfig, String> {
    let saved = crate::ai::internal::save_config(state.inner(), config)?;
    use tauri::Emitter;
    let _ = app.emit("ai-internal-availability", &crate::ai::internal::availability(&saved));
    Ok(saved)
}

/// 内置解读运行状态
#[tauri::command]
pub async fn ai_internal_status(
    state: State<'_, AppState>,
) -> Result<crate::ai::internal::InternalAiStatus, String> {
    Ok(crate::ai::internal::status(state.inner()))
}

/// 内置解读默认引导语（前端编辑器重置用）
#[tauri::command]
pub async fn ai_internal_default_prompt() -> Result<String, String> {
    Ok(crate::ai::internal::default_system_prompt().to_string())
}

/// 测试内置 AI 接口连接（使用传入的当前配置，不保存配置）
#[tauri::command]
pub async fn ai_internal_test(
    state: State<'_, AppState>,
    config: crate::ai::internal::InternalAiConfig,
) -> Result<crate::ai::internal::InternalAiTestResult, String> {
    crate::ai::internal::test_config(state.inner(), config).await
}

/// 当前已保存配置的内置 AI 是否可用（弹幕页 AI 面板用）
#[tauri::command]
pub async fn ai_internal_availability(
    state: State<'_, AppState>,
) -> Result<crate::ai::internal::InternalAiAvailability, String> {
    let config = crate::ai::internal::load_config(state.inner());
    Ok(crate::ai::internal::availability(&config))
}

/// 用当前表单配置拉取模型列表（不保存配置）
#[tauri::command]
pub async fn ai_internal_models(
    state: State<'_, AppState>,
    config: crate::ai::internal::InternalAiConfig,
) -> Result<Vec<String>, String> {
    crate::ai::internal::fetch_models(state.inner(), config).await
}
