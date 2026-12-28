//! 聚合匿名化的直播间片段（feed）：给内置模型 / MCP AI 做解读用的输入。
//!
//! 所有输出都不包含 uid / 用户名 / 头像。弹幕按文本与表情分别合并计数，
//! 礼物按（名称, 单价）汇总，活动只保留进场次数。

use crate::ai::context::{now_secs, TranscriptEntry};
use crate::ai::emoticon;
use crate::ai::insights::AiInsight;
use crate::models::message::DanmakuEvent;
use serde_json::{json, Value};
use std::collections::HashMap;

/// 热度检测与热点摘录共用同一段时间。
pub(super) const PEAK_WINDOW_SECONDS: u64 = 10;
/// 弹幕（含表情）合并后的最大组数
const MAX_DANMAKU_GROUPS: usize = 150;
/// 礼物/SC/舰长 列表最大条数
const MAX_GIFT_ENTRIES: usize = 60;
/// 字幕最多带最近多少条
const MAX_TRANSCRIPT_ENTRIES: usize = 120;
/// 附带最近解读的条数与单条文本截断长度
const MAX_RECENT_INSIGHTS: usize = 3;
const RECENT_INSIGHT_CHARS: usize = 600;
/// 下播整场总结时附带更多历史解读，便于模型回顾整场走向
const MAX_SESSION_RECENT_INSIGHTS: usize = 12;

#[derive(Debug, Clone)]
pub struct FeedOptions {
    pub window_seconds: u64,
    pub include_transcript: bool,
}

#[derive(Debug, Clone)]
pub struct FeedResult {
    pub value: serde_json::Value,
    pub text: String,
    pub room_id: u64,
    pub window_start: u64,
    pub window_end: u64,
    pub event_count: usize,
    /// 仅统计本窗口定稿，未启用语音时为 None。
    pub transcript_count: Option<usize>,
    pub global_memory: String,
    pub room_memory: String,
    /// 本次请求引用的原卡快照，供写回时校验。
    pub editable_summary: Option<AiInsight>,
}

/// 以当前时间为窗口终点，构建最近 `window_seconds` 秒的聚合片段。
pub fn build_feed(
    state: &crate::AppState,
    options: &FeedOptions,
) -> Result<FeedResult, String> {
    {
        let context = state
            .live_context
            .lock()
            .map_err(|_| "读取直播间上下文失败（锁中毒）".to_string())?;
        if context.room_id.is_none() {
            return Err("未进入任何直播间".to_string());
        }
    }
    let window_end = now_secs().max(0) as u64;
    let window_start = window_end.saturating_sub(options.window_seconds);
    build_feed_since(
        state,
        window_start,
        window_end,
        options.include_transcript,
        None,
        None,
    )
}

/// 构建指定时间窗口 [window_start, window_end] 的聚合片段。
pub fn build_feed_since(
    state: &crate::AppState,
    window_start: u64,
    window_end: u64,
    include_transcript: bool,
    peak_end: Option<u64>,
    editable_id: Option<&str>,
) -> Result<FeedResult, String> {
    build_feed_since_with(
        state,
        window_start,
        window_end,
        include_transcript,
        MAX_RECENT_INSIGHTS,
        peak_end,
        editable_id,
    )
}

/// 下播整场总结用：窗口起点取当前直播间缓冲区里最早一条事件/字幕的时间，
/// 聚合本场缓冲内的全部数据，并附带更多历史解读。
pub fn build_session_feed(
    state: &crate::AppState,
    include_transcript: bool,
) -> Result<FeedResult, String> {
    let window_end = now_secs().max(0) as u64;
    let window_start = {
        let context = state
            .live_context
            .lock()
            .map_err(|_| "读取直播间上下文失败（锁中毒）".to_string())?;
        earliest_buffer_timestamp(&context, include_transcript)
            .map(|timestamp| timestamp.min(window_end))
            .unwrap_or(window_end)
    };
    build_feed_since_with(
        state,
        window_start,
        window_end,
        include_transcript,
        MAX_SESSION_RECENT_INSIGHTS,
        None,
        None,
    )
}

/// 缓冲区中最早一条事件/字幕的 Unix 秒（0 视为缺失时间戳）；空缓冲区返回 None。
fn earliest_buffer_timestamp(
    context: &crate::ai::context::LiveContext,
    include_transcript: bool,
) -> Option<u64> {
    let mut earliest: Option<u64> = None;
    let mut consider = |timestamp: u64| {
        if timestamp > 0 {
            earliest = Some(earliest.map_or(timestamp, |current| current.min(timestamp)));
        }
    };
    for event in context
        .recent_danmaku(usize::MAX)
        .into_iter()
        .chain(context.recent_gifts(usize::MAX))
        .chain(context.recent_activity(usize::MAX))
    {
        consider(event.timestamp);
    }
    if include_transcript {
        for entry in context.recent_transcripts(usize::MAX) {
            if entry.timestamp > 0 {
                consider(entry.timestamp as u64);
            }
        }
    }
    earliest
}

