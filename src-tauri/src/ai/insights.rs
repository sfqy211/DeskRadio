//! AI 解读结果（insights）：外部 MCP AI 或内置模型生成的解读，推送到弹幕窗 AI 标签页。
//!
//! 只在内存中按房间保存最近的若干条（环形缓冲），不落盘；切换应用即清空。

use crate::ai::context::now_secs;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

/// 每个房间保留的最大解读条数
pub const MAX_INSIGHTS_PER_ROOM: usize = 50;
/// 单条解读的最大字符数
pub const MAX_INSIGHT_CHARS: usize = 8000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiInsight {
    pub id: String,
    pub room_id: u64,
    /// Unix 秒
    pub created_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<u64>,
    /// "summary" | "note" | "alert"
    pub kind: String,
    pub text: String,
    /// "internal" | "mcp"
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum SummaryAction {
    Update,
    Skip,
    #[default]
    #[serde(other)]
    New,
}

fn normalize_text(text: &str) -> String {
    text.trim().chars().take(MAX_INSIGHT_CHARS).collect()
}

#[derive(Default)]
pub struct AiInsightStore {
    rooms: HashMap<u64, VecDeque<AiInsight>>,
    seq: u64,
}

impl AiInsightStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// 写入一条解读（文本会 trim 并截断到上限），返回实际保存的条目。
    pub fn push(
        &mut self,
        room_id: u64,
        kind: &str,
        text: &str,
        source: &str,
        model: Option<String>,
    ) -> AiInsight {
        self.seq = self.seq.wrapping_add(1);
        let created_at = now_secs().max(0) as u64;
        let insight = AiInsight {
            id: format!("insight-{room_id}-{created_at}-{}", self.seq),
            room_id,
            created_at,
            updated_at: None,
            kind: normalize_kind(Some(kind)),
            text: normalize_text(text),
            source: source.to_string(),
            model,
        };
        let queue = self.rooms.entry(room_id).or_default();
        if queue.len() >= MAX_INSIGHTS_PER_ROOM {
            queue.pop_front();
        }
        queue.push_back(insight.clone());
        insight
    }

    /// 只允许编辑调度器在本场记录的那条内置总结，MCP 插入的卡片不影响目标。
    pub(super) fn editable(&self, room_id: u64, id: &str) -> Option<&AiInsight> {
        self.rooms
            .get(&room_id)?
            .iter()
            .rev()
            .find(|item| item.id == id && item.source == "internal" && item.kind == "summary")
    }

    pub(super) fn apply_summary(
        &mut self,
        room_id: u64,
        previous: Option<&AiInsight>,
        action: SummaryAction,
        text: &str,
        model: &str,
    ) -> Option<AiInsight> {
        if action == SummaryAction::Skip || text.trim().is_empty() {
            return None;
        }
        if let Some(previous) = previous {
            // 模型请求期间可能已清空、淘汰或修订了原卡，丢弃基于过期正文的回复。
            let item = self
                .rooms
                .get_mut(&room_id)?
                .iter_mut()
                .rev()
                .find(|item| item.source == "internal" && item.kind == "summary")?;
            if item.id != previous.id
                || item.text != previous.text
                || item.updated_at != previous.updated_at
            {
                return None;
            }
            let text = normalize_text(text);
            if text == item.text {
                return None;
            }
            if action == SummaryAction::Update {
                item.text = text;
                item.updated_at = Some(now_secs().max(0) as u64);
                item.model = Some(model.to_string());
                return Some(item.clone());
            }
        }
        Some(self.push(
            room_id,
            "summary",
            text,
            "internal",
            Some(model.to_string()),
        ))
    }

    /// 某房间全部解读，最新在前。
    pub fn list(&self, room_id: u64) -> Vec<AiInsight> {
        self.rooms
            .get(&room_id)
            .map(|queue| queue.iter().rev().cloned().collect())
            .unwrap_or_default()
    }

    /// 最近 limit 条解读，最新在前。
    pub fn recent(&self, room_id: u64, limit: usize) -> Vec<AiInsight> {
        if limit == 0 {
            return Vec::new();
        }
        self.rooms
            .get(&room_id)
            .map(|queue| queue.iter().rev().take(limit).cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&mut self, room_id: u64) {
        self.rooms.remove(&room_id);
    }
}

/// 规范化解读类型：只允许 summary / note / alert，其余一律回落 summary。
pub fn normalize_kind(kind: Option<&str>) -> String {
    match kind
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("note") => "note".to_string(),
        Some("alert") => "alert".to_string(),
        _ => "summary".to_string(),
    }
}

/// 写入并推送给弹幕窗口的 AI 标签页（`ai-insight` 事件）；推送失败忽略。
pub fn push_and_emit(
    app: &tauri::AppHandle,
    state: &crate::AppState,
    room_id: u64,
    kind: &str,
    text: &str,
    source: &str,
    model: Option<String>,
) -> AiInsight {
    let insight = {
        let mut store = state
            .ai_insights
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        store.push(room_id, kind, text, source, model)
    };
    emit_insight(app, &insight);
    insight
}

