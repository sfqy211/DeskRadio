//! AI 解读工具：聚合片段读取、解读写回 AI 页、提示词（全局 / UP 主）读写。

use super::{args, current_room_id};
use crate::ai::feed::{self, FeedOptions};
use crate::ai::insights;
use crate::ai::spec::{ToolError, ToolOutput};
use crate::AppState;
use serde_json::{json, Value};

/// 读取当前直播间的聚合片段（默认最近 60 秒；默认不带字幕）。
///
/// `includeFrame=true` 时附带当前直播画面帧（JPEG 图片）；抓帧失败不阻断解读，
/// 回退为纯文本结果并在 `frame` 字段说明失败原因。
pub async fn feed_get(
    app: &tauri::AppHandle,
    state: &AppState,
    raw: &Value,
) -> Result<ToolOutput, ToolError> {
    if super::current_room_id(state).is_none() {
        return Err(ToolError::not_in_room());
    }
    let window_seconds = args::capped(raw, "windowSeconds", 60, 5, 600);
    let include_transcript = args::bool_or(raw, "includeTranscript", false);
    let include_frame = args::bool_or(raw, "includeFrame", false);
    let frame_max_width = args::capped(raw, "frameMaxWidth", 1280, 320, 1920) as u32;
    let fallback_to_keyframe = args::bool_or(raw, "fallbackToKeyframe", true);
    let result = feed::build_feed(
        state,
        &FeedOptions {
            window_seconds,
            include_transcript,
        },
    )
    .map_err(ToolError::failed)?;

    let mut value = result.value;
    const HINT: &str = "用 live insight_push 把解读写回 AI 页；memory 字段是全局/主播的提示词与记忆（提示词与记忆是同一份），可用 memory set/append 基于稳定证据更新，并修订已过时的内容";

    if !include_frame {
        value["hint"] = json!(HINT);
        return Ok(ToolOutput::data(value));
    }

    match super::live::capture_current_frame(
        app,
        state,
        None,
        frame_max_width,
        fallback_to_keyframe,
    )
    .await
    {
        Ok(capture) => {
            value["frame"] = capture.metadata();
            value["hint"] = json!(format!(
                "{HINT}；本次结果已附带当前直播画面帧，作为 JPEG 图片随工具结果返回"
            ));
            Ok(ToolOutput::with_image(value, capture.tool_image()))
        }
        Err(error) => {
            value["frame"] = json!({
                "requested": true,
                "available": false,
                "error": error.message,
            });
            value["hint"] = json!(format!(
                "{HINT}；请求的画面帧抓取失败，本次仅返回纯文本输入（原因见 frame.error）"
            ));
            Ok(ToolOutput::data(value))
        }
    }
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