fn build_feed_since_with(
    state: &crate::AppState,
    window_start: u64,
    window_end: u64,
    include_transcript: bool,
    max_recent_insights: usize,
    peak_end: Option<u64>,
    editable_id: Option<&str>,
) -> Result<FeedResult, String> {
    struct Collected {
        room_id: u64,
        connected: bool,
        online_count: Option<u64>,
        watched_count: Option<u64>,
        like_count: Option<u64>,
        danmaku_per_minute: u32,
        title: Option<String>,
        danmaku: Vec<DanmakuEvent>,
        gifts: Vec<DanmakuEvent>,
        activity: Vec<DanmakuEvent>,
        transcripts: Vec<TranscriptEntry>,
        previous_transcript: Option<TranscriptEntry>,
    }

    let collected = {
        let context = state
            .live_context
            .lock()
            .map_err(|_| "读取直播间上下文失败（锁中毒）".to_string())?;
        let room_id = context
            .room_id
            .ok_or_else(|| "未进入任何直播间".to_string())?;

        let danmaku: Vec<DanmakuEvent> = context
            .recent_danmaku(usize::MAX)
            .into_iter()
            .filter(|event| in_window(event.timestamp, window_start, window_end))
            .cloned()
            .collect();
        let gifts: Vec<DanmakuEvent> = context
            .recent_gifts(usize::MAX)
            .into_iter()
            .filter(|event| in_window(event.timestamp, window_start, window_end))
            .cloned()
            .collect();
        let activity: Vec<DanmakuEvent> = context
            .recent_activity(usize::MAX)
            .into_iter()
            .filter(|event| in_window(event.timestamp, window_start, window_end))
            .cloned()
            .collect();
        let (transcripts, previous_transcript) = if include_transcript {
            transcript_window(
                context.recent_transcripts(usize::MAX),
                window_start,
                window_end,
                editable_id.is_some(),
            )
        } else {
            (Vec::new(), None)
        };

        Collected {
            room_id,
            connected: context.connected,
            online_count: context.online_count,
            watched_count: context.watched_count,
            like_count: context.like_count,
            danmaku_per_minute: context.danmaku_per_minute(),
            title: context.title.clone(),
            danmaku,
            gifts,
            activity,
            transcripts,
            previous_transcript,
        }
    };

    let singing = crate::ai::tools::live::singing_snapshot(state, Some(collected.room_id));

    // 房间静态信息优先用已保存记录；虚拟直播间回退到内置占位信息
    let mock_info = (collected.room_id == crate::bili::mock::MOCK_ROOM_ID
        && crate::bili::mock::is_enabled())
    .then(|| crate::models::room::RoomInfo::mock(collected.room_id));
    let display = crate::room_store::get_room_display_info(state, collected.room_id).or_else(|| {
        mock_info
            .as_ref()
            .map(|info| (info.room.uname.clone(), info.room.title.clone()))
    });
    let uname = display
        .as_ref()
        .map(|(uname, _)| uname.clone())
        .unwrap_or_default();
    let room_title = collected
        .title
        .clone()
        .or_else(|| display.as_ref().map(|(_, title)| title.clone()))
        .unwrap_or_default();

    // 提示词与记忆是同一份内容：全局 + 当前直播间（UP 主）；缺库时按空处理
    let (global_memory, room_memory) = {
        match state.db.lock() {
            Ok(guard) => match guard.as_ref() {
                Some(connection) => {
                    let global = crate::ai::memory::get(connection, "global", 0)
                        .ok()
                        .flatten()
                        .map(|entry| entry.content)
                        .unwrap_or_default();
                    let room = if collected.room_id == 0 {
                        String::new()
                    } else {
                        crate::ai::memory::get(connection, "room", collected.room_id)
                            .ok()
                            .flatten()
                            .map(|entry| entry.content)
                            .unwrap_or_default()
                    };
                    (global, room)
                }
                None => (String::new(), String::new()),
            },
            Err(_) => (String::new(), String::new()),
        }
    };

    // 最近的 AI 解读（供模型避免重复）
    let (recent_insight_items, editable_summary) = {
        let store = state
            .ai_insights
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let editable = editable_id
            .and_then(|id| store.editable(collected.room_id, id))
            .cloned();
        let mut recent = store.recent(collected.room_id, max_recent_insights);
        if let Some(card) = &editable {
            recent.retain(|item| item.id != card.id);
        }
        (recent, editable)
    };
    let recent_insights: Vec<Value> = recent_insight_items
        .iter()
        .map(|insight| {
            json!({
                "createdAt": insight.created_at,
                "kind": insight.kind,
                "text": truncate_chars(&insight.text, RECENT_INSIGHT_CHARS),
            })
        })
        .collect();

    let danmaku_aggregate = aggregate_danmaku(&collected.danmaku);
    let gift_aggregate = aggregate_gifts(&collected.gifts);
    let activity_entries = collected
        .activity
        .iter()
        .filter(|event| event.event_type == "entry")
        .count();
    let event_count = total_event_count(
        &danmaku_aggregate,
        &gift_aggregate,
        collected.transcripts.len(),
    );

    let transcripts_value: Vec<Value> = collected
        .transcripts
        .iter()
        .map(|entry| {
            json!({
                "text": entry.text,
                "timestampSecs": entry.timestamp,
            })
        })
        .collect();

    let mut value = json!({
        "roomId": collected.room_id,
        "uname": uname,
        "roomTitle": room_title,
        "window": {
            "startedAt": window_start,
            "endedAt": window_end,
            "seconds": window_end.saturating_sub(window_start),
        },
        "metrics": {
            "connected": collected.connected,
            "onlineCount": collected.online_count,
            "watchedCount": collected.watched_count,
            "likeCount": collected.like_count,
            "danmakuPerMinute": collected.danmaku_per_minute,
        },
        "memory": {
            "global": global_memory.clone(),
            "room": room_memory.clone(),
        },
        "recentInsights": recent_insights,
        "danmaku": danmaku_aggregate.groups,
        "gifts": gift_aggregate.entries,
        "transcripts": transcripts_value,
        "activity": { "entries": activity_entries },
        "eventCount": event_count,
    });
    if danmaku_aggregate.truncated {
        value["danmakuTruncated"] = json!(true);
    }
    if singing.available {
        value["singing"] = json!(singing);
    }
    if include_transcript {
        value["transcriptHint"] = json!("ASR 自动转写，时间为定稿时间，可能有延迟、误听或其他声源。首尾的 ♪ 表示检测到歌声，可能来自背景播放或连麦者，需核实演唱者。singing / [声学状态] 提供独立于转写文本的平滑声学状态，含 likelyBgm 与 relativeDb 以辅助区分背景播放与现场演唱。结合相邻句、同期弹幕、房间信息与画面纠错，存疑时避免断言。");
    }

    let mut text = build_feed_text(
        collected.room_id,
        &uname,
        &room_title,
        window_start,
        window_end,
        collected.connected,
        collected.online_count,
        collected.watched_count,
        collected.like_count,
        collected.danmaku_per_minute,
        &danmaku_aggregate,
        &gift_aggregate,
        &collected.transcripts,
        collected.previous_transcript.as_ref(),
        include_transcript,
        activity_entries,
        &recent_insights,
        &singing,
    );
    if let Some(end) = peak_end {
        append_peak_context(&mut text, &collected.danmaku, &collected.transcripts, end);
    }
    if let Some(card) = &editable_summary {
        text.push_str("\n[可修订的上一条总结]\n");
        text.push_str(&card.text);
    }

    Ok(FeedResult {
        value,
        text,
        room_id: collected.room_id,
        window_start,
        window_end,
        event_count,
        transcript_count: include_transcript.then_some(collected.transcripts.len()),
        global_memory,
        room_memory,
        editable_summary,
    })
}

