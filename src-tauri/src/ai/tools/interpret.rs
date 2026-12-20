//! AI 解读工具：聚合片段读取、解读写回 AI 页、提示词（全局 / UP 主）读写。

use super::{args, current_room_id};
use crate::ai::feed::{self, FeedOptions};
use crate::ai::insights;
use crate::ai::prompts;
use crate::ai::spec::ToolError;
use crate::AppState;
use serde_json::{json, Value};
use tauri::Emitter;

fn with_db<T>(
    state: &AppState,
    action: impl FnOnce(&rusqlite::Connection) -> Result<T, String>,
) -> Result<T, ToolError> {
    let guard = state
        .db
        .lock()
        .map_err(|_| ToolError::failed("数据库锁获取失败"))?;
    let connection = guard
        .as_ref()
        .ok_or_else(|| ToolError::failed("数据库尚未初始化"))?;
    action(connection).map_err(ToolError::failed)
}

/// 读取当前直播间的聚合片段（默认最近 60 秒；默认不带字幕）。
pub async fn feed_get(
    _app: &tauri::AppHandle,
    state: &AppState,
    raw: &Value,
) -> Result<Value, ToolError> {
    if super::current_room_id(state).is_none() {
        return Err(ToolError::not_in_room());
    }
    let window_seconds = args::capped(raw, "windowSeconds", 60, 5, 600);
    let include_transcript = args::bool_or(raw, "includeTranscript", false);
    let result = feed::build_feed(
        state,
        &FeedOptions {
            window_seconds,
            include_transcript,
        },
    )
    .map_err(ToolError::failed)?;

    let mut value = result.value;
    value["hint"] = json!("用 live insight_push 把解读写回 AI 页；提示词在 prompts 字段");
    Ok(value)
}

/// 写入一条解读，推送到弹幕窗 AI 标签页。
pub async fn insight_push(
    app: &tauri::AppHandle,
    state: &AppState,
    raw: &Value,
) -> Result<Value, ToolError> {
    let text = args::string(raw, "text")?;
    let text = text.trim();
    if text.is_empty() {
        return Err(ToolError::invalid_args("text 不能为空"));
    }
    let kind = insights::normalize_kind(args::opt_string(raw, "kind").as_deref());
    let room_id = match args::opt_u64(raw, "roomId") {
        Some(room_id) => room_id,
        None => current_room_id(state).ok_or_else(ToolError::not_in_room)?,
    };
    let insight = insights::push_and_emit(app, state, room_id, &kind, text, "mcp", None);
    Ok(json!({ "saved": true, "insight": insight }))
}

/// 读取某个范围（global / room）的提示词。
pub async fn prompt_get(
    _app: &tauri::AppHandle,
    state: &AppState,
    raw: &Value,
) -> Result<Value, ToolError> {
    let scope = args::string(raw, "scope")?;
    let room_id = args::opt_u64(raw, "roomId").unwrap_or(0);
    let (scope, room_id) =
        prompts::normalize_scope(&scope, room_id).map_err(ToolError::invalid_args)?;
    let entry = with_db(state, |connection| {
        prompts::get(connection, &scope, room_id)
    })?;
    Ok(match entry {
        Some(entry) => json!({
            "found": true,
            "scope": entry.scope,
            "roomId": entry.room_id,
            "content": entry.content,
            "chars": entry.chars,
            "updatedAt": entry.updated_at,
        }),
        None => json!({
            "found": false,
            "scope": scope,
            "roomId": room_id,
            "content": "",
            "chars": 0,
            "updatedAt": 0,
        }),
    })
}

/// 覆盖写入某个范围的提示词；空内容表示清空。
pub async fn prompt_set(
    app: &tauri::AppHandle,
    state: &AppState,
    raw: &Value,
) -> Result<Value, ToolError> {
    let scope = args::string(raw, "scope")?;
    let room_id = args::opt_u64(raw, "roomId").unwrap_or(0);
    let content = args::string(raw, "content")?;
    let (scope, room_id) =
        prompts::normalize_scope(&scope, room_id).map_err(ToolError::invalid_args)?;
    let chars = content.trim().chars().count();
    if chars > prompts::MAX_PROMPT_CHARS {
        return Err(ToolError::invalid_args(format!(
            "提示词 {chars} 字，超过上限 {}",
            prompts::MAX_PROMPT_CHARS
        )));
    }
    let entry = with_db(state, |connection| {
        prompts::set(connection, &scope, room_id, &content)
    })?;
    let _ = app.emit(
        "ai-prompt-changed",
        json!({
            "scope": entry.scope,
            "roomId": entry.room_id,
            "updatedAt": entry.updated_at,
        }),
    );
    Ok(json!({
        "saved": true,
        "scope": entry.scope,
        "roomId": entry.room_id,
        "chars": entry.chars,
        "updatedAt": entry.updated_at,
        "cleared": entry.content.is_empty(),
    }))
}

/// 列出全部提示词。
pub async fn prompt_list(
    _app: &tauri::AppHandle,
    state: &AppState,
    _raw: &Value,
) -> Result<Value, ToolError> {
    let entries = with_db(state, prompts::list)?;
    Ok(json!({ "count": entries.len(), "prompts": entries }))
}
