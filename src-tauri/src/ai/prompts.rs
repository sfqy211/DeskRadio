//! 提示词（AI 解读用）：全局与按直播间（UP 主）两级，存在主库 `ai_prompts` 表。
//!
//! 与 [`crate::ai::memory`] 对齐：scope + room_id 定位，global 的 room_id 恒为 0，
//! room 的 room_id 为直播间真实房间号。空内容表示删除该条。

use rusqlite::{params, Connection, OptionalExtension};

/// 单条提示词允许的最大字符数
pub const MAX_PROMPT_CHARS: usize = 4000;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptEntry {
    pub scope: String,
    pub room_id: u64,
    pub content: String,
    pub updated_at: u64,
    pub chars: usize,
}

/// 规范化 scope：global 强制 room_id=0；room 需要非零 room_id。
pub fn normalize_scope(scope: &str, room_id: u64) -> Result<(String, u64), String> {
    match scope {
        "global" => Ok(("global".to_string(), 0)),
        "room" => {
            if room_id == 0 {
                Err("room 提示词需要 roomId（用房间真实房间号）".to_string())
            } else {
                Ok(("room".to_string(), room_id))
            }
        }
        other => Err(format!("scope 只能是 global 或 room，收到 {other}")),
    }
}

fn entry_from(content: String, updated_at: i64, scope: String, room_id: u64) -> PromptEntry {
    let chars = content.chars().count();
    PromptEntry {
        scope,
        room_id,
        content,
        updated_at: updated_at.max(0) as u64,
        chars,
    }
}

pub fn get(conn: &Connection, scope: &str, room_id: u64) -> Result<Option<PromptEntry>, String> {
    let (scope, room_id) = normalize_scope(scope, room_id)?;
    conn.query_row(
        "SELECT content, updated_at FROM ai_prompts WHERE scope = ?1 AND room_id = ?2",
        params![scope, room_id as i64],
        |row| {
            let content: String = row.get(0)?;
            let updated_at: i64 = row.get(1)?;
            Ok(entry_from(content, updated_at, scope.clone(), room_id))
        },
    )
    .optional()
    .map_err(|error| format!("读取提示词失败: {error}"))
}

/// 覆盖写入。内容 trim 后为空则删除该行并返回空条目；超过上限返回错误。
pub fn set(
    conn: &Connection,
    scope: &str,
    room_id: u64,
    content: &str,
) -> Result<PromptEntry, String> {
    let (scope, room_id) = normalize_scope(scope, room_id)?;
    let content = content.trim();
    let now = crate::ai::context::now_secs().max(0) as u64;
    if content.is_empty() {
        conn.execute(
            "DELETE FROM ai_prompts WHERE scope = ?1 AND room_id = ?2",
            params![scope, room_id as i64],
        )
        .map_err(|error| format!("删除提示词失败: {error}"))?;
        return Ok(entry_from(String::new(), now as i64, scope, room_id));
    }
    let chars = content.chars().count();
    if chars > MAX_PROMPT_CHARS {
        return Err(format!(
            "提示词 {chars} 字，超过上限 {MAX_PROMPT_CHARS}；请压缩后再写"
        ));
    }
    conn.execute(
        "INSERT INTO ai_prompts (scope, room_id, content, updated_at) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT(scope, room_id) DO UPDATE SET content = excluded.content, updated_at = excluded.updated_at",
        params![scope, room_id as i64, content, now as i64],
    )
    .map_err(|error| format!("写入提示词失败: {error}"))?;
    Ok(entry_from(content.to_string(), now as i64, scope, room_id))
}

/// 一次取出 (global 内容, 当前房间内容)；缺失或 room_id=0 时对应项为空串。
pub fn load_pair(conn: &Connection, room_id: u64) -> Result<(String, String), String> {
    let global = get(conn, "global", 0)?
        .map(|entry| entry.content)
        .unwrap_or_default();
    let room = if room_id == 0 {
        String::new()
    } else {
        get(conn, "room", room_id)?
            .map(|entry| entry.content)
            .unwrap_or_default()
    };
    Ok((global, room))
}

