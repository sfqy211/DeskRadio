use crate::db;
use crate::models::room::{Emoticon, EmoticonPackage};
use crate::AppState;
use rusqlite::{params, Connection};

pub fn load_room_packages(
    state: &AppState,
    room_id: u64,
    account_id: &str,
) -> Vec<EmoticonPackage> {
    db::with_connection(state, |conn| {
        load_packages(conn, room_id, account_id).map_err(|e| e.to_string())
    })
    .unwrap_or_else(|e| {
        log::warn!("加载房间表情缓存失败: {e}");
        Vec::new()
    })
}

// id 是本地包实例，不能用 B 站的 pkg_id 或 emoticon_unique 跨账号、跨房间关联。
// 按写入顺序还原接口结果，保留空包和缺少发送标识的表情。
fn load_packages(
    conn: &Connection,
    room_id: u64,
    account_id: &str,
) -> rusqlite::Result<Vec<EmoticonPackage>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.pkg_id, p.pkg_name, p.pkg_type, p.current_cover,
                e.emoji, e.descript, e.url, e.perm, e.emoticon_unique, e.emoticon_id,
                e.height, e.width, e.is_dynamic, e.unlock_show_text, e.emoticon_options
         FROM cached_emoticon_packages p
         LEFT JOIN cached_emoticons e ON e.package_id = p.id
         WHERE p.room_id = ?1 AND p.account_id = ?2 ORDER BY p.id, e.rowid",
    )?;
    let mut rows = stmt.query(params![room_id, account_id])?;
    let mut packages = Vec::new();
    let mut last_id = None;
    while let Some(row) = rows.next()? {
        let id = row.get::<_, i64>(0)?;
        if last_id != Some(id) {
            packages.push(EmoticonPackage {
                pkg_id: row.get(1)?,
                pkg_name: row.get(2)?,
                pkg_type: row.get(3)?,
                current_cover: row.get(4)?,
                emoticons: Vec::new(),
            });
            last_id = Some(id);
        }
        if let Some(url) = row.get::<_, Option<String>>(7)? {
            let package = packages
                .last_mut()
                .expect("package initialized for this row");
            let options: Option<String> = row.get(15)?;
            package.emoticons.push(Emoticon {
                emoji: row.get(5)?,
                descript: row.get(6)?,
                url,
                perm: row.get(8)?,
                emoticon_unique: row.get(9)?,
                emoticon_id: row.get(10)?,
                pkg_id: Some(package.pkg_id),
                height: row.get(11)?,
                width: row.get(12)?,
                is_dynamic: row.get(13)?,
                unlock_show_text: row.get(14)?,
                emoticon_options: options.and_then(|v| serde_json::from_str(&v).ok()),
            });
        }
    }
    Ok(packages)
}

pub fn save_room_packages(
    state: &AppState,
    room_id: u64,
    account_id: &str,
    packages: &[EmoticonPackage],
) -> Result<(), String> {
    db::with_connection(state, |conn| {
        replace_packages(conn, room_id, account_id, packages)
            .map_err(|e| format!("保存房间表情失败: {e}"))
    })
}

/// 一次请求对应一个完整快照。包括空列表在内，只替换该房间、该发送账号的数据。
fn replace_packages(
    conn: &Connection,
    room_id: u64,
    account_id: &str,
    packages: &[EmoticonPackage],
) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM cached_emoticon_packages WHERE room_id = ?1 AND account_id = ?2",
        params![room_id, account_id],
    )?;
    {
        let mut insert_package = tx.prepare(
            "INSERT INTO cached_emoticon_packages
             (room_id, account_id, pkg_id, pkg_name, pkg_type, current_cover)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        let mut insert_emote = tx.prepare(
            "INSERT INTO cached_emoticons
             (package_id, emoticon_unique, emoji, descript, url, perm, emoticon_id,
              height, width, is_dynamic, unlock_show_text, emoticon_options)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        )?;
        for pkg in packages {
            let id = insert_package.insert(params![
                room_id,
                account_id,
                pkg.pkg_id,
                pkg.pkg_name,
                pkg.pkg_type,
                pkg.current_cover,
            ])?;
            for e in &pkg.emoticons {
                insert_emote.execute(params![
                    id,
                    e.emoticon_unique,
                    e.emoji,
                    e.descript,
                    e.url,
                    e.perm,
                    e.emoticon_id,
                    e.height,
                    e.width,
                    e.is_dynamic,
                    e.unlock_show_text,
                    e.emoticon_options.as_ref().map(|v| v.to_string()),
                ])?;
            }
        }
    }
    tx.commit()
}

