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
const FRAME_CAPTURE_MAX_WIDTH: u32 = 1280;
const FRAME_SYSTEM_PROMPT_SUFFIX: &str = "\n\n本次附带一张直播间当前画面截图（JPEG），请结合画面与弹幕解读；画面与文本冲突时以实际画面为准。";
const TEST_RESULT_REPLY_MAX_CHARS: usize = 120;
const TEST_SYSTEM_PROMPT: &str = "你是内置解读的连接测试助手，只回复 OK，不要输出其他内容。";
const TEST_USER_PROMPT: &str = "连接测试";

/// 用户可编辑的内置解读提示词最大字符数
pub const MAX_SYSTEM_PROMPT_CHARS: usize = 8000;

/// 内置解读的默认可编辑引导语（角色、解读规则与记忆更新规则）。
/// 输出 JSON 契约、记忆区块与画面附加说明由后端固定拼接，不包含在这里。
pub const DEFAULT_SYSTEM_PROMPT: &str = r#"你是一个 B 站直播间实时解读助手。请依据提供的弹幕、礼物、可选语音字幕和可选直播画面，简洁自然地解读当前直播间的讨论内容、氛围与值得注意的信息。

解读规则：
1. 只依据提供的数据解读，不要编造数据中不存在的信息。
2. 相同内容的消息已经合并并标注次数，不要把重复出现的消息当成很多不同用户在说。
3. 数据中没有提供任何用户 ID 或昵称，不要猜测或虚构具体用户身份。
4. 如果数据中包含语音字幕，可结合字幕理解直播内容；没有字幕时只依据弹幕与礼物；附带直播画面时结合画面实际可见内容解读，看不清的细节不要编造。
5. 解读正文（summary）保持简洁，约 60–160 字，突出当前话题、氛围和变化，避免与最近解读重复。

记忆更新规则：
6. 现有「全局提示词与记忆」和「当前主播提示词与记忆」是可继续修订的草稿，不是不可修改的用户原文：可以合并、改写、精简或删除过时、矛盾的内容，即使内容由用户手动填写，只要已被长期直播证据证明过时或不准确，也可以更新。
7. 只有能跨场复用的稳定信息才写入记忆，例如主播身份与直播类型、观众称呼、常见梗与黑话、固定节目或收尾时间、长期关心点、直播间规则。需要多个时间窗或多次直播反复出现，或与现有记忆明确矛盾且被反复验证；不要因单场事件、一次性话题、单条弹幕或当天情绪修改长期记忆。
8. 不要写入具体游戏进度、临时事件、具体弹幕原句、个别观众或用户身份、一次性玩笑和评价性推测。
9. 每个范围的记忆保持精简，建议 150–300 字；不要为了凑长度写入无关内容，也不要无故删除仍有效的用户偏好与规则。
10. 需要更新记忆时，提供整合现有内容后的完整文本，而不是增量片段；没有需要更新的内容时省略对应字段或设为 null。"#;

/// 程序固定追加的输出契约（不可由用户编辑）
const OUTPUT_CONTRACT: &str = "输出格式要求（由程序固定追加）：\n只输出一个 JSON 对象，不要使用 Markdown 代码块，也不要输出任何额外文字。JSON 格式：\n{\"summary\":\"本次解读正文（纯文本，可多段）\",\"roomMemory\":\"可选：更新后的完整主播提示词与记忆，不需要更新时省略或设为 null\",\"globalMemory\":\"可选：更新后的完整全局提示词与记忆，不需要更新时省略或设为 null\"}";

/// 返回默认可编辑引导语。
pub fn default_system_prompt() -> &'static str {
    DEFAULT_SYSTEM_PROMPT
}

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
    /// 每次解读时是否附带当前直播画面帧（部分模型不支持多模态，默认关闭）
    #[serde(default)]
    pub include_frame: bool,
    /// 可选：用户自定义的内置解读引导语；留空使用默认引导语
    #[serde(default)]
    pub system_prompt: String,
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
            include_frame: false,
            system_prompt: String::new(),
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

/// 内置 AI 连接测试结果（对应前端 `InternalAiTestResult`）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InternalAiTestResult {
    pub model: String,
    pub reply: String,
    pub latency_ms: u64,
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
    config.system_prompt = config.system_prompt.trim().to_string();
    if config.system_prompt.chars().count() > MAX_SYSTEM_PROMPT_CHARS {
        config.system_prompt = config
            .system_prompt
            .chars()
            .take(MAX_SYSTEM_PROMPT_CHARS)
            .collect();
    }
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