fn in_window(timestamp: u64, start: u64, end: u64) -> bool {
    timestamp >= start && timestamp <= end
}

/// 修订上一张卡时保留紧邻的半句话，仅供断句，不计入增量或 MCP 时间窗口。
fn transcript_window(
    entries: Vec<TranscriptEntry>,
    start: u64,
    end: u64,
    revising: bool,
) -> (Vec<TranscriptEntry>, Option<TranscriptEntry>) {
    let mut previous = None;
    let mut current = Vec::new();
    for entry in entries {
        let Ok(time) = u64::try_from(entry.timestamp) else {
            continue;
        };
        if in_window(time, start, end) {
            current.push(entry);
        } else if revising && time < start {
            previous = Some(entry);
        }
    }
    if current.len() > MAX_TRANSCRIPT_ENTRIES {
        current = current.split_off(current.len() - MAX_TRANSCRIPT_ENTRIES);
        previous = None;
    }
    let previous = previous.filter(|prev| {
        current.first().is_some_and(|first| {
            prev.epoch == first.epoch && first.timestamp - prev.timestamp <= 15
        })
    });
    (current, previous)
}

/// 截断到 max 个字符（超出时追加省略号）
fn truncate_chars(text: &str, max: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let mut result: String = trimmed.chars().take(max).collect();
    result.push('…');
    result
}

struct DanmakuAggregate {
    groups: Vec<Value>,
    truncated: bool,
    /// 窗口内原始弹幕事件数（含纯表情）
    raw_count: usize,
}

struct GiftAggregate {
    entries: Vec<Value>,
    /// 窗口内礼物 / SC / 舰长原始事件数
    raw_count: usize,
}

fn total_event_count(
    danmaku: &DanmakuAggregate,
    gifts: &GiftAggregate,
    transcript_count: usize,
) -> usize {
    danmaku.raw_count + gifts.raw_count + transcript_count
}