pub(super) fn emit_insight(app: &tauri::AppHandle, insight: &AiInsight) {
    use tauri::Emitter;
    let _ = app.emit_to("danmaku", "ai-insight", insight);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_keep_the_same_card_and_do_not_move_mcp_messages() {
        use SummaryAction::*;
        let mut store = AiInsightStore::new();
        let first = store.apply_summary(1, None, New, "讨论怕输", "m").unwrap();
        let note = store.push(1, "note", "外部提醒", "mcp", None);
        assert!(store.editable(1, &note.id).is_none());
        assert!(store.editable(2, &first.id).is_none());
        let edited = store
            .apply_summary(1, Some(&first), Update, "讨论怕输，观众接梗", "m")
            .unwrap();
        assert_eq!(edited.id, first.id);
        assert_eq!(edited.created_at, first.created_at);
        assert!(edited.updated_at.is_some());
        assert_eq!(store.list(1)[0].id, note.id);
        assert_eq!(store.list(1)[1].text, edited.text);
        assert!(store
            .apply_summary(1, Some(&edited), Skip, "应忽略", "m")
            .is_none());
        assert!(store
            .apply_summary(1, Some(&edited), New, &edited.text, "m")
            .is_none());
        assert!(store
            .apply_summary(1, Some(&edited), Update, " ", "m")
            .is_none());
        let next = store
            .apply_summary(1, Some(&edited), New, "开始点歌", "m")
            .unwrap();
        assert_ne!(next.id, edited.id);
        assert_eq!(store.list(1).len(), 3);
    }

    #[test]
    fn stale_replies_cannot_overwrite_newer_text_or_restore_cleared_cards() {
        use SummaryAction::*;
        let mut store = AiInsightStore::new();
        let first = store.apply_summary(1, None, Update, "第一条", "m").unwrap();
        let updated = store
            .apply_summary(1, Some(&first), Update, "已更新", "m")
            .unwrap();
        assert!(store
            .apply_summary(1, Some(&first), Update, "迟到", "m")
            .is_none());
        assert_eq!(store.list(1)[0].text, "已更新");
        store.clear(1);
        assert!(store
            .apply_summary(1, Some(&updated), Update, "迟到", "m")
            .is_none());
        assert!(store.list(1).is_empty());
    }

    #[test]
    fn ring_caps_per_room_and_keeps_newest_first() {
        let mut store = AiInsightStore::new();
        let total = MAX_INSIGHTS_PER_ROOM + 5;
        for index in 0..total {
            store.push(100, "summary", &format!("第{index}条"), "mcp", None);
        }
        let items = store.list(100);
        assert_eq!(items.len(), MAX_INSIGHTS_PER_ROOM);
        assert_eq!(items[0].text, format!("第{}条", total - 1));
        assert_eq!(
            items.last().unwrap().text,
            format!("第{}条", total - MAX_INSIGHTS_PER_ROOM)
        );
        let unique_ids: std::collections::HashSet<_> =
            items.iter().map(|item| item.id.clone()).collect();
        assert_eq!(unique_ids.len(), MAX_INSIGHTS_PER_ROOM);
        assert!(store.list(999).is_empty());
    }

    #[test]
    fn recent_returns_newest_first_and_clear_removes_room() {
        let mut store = AiInsightStore::new();
        store.push(1, "summary", "一", "mcp", None);
        store.push(1, "note", "二", "internal", Some("model".to_string()));
        store.push(1, "alert", "三", "mcp", None);
        store.push(2, "summary", "别的房间", "mcp", None);

        let recent: Vec<String> = store
            .recent(1, 2)
            .into_iter()
            .map(|item| item.text)
            .collect();
        assert_eq!(recent, vec!["三".to_string(), "二".to_string()]);
        assert!(store.recent(1, 0).is_empty());

        store.clear(1);
        assert!(store.list(1).is_empty());
        assert_eq!(store.list(2).len(), 1);
    }

    #[test]
    fn normalizes_kind_values() {
        assert_eq!(normalize_kind(None), "summary");
        assert_eq!(normalize_kind(Some("")), "summary");
        assert_eq!(normalize_kind(Some("unknown")), "summary");
        assert_eq!(normalize_kind(Some("note")), "note");
        assert_eq!(normalize_kind(Some(" ALERT ")), "alert");
        assert_eq!(normalize_kind(Some("summary")), "summary");
    }

    #[test]
    fn trims_and_truncates_text() {
        let mut store = AiInsightStore::new();
        let trimmed = store.push(1, "summary", "  hello  ", "mcp", None);
        assert_eq!(trimmed.text, "hello");
        assert_eq!(trimmed.kind, "summary");
        assert_eq!(trimmed.source, "mcp");
        assert!(trimmed.model.is_none());

        let long = "字".repeat(MAX_INSIGHT_CHARS + 20);
        let truncated = store.push(1, "nonsense", &long, "internal", Some("m".into()));
        assert_eq!(truncated.kind, "summary");
        assert_eq!(truncated.text.chars().count(), MAX_INSIGHT_CHARS);
        assert_eq!(truncated.model.as_deref(), Some("m"));
    }
}