enum ClearScope {
    Room(u64),
    RoomSpecific,
    All,
}

/// 清理缓存时仍按 URL 共享图片，避免删除其他房间或其他包正在使用的图片。
fn clear_packages(conn: &Connection, scope: ClearScope) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    let (filter, room_id) = match scope {
        ClearScope::Room(id) => ("room_id = ?1", Some(id)),
        ClearScope::RoomSpecific => ("pkg_type IN (2, 3, 4)", None),
        ClearScope::All => ("1", None),
    };
    let urls = tx
        .prepare(&format!(
            "SELECT DISTINCT url FROM cached_emoticons WHERE package_id IN
             (SELECT id FROM cached_emoticon_packages WHERE {filter})"
        ))?
        .query_map(rusqlite::params_from_iter(room_id), |row| {
            row.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    tx.execute(
        &format!("DELETE FROM cached_emoticon_packages WHERE {filter}"),
        rusqlite::params_from_iter(room_id),
    )?;
    {
        let mut delete_image = tx.prepare(
            "DELETE FROM image_cache WHERE url = ?1 AND NOT EXISTS
             (SELECT 1 FROM cached_emoticons WHERE url = ?1)",
        )?;
        for url in urls {
            delete_image.execute([url])?;
        }
    }
    tx.commit()
}

fn clear(state: &AppState, scope: ClearScope) -> Result<(), String> {
    db::with_connection(state, |conn| {
        clear_packages(conn, scope).map_err(|e| format!("清理表情缓存失败: {e}"))
    })
}

pub fn clear_room_emoticons(state: &AppState, room_id: u64) -> Result<(), String> {
    clear(state, ClearScope::Room(room_id))
}

pub fn clear_all(state: &AppState) -> Result<(), String> {
    clear(state, ClearScope::All)
}

pub fn clear_room_specific_emoticons(state: &AppState) -> Result<(), String> {
    clear(state, ClearScope::RoomSpecific)
}

/// 加载账号的收藏表情列表
pub fn load_favorites(state: &AppState, account_id: &str) -> Vec<Emoticon> {
    db::with_connection(state, |connection| {
        let mut stmt = connection
            .prepare(
                "SELECT emoticon_unique, url, descript, emoji, pkg_id \
                 FROM favorite_emoticons \
                 WHERE account_id = ?1 \
                 ORDER BY sort_order ASC, created_at ASC",
            )
            .map_err(|e| format!("准备查询收藏表情失败: {e}"))?;

        let rows: Vec<Emoticon> = stmt
            .query_map(params![account_id], |row| {
                Ok(Emoticon {
                    emoticon_unique: row.get(0)?,
                    url: row.get(1)?,
                    descript: row.get(2)?,
                    emoji: row.get(3)?,
                    pkg_id: row.get(4)?,
                    perm: None,
                    emoticon_id: None,
                    height: None,
                    width: None,
                    is_dynamic: None,
                    unlock_show_text: None,
                    emoticon_options: None,
                })
            })
            .map_err(|e| format!("查询收藏表情失败: {e}"))?
            .filter_map(|r| r.ok())
            .collect();

        Ok(rows)
    })
    .unwrap_or_default()
}

/// 添加收藏表情
pub fn add_favorite(state: &AppState, account_id: &str, emoticon: &Emoticon) -> Result<(), String> {
    let unique = emoticon.emoticon_unique.as_deref().unwrap_or("");
    if unique.is_empty() {
        return Err("表情标识为空".to_string());
    }
    let now = crate::bili::unix_secs() as i64;

    db::with_connection(state, |connection| {
        connection
            .execute(
                "INSERT OR IGNORE INTO favorite_emoticons \
             (account_id, emoticon_unique, url, descript, emoji, pkg_id, sort_order, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
                params![
                    account_id,
                    unique,
                    emoticon.url,
                    emoticon.descript,
                    emoticon.emoji,
                    emoticon.pkg_id,
                    now
                ],
            )
            .map_err(|e| format!("添加收藏失败: {e}"))?;
        Ok(())
    })
}

/// 移除收藏表情
pub fn remove_favorite(
    state: &AppState,
    account_id: &str,
    emoticon_unique: &str,
) -> Result<(), String> {
    db::with_connection(state, |connection| {
        connection
            .execute(
                "DELETE FROM favorite_emoticons WHERE account_id = ?1 AND emoticon_unique = ?2",
                params![account_id, emoticon_unique],
            )
            .map_err(|e| format!("移除收藏失败: {e}"))?;
        Ok(())
    })
}

/// 更新收藏排序
pub fn update_favorite_order(
    state: &AppState,
    account_id: &str,
    emoticon_unique: &str,
    sort_order: i32,
) -> Result<(), String> {
    db::with_connection(state, |connection| {
        connection.execute(
            "UPDATE favorite_emoticons SET sort_order = ?1 WHERE account_id = ?2 AND emoticon_unique = ?3",
            params![sort_order, account_id, emoticon_unique],
        )
        .map_err(|e| format!("更新排序失败: {e}"))?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn database() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::initialize_database(&conn).unwrap();
        conn
    }

    fn pack(perm: u64) -> EmoticonPackage {
        serde_json::from_value(json!({
            "pkgId": 123, "pkgType": 4, "pkgName": "充电表情",
            "currentCover": format!("cover-{perm}"),
            "emoticons": [{
                "pkgId": 123, "emoticonUnique": "upower_[UPOWER_42_晚安]",
                "url": "shared.png", "perm": perm,
                "unlockShowText": if perm == 0 { Some("专属") } else { None },
                "emoticonOptions": { "variant": perm }
            }]
        }))
        .unwrap()
    }

    fn assert_pack(conn: &Connection, room: u64, account: &str, perm: u64) {
        let loaded = load_packages(conn, room, account).unwrap();
        assert_eq!(json!(loaded), json!([pack(perm)]));
    }

    #[test]
    fn same_ids_keep_distinct_permissions_after_switch_refresh_and_restart() {
        let conn = database();
        replace_packages(&conn, 42, "a", &[pack(1)]).unwrap();
        replace_packages(&conn, 42, "b", &[pack(0)]).unwrap();
        replace_packages(&conn, 77, "a", &[pack(0)]).unwrap();
        db::initialize_database(&conn).unwrap();
        assert_pack(&conn, 42, "a", 1);
        assert_pack(&conn, 42, "b", 0);
        assert_pack(&conn, 77, "a", 0);
        assert!(load_packages(&conn, 77, "b").unwrap().is_empty());

        // 反向刷新和迟到写回均不能解锁另一个账号，也不能恢复已移除的包。
        replace_packages(&conn, 42, "a", &[pack(1)]).unwrap();
        assert_pack(&conn, 42, "b", 0);
        replace_packages(&conn, 42, "b", &[]).unwrap();
        assert!(load_packages(&conn, 42, "b").unwrap().is_empty());
        assert_pack(&conn, 42, "a", 1);
        assert_pack(&conn, 77, "a", 0);
    }

    #[test]
    fn failed_refresh_rolls_back_entire_snapshot() {
        let conn = database();
        replace_packages(&conn, 42, "a", &[pack(1)]).unwrap();
        conn.execute_batch(
            "CREATE TRIGGER simulate_failure BEFORE INSERT ON cached_emoticons
             BEGIN SELECT RAISE(ABORT, 'test'); END;",
        )
        .unwrap();
        assert!(replace_packages(&conn, 42, "a", &[pack(0)]).is_err());
        assert_pack(&conn, 42, "a", 1);
    }

    #[test]
    fn cleanup_preserves_shared_images_until_last_reference() {
        let conn = database();
        let mut general = pack(1);
        general.pkg_type = Some(1);
        general.pkg_name = "通用".to_owned();
        replace_packages(&conn, 42, "a", &[pack(0)]).unwrap();
        replace_packages(&conn, 42, "b", &[pack(1)]).unwrap();
        replace_packages(&conn, 77, "a", &[pack(0), general.clone()]).unwrap();
        conn.execute(
            "INSERT INTO image_cache VALUES ('shared.png', 'data', 0)",
            [],
        )
        .unwrap();
        let images = || {
            conn.query_row("SELECT COUNT(*) FROM image_cache", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        };
        clear_packages(&conn, ClearScope::Room(42)).unwrap();
        assert!(load_packages(&conn, 42, "a").unwrap().is_empty());
        assert!(load_packages(&conn, 42, "b").unwrap().is_empty());
        assert_eq!(images(), 1);
        clear_packages(&conn, ClearScope::RoomSpecific).unwrap();
        assert_eq!(
            json!(load_packages(&conn, 77, "a").unwrap()),
            json!([general])
        );
        assert_eq!(images(), 1);
        clear_packages(&conn, ClearScope::All).unwrap();
        assert_eq!(images(), 0);
        assert!(load_packages(&conn, 77, "a").unwrap().is_empty());
    }
}
