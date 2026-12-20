//! 内置 OpenAI 兼容解读（Mode B）。
//!
//! 后台定时读取当前直播间增量弹幕/字幕，经配置的 OpenAI 兼容接口生成实时解读，
//! 写入 `ai::insights` 并推送前端；模型认为值得长期保留时，也会更新全局/房间提示词。
//! 配置存在 `app_metadata` 的 `aiInternalConfig` 键里。

use serde::{Deserialize, Serialize};
use std::sync::MutexGuard;
use std::time::Duration;
use tauri::{Emitter, Manager};

const CONFIG_KEY: &str = "aiInternalConfig";
const DEFAULT_INTERVAL_SECONDS: u64 = 30;
const MIN_INTERVAL_SECONDS: u64 = 10;
const MAX_INTERVAL_SECONDS: u64 = 600;
const REQUEST_TIMEOUT_SECONDS: u64 = 60;
const ERROR_MAX_CHARS: usize = 300;
const RESPONSE_BODY_MAX_CHARS: usize = 500;
const EMPTY_PROMPT_LABEL: &str = "（未设置）";
const INPUT_MODE_DANMAKU: &str = "danmaku";
const INPUT_MODE_DANMAKU_TRANSCRIPT: &str = "danmaku+transcript";
const MISSING_CONFIG_ERROR: &str = "未配置接口地址或模型";

/// 内置 AI 解读配置（对应前端 `InternalAiConfig`）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct InternalAiConfig {
    pub enabled: bool,
    /// OpenAI 兼容接口基地址，例如 `https://api.openai.com/v1`（可带尾部斜杠）
    pub base_url: String,
    /// 可选：本地接口可留空
    pub api_key: String,
    pub model: String,
    /// `"danmaku"` 或 `"danmaku+transcript"`
    pub input_mode: String,
    /// 解读周期（秒），限制在 10..=600
    pub interval_seconds: u64,
}

impl Default for InternalAiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: String::new(),
            api_key: String::new(),
            model: String::new(),
            input_mode: INPUT_MODE_DANMAKU.to_string(),
            interval_seconds: DEFAULT_INTERVAL_SECONDS,
        }
    }
}

/// 内置 AI 运行状态（对应前端 `InternalAiStatus`）
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InternalAiStatus {
    /// 最近一次成功解读的 Unix 秒
    pub last_run_at: Option<u64>,
    pub last_error: Option<String>,
    pub last_room_id: Option<u64>,
    /// 上一次成功处理到的窗口终点（内部调度用）
    #[serde(skip)]
    pub last_window_end: u64,
    /// 下一次允许尝试的时间（内部节流用）
    #[serde(skip)]
    pub next_attempt_at: u64,
}

/// 规范化配置：去空白、校验输入模式、限制周期范围。
pub fn normalize_config(mut config: InternalAiConfig) -> InternalAiConfig {
    config.base_url = config.base_url.trim().to_string();
    config.api_key = config.api_key.trim().to_string();
    config.model = config.model.trim().to_string();
    config.input_mode = match config.input_mode.trim() {
        INPUT_MODE_DANMAKU_TRANSCRIPT => INPUT_MODE_DANMAKU_TRANSCRIPT.to_string(),
        _ => INPUT_MODE_DANMAKU.to_string(),
    };
    config.interval_seconds = config
        .interval_seconds
        .clamp(MIN_INTERVAL_SECONDS, MAX_INTERVAL_SECONDS);
    config
}

pub fn load_config(state: &crate::AppState) -> InternalAiConfig {
    crate::selections_store::load_values(state, &[CONFIG_KEY.to_string()])
        .ok()
        .and_then(|mut map| map.remove(CONFIG_KEY))
        .and_then(|value| serde_json::from_value::<InternalAiConfig>(value).ok())
        .map(normalize_config)
        .unwrap_or_else(|| normalize_config(InternalAiConfig::default()))
}

