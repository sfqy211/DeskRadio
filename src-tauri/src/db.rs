use crate::AppState;
use rusqlite::Connection;
use std::fs;
use tauri::Manager;

pub fn open_database(app: &tauri::AppHandle) -> Result<Connection, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("获取应用数据目录失败: {error}"))?;

    fs::create_dir_all(&app_data_dir).map_err(|error| format!("创建应用数据目录失败: {error}"))?;

    // 文件名保持 bilidanmu.db：AppData 目录由 identifier 决定，改名后继续读取旧数据。
    let db_path = app_data_dir.join("bilidanmu.db");
    let connection =
        Connection::open(db_path).map_err(|error| format!("打开 SQLite 数据库失败: {error}"))?;

    initialize_database(&connection)?;
    Ok(connection)
}

pub(crate) fn initialize_database(connection: &Connection) -> Result<(), String> {
    connection
        .execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS app_metadata (
              key TEXT PRIMARY KEY,
              value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ai_memory (
              scope TEXT NOT NULL,
              room_id INTEGER NOT NULL DEFAULT 0,
              content TEXT NOT NULL,
              updated_at INTEGER NOT NULL,
              PRIMARY KEY (scope, room_id)
            );

            CREATE TABLE IF NOT EXISTS rooms (
              room_id INTEGER PRIMARY KEY,
              uid INTEGER,
              title TEXT NOT NULL,
              uname TEXT NOT NULL,
              cover TEXT
            );

            CREATE TABLE IF NOT EXISTS ai_models (
              id TEXT PRIMARY KEY,
              endpoint TEXT NOT NULL,
              model_name TEXT NOT NULL,
              notes TEXT,
              is_current INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS favorite_emoticons (
              account_id TEXT NOT NULL,
              emoticon_unique TEXT NOT NULL,
              url TEXT NOT NULL,
              descript TEXT,
              emoji TEXT,
              pkg_id INTEGER,
              sort_order INTEGER NOT NULL DEFAULT 0,
              created_at INTEGER NOT NULL,
              PRIMARY KEY (account_id, emoticon_unique)
            );

            CREATE TABLE IF NOT EXISTS image_cache (
              url TEXT PRIMARY KEY,
              data_url TEXT NOT NULL,
              updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS message_templates (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              title TEXT NOT NULL,
              content TEXT NOT NULL,
              created_at INTEGER NOT NULL
            );
            "#,
        )
        .map_err(|error| format!("初始化 SQLite 数据库失败: {error}"))?;

    // 迁移: 移除 rooms.is_live 列（直播状态改为实时查询，不再持久化）
    // SQLite 3.35+ 支持 DROP COLUMN，旧版本静默忽略
    let _ = connection.execute_batch("ALTER TABLE rooms DROP COLUMN is_live");

    // 迁移: 添加主播头像列
    let _ = connection.execute_batch("ALTER TABLE rooms ADD COLUMN avatar TEXT");

    // 迁移: 添加房间排序值列（拖拽排序）。ALTER 成功 = 列刚加上，此时为存量房间
    // 一次性编号：room_id 越大（添加越晚）sort_order 越小、排在前（对齐既有展示顺序）。
    // 只在该分支执行，避免每次启动都覆盖用户拖拽出的自定义顺序。
    if connection
        .execute_batch("ALTER TABLE rooms ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0")
        .is_ok()
    {
        let _ = connection.execute(
            "UPDATE rooms SET sort_order = (SELECT COUNT(*) FROM rooms AS r2 WHERE r2.room_id >= rooms.room_id)",
            [],
        );
    }

    // 迁移: 添加上次开播时间列（秒级时间戳；直播间列表展示"已播时长/上次直播"用）。
    // 值由开播状态轮询在观察到新场次时回填，B 站接口对未开播房间不提供该信息。
    let _ = connection.execute_batch("ALTER TABLE rooms ADD COLUMN last_live_start INTEGER");

    initialize_emoticon_cache(connection).map_err(|error| format!("初始化表情缓存失败: {error}"))
}

// 旧缓存只有房间到包的映射区分账号，权限已无法归属。只淘汰这三张缓存表，
// 保留收藏及图片。新表独立命名，旧版客户端重新打开同一数据库也不会写入新缓存。
fn initialize_emoticon_cache(connection: &Connection) -> rusqlite::Result<()> {
    let tx = connection.unchecked_transaction()?;
    let migrate: bool = tx.query_row(
        "SELECT NOT EXISTS (SELECT 1 FROM app_metadata
         WHERE key = 'emoticonCacheVersion' AND CAST(value AS INTEGER) >= 4)",
        [],
        |row| row.get(0),
    )?;
    if migrate {
        tx.execute_batch(
            "DROP TABLE IF EXISTS room_emoticon_packages;
             DROP TABLE IF EXISTS emoticons;
             DROP TABLE IF EXISTS emoticon_packages;
             INSERT OR REPLACE INTO app_metadata (key, value) VALUES ('emoticonCacheVersion', '4');",
        )?;
    }
    tx.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS cached_emoticon_packages (
          id INTEGER PRIMARY KEY,
          room_id INTEGER NOT NULL,
          account_id TEXT NOT NULL,
          pkg_id INTEGER NOT NULL,
          pkg_name TEXT NOT NULL,
          pkg_type INTEGER,
          current_cover TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_emoticon_scope
          ON cached_emoticon_packages(room_id, account_id);

        CREATE TABLE IF NOT EXISTS cached_emoticons (
          package_id INTEGER NOT NULL REFERENCES cached_emoticon_packages(id) ON DELETE CASCADE,
          emoticon_unique TEXT,
          emoji TEXT,
          descript TEXT,
          url TEXT NOT NULL,
          perm INTEGER,
          emoticon_id INTEGER,
          height INTEGER,
          width INTEGER,
          is_dynamic INTEGER,
          unlock_show_text TEXT,
          emoticon_options TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_emoticon_package ON cached_emoticons(package_id);
        CREATE INDEX IF NOT EXISTS idx_emoticon_url ON cached_emoticons(url);
        "#,
    )?;
    tx.commit()
}

pub fn with_connection<T, F>(state: &AppState, handler: F) -> Result<T, String>
where
    F: FnOnce(&Connection) -> Result<T, String>,
{
    let guard = state
        .db
        .lock()
        .map_err(|_| "获取 SQLite 连接锁失败".to_string())?;

    let connection = guard
        .as_ref()
        .ok_or_else(|| "SQLite 数据库尚未初始化".to_string())?;

    handler(connection)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_shared_emoticon_cache_preserving_favorites_and_images() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        initialize_database(&conn).expect("initial schema setup");

        conn.execute_batch(
            r#"
            DROP TABLE cached_emoticons;
            DROP TABLE cached_emoticon_packages;
            UPDATE app_metadata SET value = '3' WHERE key = 'emoticonCacheVersion';
            CREATE TABLE emoticon_packages (pkg_id INTEGER PRIMARY KEY);
            CREATE TABLE room_emoticon_packages (
              room_id INTEGER, account_id TEXT, pkg_id INTEGER REFERENCES emoticon_packages(pkg_id)
            );
            CREATE TABLE emoticons (
              emoticon_unique TEXT PRIMARY KEY, pkg_id INTEGER REFERENCES emoticon_packages(pkg_id), perm INTEGER
            );
            INSERT INTO emoticon_packages VALUES (123);
            INSERT INTO room_emoticon_packages VALUES (42, 'a', 123), (42, 'b', 123);
            INSERT INTO emoticons VALUES ('upower_[UPOWER_1_hi]', 123, 0);
            INSERT INTO favorite_emoticons (account_id, emoticon_unique, url, descript, emoji, pkg_id, sort_order, created_at)
                VALUES ('182587768', 'official_331', 'https://i0.hdslb.com/fav.png', '啊', '啊', 1, 0, 100);
            INSERT INTO image_cache (url, data_url, updated_at)
                VALUES ('https://i0.hdslb.com/fav.png', 'data:image/png;base64,AA==', 100);
            "#,
        )
        .expect("seed v3 cache");

        initialize_database(&conn).expect("run migration to v4");

        let ver: String = conn
            .query_row(
                "SELECT value FROM app_metadata WHERE key = 'emoticonCacheVersion'",
                [],
                |row| row.get(0),
            )
            .expect("query cache version");
        assert_eq!(ver, "4");

        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .expect("count rows")
        };
        for legacy in ["room_emoticon_packages", "emoticon_packages", "emoticons"] {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = ?1)",
                    [legacy],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(!exists);
        }
        assert_eq!(count("cached_emoticon_packages"), 0);
        assert_eq!(count("cached_emoticons"), 0);
        assert_eq!(count("favorite_emoticons"), 1);
        assert_eq!(count("image_cache"), 1);
    }
}