pub fn list(conn: &Connection) -> Result<Vec<PromptEntry>, String> {
    let mut statement = conn
        .prepare(
            "SELECT scope, room_id, content, updated_at FROM ai_prompts ORDER BY updated_at DESC",
        )
        .map_err(|error| format!("读取提示词列表失败: {error}"))?;
    let rows = statement
        .query_map([], |row| {
            let scope: String = row.get(0)?;
            let room_id: i64 = row.get(1)?;
            let content: String = row.get(2)?;
            let updated_at: i64 = row.get(3)?;
            Ok(entry_from(
                content,
                updated_at,
                scope,
                room_id.max(0) as u64,
            ))
        })
        .map_err(|error| format!("读取提示词列表失败: {error}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("读取提示词列表失败: {error}"))
}

#[allow(dead_code)] // 保留给后续删除入口/测试使用
pub fn delete(conn: &Connection, scope: &str, room_id: u64) -> Result<bool, String> {
    let (scope, room_id) = normalize_scope(scope, room_id)?;
    let affected = conn
        .execute(
            "DELETE FROM ai_prompts WHERE scope = ?1 AND room_id = ?2",
            params![scope, room_id as i64],
        )
        .map_err(|error| format!("删除提示词失败: {error}"))?;
    Ok(affected > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().expect("memory db");
        conn.execute_batch(
            "CREATE TABLE ai_prompts (
                scope TEXT NOT NULL,
                room_id INTEGER NOT NULL DEFAULT 0,
                content TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (scope, room_id)
            );",
        )
        .expect("schema");
        conn
    }

    #[test]
    fn global_and_room_are_isolated_and_load_pair_reads_both() {
        let conn = db();
        set(&conn, "global", 0, "全局解读风格").expect("global");
        set(&conn, "room", 123, "关注主播的节奏").expect("room");

        assert_eq!(
            get(&conn, "global", 0).unwrap().unwrap().content,
            "全局解读风格"
        );
        assert_eq!(
            get(&conn, "room", 123).unwrap().unwrap().content,
            "关注主播的节奏"
        );
        assert!(get(&conn, "room", 456).unwrap().is_none());

        let (global, room) = load_pair(&conn, 123).expect("pair");
        assert_eq!(global, "全局解读风格");
        assert_eq!(room, "关注主播的节奏");

        let (global, room) = load_pair(&conn, 456).expect("missing room");
        assert_eq!(global, "全局解读风格");
        assert_eq!(room, "");
        let (global, room) = load_pair(&conn, 0).expect("room zero");
        assert_eq!(global, "全局解读风格");
        assert_eq!(room, "");
    }

    #[test]
    fn empty_content_deletes_row_and_returns_empty_entry() {
        let conn = db();
        set(&conn, "room", 1, "some prompt").expect("set");
        let cleared = set(&conn, "room", 1, "   ").expect("clear");
        assert_eq!(cleared.content, "");
        assert_eq!(cleared.chars, 0);
        assert_eq!(cleared.scope, "room");
        assert_eq!(cleared.room_id, 1);
        assert!(get(&conn, "room", 1).unwrap().is_none());
    }

    #[test]
    fn enforces_char_cap_and_validates_scope() {
        let conn = db();
        let big = "字".repeat(MAX_PROMPT_CHARS + 1);
        assert!(set(&conn, "global", 0, &big).is_err());
        let exact = "字".repeat(MAX_PROMPT_CHARS);
        let entry = set(&conn, "global", 0, &exact).expect("exact cap");
        assert_eq!(entry.chars, MAX_PROMPT_CHARS);

        assert!(set(&conn, "room", 0, "x").is_err());
        assert!(set(&conn, "nope", 1, "x").is_err());
        assert!(get(&conn, "room", 0).is_err());
        assert!(delete(&conn, "nope", 0).is_err());
        assert!(normalize_scope("global", 999).unwrap() == ("global".to_string(), 0));
    }

    #[test]
    fn list_and_delete_cover_all_rows() {
        let conn = db();
        set(&conn, "global", 0, "g").expect("global");
        set(&conn, "room", 9, "r").expect("room");
        let entries = list(&conn).expect("list");
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().any(|entry| entry.scope == "global"));
        assert!(entries.iter().any(|entry| entry.scope == "room" && entry.room_id == 9));

        assert!(delete(&conn, "room", 9).expect("delete"));
        assert!(!delete(&conn, "room", 9).expect("already gone"));
        assert_eq!(list(&conn).expect("list after").len(), 1);
    }
}
