//! 直播间表情包拉取与充电表情（Upower）补全。
//!
//! B 站 PC 网页端接口 `GetEmoticons?platform=pc` 会过滤掉移动端专属的充电表情（`pkg_type = 4`）。
//! 本模块在保留原有 PC 表情包列表的基础上：
//! 1. 追加移动端 `GetEmoticons` 请求（优先 `platform=android&mobi_app=android&build=8300300`，
//!    请求异常时回退 `platform=ios&build=84400100`），合并其中的充电表情与移动端独有包；
//! 2. 若仍未拿到充电表情包，再回退查询 UP 主充电权益接口
//!    `https://api.bilibili.com/x/upowerv2/gw/rights/guide`，按 `upower_[UPOWER_{uid}_{name}]`
//!    构造标准充电表情包并标注解锁状态（`perm`）。
//!
//! 所有充电表情包都会规范化为按房间隔离的确定性 `pkg_id`（`UPOWER_PKG_ID_BASE + room_id * 100 + slot`）
//! 且 `pkg_type = Some(4)`，避免在 SQLite `emoticon_packages(pkg_id PRIMARY KEY)` 中跨房间互相覆盖。

use crate::bili::api::BiliApiClient;
use crate::bili::credential::BiliCredential;
use crate::models::room::{Emoticon, EmoticonPackage};
use crate::AppState;
use reqwest::header::{COOKIE, ORIGIN, REFERER, USER_AGENT};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const GET_EMOTICONS_URL: &str =
    "https://api.live.bilibili.com/xlive/web-ucenter/v2/emoticon/GetEmoticons";
const UPOWER_RIGHTS_GUIDE_URL: &str = "https://api.bilibili.com/x/upowerv2/gw/rights/guide";
const ROOM_GET_INFO_URL: &str = "https://api.live.bilibili.com/room/v1/Room/get_info";

/// 充电表情专属 `pkg_type`（与 B 站移动端 GetEmoticons 保持一致）
pub const UPOWER_PKG_TYPE: u64 = 4;

/// 充电表情包的合成 `pkg_id` 基址：远高于 B 站真实 pkg_id，且远低于 JS `Number.MAX_SAFE_INTEGER` (9.007e15)。
const UPOWER_PKG_ID_BASE: u64 = 900_000_000_000_000;
const UPOWER_PKG_SLOTS_PER_ROOM: u64 = 100;

/// 表情包排序优先级（数字越小越靠前）：
/// 系统/emoji (0) → 房间专属/UP主大表情 (1) → 充电表情 (2) → 装扮/收藏集及其他 (3)
pub fn emoticon_sort_priority(pkg_type: Option<u64>) -> u8 {
    match pkg_type {
        Some(0) | Some(1) => 0,
        Some(2) | Some(3) => 1,
        Some(UPOWER_PKG_TYPE) => 2,
        _ => 3,
    }
}

/// 为指定房间的充电表情包生成确定性、跨房间不冲突的 `pkg_id`
pub fn upower_room_pkg_id(room_id: u64, slot: u64) -> u64 {
    UPOWER_PKG_ID_BASE
        .saturating_add(room_id.saturating_mul(UPOWER_PKG_SLOTS_PER_ROOM))
        .saturating_add(slot % UPOWER_PKG_SLOTS_PER_ROOM)
}

/// 判断一个表情包是否为充电表情包
pub fn is_upower_package(pkg: &EmoticonPackage) -> bool {
    if pkg.emoticons.is_empty() {
        return pkg.pkg_type == Some(UPOWER_PKG_TYPE);
    }
    pkg.emoticons.iter().any(|item| {
        item.emoticon_unique
            .as_deref()
            .is_some_and(is_upower_unique)
    })
}