pub fn save_config(
    state: &crate::AppState,
    config: InternalAiConfig,
) -> Result<InternalAiConfig, String> {
    let config = normalize_config(config);
    let value = serde_json::to_value(&config)
        .map_err(|error| format!("序列化内置 AI 配置失败: {error}"))?;
    let mut entries = serde_json::Map::new();
    entries.insert(CONFIG_KEY.to_string(), value);
    crate::selections_store::save_values(state, &entries)?;
    Ok(config)
}

pub fn status(state: &crate::AppState) -> InternalAiStatus {
    lock_status(state).clone()
}

/// 拉起后台轮询任务：每秒尝试一次解读。
pub fn spawn_runner(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            tick(&app).await;
        }
    });
}

pub(crate) fn chat_completions_url(base_url: &str) -> String {
    format!("{}/chat/completions", base_url.trim().trim_end_matches('/'))
}

pub(crate) fn build_system_prompt(global_memory: &str, room_memory: &str) -> String {
    let global_text = if global_memory.trim().is_empty() {
        EMPTY_PROMPT_LABEL
    } else {
        global_memory
    };
    let room_text = if room_memory.trim().is_empty() {
        EMPTY_PROMPT_LABEL
    } else {
        room_memory
    };

    let mut prompt = String::new();
    prompt.push_str(
        "你是一个 B 站直播间实时解读助手。请只依据下面提供的弹幕、礼物和可选语音字幕数据，用简洁自然的中文解读当前直播间的讨论内容、氛围与值得注意的信息。\n\n",
    );
    prompt.push_str("规则：\n");
    prompt.push_str("1. 只依据提供的数据解读，不要编造数据中不存在的信息。\n");
    prompt.push_str(
        "2. 相同内容的消息已经合并并标注次数，不要把重复出现的消息当成很多不同用户在说。\n",
    );
    prompt.push_str("3. 数据中没有提供任何用户 ID 或昵称，不要猜测或虚构具体用户身份。\n");
    prompt.push_str(
        "4. 如果数据中包含语音字幕，可结合字幕理解直播内容；没有字幕时只依据弹幕与礼物。\n",
    );
    prompt.push_str(
        "5. 只输出一个 JSON 对象，不要使用 Markdown 代码块，也不要输出任何额外文字。JSON 格式：\n",
    );
    prompt.push_str(
        "{\"summary\":\"本次解读正文（可多段，纯文本）\",\"roomMemory\":\"可选：整合后的完整 UP 主提示词与记忆，只在发现值得长期保留的稳定信息（常聊话题、口癖、直播间规则、观众梗等）时提供\",\"globalMemory\":\"可选：整合后的完整全局提示词与记忆，只在确有必要时提供\"}\n",
    );
    prompt.push_str(
        "6. 没有需要更新的记忆时，请省略 roomMemory 和 globalMemory，或将它们设为 null。\n",
    );
    prompt.push_str(
        "7. 不要因为一次性或临时信息更新记忆；如提供 roomMemory 或 globalMemory，必须是整合现有内容后的完整文本，而不是增量片段。\n",
    );
    prompt.push_str("\n[全局提示词与记忆]\n");
    prompt.push_str(global_text);
    prompt.push_str("\n\n[当前主播提示词与记忆]\n");
    prompt.push_str(room_text);
    prompt
}

fn strip_code_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    let Some(after_open) = trimmed.strip_prefix("```") else {
        return trimmed;
    };
    // 开标签可能带语言说明（如 ```json）；换行后的部分才是正文。
    let after_header = match after_open.find('\n') {
        Some(index) => &after_open[index + 1..],
        None => {
            // 单行围栏：跳过紧跟在 ``` 后的 json 语言标记
            let rest = after_open.trim_start_matches([' ', '\t']);
            rest.strip_prefix("json")
                .or_else(|| rest.strip_prefix("JSON"))
                .map(str::trim_start)
                .unwrap_or(rest)
        }
    };
    let body = after_header.trim_end();
    body.strip_suffix("```").unwrap_or(body).trim()
}

#[derive(Debug, Deserialize)]
struct ModelReply {
    #[serde(default)]
    summary: Option<String>,
    #[serde(default, rename = "roomMemory")]
    room_memory: Option<String>,
    #[serde(default, rename = "globalMemory")]
    global_memory: Option<String>,
}

