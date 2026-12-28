//! FunASR Nano 直播切句。VAD 负责找停顿，ASR 保留切点两侧的原始音频。
use super::{decode_offline, samples_ms, sanitize_asr_text, LiveLine, TARGET_SAMPLE_RATE};
use crate::stt::singing::{caption, SingingDetector};
use jieba_rs::Jieba;
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerResult, VoiceActivityDetector};
use std::cell::OnceCell;

const MS: usize = TARGET_SAMPLE_RATE as usize / 1000;
const PREROLL: usize = 640 * MS;
const CHUNK: usize = 2500 * MS;
const LOOKAHEAD: usize = 400 * MS;
const HISTORY: usize = 2000 * MS;

#[derive(Default)]
pub(super) struct NanoSpeech {
    // 跟随 Nano 实例释放，切到低占用模式时归还分词词典。
    words: OnceCell<Jieba>,
    samples: Vec<f32>,
    active: bool,
    voiced: bool,
    // [0, committed) 已经展示，只给下一次识别提供上下文。
    committed: usize,
    previous: Option<(String, i64)>,
    amplified: Vec<f32>,
}

impl NanoSpeech {
    /// VAD 用来找停顿。游戏音乐会压低检测分数，持续有声音时仍交给 ASR 判断内容。
    pub fn ingest(
        &mut self,
        recognizer: &OfflineRecognizer,
        vad: &VoiceActivityDetector,
        detector: Option<&mut SingingDetector>,
        pcm: &[f32],
        end_ms: i64,
    ) -> Vec<LiveLine> {
        self.accept(vad, pcm);
        let done = !vad.is_empty();
        if !self.voiced && vad.detected() {
            self.begin_speech();
        }
        while !vad.is_empty() {
            vad.pop();
        }
        if !done && !vad.detected() && !self.active && !audible(&self.samples) {
            return Vec::new();
        }

        let quiet = self.samples.len() >= 450 * MS
            && self
                .samples
                .iter()
                .rev()
                .take(450 * MS)
                .all(|sample| sample.abs() < 0.001);
        let endpoint = done || (quiet && !vad.detected());
        self.decode(recognizer, detector, end_ms, endpoint)
    }

    // 主播在背景音乐中开口时，缩短已识别的伴奏历史。
    // 保留起音前的预滚和全部待识别音频，连续说话期间沿用较长上下文。
    fn begin_speech(&mut self) {
        self.voiced = true;
        let discard = self
            .committed
            .min(self.samples.len().saturating_sub(PREROLL));
        self.samples.drain(..discard);
        self.committed -= discard;
    }

    /// 只增强人声检测器的输入，播放、歌声分类和转写都使用原音量。
    fn accept(&mut self, vad: &VoiceActivityDetector, pcm: &[f32]) {
        self.samples.extend_from_slice(pcm);
        if !self.active && self.samples.len() > PREROLL {
            self.samples.drain(..self.samples.len() - PREROLL);
        }
        let peak = self
            .samples
            .iter()
            .rev()
            .take(240 * MS)
            .map(|x| x.abs())
            .fold(0.0_f32, f32::max);
        let gain = (0.08 / peak.max(0.0025)).clamp(1.0, 32.0);
        if gain > 1.0 {
            self.amplified.clear();
            self.amplified.extend(pcm.iter().map(|s| s * gain));
            vad.accept_waveform(&self.amplified);
        } else {
            vad.accept_waveform(pcm);
        }
    }

    pub fn flush(
        &mut self,
        recognizer: &OfflineRecognizer,
        vad: &VoiceActivityDetector,
        detector: Option<&mut SingingDetector>,
        end_ms: i64,
    ) -> Vec<LiveLine> {
        if self.active || !vad.is_empty() || audible(&self.samples) {
            self.decode(recognizer, detector, end_ms, true)
        } else {
            Vec::new()
        }
    }

