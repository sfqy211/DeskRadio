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
    /// "summary" | "note" | "alert"
    pub kind: String,
    pub text: String,
    /// "internal" | "mcp"
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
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
        let trimmed = text.trim();
        let text = if trimmed.chars().count() > MAX_INSIGHT_CHARS {
            trimmed.chars().take(MAX_INSIGHT_CHARS).collect()
        } else {
            trimmed.to_string()
        };
        self.seq = self.seq.wrapping_add(1);
        let created_at = now_secs().max(0) as u64;
        let insight = AiInsight {
            id: format!("insight-{room_id}-{created_at}-{}", self.seq),
            room_id,
            created_at,
            kind: normalize_kind(Some(kind)),
            text,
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
    use tauri::Emitter;
    let _ = app.emit_to("danmaku", "ai-insight", &insight);
    insight
}

#[cfg(test)]
mod tests {
    use super::*;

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