/// 组装最终的系统提示词：可编辑引导语（留空用默认）+ 固定输出契约
/// + 可选画面说明 + 全局/当前主播记忆区块。
pub(crate) fn build_system_prompt(
    custom_guidance: &str,
    global_memory: &str,
    room_memory: &str,
    has_frame: bool,
) -> String {
    let trimmed_guidance = custom_guidance.trim();
    let guidance = if trimmed_guidance.is_empty() {
        default_system_prompt()
    } else {
        trimmed_guidance
    };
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
    prompt.push_str(guidance);
    prompt.push_str("\n\n");
    prompt.push_str(OUTPUT_CONTRACT);
    if has_frame {
        prompt.push_str(FRAME_SYSTEM_PROMPT_SUFFIX);
    }
    prompt.push_str("\n\n[全局提示词与记忆]\n");
    prompt.push_str(global_text);
    prompt.push_str("\n\n[当前主播提示词与记忆]\n");
    prompt.push_str(room_text);
    prompt
}

/// 构造 OpenAI 兼容 Chat Completions 请求体。
/// 未附带画面时用户消息保持纯文本字符串；附带画面时改为多模态内容数组。
pub(crate) fn build_chat_body(
    config: &InternalAiConfig,
    feed: &crate::ai::feed::FeedResult,
    frame: Option<&crate::ai::tools::live::CapturedFrame>,
) -> serde_json::Value {
    let system_prompt = build_system_prompt(
        &config.system_prompt,
        &feed.global_memory,
        &feed.room_memory,
        frame.is_some(),
    );
    let user_content = match frame {
        Some(frame) => serde_json::json!([
            { "type": "text", "text": &feed.text },
            {
                "type": "image_url",
                "image_url": {
                    "url": format!("data:image/jpeg;base64,{}", frame.image_base64),
                }
            }
        ]),
        None => serde_json::json!(&feed.text),
    };
    serde_json::json!({
        "model": &config.model,
        "messages": [
            { "role": "system", "content": &system_prompt },
            { "role": "user", "content": user_content },
        ],
        "temperature": 0.3,
        "stream": false,
    })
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

fn build_test_chat_body(config: &InternalAiConfig) -> serde_json::Value {
    serde_json::json!({
        "model": &config.model,
        "messages": [
            { "role": "system", "content": TEST_SYSTEM_PROMPT },
            { "role": "user", "content": TEST_USER_PROMPT },
        ],
        "stream": false,
    })
}

async fn request_chat_content(
    client: &reqwest::Client,
    config: &InternalAiConfig,
    body: &serde_json::Value,
) -> Result<String, String> {
    let url = chat_completions_url(&config.base_url);
    let mut request = client
        .post(&url)
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECONDS))
        .header("Content-Type", "application/json")
        .json(body);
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

async fn request_summary(
    state: &crate::AppState,
    config: &InternalAiConfig,
    feed: &crate::ai::feed::FeedResult,
    frame: Option<&crate::ai::tools::live::CapturedFrame>,
) -> Result<String, String> {
    if let Some(frame) = frame {
        log::debug!(
            "[ai] 内置解读附带画面：房间 {} source={} 标题={}",
            frame.room_id,
            frame.source,
            frame.room_title
        );
    }
    let body = build_chat_body(config, feed, frame);
    request_chat_content(&state.proxy_client, config, &body).await
}

async fn test_config_with_client(
    client: &reqwest::Client,
    config: InternalAiConfig,
) -> Result<InternalAiTestResult, String> {
    let config = normalize_config(config);
    if config.base_url.is_empty() || config.model.is_empty() {
        return Err(MISSING_CONFIG_ERROR.to_string());
    }
    let started = std::time::Instant::now();
    let body = build_test_chat_body(&config);
    let content = request_chat_content(client, &config, &body).await?;
    Ok(InternalAiTestResult {
        model: config.model.clone(),
        reply: truncate_chars(content.trim(), TEST_RESULT_REPLY_MAX_CHARS),
        latency_ms: started.elapsed().as_millis() as u64,
    })
}