    fn decode(
        &mut self,
        recognizer: &OfflineRecognizer,
        detector: Option<&mut SingingDetector>,
        end_ms: i64,
        done: bool,
    ) -> Vec<LiveLine> {
        self.active = true;
        if !done && self.samples.len() < self.committed + CHUNK + LOOKAHEAD {
            return Vec::new();
        }
        let base = (end_ms - samples_ms(self.samples.len() as u64)).max(0);
        let mut right = if done {
            self.samples.len()
        } else {
            self.samples.len() - LOOKAHEAD
        };
        let mut start_ms = base + samples_ms(self.committed as u64);
        let mut text = String::new();
        if self.samples.len() >= 100 * MS {
            let stream = recognizer.create_stream();
            stream.accept_waveform(TARGET_SAMPLE_RATE as i32, &self.samples);
            recognizer.decode(&stream);
            if let Some(result) = stream.get_result() {
                if let Some(times) = token_times(&result) {
                    if !done {
                        right = split_point(
                            self.words.get_or_init(Jieba::new),
                            &result.tokens,
                            times,
                            self.committed,
                            right,
                        );
                    }
                    let (words, first) = self.take_tokens(&result.tokens, times, base, right, done);
                    text = words;
                    if let Some(stamp) = first {
                        start_ms = start_ms.max(stamp - 100);
                    }
                } else {
                    let sanitized = sanitize_asr_text(&result.text);
                    if !sanitized.is_empty() {
                        // 部分模型导出版本没有 token 时间。只解码本次新区间，避免重复提交上下文。
                        text = if done && self.committed == 0 {
                            sanitized
                        } else {
                            decode_offline(recognizer, &self.samples[self.committed..right])
                                .unwrap_or_default()
                        };
                    }
                }
            }
        }
        let until_ms = base + samples_ms(right as u64);
        let mut lines = Vec::new();
        let text = sanitize_asr_text(&text);
        if !text.is_empty() {
            let singing =
                detector.is_some_and(|d| d.detect(&self.samples[self.committed..right], until_ms));
            let text = caption(&text, singing);
            if !text.is_empty() {
                lines.push(LiveLine {
                    text,
                    start_ms: start_ms.min(until_ms - 1).max(0),
                    end_ms: until_ms,
                });
            }
        }
        if done {
            self.samples.clear();
            self.active = false;
            self.voiced = false;
            self.committed = 0;
            self.previous = None;
        } else {
            self.committed = right.min(if self.voiced { HISTORY } else { PREROLL });
            self.samples.drain(..right - self.committed);
        }
        lines
    }

    fn take_tokens(
        &mut self,
        tokens: &[String],
        times: &[f32],
        base: i64,
        right: usize,
        done: bool,
    ) -> (String, Option<i64>) {
        let mut text = String::new();
        let mut first = None;
        let mut last = None;
        for (token, &time) in tokens.iter().zip(times) {
            if sanitize_asr_text(token).is_empty() {
                continue;
            }
            let offset = sample_index(time);
            if offset < self.committed || (!done && offset >= right) {
                continue;
            }
            let stamp = base + samples_ms(offset as u64);
            // 两次解码的同一个字可能偏移一帧。仅在交界处核对时间和文字，保留真实叠词。
            if text.is_empty()
                && self
                    .previous
                    .as_ref()
                    .is_some_and(|(word, prev)| word == token && (stamp - prev).abs() < 120)
            {
                continue;
            }
            first.get_or_insert(stamp);
            text.push_str(token);
            last = Some((token.clone(), stamp));
        }
        self.previous = last;
        (text, first)
    }
}

// 最近 640ms 中至少有 200ms 持续高于约 -46 dBFS，避免纯静音和单次点击触发。
fn audible(samples: &[f32]) -> bool {
    const FRAME: usize = 40 * MS;
    samples.len() >= PREROLL
        && samples
            .chunks_exact(FRAME)
            .filter(|frame| frame.iter().map(|s| s * s).sum::<f32>() > FRAME as f32 * 0.000025)
            .take(5)
            .count()
            == 5
}

fn token_times(result: &OfflineRecognizerResult) -> Option<&[f32]> {
    let times = result.timestamps.as_deref()?;
    (!times.is_empty()
        && times.len() == result.tokens.len()
        && times
            .iter()
            .all(|t| t.is_finite() && (0.0..=6.0).contains(t))
        && times.windows(2).all(|pair| pair[0] <= pair[1]))
    .then_some(times)
}

fn sample_index(seconds: f32) -> usize {
    (seconds * TARGET_SAMPLE_RATE as f32).round() as usize
}

