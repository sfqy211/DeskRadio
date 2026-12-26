//! 本地调度读取缓冲区中的弹幕和可选定稿字幕。窗口使用 [start, now)，等当前秒结束后再消费。

use super::{InternalAiConfig, MIN_INTERVAL_SECONDS};
use crate::ai::context::LiveContext;
use crate::ai::feed::PEAK_WINDOW_SECONDS as BUCKET_SECONDS;
use crate::models::message::DanmakuEvent;
use serde::Serialize;
use std::collections::HashSet;

// 与 danmaku-kit 的 LiveContext 弹幕环形缓冲上限一致。
pub(super) const BUFFER_CAPACITY: usize = 2000;
const BASELINE_BUCKETS: usize = 6;
const PEAK_COOLDOWN: u64 = 30;
const PEAK_MIN_MESSAGES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Trigger {
    Interval,
    Speech,
    Limit,
    Peak,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Window {
    pub start: u64,
    pub end: u64,
    pub trigger: Trigger,
    pub peak_end: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Schedule {
    pub start: Option<u64>,
    observed_from: Option<u64>,
    last_peak: Option<u64>,
    pending_peak: Option<u64>,
    last_check: Option<u64>,
}

impl Schedule {
    pub fn poll(
        &mut self,
        context: &LiveContext,
        config: &InternalAiConfig,
        now: u64,
    ) -> (Option<usize>, Option<Window>) {
        let end = now.saturating_sub(1);
        let observed_from = *self.observed_from.get_or_insert(end);
        let start = *self.start.get_or_insert(if config.smart_trigger {
            observed_from
        } else {
            now.saturating_sub(config.interval_seconds)
        });
        let elapsed = now.saturating_sub(start);
        let due = elapsed >= config.interval_seconds;
        let window = |trigger, peak_end| Window {
            start,
            end,
            trigger,
            peak_end,
        };
        if !config.smart_trigger {
            self.pending_peak = None;
            return (None, due.then(|| window(Trigger::Interval, None)));
        }

        let events = context.recent_danmaku(BUFFER_CAPACITY);
        let pending = events
            .iter()
            .filter(|event| {
                event.event_type == "danmaku" && (start..now).contains(&event.timestamp)
            })
            .count();
        // 抓帧、模型响应或重试期间也可能出现热点，按半个桶的步长回看尚未检查的时间。
        let mut history_start = observed_from;
        if events.len() == BUFFER_CAPACITY {
            history_start = history_start.max(events[0].timestamp.saturating_add(1));
        }
        let since = self.last_check.replace(now).unwrap_or(now);
        let earliest = since
            .max(start)
            .max(now.saturating_sub(super::MAX_INTERVAL_SECONDS));
        if self.pending_peak.is_none() && pending >= PEAK_MIN_MESSAGES {
            self.pending_peak = (earliest..now)
                .rev()
                .step_by((BUCKET_SECONDS / 2) as usize)
                .find(|&at| {
                    self.last_peak
                        .is_none_or(|last| at + 1 >= last + PEAK_COOLDOWN)
                        && is_peak(&events, history_start, start, at)
                });
        }

        // 首次达到上限可立即触发，连续请求至少相隔 10 秒。等待不推进游标。
        let cooling = start > observed_from && elapsed < MIN_INTERVAL_SECONDS;
        let decision = if cooling {
            None
        } else if pending < config.min_danmaku {
            // 只有定稿的连续语音可以在到点后独立触发；不计入弹幕峰值和条数上限。
            let speech = due
                && config.input_mode == super::INPUT_MODE_DANMAKU_TRANSCRIPT
                && has_speech(context, start, end);
            speech.then(|| window(Trigger::Speech, None))
        } else if let Some(peak_end) = self.pending_peak {
            Some(window(Trigger::Peak, Some(peak_end)))
        } else if pending >= config.max_danmaku {
            Some(window(Trigger::Limit, None))
        } else if due {
            Some(window(Trigger::Interval, None))
        } else {
            None
        };
        (Some(pending), decision)
    }

    pub fn consume(&mut self, window: Window) {
        self.start = Some(window.end + 1);
        if window.trigger == Trigger::Peak {
            self.last_peak = Some(window.end + 1);
        }
        self.pending_peak = None;
    }
}

fn has_speech(context: &LiveContext, start: u64, end: u64) -> bool {
    let mut segments = 0;
    let mut chars = 0;
    for entry in context.recent_transcripts(24) {
        if entry.timestamp < 0 || !(start..=end).contains(&(entry.timestamp as u64)) {
            continue;
        }
        let length = entry.text.chars().filter(|c| c.is_alphanumeric()).count();
        if length >= 4 {
            segments += 1;
            chars += length;
        }
    }
    segments >= 2 && chars >= 24
}

fn is_peak(events: &[&DanmakuEvent], history_start: u64, start: u64, end: u64) -> bool {
    // 只用完整的历史桶作基线，避免把刚进房或缓冲淘汰前的时间误判为冷场。
    let complete = ((end + 1).saturating_sub(history_start) / BUCKET_SECONDS) as usize;
    let baseline_len = complete.saturating_sub(1).min(BASELINE_BUCKETS);
    if baseline_len < 3 || end + 1 < start + BUCKET_SECONDS {
        return false;
    }
    let mut history = [0usize; BASELINE_BUCKETS];
    let mut recent = 0;
    let mut participants = HashSet::new();
    for event in events {
        if event.event_type != "danmaku" || event.timestamp > end {
            continue;
        }
        let bucket = ((end - event.timestamp) / BUCKET_SECONDS) as usize;
        if bucket == 0 {
            recent += 1;
            if event.uid != 0 {
                participants.insert(event.uid);
            }
        } else if bucket <= baseline_len {
            history[bucket - 1] += 1;
        }
    }
    history[..baseline_len].sort_unstable();
    let twice_median = history[(baseline_len - 1) / 2] + history[baseline_len / 2];
    // 至少三名参与者，短时速率达到历史中位数的 2.5 倍。
    recent >= PEAK_MIN_MESSAGES && participants.len() >= 3 && recent * 4 >= twice_median * 5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(context: &mut LiveContext, time: u64, count: u64, viewers: u64) {
        for index in 0..count {
            let event = serde_json::from_value(serde_json::json!({
                "id": index.to_string(), "roomId": 1, "type": "danmaku",
                "username": "观众", "content": "绝了", "timestamp": time,
                "uid": index % viewers + 1, "color": 0, "guardLevel": 0,
                "isAdmin": false, "dmType": 0
            }))
            .unwrap();
            context.push(&event);
        }
    }

    #[test]
    fn quiet_intervals_keep_accumulating_until_enough_chat_arrives() {
        let mut context = LiveContext::new();
        let mut schedule = Schedule::default();
        let config = InternalAiConfig::default();
        schedule.poll(&context, &config, 101);
        add(&mut context, 110, 4, 2);
        context.push_transcript("字幕", 0, 1);
        assert_eq!(schedule.poll(&context, &config, 130), (Some(4), None));
        assert_eq!(schedule.poll(&context, &config, 160), (Some(4), None));
        add(&mut context, 160, 1, 1);
        let window = schedule.poll(&context, &config, 161).1.unwrap();
        assert_eq!(window.trigger, Trigger::Interval);
        assert_eq!((window.start, window.end), (100, 160));
        schedule.consume(window);
        assert_eq!(schedule.poll(&context, &config, 191), (Some(0), None));
    }

    #[test]
    fn speech_needs_new_final_segments_and_an_elapsed_interval() {
        let mut context = LiveContext::new();
        let mut schedule = Schedule::default();
        let config = InternalAiConfig {
            input_mode: super::super::INPUT_MODE_DANMAKU_TRANSCRIPT.into(),
            ..Default::default()
        };
        context.push_transcript("这次比赛暂时停一下等队友回来", 1000, 1);
        let t = context.recent_transcripts(1)[0].timestamp as u64;
        schedule.poll(&context, &config, t);
        assert!(schedule.poll(&context, &config, t + 30).1.is_none());
        context.push_transcript("等网络恢复之后就可以继续比赛了", 4000, 1);
        assert!(schedule.poll(&context, &InternalAiConfig::default(), t + 31).1.is_none());
        let mut fresh = Schedule::default();
        fresh.poll(&context, &config, t);
        assert!(fresh.poll(&context, &config, t + 10).1.is_none());
        let (pending, window) = fresh.poll(&context, &config, t + 30);
        assert_eq!(pending, Some(0));
        let window = window.unwrap();
        assert_eq!(window.trigger, Trigger::Speech);
        fresh.consume(window);
        assert!(fresh.poll(&context, &config, t + 60).1.is_none());
    }

    #[test]
    fn limit_is_early_and_failed_attempt_does_not_consume_messages() {
        let mut context = LiveContext::new();
        let mut schedule = Schedule::default();
        let config = InternalAiConfig {
            max_danmaku: 6,
            ..Default::default()
        };
        schedule.poll(&context, &config, 101);
        add(&mut context, 103, 6, 1);
        let window = schedule.poll(&context, &config, 104).1.unwrap();
        assert_eq!(window.trigger, Trigger::Limit);
        let retry = schedule.poll(&context, &config, 134).1.unwrap();
        assert_eq!(retry.start, window.start);
        schedule.consume(retry);
        add(&mut context, 134, 6, 1);
        assert_eq!(schedule.poll(&context, &config, 135), (Some(6), None));
        let next = schedule.poll(&context, &config, 144).1.unwrap();
        assert_eq!(next.start, retry.end + 1);
        assert_eq!(next.trigger, Trigger::Limit);
    }

    #[test]
    fn peak_uses_room_baseline_and_multiple_viewers_with_cooldown() {
        let mut context = LiveContext::new();
        let config = InternalAiConfig {
            interval_seconds: 180,
            ..Default::default()
        };
        let mut schedule = Schedule::default();
        schedule.poll(&context, &config, 101);
        for time in [105, 115, 125] {
            add(&mut context, time, 4, 3);
        }
        add(&mut context, 135, 10, 1);
        assert_eq!(schedule.poll(&context, &config, 140).1, None);
        add(&mut context, 140, 2, 3);
        add(&mut context, 141, 3, 3);
        let peak = schedule.poll(&context, &config, 142).1.unwrap();
        assert_eq!(peak.trigger, Trigger::Peak);
        assert_eq!(peak.peak_end, Some(141));
        schedule.consume(peak);
        add(&mut context, 150, 20, 4);
        assert_eq!(schedule.poll(&context, &config, 152).1, None);
        add(&mut context, 175, 25, 4);
        // 模型耗时较长，下一次轮询时热点已过去。
        let delayed = schedule.poll(&context, &config, 202).1.unwrap();
        assert_eq!(delayed.trigger, Trigger::Peak);
        assert!((175..185).contains(&delayed.peak_end.unwrap()));
    }

    #[test]
    fn sustained_busy_chat_is_not_a_peak_and_fixed_mode_has_no_count_gate() {
        let mut context = LiveContext::new();
        let mut schedule = Schedule::default();
        let mut config = InternalAiConfig {
            interval_seconds: 120,
            ..Default::default()
        };
        schedule.poll(&context, &config, 101);
        for time in [105, 115, 125, 135] {
            add(&mut context, time, 10, 4);
        }
        assert_eq!(schedule.poll(&context, &config, 140), (Some(40), None));
        config.smart_trigger = false;
        config.max_danmaku = 5;
        assert_eq!(schedule.poll(&context, &config, 141), (None, None));
        let empty = LiveContext::new();
        let due = schedule.poll(&empty, &config, 220).1.unwrap();
        assert_eq!(due.trigger, Trigger::Interval);
    }
}