fn is_upower_unique(unique: &str) -> bool {
    let trimmed = unique.trim();
    let Some(rest) = trimmed
        .get(..7)
        .filter(|prefix| prefix.eq_ignore_ascii_case("upower_"))
        .and_then(|_| trimmed.get(7..))
    else {
        return false;
    };
    let Some(bracketed) = rest.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return false;
    };
    let Some(after_tag) = bracketed
        .get(..7)
        .filter(|prefix| prefix.eq_ignore_ascii_case("UPOWER_"))
        .and_then(|_| bracketed.get(7..))
    else {
        return false;
    };
    let Some((digits, name)) = after_tag.split_once('_') else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && !name.is_empty()
}

/// 拉取房间完整表情包列表（PC 端基础包 + 移动端充电/独有包 + 充电权益兜底）。
pub async fn fetch_room_emoticons(
    state: &AppState,
    room_id: u64,
    credential: Option<BiliCredential>,
) -> Result<Vec<EmoticonPackage>, String> {
    if room_id == 0 && crate::bili::mock::is_enabled() {
        return Ok(Vec::new());
    }

    let api = BiliApiClient::new(
        state.proxy_client.clone(),
        credential.clone(),
        state.wbi_cache.clone(),
    );

    let pc_packages = api.get_emoticons(room_id).await?;
    let mut merged = normalize_upower_packages(pc_packages, room_id);

    let Some(cred) = credential.filter(|c| c.has_sessdata()) else {
        return Ok(merged);
    };

    // 1. 尝试通过移动端 GetEmoticons 参数拉取官方充电表情及移动端独有表情包
    let mobile_packages = match fetch_mobile_emoticons(
        &state.proxy_client,
        room_id,
        &cred,
        "android",
        Some("android"),
        "8300300",
    )
    .await
    {
        Ok(packages) => Some(packages),
        Err(android_err) => {
            log::warn!(
                "拉取安卓端直播表情失败（room_id={room_id}），尝试 iOS 参数回退: {android_err}"
            );
            match fetch_mobile_emoticons(
                &state.proxy_client,
                room_id,
                &cred,
                "ios",
                None,
                "84400100",
            )
            .await
            {
                Ok(packages) => Some(packages),
                Err(ios_err) => {
                    log::warn!("拉取 iOS 端直播表情失败（room_id={room_id}）: {ios_err}");
                    None
                }
            }
        }
    };

    if let Some(extra) = mobile_packages {
        merged = merge_mobile_packages(merged, extra, room_id);
    }

    // 2. 若移动端接口仍未返回充电表情包，回退查询 UP 主充电权益接口
    if !merged.iter().any(is_upower_package) {
        if let Some(up_mid) = resolve_room_uid(state, room_id, &cred).await {
            match fetch_upower_guide_package(&state.proxy_client, room_id, up_mid, &cred).await {
                Ok(Some(pkg)) => {
                    merged = merge_mobile_packages(merged, vec![pkg], room_id);
                }
                Ok(None) => {}
                Err(error) => {
                    log::warn!(
                        "拉取 UP 主充电权益表情失败（room_id={room_id}, up_mid={up_mid}）: {error}"
                    );
                }
            }
        }
    }

    Ok(merged)
}

async fn resolve_room_uid(
    state: &AppState,
    room_id: u64,
    credential: &BiliCredential,
) -> Option<u64> {
    if let Some(uid) = crate::room_store::get_room_uid(state, room_id).filter(|&u| u > 0) {
        return Some(uid);
    }

    let cookie = credential.cookie_header();
    let mut req = state
        .proxy_client
        .get(ROOM_GET_INFO_URL)
        .query(&[("room_id", room_id.to_string())])
        .header(USER_AGENT, BROWSER_USER_AGENT)
        .header(REFERER, format!("https://live.bilibili.com/{room_id}"));
    if !cookie.is_empty() {
        req = req.header(COOKIE, cookie);
    }

    let resp = req.send().await.ok()?;
    let json: Value = resp.json().await.ok()?;
    if json.get("code").and_then(Value::as_i64) != Some(0) {
        return None;
    }
    json.get("data")
        .and_then(|d| d.get("uid"))
        .and_then(value_as_u64)
        .filter(|&u| u > 0)
}