/// 取实际词边界，优先在停顿或语气词后断开。识别窗口大小只限定最长等待。
fn split_point(
    segmenter: &Jieba,
    tokens: &[String],
    times: &[f32],
    committed: usize,
    limit: usize,
) -> usize {
    let text = tokens.concat();
    let words = segmenter.cut(&text, false);
    let mut end = 0;
    let mut best = None;
    for (index, pair) in times.windows(2).enumerate() {
        end += tokens[index].len();
        let left = sample_index(pair[0]);
        let right = sample_index(pair[1]);
        let mid = (left + right) / 2;
        if mid < committed + 1450 * MS || mid > limit {
            continue;
        }
        if !words.iter().any(|word| word.byte_end == end) {
            continue;
        }
        let before = text[..end].trim_end();
        let after = text[end..].trim_start();
        let clause = before.ends_with([
            '。', '，', '？', '！', '啊', '吧', '呢', '吗', '呀', '啦', '了',
        ]) || ["然后", "但是", "因为", "所以", "不过", "如果", "其实"]
            .iter()
            .any(|w| after.starts_with(w));
        let pause = (right - left).min(500 * MS);
        let score = (mid - committed) / 3 + pause + if clause { 200 * MS } else { 0 };
        if best.is_none_or(|(value, _)| score >= value) {
            best = Some((score, mid));
        }
    }
    // 没有可用词界（例如很长的外语单词）时仍在相邻 token 中间切开。
    best.map(|(_, point)| point).unwrap_or_else(|| {
        times
            .windows(2)
            .rev()
            .map(|pair| (sample_index(pair[0]) + sample_index(pair[1])) / 2)
            .find(|&mid| mid >= committed + 1450 * MS && mid <= limit)
            .unwrap_or(limit)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_decode_preserves_final_word_and_real_repetition() {
        let mut speech = NanoSpeech::default();
        let tokens = ["一", "万", "平", "方", "米"].map(String::from);
        let times = [1.80, 2.04, 2.28, 2.46, 2.70];
        let split = 2370 * MS;
        let (first, _) = speech.take_tokens(&tokens, &times, 0, split, false);
        assert_eq!(first, "一万平");
        speech.committed = 720 * MS;
        let (tail, _) = speech.take_tokens(
            &tokens,
            &[0.15, 0.39, 0.63, 0.81, 1.05],
            1650,
            1800 * MS,
            true,
        );
        assert_eq!(tail, "方米");
        let repeated = ["米", "米"].map(String::from);
        let (next, _) = speech.take_tokens(&repeated, &[0.73, 0.91], 2000, 1400 * MS, true);
        assert_eq!(next, "米");
    }

    #[test]
    fn split_keeps_words_intact_and_prefers_a_pause() {
        let segmenter = Jieba::new();
        let tokens = ["请", "打", "开", "数", "据", "库", "查", "询"].map(String::from);
        let times = [0.9, 1.1, 1.4, 1.84, 2.1, 2.4, 2.62, 2.88];
        assert_eq!(
            split_point(&segmenter, &tokens, &times, 0, CHUNK),
            1620 * MS
        );
        let tokens = ["我", "们", "出", "发", "吧", "然", "后", "回", "家"].map(String::from);
        let times = [0.4, 0.75, 1.2, 1.45, 1.6, 2.06, 2.18, 2.36, 2.58];
        assert_eq!(
            split_point(&segmenter, &tokens, &times, 0, CHUNK),
            1830 * MS
        );
    }

    #[test]
    fn background_audio_can_reach_asr_without_a_speech_event() {
        let mut pcm = vec![0.0; PREROLL];
        assert!(!audible(&pcm));
        pcm[0] = 0.7;
        assert!(!audible(&pcm));
        pcm[200 * MS..440 * MS].fill(0.02);
        assert!(audible(&pcm));
    }

    #[test]
    fn voice_onset_keeps_preroll_and_all_uncommitted_audio() {
        let mut speech = NanoSpeech {
            samples: vec![0.0; PREROLL + 200 * MS],
            committed: PREROLL,
            ..Default::default()
        };
        speech.begin_speech();
        assert_eq!(speech.samples.len(), PREROLL);
        assert_eq!(speech.committed, PREROLL - 200 * MS);

        speech.samples = vec![0.0; PREROLL + 1200 * MS];
        speech.committed = PREROLL;
        speech.begin_speech();
        assert_eq!(speech.samples.len(), 1200 * MS);
        assert_eq!(speech.committed, 0);
    }

    #[test]
    fn short_sentence_commits_every_token_at_the_endpoint() {
        let mut speech = NanoSpeech::default();
        let tokens = ["不", "换", "人"].map(String::from);
        let (text, first) = speech.take_tokens(&tokens, &[0.0, 0.12, 0.24], 800, 320 * MS, true);
        assert_eq!(text, "不换人");
        assert_eq!(first, Some(800));
    }
}
