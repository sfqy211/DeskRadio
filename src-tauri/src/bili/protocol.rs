//! 保留客户端原有协议入口，实现在共享核心中维护。

pub use danmaku_kit::protocol::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::message::{DanmakuEvent, Medal};
    use serde_json::json;

    #[test]
    fn client_paths_use_shared_protocol_and_event_types() {
        let command = json!({"cmd": "LIVE", "live_time": 1_723_979_200u64});
        let packet = make_packet(&serde_json::to_vec(&command).unwrap(), OP_SEND_MSG).unwrap();
        let packets: Vec<danmaku_kit::protocol::ParsedPacket> = decode_packets(&packet).unwrap();
        let ParsedPacket::Command(command) = &packets[0] else {
            panic!("expected a command packet");
        };
        let mut events: Vec<DanmakuEvent> = parse_danmaku_events(command, 123);
        let shared_event: danmaku_kit::DanmakuEvent = events.remove(0);
        let event: DanmakuEvent = shared_event;
        let shared_medal: Option<danmaku_kit::Medal> = event.medal;
        let _: Option<Medal> = shared_medal;

        assert_eq!(event.room_id, 123);
        assert_eq!(event.timestamp, 1_723_979_200);
        assert_eq!(event.event_type, "live");
        assert_eq!(event.content, "开播了");
        assert!(parse_live_status(command, 123, "preparing", "下播了").is_some());
    }

    #[test]
    fn room_change_carries_area_ids() {
        // 分区名称可能重名，判断「分区是否真的变了」只能看 ID
        let command = json!({
            "cmd": "ROOM_CHANGE",
            "data": {
                "title": "新标题",
                "area_name": "虚拟主播",
                "parent_area_name": "虚拟主播",
                "area_id": 207,
                "parent_area_id": 9,
            },
        });
        let event = parse_danmaku_command(&command, 123).expect("room change should parse");
        assert_eq!(event.event_type, "roomName");
        assert_eq!(event.content, "新标题");
        assert_eq!(event.extra.area.as_deref(), Some("虚拟主播"));
        assert_eq!(event.extra.area_id, Some(207));
        assert_eq!(event.extra.parent_area_id, Some(9));
    }

    #[test]
    fn live_cutoff_v2_uses_server_timestamp_and_reason() {
        // CUT_OFF_V2 带服务端时间戳与结构化原因，归档只认这一种
        let command = json!({
            "cmd": "CUT_OFF_V2",
            "data": {
                "timestamp": 1_800_000_000u64,
                "cut_off_data": {
                    "cut_off_message_list": [
                        { "label": "处理方式", "content": "切断直播" },
                        { "label": "违规原因", "content": "直播内容违规" },
                    ],
                },
            },
        });
        let event = parse_danmaku_command(&command, 123).expect("cut off should parse");
        assert_eq!(event.event_type, "liveCutoff");
        assert_eq!(event.timestamp, 1_800_000_000);
        assert_eq!(event.content, "直播内容违规");
    }

    #[test]
    fn status_commands_resolve_through_shared_parsers() {
        // ws_client 现在从共享事件里取字段，这里锁定 payload → 字段的映射
        let likes = json!({"cmd": "LIKE_INFO_V3_UPDATE", "data": {"click_count": 42}});
        assert_eq!(
            parse_danmaku_command(&likes, 123).and_then(|e| e.extra.likes),
            Some(42)
        );

        let online = json!({"cmd": "ONLINE_RANK_COUNT", "data": {"online_count": 120}});
        assert_eq!(
            parse_danmaku_command(&online, 123).and_then(|e| e.extra.online),
            Some(120)
        );

        let watched = json!({"cmd": "WATCHED_CHANGE", "data": {"num": 1234}});
        assert_eq!(
            parse_danmaku_command(&watched, 123).and_then(|e| e.extra.watched),
            Some(1234)
        );

        // ONLINE_RANK_V2 的列表在 data.online_list，不是 data.list
        let rank = json!({
            "cmd": "ONLINE_RANK_V2",
            "data": {
                "rank_type": "gold",
                "online_list": [{"uid": 1000, "rank": 1}],
            },
        });
        let list = parse_danmaku_command(&rank, 123)
            .and_then(|e| e.extra.list)
            .and_then(|value| value.as_array().cloned())
            .expect("online rank list");
        assert_eq!(list[0].get("uid").and_then(|v| v.as_u64()), Some(1000));
    }
}