async fn fetch_mobile_emoticons(
    client: &reqwest::Client,
    room_id: u64,
    credential: &BiliCredential,
    platform: &str,
    mobi_app: Option<&str>,
    build: &str,
) -> Result<Vec<EmoticonPackage>, String> {
    let mut query = vec![
        ("platform", platform.to_string()),
        ("build", build.to_string()),
        ("room_id", room_id.to_string()),
    ];
    if let Some(app) = mobi_app {
        query.push(("mobi_app", app.to_string()));
    }

    let mut req = client
        .get(GET_EMOTICONS_URL)
        .query(&query)
        .header(USER_AGENT, BROWSER_USER_AGENT)
        .header(REFERER, format!("https://live.bilibili.com/{room_id}"))
        .header(ORIGIN, "https://live.bilibili.com");
    let cookie = credential.cookie_header();
    if !cookie.is_empty() {
        req = req.header(COOKIE, cookie);
    }

    let response = req
        .send()
        .await
        .map_err(|e| format!("请求移动端 GetEmoticons 失败: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("移动端 GetEmoticons HTTP {}", response.status()));
    }
    let payload: Value = response
        .json()
        .await
        .map_err(|e| format!("解析移动端 GetEmoticons JSON 失败: {e}"))?;

    parse_get_emoticons_response(&payload)
}

async fn fetch_upower_guide_package(
    client: &reqwest::Client,
    room_id: u64,
    up_mid: u64,
    credential: &BiliCredential,
) -> Result<Option<EmoticonPackage>, String> {
    let mut query = vec![("up_mid", up_mid.to_string())];
    if let Some(csrf) = credential.csrf().filter(|s| !s.is_empty()) {
        query.push(("csrf", csrf.to_string()));
    }

    let mut req = client
        .get(UPOWER_RIGHTS_GUIDE_URL)
        .query(&query)
        .header(USER_AGENT, BROWSER_USER_AGENT)
        .header(REFERER, format!("https://live.bilibili.com/{room_id}"))
        .header(ORIGIN, "https://live.bilibili.com");
    let cookie = credential.cookie_header();
    if !cookie.is_empty() {
        req = req.header(COOKIE, cookie);
    }

    let response = req
        .send()
        .await
        .map_err(|e| format!("请求充电权益接口失败: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("充电权益接口 HTTP {}", response.status()));
    }
    let payload: Value = response
        .json()
        .await
        .map_err(|e| format!("解析充电权益 JSON 失败: {e}"))?;

    parse_upower_rights_guide(&payload, room_id, up_mid)
}

fn parse_get_emoticons_response(payload: &Value) -> Result<Vec<EmoticonPackage>, String> {
    let code = payload.get("code").and_then(Value::as_i64).unwrap_or(-1);
    if code != 0 {
        let msg = payload
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("未知错误");
        return Err(format!("GetEmoticons 返回错误 {code}: {msg}"));
    }

    let packages = payload
        .get("data")
        .and_then(|d| d.get("data"))
        .and_then(Value::as_array)
        .ok_or_else(|| "GetEmoticons 缺少 data.data 字段".to_string())?;

    let mut result = Vec::with_capacity(packages.len());
    for raw_pkg in packages {
        if let Some(pkg) = parse_emoticon_package(raw_pkg) {
            result.push(pkg);
        }
    }
    Ok(result)
}

fn parse_emoticon_package(value: &Value) -> Option<EmoticonPackage> {
    let emoticons: Vec<Emoticon> = value
        .get("emoticons")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_emoticon).collect())
        .unwrap_or_default();

    Some(EmoticonPackage {
        pkg_id: value
            .get("pkg_id")
            .and_then(value_as_u64)
            .unwrap_or_default(),
        pkg_name: value
            .get("pkg_name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        pkg_type: value.get("pkg_type").and_then(value_as_u64),
        current_cover: value
            .get("current_cover")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(normalize_url),
        emoticons,
    })
}

fn parse_emoticon(value: &Value) -> Option<Emoticon> {
    let url = value
        .get("url")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;

    let emoticon_unique = value
        .get("emoticon_unique")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let emoji = value
        .get("emoji")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let descript = value
        .get("descript")
        .and_then(Value::as_str)
        .map(clean_upower_display_label)
        .or_else(|| emoji.as_deref().map(clean_upower_display_label));

    Some(Emoticon {
        emoji,
        descript,
        url: normalize_url(url),
        perm: value.get("perm").and_then(value_as_u64),
        emoticon_unique,
        emoticon_id: value.get("emoticon_id").and_then(value_as_u64),
        pkg_id: value.get("pkg_id").and_then(value_as_u64),
        height: value.get("height").and_then(value_as_u64),
        width: value.get("width").and_then(value_as_u64),
        is_dynamic: value.get("is_dynamic").and_then(value_as_u64),
        unlock_show_text: value
            .get("unlock_show_text")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        emoticon_options: value.get("emoticon_options").cloned(),
    })
}

/// 解析 `api.bilibili.com/x/upowerv2/gw/rights/guide` 返回的充电表情权益。
pub fn parse_upower_rights_guide(
    payload: &Value,
    room_id: u64,
    up_mid: u64,
) -> Result<Option<EmoticonPackage>, String> {
    let code = payload.get("code").and_then(Value::as_i64).unwrap_or(-1);
    if code != 0 {
        let msg = payload
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("未知错误");
        return Err(format!("充电权益接口返回错误 {code}: {msg}"));
    }

    let Some(rights) = payload
        .get("data")
        .and_then(|d| d.get("rights"))
        .and_then(Value::as_array)
    else {
        return Ok(None);
    };

    let pkg_id = upower_room_pkg_id(room_id, 0);
    let mut order: Vec<String> = Vec::new();
    let mut emotes_by_unique: HashMap<String, Emoticon> = HashMap::new();

    for right in rights {
        let Some(right_list) = right.get("right_list").and_then(Value::as_array) else {
            continue;
        };

        // 若该档位的 emote 项自身缺少 locked 字段，则回退参考同档位 medal 的 locked 状态
        let medal_unlocked = right_list
            .iter()
            .find(|item| item.get("right_type").and_then(Value::as_str) == Some("medal"))
            .and_then(|item| item.get("locked").and_then(Value::as_bool))
            .map(|locked| !locked);

        for item in right_list {
            if item.get("right_type").and_then(Value::as_str) != Some("emote") {
                continue;
            }
            let tier_unlocked = item
                .get("locked")
                .and_then(Value::as_bool)
                .map(|locked| !locked)
                .or(medal_unlocked)
                .unwrap_or(false);

            let Some(list) = item.get("list").and_then(Value::as_array) else {
                continue;
            };

            for raw in list {
                let Some(name) = raw
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let Some(icon) = raw
                    .get("icon")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };

                let unique = format!("upower_[UPOWER_{up_mid}_{name}]");
                let perm = if tier_unlocked { 1 } else { 0 };
                let unlock_show_text = if tier_unlocked {
                    None
                } else {
                    Some("充电解锁".to_string())
                };

                if let Some(existing) = emotes_by_unique.get_mut(&unique) {
                    // 同一表情若出现在多个充电档位中，只要任意档位已解锁即视为可用
                    if perm == 1 {
                        existing.perm = Some(1);
                        existing.unlock_show_text = None;
                    }
                    continue;
                }

                order.push(unique.clone());
                emotes_by_unique.insert(
                    unique.clone(),
                    Emoticon {
                        emoji: Some(name.to_string()),
                        descript: Some(name.to_string()),
                        url: normalize_url(icon),
                        perm: Some(perm),
                        emoticon_unique: Some(unique),
                        emoticon_id: raw.get("id").and_then(value_as_u64),
                        pkg_id: Some(pkg_id),
                        height: Some(162),
                        width: Some(162),
                        is_dynamic: Some(0),
                        unlock_show_text,
                        emoticon_options: None,
                    },
                );
            }
        }
    }

    if order.is_empty() {
        return Ok(None);
    }

    let emoticons: Vec<Emoticon> = order
        .into_iter()
        .filter_map(|key| emotes_by_unique.remove(&key))
        .collect();
    let current_cover = emoticons.first().map(|e| e.url.clone());

    Ok(Some(EmoticonPackage {
        pkg_id,
        pkg_name: "充电表情".to_string(),
        pkg_type: Some(UPOWER_PKG_TYPE),
        current_cover,
        emoticons,
    }))
}