/// 合并窗口内的弹幕：文字按 trim 后正文合并，纯表情按表情身份合并；
/// 结果按出现次数降序、首次出现时间升序排列，最多保留 150 组。
fn aggregate_danmaku<'a>(events: impl IntoIterator<Item = &'a DanmakuEvent>) -> DanmakuAggregate {
    struct Group {
        is_emoticon: bool,
        content: String,
        count: u64,
        first_at: u64,
        last_at: u64,
    }

    let mut groups: HashMap<String, Group> = HashMap::new();
    let mut raw_count = 0usize;

    for event in events {
        if event.event_type != "danmaku" {
            continue;
        }
        raw_count += 1;

        let (key, is_emoticon, content) = if emoticon::is_pure_emoticon(event) {
            let (identity, label) = match emoticon::emoticon_meta(event) {
                Some(meta) => {
                    let name = meta.name.trim();
                    let name = if name.is_empty() {
                        event.content.trim().to_string()
                    } else {
                        name.to_string()
                    };
                    (format!("emoticon:{}", meta.unique), name)
                }
                None => {
                    let text = event.content.trim().to_string();
                    (format!("emoji:{text}"), text)
                }
            };
            let content = if label.is_empty() {
                format!("[表情:{}]", event.content.trim())
            } else {
                format!("[表情:{label}]")
            };
            (format!("e:{identity}"), true, content)
        } else {
            let text = event.content.trim();
            if text.is_empty() {
                continue;
            }
            (format!("t:{text}"), false, text.to_string())
        };

        let group = groups.entry(key).or_insert_with(|| Group {
            is_emoticon,
            content,
            count: 0,
            first_at: event.timestamp,
            last_at: event.timestamp,
        });
        group.count += 1;
        group.first_at = group.first_at.min(event.timestamp);
        group.last_at = group.last_at.max(event.timestamp);
    }

    let mut ordered: Vec<Group> = groups.into_values().collect();
    ordered.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.first_at.cmp(&b.first_at))
            .then_with(|| a.content.cmp(&b.content))
    });
    let truncated = ordered.len() > MAX_DANMAKU_GROUPS;
    ordered.truncate(MAX_DANMAKU_GROUPS);

    let groups = ordered
        .into_iter()
        .map(|group| {
            json!({
                "type": if group.is_emoticon { "emoticon" } else { "danmaku" },
                "content": group.content,
                "count": group.count,
                "firstAtSecs": group.first_at,
                "lastAtSecs": group.last_at,
            })
        })
        .collect();

    DanmakuAggregate {
        groups,
        truncated,
        raw_count,
    }
}

// 全窗口按频次排序会淹没短时反应。另取峰值附近的匿名内容，给模型定位起因与回应。
fn append_peak_context(
    text: &mut String,
    events: &[DanmakuEvent],
    transcripts: &[TranscriptEntry],
    end: u64,
) {
    let start = end.saturating_sub(PEAK_WINDOW_SECONDS - 1);
    let before = start.saturating_sub(PEAK_WINDOW_SECONDS);
    text.push_str("\n[疑似热点] 以下是本窗口的局部摘录。结合上下文核实事件和观众反应，证据不足就简述当前话题。\n");
    for (label, from, to) in [
        ("升温前", before, start.saturating_sub(1)),
        ("集中反应", start, end),
    ] {
        let messages =
            aggregate_danmaku(events.iter().filter(|e| in_window(e.timestamp, from, to)));
        text.push_str(&format!("{label}：\n"));
        for entry in transcripts
            .iter()
            .filter(|entry| in_window(entry.timestamp as u64, from, to))
            .take(5)
        {
            text.push_str(&format!("- 字幕 {}\n", truncate_chars(&entry.text, 120)));
        }
        for group in messages.groups.iter().take(8) {
            let content = group["content"].as_str().unwrap_or_default();
            text.push_str(&format!(
                "- ×{} {}\n",
                group["count"],
                truncate_chars(content, 80)
            ));
        }
    }
}

