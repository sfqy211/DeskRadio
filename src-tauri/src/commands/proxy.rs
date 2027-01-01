use crate::AppState;
use base64::Engine;
use rusqlite::params;
use tauri::{Manager, State};

const MAX_BODY_BYTES: usize = 5 * 1024 * 1024; // 5 MB

/// Returns true if the host is a known Bilibili CDN / asset domain.
fn is_allowed_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h.ends_with(".hdslb.com")
        || h.ends_with(".bilibili.com")
        || h == "hdslb.com"
        || h == "bilibili.com"
}

fn host_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    rest.split(&['/', '?', '#'][..]).next()
}

/// 从缓存加载图片
fn load_from_cache(state: &AppState, url: &str) -> Option<String> {
    crate::db::with_connection(state, |connection| {
        let result = connection.query_row(
            "SELECT data_url FROM image_cache WHERE url = ?1",
            params![url],
            |row| row.get::<_, String>(0),
        );
        Ok(result.ok())
    })
    .ok()
    .flatten()
}

/// 保存图片到缓存
fn save_to_cache(state: &AppState, url: &str, data_url: &str) {
    let now = crate::bili::unix_secs() as i64;
    if let Err(e) = crate::db::with_connection(state, |connection| {
        connection.execute(
            "INSERT OR REPLACE INTO image_cache (url, data_url, updated_at) VALUES (?1, ?2, ?3)",
            params![url, data_url, now],
        )
        .map_err(|e| format!("保存图片缓存失败: {e}"))?;
        Ok(())
    }) {
        log::warn!("保存图片缓存失败: {e}");
    }
}

#[tauri::command]
pub async fn proxy_image(
    url: String,
    persistent: Option<bool>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    if let Some(level) = url.strip_prefix("wealth-level://") {
        let level = level
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=80).contains(n))
            .ok_or_else(|| format!("无效的荣耀等级: {level}"))?;
        let cache_key = format!("wealth-level://{level}");
        if let Some(cached) = load_from_cache(state.inner(), &cache_key) {
            return Ok(cached);
        }
        let path = app.path().resource_dir().map_err(|e| e.to_string())?
            .join("resources/wealth-level").join(format!("{level}.webp"));
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|e| format!("读取荣耀等级图标失败: {e}"))?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        let data_url = format!("data:image/webp;base64,{encoded}");
        save_to_cache(state.inner(), &cache_key, &data_url);
        return Ok(data_url);
    }

    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(format!("无效的图片 URL: {url}"));
    }

    let persistent = persistent.unwrap_or(false);

    // 持久模式：先查 SQLite 缓存
    if persistent {
        if let Some(cached) = load_from_cache(state.inner(), &url) {
            return Ok(cached);
        }
    }

    let host = host_of(&url).ok_or_else(|| format!("无法解析 URL 主机: {url}"))?;
    if !is_allowed_host(host) {
        return Err(format!("URL 不在白名单内: {host}"));
    }

    let response = state
        .proxy_client
        .get(&url)
        .header("Referer", crate::bili::BILI_REFERER)
        .send()
        .await
        .map_err(|error| format!("代理图片请求失败: {error}"))?;

    if !response.status().is_success() {
        return Err(format!("代理图片请求失败: {}", response.status()));
    }

    let content_length = response.content_length().unwrap_or(0);
    if content_length > MAX_BODY_BYTES as u64 {
        return Err(format!(
            "图片大小超过限制: {content_length} bytes (上限 {MAX_BODY_BYTES})"
        ));
    }

    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_string();

    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("读取图片数据失败: {error}"))?;

    if bytes.len() > MAX_BODY_BYTES {
        return Err(format!(
            "图片大小超过限制: {} bytes (上限 {MAX_BODY_BYTES})",
            bytes.len()
        ));
    }

    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let data_url = format!("data:{content_type};base64,{encoded}");

    // 持久模式：写入 SQLite 缓存
    if persistent {
        save_to_cache(state.inner(), &url, &data_url);
    }

    Ok(data_url)
}

/// 清理封面和头像缓存（保留固定资源和表情图片）
#[tauri::command]
pub async fn clear_image_cache(state: State<'_, AppState>) -> Result<(), String> {
    crate::db::with_connection(state.inner(), |connection| {
        connection
            .execute(
                "DELETE FROM image_cache \
                 WHERE url NOT LIKE 'wealth-level://%' \
                 AND NOT EXISTS (SELECT 1 FROM cached_emoticons e WHERE e.url = image_cache.url)",
                [],
            )
            .map_err(|e| format!("清理图片缓存失败: {e}"))?;
        Ok(())
    })
}

/// 获取缓存统计信息（排除固定资源）
#[tauri::command]
pub async fn get_cache_stats(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    crate::db::with_connection(state.inner(), |connection| {
        // 封面和头像缓存（排除固定资源和表情图片）
        let image_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM image_cache i \
                 WHERE i.url NOT LIKE 'wealth-level://%' \
                 AND NOT EXISTS (SELECT 1 FROM cached_emoticons e WHERE e.url = i.url)",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        let image_size: i64 = connection
            .query_row(
                "SELECT COALESCE(SUM(LENGTH(i.data_url)), 0) FROM image_cache i \
                 WHERE i.url NOT LIKE 'wealth-level://%' \
                 AND NOT EXISTS (SELECT 1 FROM cached_emoticons e WHERE e.url = i.url)",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);

        // 表情缓存统计（元数据 + 图片）
        let emoticon_pkg_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM cached_emoticon_packages", [], |row| row.get(0))
            .unwrap_or(0);
        let emoticon_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM cached_emoticons", [], |row| row.get(0))
            .unwrap_or(0);
        let emoticon_image_size: i64 = connection
            .query_row(
                "SELECT COALESCE(SUM(LENGTH(i.data_url)), 0) FROM image_cache i \
                 WHERE EXISTS (SELECT 1 FROM cached_emoticons e WHERE e.url = i.url)",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);

        Ok(serde_json::json!({
            "imageCount": image_count,
            "imageSize": image_size,
            "emoticonPkgCount": emoticon_pkg_count,
            "emoticonCount": emoticon_count,
            "emoticonImageSize": emoticon_image_size,
        }))
    })
}