fn normalize_upower_packages(
    packages: Vec<EmoticonPackage>,
    room_id: u64,
) -> Vec<EmoticonPackage> {
    let mut upower_slot = 0u64;
    packages
        .into_iter()
        .map(|mut pkg| {
            if is_upower_package(&pkg) {
                normalize_single_upower_package(&mut pkg, room_id, upower_slot);
                upower_slot += 1;
            }
            pkg
        })
        .collect()
}

fn normalize_single_upower_package(pkg: &mut EmoticonPackage, room_id: u64, slot: u64) {
    let scoped_id = upower_room_pkg_id(room_id, slot);
    pkg.pkg_id = scoped_id;
    pkg.pkg_type = Some(UPOWER_PKG_TYPE);
    if pkg.pkg_name.trim().is_empty() {
        pkg.pkg_name = "充电表情".to_string();
    }
    if pkg
        .current_cover
        .as_deref()
        .is_none_or(|s| s.trim().is_empty())
    {
        pkg.current_cover = pkg.emoticons.first().map(|e| e.url.clone());
    }
    for emote in &mut pkg.emoticons {
        emote.pkg_id = Some(scoped_id);
        if let Some(desc) = emote.descript.as_deref() {
            emote.descript = Some(clean_upower_display_label(desc));
        }
        if emote.perm == Some(0)
            && emote
                .unlock_show_text
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
        {
            emote.unlock_show_text = Some("充电解锁".to_string());
        }
    }
}