/// 测试当前配置的内置 AI 接口是否可用（不保存配置、不要求启用）。
pub async fn test_config(
    state: &crate::AppState,
    config: InternalAiConfig,
) -> Result<InternalAiTestResult, String> {
    test_config_with_client(&state.proxy_client, config).await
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

    // 可选附带当前直播画面帧；抓帧失败不阻断解读，退回仅文本
    let frame = if config.include_frame {
        match crate::ai::tools::live::capture_current_frame(
            app,
            state,
            Some(room_id),
            FRAME_CAPTURE_MAX_WIDTH,
            true,
        )
        .await
        {
            Ok(frame) => Some(frame),
            Err(error) => {
                log::warn!("[ai] 内置解读抓帧失败，改为仅发送文本: {error}");
                None
            }
        }
    } else {
        None
    };

    let content = match request_summary(state, &config, &feed, frame.as_ref()).await {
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
            include_frame: true,
            system_prompt: "   ".to_string(),
        });
        assert!(normalized.enabled);
        assert!(normalized.include_frame);
        assert_eq!(normalized.base_url, "https://api.example.com/v1/");
        assert_eq!(normalized.api_key, "sk-test");
        assert_eq!(normalized.model, "gpt-test");
        assert_eq!(normalized.input_mode, "danmaku");
        assert_eq!(normalized.interval_seconds, 10);
        assert_eq!(normalized.system_prompt, "");

        let transcript = normalize_config(InternalAiConfig {
            input_mode: "danmaku+transcript".to_string(),
            interval_seconds: 9999,
            ..InternalAiConfig::default()
        });
        assert_eq!(transcript.input_mode, "danmaku+transcript");
        assert_eq!(transcript.interval_seconds, 600);
        assert_eq!(InternalAiConfig::default().interval_seconds, 30);
        assert_eq!(InternalAiConfig::default().input_mode, "danmaku");
        assert!(!InternalAiConfig::default().include_frame);
        assert!(!transcript.include_frame);
        assert_eq!(InternalAiConfig::default().system_prompt, "");
    }

    #[test]
    fn normalize_config_trims_preserves_and_caps_system_prompt() {
        let custom = normalize_config(InternalAiConfig {
            system_prompt: "  只依据数据解读  ".to_string(),
            ..InternalAiConfig::default()
        });
        assert_eq!(custom.system_prompt, "只依据数据解读");

        let long_text = "字".repeat(MAX_SYSTEM_PROMPT_CHARS + 25);
        let capped = normalize_config(InternalAiConfig {
            system_prompt: format!("  {long_text}  "),
            ..InternalAiConfig::default()
        });
        assert_eq!(capped.system_prompt.chars().count(), MAX_SYSTEM_PROMPT_CHARS);
        assert!(capped.system_prompt.chars().all(|ch| ch == '字'));
    }

    #[test]
    fn config_system_prompt_serde_defaults_and_round_trips() {
        let old = serde_json::json!({
            "enabled": false,
            "baseUrl": "",
            "apiKey": "",
            "model": "",
            "inputMode": "danmaku",
            "intervalSeconds": 30
        });
        let parsed: InternalAiConfig = serde_json::from_value(old).expect("旧配置应可反序列化");
        assert_eq!(parsed.system_prompt, "");

        let serialized = serde_json::to_value(InternalAiConfig {
            system_prompt: "自定义引导语".to_string(),
            ..InternalAiConfig::default()
        })
        .expect("序列化配置");
        assert_eq!(serialized["systemPrompt"], serde_json::json!("自定义引导语"));
        let roundtrip: InternalAiConfig =
            serde_json::from_value(serialized).expect("新配置应可反序列化");
        assert_eq!(roundtrip.system_prompt, "自定义引导语");
    }

    #[test]
    fn config_include_frame_serde_defaults_and_round_trips() {
        let old = serde_json::json!({
            "enabled": true,
            "baseUrl": "https://api.example.com/v1",
            "apiKey": "",
            "model": "gpt-test",
            "inputMode": "danmaku",
            "intervalSeconds": 30
        });
        let parsed: InternalAiConfig = serde_json::from_value(old).expect("旧配置应可反序列化");
        assert!(!parsed.include_frame);

        let with_frame: InternalAiConfig =
            serde_json::from_value(serde_json::json!({ "includeFrame": true }))
                .expect("新配置应可反序列化");
        assert!(with_frame.include_frame);

        let serialized = serde_json::to_value(InternalAiConfig {
            include_frame: true,
            ..InternalAiConfig::default()
        })
        .expect("序列化配置");
        assert_eq!(serialized["includeFrame"], serde_json::json!(true));
    }

    fn sample_feed() -> crate::ai::feed::FeedResult {
        crate::ai::feed::FeedResult {
            value: serde_json::json!({}),
            text: "弹幕：今晚聊新版本".to_string(),
            room_id: 1001,
            window_start: 100,
            window_end: 130,
            event_count: 2,
            global_memory: "全局记忆".to_string(),
            room_memory: "房间记忆".to_string(),
        }
    }

    fn sample_frame() -> crate::ai::tools::live::CapturedFrame {
        crate::ai::tools::live::CapturedFrame {
            room_id: 1001,
            room_title: "测试直播间".to_string(),
            source: "live",
            image_base64: "QUJDREVGRw==".to_string(),
            width: Some(1280),
            height: Some(720),
            captured_at: Some(130),
            age_secs: Some(1),
            fallback_reason: None,
        }
    }

    #[test]
    fn build_chat_body_without_frame_keeps_text_content() {
        let config = InternalAiConfig {
            model: "gpt-test".to_string(),
            ..InternalAiConfig::default()
        };
        let feed = sample_feed();
        let body = build_chat_body(&config, &feed, None);
        assert_eq!(body["model"], serde_json::json!("gpt-test"));
        let messages = body["messages"].as_array().expect("messages");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(messages[1]["role"], "user");
        assert_eq!(messages[1]["content"], serde_json::json!(feed.text));
        let system_prompt = messages[0]["content"].as_str().expect("system content");
        assert!(system_prompt.starts_with(DEFAULT_SYSTEM_PROMPT));
        assert!(system_prompt.contains("只输出一个 JSON 对象"));
        assert!(system_prompt.contains("[全局提示词与记忆]"));
        assert!(system_prompt.contains(feed.global_memory.as_str()));
        assert!(system_prompt.contains(feed.room_memory.as_str()));
        assert!(!system_prompt.contains("本次附带一张直播间当前画面截图"));
        assert!(!body.to_string().contains("image_url"));
    }

    #[test]
    fn build_chat_body_custom_system_prompt_overrides_default() {
        let config = InternalAiConfig {
            model: "gpt-test".to_string(),
            system_prompt: "  只输出简短中文总结。  ".to_string(),
            ..InternalAiConfig::default()
        };
        let feed = sample_feed();
        let body = build_chat_body(&config, &feed, None);
        let system_prompt = body["messages"][0]["content"]
            .as_str()
            .expect("system content");
        assert!(system_prompt.starts_with("只输出简短中文总结。\n\n"));
        assert!(!system_prompt.contains(DEFAULT_SYSTEM_PROMPT));
        assert!(system_prompt.contains("只输出一个 JSON 对象"));
        assert!(system_prompt.contains("\"summary\""));
        assert!(system_prompt.contains("\"roomMemory\""));
        assert!(system_prompt.contains("\"globalMemory\""));
        assert!(system_prompt.contains(feed.global_memory.as_str()));
        assert!(system_prompt.contains(feed.room_memory.as_str()));
    }

    #[test]
    fn build_chat_body_with_frame_uses_multimodal_content() {
        let config = InternalAiConfig {
            model: "gpt-test".to_string(),
            ..InternalAiConfig::default()
        };
        let feed = sample_feed();
        let frame = sample_frame();
        let body = build_chat_body(&config, &feed, Some(&frame));
        let messages = body["messages"].as_array().expect("messages");
        assert_eq!(messages.len(), 2);
        let system_prompt = messages[0]["content"].as_str().expect("system content");
        assert!(system_prompt.contains("本次附带一张直播间当前画面截图（JPEG）"));
        assert!(system_prompt.contains("以实际画面为准"));
        assert!(!system_prompt.contains(&frame.image_base64));

        let content = messages[1]["content"].as_array().expect("多模态数组");
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["type"], "text");
        assert_eq!(content[0]["text"], serde_json::json!(feed.text));
        assert_eq!(content[1]["type"], "image_url");
        assert_eq!(
            content[1]["image_url"]["url"],
            serde_json::json!("data:image/jpeg;base64,QUJDREVGRw==")
        );
    }

    #[test]
    fn build_system_prompt_appends_frame_instruction_only_with_frame() {
        let without = build_system_prompt("", "g", "r", false);
        assert!(!without.contains("本次附带一张直播间当前画面截图"));
        assert!(without.contains("输出格式要求（由程序固定追加）"));
        assert!(without.contains("[全局提示词与记忆]"));
        assert!(without.contains("[当前主播提示词与记忆]"));

        let with = build_system_prompt("", "g", "r", true);
        assert!(with.contains("本次附带一张直播间当前画面截图（JPEG）"));
        let frame_pos = with
            .find("本次附带一张直播间当前画面截图（JPEG）")
            .expect("frame suffix");
        let contract_pos = with.find("输出格式要求（由程序固定追加）").expect("contract");
        let global_pos = with.find("[全局提示词与记忆]").expect("global section");
        let room_pos = with.find("[当前主播提示词与记忆]").expect("room section");
        assert!(contract_pos < frame_pos);
        assert!(frame_pos < global_pos);
        assert!(global_pos < room_pos);
    }

    #[test]
    fn default_prompt_contains_memory_update_rules_and_excludes_fixed_parts() {
        assert_eq!(default_system_prompt(), DEFAULT_SYSTEM_PROMPT);
        let prompt = default_system_prompt();
        assert!(prompt.contains("B 站直播间实时解读助手"));
        assert!(prompt.contains("可继续修订"));
        assert!(prompt.contains("用户手动填写"));
        assert!(prompt.contains("证据"));
        assert!(prompt.contains("一次性"));
        assert!(prompt.contains("150–300"));
        assert!(!prompt.contains("输出格式要求（由程序固定追加）"));
        assert!(!prompt.contains("[全局提示词与记忆]"));
        assert!(!prompt.contains("\"summary\""));
        assert!(!prompt.contains("\"roomMemory\""));
        assert!(!prompt.contains("\"globalMemory\""));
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
        let prompt = build_system_prompt("", global, room, false);
        assert!(prompt.contains("[全局提示词与记忆]"));
        assert!(prompt.contains("[当前主播提示词与记忆]"));
        assert!(prompt.contains(global));
        assert!(prompt.contains(room));
        assert!(prompt.contains("只输出一个 JSON 对象，不要使用 Markdown 代码块，也不要输出任何额外文字"));
        assert!(prompt.contains("\"summary\""));
        assert!(prompt.contains("\"roomMemory\""));
        assert!(prompt.contains("\"globalMemory\""));
        assert!(prompt.contains("JSON"));

        let empty = build_system_prompt("", "  ", "", false);
        assert_eq!(empty.matches(EMPTY_PROMPT_LABEL).count(), 2);
        assert!(empty.contains("[全局提示词与记忆]\n（未设置）\n\n[当前主播提示词与记忆]\n（未设置）"));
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

    #[test]
    fn build_test_chat_body_uses_short_test_prompt() {
        let config = InternalAiConfig {
            model: "mock-vision".to_string(),
            ..InternalAiConfig::default()
        };
        let body = build_test_chat_body(&config);
        assert_eq!(body["model"], serde_json::json!("mock-vision"));
        assert_eq!(body["stream"], serde_json::json!(false));
        let messages = body["messages"].as_array().expect("messages");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], serde_json::json!("system"));
        assert_eq!(messages[1]["role"], serde_json::json!("user"));
        assert!(messages[0]["content"].as_str().unwrap().contains("连接测试"));
        assert_eq!(messages[1]["content"], serde_json::json!(TEST_USER_PROMPT));
        assert!(!body.to_string().contains("image_url"));
    }

    #[tokio::test]
    async fn test_config_with_client_rejects_missing_endpoint_or_model() {
        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("client");
        let error = test_config_with_client(&client, InternalAiConfig::default())
            .await
            .expect_err("missing config should fail");
        assert_eq!(error, MISSING_CONFIG_ERROR);

        let no_model = InternalAiConfig {
            base_url: "http://127.0.0.1:1/v1".to_string(),
            ..InternalAiConfig::default()
        };
        let error = test_config_with_client(&client, no_model)
            .await
            .expect_err("missing model should fail");
        assert_eq!(error, MISSING_CONFIG_ERROR);
    }

    #[tokio::test]
    async fn test_config_with_client_reads_reply_from_local_mock_endpoint() {
        use std::io::{Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock endpoint");
        let addr = listener.local_addr().expect("mock endpoint addr");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            let mut buffer = [0u8; 8192];
            let _ = stream.read(&mut buffer);
            let body = r#"{"choices":[{"message":{"content":"OK"}}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream
                .write_all(response.as_bytes())
                .expect("write mock response");
        });

        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("client");
        let config = InternalAiConfig {
            base_url: format!("http://{addr}/v1"),
            api_key: "local-test-key".to_string(),
            model: "mock-test".to_string(),
            ..InternalAiConfig::default()
        };
        let result = test_config_with_client(&client, config)
            .await
            .expect("local mock endpoint should succeed");
        assert_eq!(result.model, "mock-test");
        assert_eq!(result.reply, "OK");
        server.join().expect("mock server thread");
    }
}