/// 合并礼物（按名称+单价）、保留醒目留言、合并舰长；
/// 总条目数上限 60。
fn aggregate_gifts(events: &[DanmakuEvent]) -> GiftAggregate {
    struct GiftGroup {
        name: String,
        price: u32,
        count: u64,
        total_units: f64,
    }

    let mut gift_groups: HashMap<(String, u32), GiftGroup> = HashMap::new();
    let mut guard_counts: HashMap<String, u64> = HashMap::new();
    let mut super_chats: Vec<Value> = Vec::new();
    let mut raw_count = 0usize;

    for event in events {
        match event.event_type.as_str() {
            "gift" => {
                raw_count += 1;
                let name = event
                    .gift_name
                    .clone()
                    .map(|name| name.trim().to_string())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| event.event_type.clone());
                let price = event.price.unwrap_or(0);
                let count = event.count.unwrap_or(1) as u64;
                let group = gift_groups
                    .entry((name.clone(), price))
                    .or_insert_with(|| GiftGroup {
                        name,
                        price,
                        count: 0,
                        total_units: 0.0,
                    });
                group.count += count;
                group.total_units += price as f64 * count as f64;
            }
            "superChat" => {
                raw_count += 1;
                let mut item = json!({
                    "type": "super_chat",
                    "content": event.content.trim(),
                    "priceYuan": event.price.unwrap_or(0),
                    "timestampSecs": event.timestamp,
                });
                if let Some(translated) = event
                    .content_trans
                    .as_ref()
                    .map(|text| text.trim())
                    .filter(|text| !text.is_empty())
                {
                    item["translated"] = json!(translated);
                }
                super_chats.push(item);
            }
            "guard" => {
                raw_count += 1;
                let name = event
                    .gift_name
                    .clone()
                    .map(|name| name.trim().to_string())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| event.content.trim().to_string());
                let name = if name.is_empty() {
                    event.event_type.clone()
                } else {
                    name
                };
                let count = event.count.unwrap_or(1) as u64;
                *guard_counts.entry(name).or_insert(0) += count;
            }
            _ => {}
        }
    }

    let mut gifts: Vec<GiftGroup> = gift_groups.into_values().collect();
    gifts.sort_by(|a, b| {
        b.total_units
            .partial_cmp(&a.total_units)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.price.cmp(&b.price))
    });

    let mut guards: Vec<(String, u64)> = guard_counts.into_iter().collect();
    guards.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut entries: Vec<Value> = Vec::new();
    for gift in gifts {
        entries.push(json!({
            "type": "gift",
            "name": gift.name,
            "count": gift.count,
            "totalYuan": round2(gift.total_units / 1000.0),
        }));
    }
    entries.extend(super_chats);
    for (name, count) in guards {
        entries.push(json!({
            "type": "guard",
            "name": name,
            "count": count,
        }));
    }
    entries.truncate(MAX_GIFT_ENTRIES);

    GiftAggregate {
        entries,
        raw_count,
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

#[allow(clippy::too_many_arguments)]
fn build_feed_text(
    room_id: u64,
    uname: &str,
    room_title: &str,
    window_start: u64,
    window_end: u64,
    connected: bool,
    online_count: Option<u64>,
    watched_count: Option<u64>,
    like_count: Option<u64>,
    danmaku_per_minute: u32,
    danmaku: &DanmakuAggregate,
    gifts: &GiftAggregate,
    transcripts: &[TranscriptEntry],
    previous_transcript: Option<&TranscriptEntry>,
    include_transcript: bool,
    activity_entries: usize,
    recent_insights: &[Value],
    singing: &crate::stt::SingingSnapshot,
) -> String {
    let mut out = String::new();
    out.push_str("直播间片段（已匿名化，不含用户名/UID）\n");
    out.push_str(&format!(
        "直播间：{}（房间 {}）｜标题：{}\n",
        if uname.trim().is_empty() {
            "未知"
        } else {
            uname.trim()
        },
        room_id,
        if room_title.trim().is_empty() {
            "无标题"
        } else {
            room_title.trim()
        },
    ));
    out.push_str(&format!(
        "时间窗口：{} 秒（{} ~ {}）\n",
        window_end.saturating_sub(window_start),
        window_start,
        window_end
    ));
    out.push_str(&format!(
        "指标（仅供判断热度/节奏，不要在解读正文里复述数字）：连接={}｜在线={}｜看过={}｜点赞={}｜弹幕速率={}/分钟\n",
        if connected { "是" } else { "否" },
        format_opt(online_count),
        format_opt(watched_count),
        format_opt(like_count),
        danmaku_per_minute,
    ));

    if singing.active {
        use crate::stt::AudioActivityState;
        let label = match singing.state {
            AudioActivityState::Singing => "唱歌中",
            AudioActivityState::Interlude => "歌曲间奏",
            AudioActivityState::Music => "背景音乐",
            AudioActivityState::Speaking => "说话中",
            AudioActivityState::Silent => "静音",
            AudioActivityState::Idle => "空闲",
        };
        let mut line = format!("[声学状态] {label}（已持续 {}s）", singing.state_duration_secs);
        if let Some(db) = singing.relative_db {
            line.push_str(&format!("，相对说话音量 {db:+.1}dB"));
        }
        if singing.likely_bgm {
            line.push_str("，疑似背景播放/原唱");
        }
        if !singing.speech_baseline_ready
            && matches!(
                singing.state,
                AudioActivityState::Singing
                    | AudioActivityState::Interlude
                    | AudioActivityState::Music
            )
        {
            line.push_str("，说话响度基线校准中");
        }
        out.push_str(&line);
        out.push('\n');
    }

    out.push_str(&format!(
        "弹幕：原始 {} 条，合并后 {} 组{}\n",
        danmaku.raw_count,
        danmaku.groups.len(),
        if danmaku.truncated { "（已截断）" } else { "" }
    ));
    if danmaku.groups.is_empty() {
        out.push_str("（无弹幕）\n");
    } else {
        let show_time = include_transcript && !transcripts.is_empty();
        if show_time {
            out.push_str("每组的 +秒表示该弹幕首次出现的时间，相对窗口起点。\n");
        }
        for group in &danmaku.groups {
            let count = group.get("count").and_then(Value::as_u64).unwrap_or(0);
            let content = group.get("content").and_then(Value::as_str).unwrap_or("");
            if show_time {
                let first = group["firstAtSecs"].as_u64().unwrap_or(window_start);
                let offset = first.saturating_sub(window_start);
                out.push_str(&format!("- +{offset}s ×{count} {content}\n"));
            } else {
                out.push_str(&format!("- ×{count} {content}\n"));
            }
        }
    }

    out.push_str("礼物与醒目留言：\n");
    if gifts.entries.is_empty() {
        out.push_str("（无）\n");
    } else {
        for item in &gifts.entries {
            match item.get("type").and_then(Value::as_str).unwrap_or_default() {
                "gift" => {
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                    let count = item.get("count").and_then(Value::as_u64).unwrap_or(0);
                    let total = item
                        .get("totalYuan")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0);
                    out.push_str(&format!("- 礼物 {name} ×{count}，合计 {total:.2} 元\n"));
                }
                "super_chat" => {
                    let content = item.get("content").and_then(Value::as_str).unwrap_or("");
                    let price = item
                        .get("priceYuan")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    out.push_str(&format!("- SC ¥{price}：{content}"));
                    if let Some(translated) = item.get("translated").and_then(Value::as_str) {
                        out.push_str(&format!("（译：{translated}）"));
                    }
                    out.push('\n');
                }
                "guard" => {
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                    let count = item.get("count").and_then(Value::as_u64).unwrap_or(0);
                    out.push_str(&format!("- 舰长 {name} ×{count}\n"));
                }
                _ => {}
            }
        }
    }

    out.push_str(&format!("进场：{activity_entries} 次\n"));

    if include_transcript {
        out.push_str("语音字幕（ASR 自动转写，可能误听；+秒为相对窗口起点的定稿时间，可能晚于实际发言）：\n");
        if transcripts.is_empty() {
            out.push_str("（无）\n");
        } else {
            if let Some(previous) = previous_transcript {
                out.push_str(&format!(
                    "上轮末句（仅供衔接）：{}\n",
                    truncate_chars(&previous.text, 120)
                ));
            }
            for entry in transcripts {
                let offset = (entry.timestamp.max(0) as u64).saturating_sub(window_start);
                out.push_str(&format!("- +{offset}s {}\n", entry.text));
            }
        }
    }

    if !recent_insights.is_empty() {
        out.push_str("最近 AI 解读：\n");
        for insight in recent_insights {
            let kind = insight
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("summary");
            let text = insight.get("text").and_then(Value::as_str).unwrap_or("");
            out.push_str(&format!("- [{kind}] {text}\n"));
        }
    }

    out
}