/// 将移动端额外拉取到的表情包合并进基础 PC 表情包列表：
/// - 充电表情包规范化为 `pkg_type = 4` 与房间隔离 `pkg_id`；
/// - 非充电包按 `pkg_id` 与已有 `emoticon_unique` 去重，避免重复注入 PC 端已有的包。
pub fn merge_mobile_packages(
    mut base: Vec<EmoticonPackage>,
    mobile: Vec<EmoticonPackage>,
    room_id: u64,
) -> Vec<EmoticonPackage> {
    let mut existing_pkg_ids: HashSet<u64> = base.iter().map(|p| p.pkg_id).collect();
    let mut existing_uniques: HashSet<String> = base
        .iter()
        .flat_map(|p| p.emoticons.iter())
        .filter_map(|e| e.emoticon_unique.clone())
        .collect();
    let mut upower_slot: u64 = base.iter().filter(|p| is_upower_package(p)).count() as u64;

    for mut pkg in mobile {
        if pkg.emoticons.is_empty() {
            continue;
        }

        let pkg_uniques: Vec<&str> = pkg
            .emoticons
            .iter()
            .filter_map(|e| e.emoticon_unique.as_deref())
            .collect();
        let all_known = !pkg_uniques.is_empty()
            && pkg_uniques
                .iter()
                .all(|unique| existing_uniques.contains(*unique));
        if all_known {
            continue;
        }

        if is_upower_package(&pkg) {
            normalize_single_upower_package(&mut pkg, room_id, upower_slot);
            upower_slot += 1;
        } else {
            if existing_pkg_ids.contains(&pkg.pkg_id) {
                continue;
            }
            pkg.emoticons.retain(|emote| {
                emote
                    .emoticon_unique
                    .as_deref()
                    .is_none_or(|unique| !existing_uniques.contains(unique))
            });
            if pkg.emoticons.is_empty() {
                continue;
            }
        }

        existing_pkg_ids.insert(pkg.pkg_id);
        for emote in &pkg.emoticons {
            if let Some(unique) = &emote.emoticon_unique {
                existing_uniques.insert(unique.clone());
            }
        }
        base.push(pkg);
    }

    base
}

