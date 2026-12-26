//! CED Tiny 只判断当前音频片段有没有歌声，文字由用户选择的直播识别器生成。
use sherpa_onnx::{AudioTagging, AudioTaggingConfig};
use std::path::Path;

const RATE: usize = 16_000;

#[derive(Default)]
struct Scores {
    vocal: f32,
    speech: f32,
    music: f32,
    song: f32,
}

impl Scores {
    fn singing(&self) -> bool {
        // AudioSet 是多标签分类。只有伴奏、说话占主导时都不标注。
        if self.speech >= 0.12 || self.vocal < 0.006 {
            return false;
        }
        // 两场录播的前一小时，按 2 秒窗与自动字幕音符对齐后拟合的逻辑回归。
        // 使用对数分数避免把很高的 Music 分数直接当成 Singing。
        let log = |p: f32| (p + 0.001).ln();
        let score = 9.559 + 0.943 * log(self.vocal) - 0.535 * log(self.speech)
            + 1.040 * log(self.music)
            + 1.209 * log(self.song);
        score >= 0.62
    }
}

pub(super) struct SingingDetector {
    tagger: AudioTagging,
    last_speech: Option<(i64, f32)>,
}

impl SingingDetector {
    pub fn load(dir: &Path) -> Option<Self> {
        let model = dir.join("model.int8.onnx");
        let labels = dir.join("class_labels_indices.csv");
        if !model.is_file() || !labels.is_file() {
            return None;
        }
        let path = |p: &Path| p.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
        let mut config = AudioTaggingConfig::default();
        config.model.ced = Some(path(&model));
        config.model.num_threads = 1;
        config.labels = Some(path(&labels));
        config.top_k = 527;
        AudioTagging::create(&config).map(|tagger| Self {
            tagger,
            last_speech: None,
        })
    }

    pub fn reset(&mut self) {
        self.last_speech = None;
    }

    pub fn detect(&mut self, samples: &[f32], end_ms: i64) -> bool {
        // 短音效和静音直接跳过，避免无意义的推理。
        if samples.len() < RATE / 2 || !samples.iter().any(|v| v.abs() > 0.01) {
            return false;
        }
        let stream = self.tagger.create_stream();
        stream.accept_waveform(RATE as i32, samples);
        let mut scores = Scores::default();
        for event in self.tagger.compute(&stream, 527) {
            match event.name.trim_matches('"') {
                "Singing" | "Male singing" | "Female singing" | "Child singing" | "Choir" => {
                    scores.vocal = scores.vocal.max(event.prob);
                }
                "Music" => scores.music = event.prob,
                "Speech" => scores.speech = event.prob,
                "Song" => scores.song = event.prob,
                _ => {}
            }
        }
        let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
        if scores.speech >= 0.3 {
            self.last_speech = Some((end_ms, power));
        }
        // 聊天间隙常露出背景原唱。相比刚才的说话声低约 6 dB 时保守处理。
        let background = self.last_speech.is_some_and(|(time, level)| {
            (0..=6000).contains(&(end_ms - time)) && power * 4.0 < level
        });
        !background && scores.singing()
    }
}

/// 只在识别出口加一次音符，字幕窗、AI 和 MCP 读取相同的定稿。
pub(super) fn caption(text: &str, singing: bool) -> String {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '♪');
    if singing && !text.is_empty() {
        format!("♪ {text} ♪")
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_alone_and_foreground_speech_are_not_singing() {
        let mut scores = Scores {
            music: 0.9,
            ..Scores::default()
        };
        assert!(!scores.singing());
        scores.vocal = 0.08;
        scores.song = 0.01;
        scores.speech = 0.006;
        assert!(scores.singing());
        scores.speech = 0.6;
        assert!(!scores.singing());
    }

    #[test]
    fn notes_are_paired_and_do_not_depend_on_language() {
        assert_eq!(caption(" ♪ 测试 ♪ ", true), "♪ 测试 ♪");
        assert_eq!(caption("hello everyone", false), "hello everyone");
        assert_eq!(caption("♪ 明天见", false), "明天见");
        assert_eq!(caption("♪", true), "");
    }

    #[test]
    fn bundled_detector_loads_and_skips_silence() {
        let mut detector = SingingDetector::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("resources/ced")
                .as_path(),
        )
        .unwrap();
        assert!(!detector.detect(&vec![0.0; RATE * 3], 3000));
    }
}