fn format_opt(value: Option<u64>) -> String {
    value
        .map(|number| number.to_string())
        .unwrap_or_else(|| "未知".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(value: Value) -> DanmakuEvent {
        serde_json::from_value(value).expect("event")
    }

    fn danmaku(content: &str, username: &str, timestamp: u64) -> DanmakuEvent {
        event(json!({
            "id": "1",
            "roomId": 1,
            "type": "danmaku",
            "username": username,
            "content": content,
            "timestamp": timestamp,
            "uid": 42,
            "color": 16777215,
            "guardLevel": 0,
            "isAdmin": false,
            "dmType": 0
        }))
    }

    fn sticker(content: &str, unique: &str, name: &str, username: &str, timestamp: u64) -> DanmakuEvent {
        event(json!({
            "id": "s",
            "roomId": 1,
            "type": "danmaku",
            "username": username,
            "content": content,
            "timestamp": timestamp,
            "uid": 42,
            "color": 16777215,
            "guardLevel": 0,
            "isAdmin": false,
            "dmType": 1,
            "emots": {
                "笑": { "emotion_unique": unique, "descript": name }
            }
        }))
    }

    fn gift(name: &str, price: u32, count: u32, username: &str, timestamp: u64) -> DanmakuEvent {
        event(json!({
            "id": "g",
            "roomId": 1,
            "type": "gift",
            "username": username,
            "content": format!("投喂 {name}"),
            "timestamp": timestamp,
            "uid": 42,
            "color": 16777215,
            "guardLevel": 0,
            "isAdmin": false,
            "dmType": 0,
            "giftName": name,
            "price": price,
            "count": count
        }))
    }

    fn super_chat(
        content: &str,
        price: u32,
        translated: Option<&str>,
        username: &str,
        timestamp: u64,
    ) -> DanmakuEvent {
        let mut value = json!({
            "id": "sc",
            "roomId": 1,
            "type": "superChat",
            "username": username,
            "content": content,
            "timestamp": timestamp,
            "uid": 42,
            "color": 16777215,
            "guardLevel": 0,
            "isAdmin": false,
            "dmType": 0,
            "giftName": "醒目留言",
            "price": price,
            "count": 1
        });
        if let Some(translated) = translated {
            value["contentTrans"] = json!(translated);
        }
        event(value)
    }

    fn guard(name: &str, count: u32, username: &str, timestamp: u64) -> DanmakuEvent {
        event(json!({
            "id": "guard",
            "roomId": 1,
            "type": "guard",
            "username": username,
            "content": format!("开通了 {name} ×{count}"),
            "timestamp": timestamp,
            "uid": 42,
            "color": 16777215,
            "guardLevel": 3,
            "isAdmin": false,
            "dmType": 0,
            "giftName": name,
            "price": 198000,
            "count": count
        }))
    }

    #[test]
    fn transcript_offsets_and_adjacent_context_are_scoped_to_the_stream() {
        let line = |time, epoch, text: &str| TranscriptEntry {
            text: text.into(),
            audio_ts_ms: 0,
            timestamp: time,
            epoch,
        };
        let before = line(98, 1, "不是今晚开");
        let after = line(104, 1, "播，是明天晚上八点");
        let entries = vec![before.clone(), after];
        assert!(transcript_window(entries.clone(), 100, 110, false).1.is_none());
        for other in [line(104, 2, "重连"), line(124, 1, "稍后")] {
            assert!(transcript_window(vec![before.clone(), other], 100, 130, true).1.is_none());
        }
        let (lines, previous) = transcript_window(entries, 100, 110, true);
        assert_eq!(lines.len(), 1);
        let chat = aggregate_danmaku(&[danmaku("几点开播", "alice", 102)]);
        let inactive_singing = crate::stt::SingingTracker::new().snapshot(Some(1), false, 110);
        let render = |enabled| build_feed_text(
            1, "主播", "直播", 100, 110, true, None, None, None, 0,
            &chat, &aggregate_gifts(&[]), &lines, previous.as_ref(), enabled, 0, &[],
            &inactive_singing,
        );
        let text = render(true);
        assert!(text.contains("+2s ×1 几点开播"));
        assert!(text.contains("上轮末句（仅供衔接）：不是今晚开\n- +4s 播，是明天晚上八点"));
        let chat_only = render(false);
        assert!(chat_only.contains("- ×1 几点开播"));
        assert!(!chat_only.contains("今晚") && !chat_only.contains("明天"));
    }

    #[test]
    fn peak_excerpt_separates_lead_in_and_reactions_without_identity() {
        let events = [
            danmaku("旧话题", "alice", 80),
            danmaku("最后一局", "alice", 90),
            danmaku("翻盘了", "bob", 91),
            danmaku("翻盘了", "carol", 100),
            danmaku("新话题", "alice", 101),
        ];
        let transcript = TranscriptEntry {
            text: "还剩一秒".into(),
            audio_ts_ms: 0,
            epoch: 1,
            timestamp: 85,
        };
        let mut text = String::new();
        append_peak_context(&mut text, &events, &[transcript], 100);
        assert!(text.contains("升温前：\n- 字幕 还剩一秒\n- ×1 最后一局"));
        assert!(text.contains("集中反应：\n- ×2 翻盘了"));
        assert!(!text.contains("旧话题"));
        assert!(!text.contains("新话题"));
        assert!(!text.contains("alice"));
        assert!(!text.contains("bob"));
    }

    #[test]
    fn merges_text_and_emoticons_without_identity() {
        let events = vec![
            danmaku("哈哈", "alice", 100),
            danmaku("哈哈", "bob", 105),
            danmaku("2333", "alice", 101),
            danmaku("👀", "alice", 102),
            danmaku("👀", "bob", 103),
            sticker("[笑]", "emoji_1", "笑", "alice", 104),
            sticker("[笑]", "emoji_1", "笑", "bob", 106),
            gift("小花花", 1000, 1, "alice", 107), // 非弹幕不参与
        ];
        let aggregate = aggregate_danmaku(&events);
        assert_eq!(aggregate.raw_count, 7);
        assert!(!aggregate.truncated);
        assert_eq!(aggregate.groups.len(), 4);

        assert_eq!(aggregate.groups[0]["type"], "danmaku");
        assert_eq!(aggregate.groups[0]["content"], "哈哈");
        assert_eq!(aggregate.groups[0]["count"], 2);
        assert_eq!(aggregate.groups[0]["firstAtSecs"], 100);
        assert_eq!(aggregate.groups[0]["lastAtSecs"], 105);

        let emoji = aggregate
            .groups
            .iter()
            .find(|group| group["content"] == "[表情:👀]")
            .expect("emoji group");
        assert_eq!(emoji["type"], "emoticon");
        assert_eq!(emoji["count"], 2);

        let emote = aggregate
            .groups
            .iter()
            .find(|group| group["content"] == "[表情:笑]")
            .expect("sticker group");
        assert_eq!(emote["type"], "emoticon");
        assert_eq!(emote["count"], 2);

        let serialized = serde_json::to_string(&aggregate.groups).expect("json");
        assert!(!serialized.contains("alice"));
        assert!(!serialized.contains("bob"));
        assert!(!serialized.contains("\"uid\""));
        assert!(!serialized.contains("username"));
    }

    #[test]
    fn caps_danmaku_groups_and_flags_truncation() {
        let events: Vec<DanmakuEvent> = (0..(MAX_DANMAKU_GROUPS + 10))
            .map(|index| danmaku(&format!("内容{index}"), "u", 100 + index as u64))
            .collect();
        let aggregate = aggregate_danmaku(&events);
        assert_eq!(aggregate.raw_count, MAX_DANMAKU_GROUPS + 10);
        assert_eq!(aggregate.groups.len(), MAX_DANMAKU_GROUPS);
        assert!(aggregate.truncated);
    }

    #[test]
    fn aggregates_gifts_super_chats_and_guards() {
        let events = vec![
            gift("小花花", 1000, 2, "alice", 10),
            gift("小花花", 1000, 3, "bob", 11),
            gift("辣条", 100, 4, "alice", 12),
            super_chat("加油", 30, Some("go"), "alice", 13),
            super_chat("再来", 50, None, "bob", 14),
            guard("舰长", 1, "alice", 15),
            guard("舰长", 2, "bob", 16),
            danmaku("哈哈", "alice", 17), // 非礼物不参与
        ];
        let aggregate = aggregate_gifts(&events);
        assert_eq!(aggregate.raw_count, 7);
        assert_eq!(aggregate.entries.len(), 5);

        let flower = aggregate
            .entries
            .iter()
            .find(|entry| entry["name"] == "小花花")
            .expect("flower");
        assert_eq!(flower["type"], "gift");
        assert_eq!(flower["count"], 5);
        assert_eq!(flower["totalYuan"], 5.0);

        let spicy = aggregate
            .entries
            .iter()
            .find(|entry| entry["name"] == "辣条")
            .expect("spicy");
        assert_eq!(spicy["count"], 4);
        assert_eq!(spicy["totalYuan"], 0.4);

        let chat = aggregate
            .entries
            .iter()
            .find(|entry| entry["content"] == "加油")
            .expect("sc");
        assert_eq!(chat["type"], "super_chat");
        assert_eq!(chat["priceYuan"], 30);
        assert_eq!(chat["translated"], "go");
        assert_eq!(chat["timestampSecs"], 13);

        let plain_chat = aggregate
            .entries
            .iter()
            .find(|entry| entry["content"] == "再来")
            .expect("sc 2");
        assert!(plain_chat.get("translated").is_none());

        let guard_entry = aggregate
            .entries
            .iter()
            .find(|entry| entry["type"] == "guard")
            .expect("guard");
        assert_eq!(guard_entry["name"], "舰长");
        assert_eq!(guard_entry["count"], 3);

        let serialized = serde_json::to_string(&aggregate.entries).expect("json");
        assert!(!serialized.contains("alice"));
        assert!(!serialized.contains("bob"));
        assert!(!serialized.contains("\"uid\""));
    }

    #[test]
    fn total_event_count_sums_raw_events_and_included_transcripts() {
        let danmaku_events = vec![
            danmaku("哈哈", "a", 1),
            danmaku("👀", "a", 2),
            danmaku("2333", "b", 3),
        ];
        let gift_events = vec![gift("小花花", 1000, 2, "a", 4), guard("舰长", 1, "b", 5)];
        let danmaku_aggregate = aggregate_danmaku(&danmaku_events);
        let gift_aggregate = aggregate_gifts(&gift_events);
        assert_eq!(total_event_count(&danmaku_aggregate, &gift_aggregate, 4), 9);
        assert_eq!(total_event_count(&danmaku_aggregate, &gift_aggregate, 0), 5);
    }

    #[test]
    fn earliest_buffer_timestamp_uses_oldest_buffered_event() {
        let mut context = crate::ai::context::LiveContext::new();
        context.push(&danmaku("a", "u", 150));
        context.push(&gift("小花花", 1000, 1, "u", 120));
        assert_eq!(earliest_buffer_timestamp(&context, false), Some(120));
        assert_eq!(earliest_buffer_timestamp(&context, true), Some(120));

        let empty = crate::ai::context::LiveContext::new();
        assert_eq!(earliest_buffer_timestamp(&empty, true), None);

        let mut transcript_only = crate::ai::context::LiveContext::new();
        transcript_only.push_transcript("你好", 0, 0);
        assert_eq!(earliest_buffer_timestamp(&transcript_only, false), None);
        let now = now_secs().max(0) as u64;
        assert_eq!(earliest_buffer_timestamp(&transcript_only, true), Some(now));
    }

    #[test]
    fn truncate_chars_marks_long_text() {
        assert_eq!(truncate_chars("  你好  ", 10), "你好");
        let truncated = truncate_chars("一二三四五", 3);
        assert_eq!(truncated, "一二三…");
    }
}
