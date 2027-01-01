//! Text translation with NLLB-200 (CTranslate2).

use anyhow::{anyhow, Result};
use ct2rs::tokenizers::sentencepiece;
use ct2rs::{ComputeType, Config, TranslationOptions, Translator};

/// (Whisper code, name, NLLB code)
pub const LANGUAGES: &[(&str, &str, &str)] = &[
    ("en", "English", "eng_Latn"),
    ("ne", "Nepali (experimental)", "npi_Deva"),
    ("hi", "Hindi", "hin_Deva"),
    ("ar", "Arabic", "arb_Arab"),
    ("bn", "Bengali", "ben_Beng"),
    ("zh", "Chinese", "zho_Hans"),
    ("nl", "Dutch", "nld_Latn"),
    ("fr", "French", "fra_Latn"),
    ("de", "German", "deu_Latn"),
    ("id", "Indonesian", "ind_Latn"),
    ("it", "Italian", "ita_Latn"),
    ("ja", "Japanese", "jpn_Jpan"),
    ("ko", "Korean", "kor_Hang"),
    ("pl", "Polish", "pol_Latn"),
    ("pt", "Portuguese", "por_Latn"),
    ("ru", "Russian", "rus_Cyrl"),
    ("es", "Spanish", "spa_Latn"),
    ("sv", "Swedish", "swe_Latn"),
    ("ta", "Tamil", "tam_Taml"),
    ("th", "Thai", "tha_Thai"),
    ("tr", "Turkish", "tur_Latn"),
    ("uk", "Ukrainian", "ukr_Cyrl"),
    ("ur", "Urdu", "urd_Arab"),
    ("vi", "Vietnamese", "vie_Latn"),
];

pub fn nllb_code(iso: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|l| l.0 == iso).map(|l| l.2)
}

pub fn language_name(iso: &str) -> &str {
    LANGUAGES.iter().find(|l| l.0 == iso).map_or(iso, |l| l.1)
}

/// NLLB drops text when given several sentences at once, so translate them one by one.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let end = i + c.len_utf8();
        let spaced = chars.peek().map_or(true, |&(_, n)| n.is_whitespace());
        if matches!(c, '。' | '！' | '？' | '।') || (matches!(c, '.' | '!' | '?') && spaced) {
            out.push(text[start..end].trim());
            start = end;
        }
    }
    out.push(text[start..].trim());
    out.retain(|s| !s.is_empty());
    out
}

/// NLLB wants `<source language> pieces </s>`; the input is "<code>\n<text>".
struct NllbTokenizer(sentencepiece::Tokenizer);

impl ct2rs::Tokenizer for NllbTokenizer {
    fn encode(&self, input: &str) -> Result<Vec<String>> {
        let (source, text) = input
            .split_once('\n')
            .ok_or_else(|| anyhow!("missing source code"))?;
        let mut tokens = vec![source.to_string()];
        tokens.extend(self.0.encode(text)?);
        Ok(tokens)
    }

    fn decode(&self, tokens: Vec<String>) -> Result<String> {
        self.0.decode(tokens)
    }
}

pub struct Nllb(Translator<NllbTokenizer>);

impl Nllb {
    pub fn load(dir: &str, threads: usize) -> Result<Self> {
        let spm = format!("{dir}/sentencepiece.bpe.model");
        let tokenizer = NllbTokenizer(sentencepiece::Tokenizer::from_file(&spm, &spm)?);
        let config = Config {
            compute_type: ComputeType::INT8,
            num_threads_per_replica: threads,
            ..Config::default()
        };
        Ok(Self(Translator::with_tokenizer(dir, tokenizer, &config)?))
    }

    /// `source` and `target` are ISO 639-1 codes.
    pub fn translate(&self, text: &str, source: &str, target: &str) -> Result<String> {
        let code = |iso| nllb_code(iso).ok_or_else(|| anyhow!("unsupported language {iso}"));
        let target = code(target)?;
        let source = code(source)?;
        let inputs: Vec<String> = sentences(text).iter().map(|s| format!("{source}\n{s}")).collect();
        if inputs.is_empty() {
            return Ok(String::new());
        }
        let prefixes = vec![vec![target.to_string()]; inputs.len()];
        let options: TranslationOptions<String, String> = TranslationOptions {
            beam_size: 1,
            max_decoding_length: 256,
            repetition_penalty: 1.1,
            ..Default::default()
        };
        let out = self
            .0
            .translate_batch_with_target_prefix(&inputs, &prefixes, &options, None)?;
        let parts: Vec<&str> = out
            .iter()
            .map(|(t, _)| t.trim_start_matches(target).trim())
            .collect();
        Ok(parts.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_sentences_but_not_decimals() {
        assert_eq!(
            sentences("It is 3.5 km. Go! यो घर हो। 好。好"),
            ["It is 3.5 km.", "Go!", "यो घर हो।", "好。", "好"]
        );
        assert!(sentences("  ").is_empty());
    }
}