/// 将 `[UPOWER_12345_比心]` 或 `upower_[UPOWER_12345_比心]` 清理为可读展示名 `比心`；
/// 非充电格式文案原样返回。
pub fn clean_upower_display_label(raw: &str) -> String {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix("upower_")
        .or_else(|| trimmed.strip_prefix("UPOWER_"))
        .unwrap_or(trimmed);
    if let Some(bracketed) = inner.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        if let Some(rest) = bracketed.strip_prefix("UPOWER_") {
            if let Some((digits, name)) = rest.split_once('_') {
                if !digits.is_empty()
                    && digits.bytes().all(|b| b.is_ascii_digit())
                    && !name.is_empty()
                {
                    return name.to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

fn normalize_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        trimmed.to_string()
    }
}

fn value_as_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|n| u64::try_from(n).ok()))
        .or_else(|| value.as_str().and_then(|s| s.parse::<u64>().ok()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_upower_rights_guide_locked_and_unlocked() {
        let payload = json!({
            "code": 0,
            "data": {
                "rights": [
                    {
                        "level_type": 10,
                        "right_list": [
                            {
                                "right_type": "emote",
                                "locked": true,
                                "list": [
                                    {
                                        "id": 133542,
                                        "name": "比心",
                                        "icon": "http://i0.hdslb.com/bfs/garb/a.png"
                                    },
                                    {
                                        "id": 133543,
                                        "name": "OK",
                                        "icon": "//i0.hdslb.com/bfs/garb/b.png"
                                    }
                                ]
                            },
                            {
                                "right_type": "medal",
                                "locked": true,
                                "list": [{ "fans_name": "脆鲨" }]
                            }
                        ]
                    },
                    {
                        "level_type": 30,
                        "right_list": [
                            {
                                "right_type": "emote",
                                "locked": false,
                                "list": [
                                    {
                                        "id": 133543,
                                        "name": "OK",
                                        "icon": "https://i0.hdslb.com/bfs/garb/b.png"
                                    },
                                    {
                                        "id": 133544,
                                        "name": "冲",
                                        "icon": "https://i0.hdslb.com/bfs/garb/c.png"
                                    }
                                ]
                            }
                        ]
                    }
                ]
            }
        });

        let pkg = parse_upower_rights_guide(&payload, 21452505, 434334701)
            .expect("should parse")
            .expect("should produce package");

        assert_eq!(pkg.pkg_id, upower_room_pkg_id(21452505, 0));
        assert_eq!(pkg.pkg_type, Some(UPOWER_PKG_TYPE));
        assert_eq!(pkg.pkg_name, "充电表情");
        assert_eq!(pkg.emoticons.len(), 3);

        // 比心仅在未解锁档位 -> perm = 0
        assert_eq!(
            pkg.emoticons[0].emoticon_unique.as_deref(),
            Some("upower_[UPOWER_434334701_比心]")
        );
        assert_eq!(pkg.emoticons[0].perm, Some(0));
        assert_eq!(pkg.emoticons[0].unlock_show_text.as_deref(), Some("充电解锁"));
        assert_eq!(pkg.emoticons[0].url, "https://i0.hdslb.com/bfs/garb/a.png");

        // OK 同时在未解锁与已解锁档位 -> 已解锁优先，perm = 1
        assert_eq!(
            pkg.emoticons[1].emoticon_unique.as_deref(),
            Some("upower_[UPOWER_434334701_OK]")
        );
        assert_eq!(pkg.emoticons[1].perm, Some(1));
        assert_eq!(pkg.emoticons[1].unlock_show_text, None);
        assert_eq!(pkg.emoticons[1].url, "https://i0.hdslb.com/bfs/garb/b.png");

        // 冲在已解锁档位 -> perm = 1
        assert_eq!(
            pkg.emoticons[2].emoticon_unique.as_deref(),
            Some("upower_[UPOWER_434334701_冲]")
        );
        assert_eq!(pkg.emoticons[2].perm, Some(1));
    }

    #[test]
    fn merges_mobile_upower_without_duplicating_pc_or_colliding_pkg_id() {
        let pc = vec![EmoticonPackage {
            pkg_id: 100,
            pkg_name: "通用表情".to_string(),
            pkg_type: Some(1),
            current_cover: None,
            emoticons: vec![Emoticon {
                emoji: Some("赞".to_string()),
                descript: Some("赞".to_string()),
                url: "https://i0.hdslb.com/a.png".to_string(),
                perm: Some(1),
                emoticon_unique: Some("official_147".to_string()),
                emoticon_id: Some(147),
                pkg_id: Some(100),
                height: Some(162),
                width: Some(162),
                is_dynamic: Some(0),
                unlock_show_text: None,
                emoticon_options: None,
            }],
        }];

        let mobile = vec![
            // 与 PC 重复的通用表情包
            pc[0].clone(),
            // 移动端返回的充电表情包，即使原始 pkg_id 与 PC 冲突 (100) 也会被隔离重映射
            EmoticonPackage {
                pkg_id: 100,
                pkg_name: "充电专属表情".to_string(),
                pkg_type: Some(4),
                current_cover: None,
                emoticons: vec![Emoticon {
                    emoji: Some("[UPOWER_434334701_比心]".to_string()),
                    descript: Some("[UPOWER_434334701_比心]".to_string()),
                    url: "https://i0.hdslb.com/upower.png".to_string(),
                    perm: Some(1),
                    emoticon_unique: Some("upower_[UPOWER_434334701_比心]".to_string()),
                    emoticon_id: Some(133542),
                    pkg_id: Some(100),
                    height: Some(162),
                    width: Some(162),
                    is_dynamic: Some(0),
                    unlock_show_text: None,
                    emoticon_options: None,
                }],
            },
        ];

        let merged = merge_mobile_packages(pc, mobile, 21452505);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].pkg_id, 100);
        assert_eq!(merged[1].pkg_id, upower_room_pkg_id(21452505, 0));
        assert_eq!(merged[1].pkg_type, Some(4));
        assert_eq!(merged[1].emoticons[0].descript.as_deref(), Some("比心"));
        assert_eq!(
            merged[1].emoticons[0].emoticon_unique.as_deref(),
            Some("upower_[UPOWER_434334701_比心]")
        );
        // 不同房间生成不同的 pkg_id，且在 JS 安全整数范围内
        assert_ne!(upower_room_pkg_id(21452505, 0), upower_room_pkg_id(22637261, 0));
        assert!(upower_room_pkg_id(1_999_999_999, 99) < 9_007_199_254_740_991);
    }

    #[test]
    fn cleans_upower_display_labels() {
        assert_eq!(clean_upower_display_label("[UPOWER_434334701_比心]"), "比心");
        assert_eq!(
            clean_upower_display_label("upower_[UPOWER_434334701_拜托_拜托]"),
            "拜托_拜托"
        );
        assert_eq!(clean_upower_display_label("比心"), "比心");
        assert_eq!(clean_upower_display_label("[doge]"), "[doge]");
    }

    #[test]
    fn distinguishes_regular_garb_from_genuine_upower_packages() {
        let make_emote = |unique: &str, name: &str, pkg_id: u64| Emoticon {
            emoji: Some(name.to_string()),
            descript: Some(name.to_string()),
            url: "https://i0.hdslb.com/bfs/garb/test.png".to_string(),
            perm: Some(1),
            emoticon_unique: Some(unique.to_string()),
            emoticon_id: Some(1),
            pkg_id: Some(pkg_id),
            height: Some(162),
            width: Some(162),
            is_dynamic: Some(0),
            unlock_show_text: None,
            emoticon_options: None,
        };

        let garb_type_5 = EmoticonPackage {
            pkg_id: 4002,
            pkg_name: "装扮表情".to_string(),
            pkg_type: Some(5),
            current_cover: None,
            emoticons: vec![
                make_emote("upower_[doge_金箍]", "金箍", 4002),
                make_emote("upower_[笑哭]", "笑哭", 4002),
            ],
        };
        let garb_type_4 = EmoticonPackage {
            pkg_id: 5813,
            pkg_name: "装扮表情".to_string(),
            pkg_type: Some(4),
            current_cover: None,
            emoticons: vec![make_emote("upower_[岁己收藏集表情包_好耶]", "好耶", 5813)],
        };
        let genuine_upower = EmoticonPackage {
            pkg_id: 999,
            pkg_name: "充电表情".to_string(),
            pkg_type: Some(4),
            current_cover: None,
            emoticons: vec![make_emote("upower_[UPOWER_1298779265_品]", "品", 999)],
        };

        assert!(!is_upower_package(&garb_type_5));
        assert!(!is_upower_package(&garb_type_4));
        assert!(is_upower_package(&genuine_upower));

        let normalized = normalize_upower_packages(
            vec![garb_type_5.clone(), garb_type_4.clone(), genuine_upower],
            1713546334,
        );
        assert_eq!(normalized[0].pkg_id, 4002);
        assert_eq!(normalized[0].pkg_type, Some(5));
        assert_eq!(normalized[1].pkg_id, 5813);
        assert_eq!(normalized[1].pkg_type, Some(4));
        assert_eq!(normalized[2].pkg_id, upower_room_pkg_id(1713546334, 0));
        assert_eq!(normalized[2].pkg_type, Some(4));

        // 移动端合并时，普通装扮表情保留原始 pkg_id 与 pkg_type，不占用充电槽位
        let merged = merge_mobile_packages(
            vec![],
            vec![garb_type_5, garb_type_4],
            1713546334,
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].pkg_id, 4002);
        assert_eq!(merged[0].pkg_type, Some(5));
        assert_eq!(merged[1].pkg_id, 5813);
        assert_eq!(merged[1].pkg_type, Some(4));
        assert!(!merged.iter().any(is_upower_package));
    }

    #[test]
    fn mobile_non_upower_merge_filters_overlapping_uniques() {
        let make_emote = |unique: &str, pkg_id: u64| Emoticon {
            emoji: Some(unique.to_string()),
            descript: Some(unique.to_string()),
            url: "https://i0.hdslb.com/a.png".to_string(),
            perm: Some(1),
            emoticon_unique: Some(unique.to_string()),
            emoticon_id: Some(1),
            pkg_id: Some(pkg_id),
            height: Some(162),
            width: Some(162),
            is_dynamic: Some(0),
            unlock_show_text: None,
            emoticon_options: None,
        };

        let base = vec![EmoticonPackage {
            pkg_id: 4002,
            pkg_name: "装扮表情".to_string(),
            pkg_type: Some(5),
            current_cover: None,
            emoticons: vec![make_emote("upower_[doge_金箍]", 4002)],
        }];
        let mobile = vec![EmoticonPackage {
            pkg_id: 5000,
            pkg_name: "装扮表情".to_string(),
            pkg_type: Some(5),
            current_cover: None,
            emoticons: vec![
                make_emote("upower_[doge_金箍]", 5000),
                make_emote("upower_[笑哭]", 5000),
            ],
        }];

        let merged = merge_mobile_packages(base, mobile, 1713546334);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].emoticons.len(), 1);
        assert_eq!(merged[1].pkg_id, 5000);
        assert_eq!(merged[1].emoticons.len(), 1);
        assert_eq!(
            merged[1].emoticons[0].emoticon_unique.as_deref(),
            Some("upower_[笑哭]")
        );
    }
}