/// 解析模型回复。支持可选的 Markdown 代码围栏；解析失败或 summary 为空时，
/// 将整段清理后的文本当作解读正文（不做记忆更新）。
pub(crate) fn parse_reply(content: &str) -> (String, Option<String>, Option<String>) {
    let cleaned = strip_code_fence(content).trim();
    if let Ok(reply) = serde_json::from_str::<ModelReply>(cleaned) {
        if let Some(summary) = reply
            .summary
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            let room_memory = reply
                .room_memory
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string);
            let global_memory = reply
                .global_memory
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string);
            return (summary.to_string(), room_memory, global_memory);
        }
    }
    (cleaned.to_string(), None, None)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let mut result: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        result.push('…');
    }
    result
}

fn lock_status(state: &crate::AppState) -> MutexGuard<'_, InternalAiStatus> {
    state
        .ai_internal_status
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

async fn request_summary(
    state: &crate::AppState,
    config: &InternalAiConfig,
    feed: &crate::ai::feed::FeedResult,
) -> Result<String, String> {
    let system_prompt = build_system_prompt(&feed.global_memory, &feed.room_memory);
    let url = chat_completions_url(&config.base_url);
    let body = serde_json::json!({
        "model": &config.model,
        "messages": [
            { "role": "system", "content": &system_prompt },
            { "role": "user", "content": &feed.text },
        ],
        "temperature": 0.3,
        "stream": false,
    });

    let mut request = state
        .proxy_client
        .post(&url)
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECONDS))
        .header("Content-Type", "application/json")
        .json(&body);
    let api_key = config.api_key.trim();
    if !api_key.is_empty() {
        request = request.bearer_auth(api_key);
    }

    let response = request
        .send()
        .await
        .map_err(|error| format!("请求 AI 接口失败: {error}"))?;
    let http_status = response.status();
    if !http_status.is_success() {
        let body_text = response.text().await.unwrap_or_default();
        let snippet = truncate_chars(body_text.trim(), RESPONSE_BODY_MAX_CHARS);
        return Err(if snippet.is_empty() {
            format!("AI 接口返回 HTTP {http_status}")
        } else {
            format!("AI 接口返回 HTTP {http_status}: {snippet}")
        });
    }

    let payload: serde_json::Value = response
        .json()
        .await
        .map_err(|error| format!("解析 AI 接口响应失败: {error}"))?;
    let content = payload
        .get("choices")
        .and_then(|value| value.get(0))
        .and_then(|value| value.get("message"))
        .and_then(|value| value.get("content"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if content.is_empty() {
        return Err("AI 接口响应缺少有效内容".to_string());
    }
    Ok(content.to_string())
}

fn apply_memory_update(
    app: &tauri::AppHandle,
    state: &crate::AppState,
    scope: &str,
    room_id: u64,
    content: &str,
) {
    // 数据库锁必须在 emit 之前释放
    let saved = {
        let guard = match state.db.lock() {
            Ok(guard) => guard,
            Err(_) => {
                log::warn!("[ai] 自动更新 {scope} 记忆失败: 数据库锁获取失败");
                return;
            }
        };
        let Some(connection) = guard.as_ref() else {
            log::warn!("[ai] 自动更新 {scope} 记忆失败: 数据库尚未初始化");
            return;
        };
        crate::ai::memory::set(connection, scope, room_id, content)
    };

    match saved {
        Ok(entry) => {
            let _ = app.emit(
                "ai-memory-changed",
                serde_json::json!({
                    "scope": scope,
                    "roomId": room_id,
                    "updatedAt": entry.updated_at,
                }),
            );
        }
        Err(error) => log::warn!("[ai] 自动更新 {scope} 记忆失败: {error}"),
    }
}

/// 单次调度：读取配置 → 判断窗口 → 调模型 → 保存结果与提示词。
pub async fn tick(app: &tauri::AppHandle) {
    let state_handle = app.state::<crate::AppState>();
    let state = state_handle.inner();
    let config = load_config(state);
    let now = crate::ai::context::now_secs().max(0) as u64;

    if !config.enabled {
        let mut current = lock_status(state);
        current.last_error = None;
        current.last_room_id = None;
        current.last_window_end = 0;
        current.next_attempt_at = 0;
        return;
    }

    if config.base_url.is_empty() || config.model.is_empty() {
        let mut current = lock_status(state);
        if current.last_error.as_deref() != Some(MISSING_CONFIG_ERROR) {
            current.last_error = Some(MISSING_CONFIG_ERROR.to_string());
        }
        return;
    }

    let (room_id, connected) = {
        let context = state
            .live_context
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        (context.room_id, context.connected)
    };
    let Some(room_id) = room_id else {
        return;
    };
    if !connected {
        return;
    }

    let (last_room_id, last_window_end, next_attempt_at) = {
        let current = lock_status(state);
        (
            current.last_room_id,
            current.last_window_end,
            current.next_attempt_at,
        )
    };
    if now < next_attempt_at {
        return;
    }

    let window_end = now;
    let window_start =
        if last_room_id == Some(room_id) && last_window_end > 0 && last_window_end < window_end {
            last_window_end
        } else {
            now.saturating_sub(config.interval_seconds)
        };

    let include_transcript = config.input_mode == INPUT_MODE_DANMAKU_TRANSCRIPT;
    let feed = match crate::ai::feed::build_feed_since(
        state,
        window_start,
        window_end,
        include_transcript,
    ) {
        Ok(feed) => feed,
        Err(error) => {
            log::warn!("[ai] 内置解读准备输入失败: {error}");
            let mut current = lock_status(state);
            current.last_error = Some(truncate_chars(&error, ERROR_MAX_CHARS));
            current.next_attempt_at = now.saturating_add(config.interval_seconds);
            return;
        }
    };

    if feed.event_count == 0 {
        let mut current = lock_status(state);
        current.last_error = None;
        current.last_room_id = Some(room_id);
        current.last_window_end = window_end;
        current.next_attempt_at = now.saturating_add(config.interval_seconds);
        return;
    }

    let content = match request_summary(state, &config, &feed).await {
        Ok(content) => content,
        Err(error) => {
            log::warn!("[ai] 内置解读请求失败: {error}");
            let mut current = lock_status(state);
            current.last_error = Some(truncate_chars(&error, ERROR_MAX_CHARS));
            if current.last_room_id != Some(room_id) {
                current.last_window_end = 0;
            }
            current.last_room_id = Some(room_id);
            current.next_attempt_at = now.saturating_add(config.interval_seconds);
            return;
        }
    };

    let (summary, room_update, global_update) = parse_reply(&content);
    let summary = summary.trim();
    if !summary.is_empty() {
        crate::ai::insights::push_and_emit(
            app,
            state,
            feed.room_id,
            "summary",
            summary,
            "internal",
            Some(config.model.clone()),
        );
    }

    if let Some(room_memory) = room_update.as_deref() {
        if !room_memory.is_empty() && room_memory != feed.room_memory.trim() {
            apply_memory_update(app, state, "room", feed.room_id, room_memory);
        }
    }
    if let Some(global_memory) = global_update.as_deref() {
        if !global_memory.is_empty() && global_memory != feed.global_memory.trim() {
            apply_memory_update(app, state, "global", 0, global_memory);
        }
    }

    log::debug!(
        "[ai] 内置解读完成：房间 {} 窗口 {}~{}",
        feed.room_id,
        feed.window_start,
        feed.window_end
    );
    let mut current = lock_status(state);
    current.last_run_at = Some(now);
    current.last_error = None;
    current.last_room_id = Some(feed.room_id);
    current.last_window_end = feed.window_end;
    current.next_attempt_at = now.saturating_add(config.interval_seconds);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_config_trims_and_clamps() {
        let normalized = normalize_config(InternalAiConfig {
            enabled: true,
            base_url: "  https://api.example.com/v1/  ".to_string(),
            api_key: "  sk-test  ".to_string(),
            model: "  gpt-test ".to_string(),
            input_mode: "unknown".to_string(),
            interval_seconds: 1,
        });
        assert!(normalized.enabled);
        assert_eq!(normalized.base_url, "https://api.example.com/v1/");
        assert_eq!(normalized.api_key, "sk-test");
        assert_eq!(normalized.model, "gpt-test");
        assert_eq!(normalized.input_mode, "danmaku");
        assert_eq!(normalized.interval_seconds, 10);

        let transcript = normalize_config(InternalAiConfig {
            input_mode: "danmaku+transcript".to_string(),
            interval_seconds: 9999,
            ..InternalAiConfig::default()
        });
        assert_eq!(transcript.input_mode, "danmaku+transcript");
        assert_eq!(transcript.interval_seconds, 600);
        assert_eq!(InternalAiConfig::default().interval_seconds, 30);
        assert_eq!(InternalAiConfig::default().input_mode, "danmaku");
    }

    #[test]
    fn chat_completions_url_trims_trailing_slashes() {
        assert_eq!(
            chat_completions_url("https://api.openai.com/v1/"),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            chat_completions_url("http://127.0.0.1:8080/v1///"),
            "http://127.0.0.1:8080/v1/chat/completions"
        );
    }

    #[test]
    fn system_prompt_contains_verbatim_prompts_and_schema() {
        let global = "全局规则：保持简洁";
        let room = "主播常聊：明日方舟";
        let prompt = build_system_prompt(global, room);
        assert!(prompt.contains("[全局提示词与记忆]"));
        assert!(prompt.contains("[当前主播提示词与记忆]"));
        assert!(prompt.contains(global));
        assert!(prompt.contains(room));
        assert!(prompt.contains("\"summary\""));
        assert!(prompt.contains("\"roomMemory\""));
        assert!(prompt.contains("\"globalMemory\""));
        assert!(prompt.contains("JSON"));

        let empty = build_system_prompt("  ", "");
        assert_eq!(empty.matches(EMPTY_PROMPT_LABEL).count(), 2);
    }

    #[test]
    fn parse_reply_reads_json_and_strips_fences() {
        let content = "```json\n{\"summary\":\" 今晚在聊新版本 \",\"roomMemory\":\" 主播常聊新版本 \",\"globalMemory\":null}\n```";
        let (summary, room, global) = parse_reply(content);
        assert_eq!(summary, "今晚在聊新版本");
        assert_eq!(room.as_deref(), Some("主播常聊新版本"));
        assert_eq!(global, None);

        let single_line = "```json {\"summary\":\"单行\",\"roomMemory\":\"r\"}```";
        let (summary, room, global) = parse_reply(single_line);
        assert_eq!(summary, "单行");
        assert_eq!(room.as_deref(), Some("r"));
        assert_eq!(global, None);
    }

    #[test]
    fn parse_reply_treats_empty_prompts_as_none() {
        let content = "{\"summary\":\"解读\",\"roomMemory\":\"\",\"globalMemory\":\"   \"}";
        let (summary, room, global) = parse_reply(content);
        assert_eq!(summary, "解读");
        assert_eq!(room, None);
        assert_eq!(global, None);
    }

    #[test]
    fn parse_reply_falls_back_to_raw_text() {
        let (summary, room, global) = parse_reply("直播间气氛轻松愉快");
        assert_eq!(summary, "直播间气氛轻松愉快");
        assert_eq!(room, None);
        assert_eq!(global, None);

        let (summary, room, global) = parse_reply("```\n纯文本解读\n```");
        assert_eq!(summary, "纯文本解读");
        assert_eq!(room, None);
        assert_eq!(global, None);

        let content = "{\"roomMemory\":\"只有提示词\"}";
        let (summary, room, global) = parse_reply(content);
        assert_eq!(summary, content);
        assert_eq!(room, None);
        assert_eq!(global, None);
    }

    #[test]
    fn truncate_chars_marks_truncation() {
        assert_eq!(truncate_chars("一二三四", 2), "一二…");
        assert_eq!(truncate_chars("一二", 2), "一二");
    }
}
