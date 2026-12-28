use crate::db;
use crate::models::room::Room;
use crate::AppState;
use rusqlite::params;
use std::collections::HashMap;

pub fn load_rooms(state: &AppState) -> Result<Vec<Room>, String> {
    db::with_connection(state, |connection| {
        let mut statement = connection
            .prepare(
                "SELECT room_id, uid, title, uname, cover, avatar, sort_order, last_live_start FROM rooms ORDER BY sort_order ASC, room_id DESC",
            )
            .map_err(|error| format!("准备查询房间列表失败: {error}"))?;

        let rows = statement
            .query_map([], |row| {
                Ok(Room {
                    id: row.get::<_, u64>(0)?.to_string(),
                    room_id: row.get(0)?,
                    uid: row.get(1)?,
                    title: row.get(2)?,
                    uname: row.get(3)?,
                    cover: row.get(4)?,
                    avatar: row.get(5)?,
                    sort_order: row.get(6)?,
                    last_live_start: row.get(7)?,
                })
            })
            .map_err(|error| format!("查询房间列表失败: {error}"))?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("读取房间列表失败: {error}"))
    })
}

pub fn get_room_display_info(state: &AppState, room_id: u64) -> Option<(String, String)> {
    db::with_connection(state, |connection| {
        connection
            .query_row(
                "SELECT uname, title FROM rooms WHERE room_id = ?1",
                params![room_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .map_err(|error| format!("查询房间信息失败: {error}"))
    })
    .ok()
}

pub fn get_room_uid(state: &AppState, room_id: u64) -> Option<u64> {
    db::with_connection(state, |connection| {
        connection
            .query_row(
                "SELECT uid FROM rooms WHERE room_id = ?1",
                params![room_id],
                |row| row.get::<_, Option<u64>>(0),
            )
            .map_err(|error| format!("查询房间主播 UID 失败: {error}"))
    })
    .ok()
    .flatten()
}

pub fn upsert_room(state: &AppState, room: &Room) -> Result<(), String> {
    db::with_connection(state, |connection| {
        connection
            .execute(
                r#"
                INSERT INTO rooms (room_id, uid, title, uname, cover, avatar, sort_order)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, COALESCE((SELECT MIN(sort_order) FROM rooms), 1) - 1)
                ON CONFLICT(room_id) DO UPDATE SET
                  uid = COALESCE(excluded.uid, rooms.uid),
                  -- 补充接口偶发失败（限频/风控静默降级）会拿到空串而非 NULL，
                  -- 空串同样视为"没有新数据"，保留库内旧值，待下次成功刷新再覆盖
                  title = CASE WHEN excluded.title = '' THEN rooms.title ELSE excluded.title END,
                  uname = CASE WHEN excluded.uname = '' THEN rooms.uname ELSE excluded.uname END,
                  cover = CASE WHEN excluded.cover IS NULL OR excluded.cover = '' THEN rooms.cover ELSE excluded.cover END,
                  avatar = CASE WHEN excluded.avatar IS NULL OR excluded.avatar = '' THEN rooms.avatar ELSE excluded.avatar END
                "#,
                params![room.room_id, room.uid, room.title, room.uname, room.cover, room.avatar],
            )
            .map_err(|error| format!("保存房间失败: {error}"))?;

        Ok(())
    })
}

/// 用库内已有记录补齐新拉取房间信息里的缺项（UID / 标题 / 昵称 / 封面 / 头像）。
///
/// 主播信息补取接口限频或降级时会返回空值：返回给前端的 `RoomInfo` 同样要保留
/// 旧值，不能因为这一次没拿到新头像就把已保存/已展示的头像清空。
pub fn fill_missing_room_fields(state: &AppState, room: &mut Room) -> Result<(), String> {
    let saved = load_rooms(state)?
        .into_iter()
        .find(|saved| saved.room_id == room.room_id);
    let Some(saved) = saved else {
        return Ok(());
    };
    if room.uid.is_none() {
        room.uid = saved.uid;
    }
    if room.title.trim().is_empty() {
        room.title = saved.title;
    }
    if room.uname.trim().is_empty() {
        room.uname = saved.uname;
    }
    if room
        .cover
        .as_deref()
        .is_none_or(|value| value.trim().is_empty())
    {
        room.cover = saved.cover;
    }
    if room
        .avatar
        .as_deref()
        .is_none_or(|value| value.trim().is_empty())
    {
        room.avatar = saved.avatar;
    }
    Ok(())
}

/// 回填各主播最近一次的开播起始时间（uid -> 秒级时间戳）。
/// 只更新与库内值不同的行：60s 轮询反复调用时绝大多数时候是零写入。
/// B 站接口对未开播房间不提供该信息，因此这里只增不删——下播后保留上一场的开播时间。
pub fn update_last_live_starts(state: &AppState, starts: &HashMap<u64, i64>) {
    if starts.is_empty() {
        return;
    }
    let result = db::with_connection(state, |connection| {
        let mut statement = connection
            .prepare(
                "UPDATE rooms SET last_live_start = ?1 WHERE uid = ?2 AND (last_live_start IS NULL OR last_live_start != ?1)",
            )
            .map_err(|error| format!("准备回填上次开播时间失败: {error}"))?;
        for (uid, start) in starts {
            statement
                .execute(params![start, uid])
                .map_err(|error| format!("回填上次开播时间失败: {error}"))?;
        }
        Ok(())
    });
    // 回填只是展示辅助，失败不影响主流程
    if let Err(error) = result {
        log::warn!("回填上次开播时间失败: {error}");
    }
}

/// 用批量开播状态里的实时标题刷新房间记录，返回是否真有标题发生变化。
///
/// 仅按 uid 匹配；空标题表示接口没给出可用值（未开播/轮播时常见），跳过它保留库内旧值。
/// 返回 true 时调用方应通知前端重新读取房间列表，否则列表会一直显示加入时的旧标题。
pub fn update_room_titles(state: &AppState, titles: &HashMap<u64, String>) -> bool {
    let titles: HashMap<u64, String> = titles
        .iter()
        .filter(|(_, title)| !title.trim().is_empty())
        .map(|(uid, title)| (*uid, title.clone()))
        .collect();
    if titles.is_empty() {
        return false;
    }
    let result = db::with_connection(state, |connection| {
        let mut statement = connection
            .prepare("UPDATE rooms SET title = ?1 WHERE uid = ?2 AND title != ?1")
            .map_err(|error| format!("准备刷新直播间标题失败: {error}"))?;
        let mut changed = 0usize;
        for (uid, title) in &titles {
            changed += statement
                .execute(params![title, uid])
                .map_err(|error| format!("刷新直播间标题失败: {error}"))?;
        }
        Ok(changed)
    });
    match result {
        Ok(changed) => changed > 0,
        Err(error) => {
            // 标题刷新只是展示辅助，失败不影响开播状态主流程
            log::warn!("刷新直播间标题失败: {error}");
            false
        }
    }
}

/// 按给定顺序重排房间（sort_order = 下标）。
/// 给定的应是完整显示顺序（直播中在前），之后直播状态变化时各组内仍按该自定义顺序排列。
pub fn reorder_rooms(state: &AppState, room_ids: &[u64]) -> Result<(), String> {
    db::with_connection(state, |connection| {
        let tx = connection
            .unchecked_transaction()
            .map_err(|error| format!("开启排序事务失败: {error}"))?;

        for (index, room_id) in room_ids.iter().enumerate() {
            tx.execute(
                "UPDATE rooms SET sort_order = ?1 WHERE room_id = ?2",
                params![index as i64, room_id],
            )
            .map_err(|error| format!("更新房间排序失败: {error}"))?;
        }

        tx.commit()
            .map_err(|error| format!("提交房间排序失败: {error}"))?;
        Ok(())
    })
}

pub fn remove_room(state: &AppState, room_id: u64) -> Result<(), String> {
    db::with_connection(state, |connection| {
        connection
            .execute("DELETE FROM rooms WHERE room_id = ?1", params![room_id])
            .map_err(|error| format!("删除房间失败: {error}"))?;
        Ok(())
    })
}
