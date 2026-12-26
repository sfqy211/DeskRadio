//! X-ASR 中文热词。SentencePiece 词表只在安装时转换，识别时复用。
use prost::Message;
use sherpa_onnx::OnlineRecognizerConfig;
use std::collections::HashSet;
use std::path::Path;

pub const MODEL_ID: &str =
    "sherpa-onnx-x-asr-480ms-streaming-zipformer-transducer-zh-en-punct-int8-2026-06-05";

pub fn is_model_dir(dir: &Path) -> bool {
    dir.file_name().and_then(|name| name.to_str()) == Some(MODEL_ID)
}

// 只读取 SentencePiece ModelProto 中的 pieces，保留原始分数供 sherpa 分词。
#[derive(Message)]
struct Vocabulary {
    #[prost(message, repeated, tag = "1")]
    pieces: Vec<Piece>,
}

#[derive(Message)]
struct Piece {
    #[prost(string, tag = "1")]
    text: String,
    #[prost(float, tag = "2")]
    score: f32,
}

pub fn prepare_vocab(dir: &Path) -> Result<(), String> {
    use std::fmt::Write;
    let data = std::fs::read(dir.join("bpe.model")).map_err(|e| e.to_string())?;
    let vocab = Vocabulary::decode(data.as_slice()).map_err(|e| e.to_string())?;
    if vocab.pieces.is_empty() {
        return Err("X-ASR 分词表为空".into());
    }
    let mut output = String::new();
    for piece in vocab.pieces {
        writeln!(output, "{}\t{}", piece.text, piece.score).unwrap();
    }
    let temp = dir.join(format!("bpe.{}.tmp", uuid::Uuid::new_v4()));
    let result =
        std::fs::write(&temp, output).and_then(|()| std::fs::rename(&temp, dir.join("bpe.vocab")));
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result.map_err(|e| e.to_string())
}

/// X-ASR 的汉字 token 带 ▁ 前缀。按字分隔后交给 BPE，跳过词表不支持的名字。
fn hotwords(tokens: &str, anchor: &str) -> String {
    let supported: HashSet<char> = tokens
        .lines()
        .filter_map(|line| line.strip_prefix('▁')?.split_once(' '))
        .filter_map(|(piece, _)| piece.chars().next().filter(|c| c.len_utf8() == piece.len()))
        .collect();
    let names = anchor.split(|c: char| !('\u{4e00}'..='\u{9fff}').contains(&c));
    let terms = "直播间 弹幕 上舰 舰长 醒目留言 连麦 新衣回 歌回 无畏契约 和平精英 王者荣耀";
    let mut seen = HashSet::new();
    terms
        .split_whitespace()
        .chain(names)
        .filter(|word| (2..=10).contains(&word.chars().count()))
        .filter(|word| word.chars().all(|c| supported.contains(&c)) && seen.insert(*word))
        .map(|word| {
            word.chars()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn configure_live(config: &mut OnlineRecognizerConfig, dir: &Path, anchor: &str) {
    config.model_config.num_threads = 1;
    config.rule2_min_trailing_silence = 0.8;
    let vocab = dir.join("bpe.vocab");
    if !vocab.is_file() {
        // 手动安装的模型可能仅有 bpe.model，目录只读时仍可使用普通识别。
        if let Err(error) = prepare_vocab(dir) {
            log::warn!("[stt] X-ASR 热词词表不可用: {error}");
            return;
        }
    }
    let Ok(tokens) = std::fs::read_to_string(dir.join("tokens.txt")) else {
        return;
    };
    let words = hotwords(&tokens, anchor);
    if words.is_empty() {
        return;
    }
    config.decoding_method = Some("modified_beam_search".into());
    config.max_active_paths = 4;
    config.model_config.modeling_unit = Some("bpe".into());
    config.model_config.bpe_vocab = Some(vocab.to_string_lossy().into_owned());
    config.hotwords_score = 2.5;
    config.hotwords_buf = Some(words.into_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotwords_filter_unsupported_chars_and_ignore_name_suffixes() {
        let tokens = "▁上 1\n▁舰 2\n▁阿 3\n▁梓 4\n▁弹 5\n▁幕 6";
        assert_eq!(hotwords(tokens, "阿梓_Azi_阿梓"), "弹 幕\n上 舰\n阿 梓");
        assert_eq!(hotwords(tokens, "阿某"), "弹 幕\n上 舰");
        assert_eq!(hotwords("", "阿梓"), "");
    }
}
