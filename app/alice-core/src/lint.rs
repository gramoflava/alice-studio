use crate::custom::LintConfig;
use anyhow::{bail, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintReport {
    pub file: String,
    pub title: String,
    pub words: usize,
    pub paragraphs: usize,
    pub avg_sentence_words: f64,
    pub ok: bool,
    pub fails: Vec<String>,
    pub warnings: Vec<String>,
}

impl LintReport {
    pub fn format_human(&self) -> String {
        let status = if self.ok { "OK" } else { "FAIL" };
        let mut out = format!(
            "[{status}] {} — {} words, {} paragraphs, avg {:.1} words/sentence",
            self.file, self.words, self.paragraphs, self.avg_sentence_words
        );
        for f in &self.fails {
            out.push_str(&format!("\n  FAIL: {f}"));
        }
        for w in &self.warnings {
            out.push_str(&format!("\n  WARN: {w}"));
        }
        if self.fails.is_empty() && self.warnings.is_empty() {
            out.push_str("\n  Clean.");
        }
        out
    }
}

fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

pub fn split_title_and_body(text: &str) -> (String, String) {
    let mut lines = text.lines();
    if let Some(first) = lines.next() {
        if first.starts_with('#') {
            let raw = first.trim_start_matches('#').trim();
            let ch_re = Regex::new(r"(?i)^Chapter\s+\d+\s*[:—-]\s*").unwrap();
            let title = ch_re.replace(raw, "").trim().to_string();
            let body = lines.collect::<Vec<_>>().join("\n").trim().to_string();
            return (title, body);
        }
    }
    (String::new(), text.trim().to_string())
}

fn token_jaccard_and_overlap(a: &str, b: &str) -> f64 {
    let ta: HashSet<&str> = a.split_whitespace().collect();
    let tb: HashSet<&str> = b.split_whitespace().collect();
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f64;
    let union = ta.union(&tb).count() as f64;
    inter / union
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        cur.push(c);
        if (c == '.' || c == '!' || c == '?')
            && i + 1 < chars.len()
            && chars[i + 1].is_whitespace()
        {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
            cur.clear();
        }
        i += 1;
    }
    let trimmed = cur.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
    out
}

pub fn check_chapter(path: &Path, min_words: Option<usize>) -> Result<LintReport> {
    let mut cfg = LintConfig::default();
    if min_words.is_some() {
        cfg.min_words = min_words;
    }
    check_chapter_with_config(path, &cfg)
}

pub fn check_chapter_with_config(path: &Path, cfg: &LintConfig) -> Result<LintReport> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read chapter {}", path.display()))?;
    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    Ok(check_str_named_with_config(&file_name, &text, cfg))
}

pub fn check_str_with_config(text: &str, cfg: &LintConfig) -> LintReport {
    check_str_named_with_config("draft.md", text, cfg)
}

pub fn check_str_named_with_config(file_name: &str, text: &str, cfg: &LintConfig) -> LintReport {
    let (title, body) = split_title_and_body(text);
    let words = body.split_whitespace().count();

    let mut fails = Vec::new();
    let mut warnings = Vec::new();

    if let Some(min) = cfg.min_words {
        if words < min {
            fails.push(format!("length {words} words < minimum {min}"));
        }
    }
    if let Some(max) = cfg.max_words {
        if words > max {
            warnings.push(format!("length {words} words > configured max {max}"));
        }
    }

    let meta_re = Regex::new(
        r"(?im)^\s*(Beat \d+:|Comment:|Status:\s*[^\w]|Chapter \d+:|TODO\b|FIXME\b|\bXXX\b|<\w*ARTIFACT|\[[^\]]*ARTIFACT|\[[^\]]+\]\(https?://)",
    )
    .unwrap();
    if let Some(m) = meta_re.find(&body) {
        fails.push(format!("prose meta leakage near: {:?}", m.as_str().trim()));
    }

    if cfg.check_title_echo && title.len() >= 4 && norm(&body).contains(&norm(&title)) {
        fails.push(format!("chapter title {:?} echoed verbatim inside prose", title));
    }

    let para_re = Regex::new(r"\n\s*\n").unwrap();
    let paras: Vec<&str> = para_re
        .split(&body)
        .map(str::trim)
        .filter(|p| p.split_whitespace().count() > 3)
        .collect();

    let mut seen_paras: HashMap<String, usize> = HashMap::new();
    for (idx, p) in paras.iter().enumerate() {
        let key = norm(p);
        if let Some(prev) = seen_paras.get(&key) {
            fails.push(format!("duplicate paragraph (¶{} = ¶{})", prev, idx + 1));
        } else {
            seen_paras.insert(key, idx + 1);
        }
    }

    let mut long_sents: Vec<(String, String)> = Vec::new();
    for p in &paras {
        for s in split_sentences(p) {
            if s.len() > 40 {
                long_sents.push((norm(&s), s));
            }
        }
    }
    for i in 0..long_sents.len() {
        for j in (i + 1)..long_sents.len() {
            if long_sents[i].0 == long_sents[j].0 {
                let preview: String = long_sents[i].1.chars().take(60).collect();
                fails.push(format!("duplicate sentence: {:?}", preview));
                break;
            }
            if token_jaccard_and_overlap(&long_sents[i].0, &long_sents[j].0) > 0.86 {
                let p1: String = long_sents[i].1.chars().take(50).collect();
                let p2: String = long_sents[j].1.chars().take(50).collect();
                fails.push(format!("near-duplicate sentence: {:?} ~ {:?}", p1, p2));
                break;
            }
        }
    }

    let n_semi = body.matches(';').count();
    if n_semi > cfg.max_semicolons {
        warnings.push(format!(
            "{n_semi} semicolons (limit {}; check for stiffness or overuse)",
            cfg.max_semicolons
        ));
    }

    let n_dash = body.matches('—').count();
    if n_dash > cfg.max_em_dashes {
        warnings.push(format!(
            "{n_dash} em dashes (limit {}; use sparingly)",
            cfg.max_em_dashes
        ));
    }

    let watch_re = Regex::new(r"(?i)\b(watch\w*|look\w*|glance\w*|gaze\w*|stare\w*|sees?|saw)\b").unwrap();
    let watch_count = watch_re.find_iter(&body).count();
    let watch_per_k = (watch_count as f64) * 1000.0 / (words.max(1) as f64);
    if watch_per_k > cfg.max_watch_per_1k {
        warnings.push(format!(
            "{watch_count} watch/look-family verbs ({watch_per_k:.1}/1k words; aim ≤{:.1})",
            cfg.max_watch_per_1k
        ));
    }

    let still_re = Regex::new(r"(?i)\bstill\b").unwrap();
    let still_count = still_re.find_iter(&body).count();
    if still_count >= cfg.max_still_count {
        warnings.push(format!("'still' used {still_count}x (hedges piling up)"));
    }

    let mut stop: HashSet<String> = [
        "about", "after", "again", "against", "before", "being", "between", "could", "every",
        "first", "found", "great", "herself", "himself", "itself", "little", "never", "nothing",
        "other", "right", "should", "since", "something", "still", "their", "there", "these",
        "thing", "think", "those", "through", "under", "until", "water", "where", "which", "while",
        "without", "would",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    for extra in &cfg.extra_stop_words {
        stop.insert(extra.trim().to_ascii_lowercase());
    }

    let word_re = Regex::new(r"[a-z]{5,}").unwrap();
    let lower = body.to_ascii_lowercase();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for m in word_re.find_iter(&lower) {
        let w = m.as_str();
        if !stop.contains(w) {
            *counts.entry(w).or_insert(0) += 1;
        }
    }
    let mut top: Vec<(&str, usize)> = counts
        .into_iter()
        .filter(|(_, c)| *c >= cfg.min_repeat_count)
        .collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    top.truncate(10);
    if !top.is_empty() {
        let joined = top
            .iter()
            .map(|(w, c)| format!("{w}×{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        warnings.push(format!("heavy content-word repetition: {joined}"));
    }

    for phrase in &cfg.banned_phrases {
        let p = phrase.trim();
        if !p.is_empty() && lower.contains(&p.to_ascii_lowercase()) {
            warnings.push(format!("custom banned phrase matched: {:?}", p));
        }
    }

    let all_sents: Vec<String> = split_sentences(&body)
        .into_iter()
        .filter(|s| s.split_whitespace().count() > 2)
        .collect();
    let chains: Vec<&String> = all_sents
        .iter()
        .filter(|s| {
            s.split_whitespace().count() > cfg.max_chain_words
                && s.matches(',').count() >= cfg.max_chain_commas
        })
        .collect();
    if !chains.is_empty() {
        let preview: String = chains[0].chars().take(60).collect();
        warnings.push(format!(
            "{} chain sentence(s) >{} words with {}+ commas (first: {:?})",
            chains.len(),
            cfg.max_chain_words,
            cfg.max_chain_commas,
            preview
        ));
    }

    let lens: Vec<f64> = all_sents
        .iter()
        .map(|s| s.split_whitespace().count() as f64)
        .collect();
    let avg_len = if lens.is_empty() {
        0.0
    } else {
        (lens.iter().sum::<f64>() / lens.len() as f64 * 10.0).round() / 10.0
    };
    if lens.len() >= 30 {
        let mean = lens.iter().sum::<f64>() / lens.len() as f64;
        let var = lens.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / lens.len() as f64;
        let sd = var.sqrt();
        if mean > 0.0 && (sd / mean) < cfg.min_rhythm_cv {
            warnings.push(format!(
                "sentence lengths near-uniform (mean {mean:.1}, sd {sd:.1}) — vary rhythm"
            ));
        }
    }

    let ok = fails.is_empty();

    LintReport {
        file: file_name.to_string(),
        title,
        words,
        paragraphs: paras.len(),
        avg_sentence_words: avg_len,
        ok,
        fails,
        warnings,
    }
}

pub fn compile_book(book_dir: &Path) -> Result<(String, usize, usize)> {
    if !book_dir.is_dir() {
        bail!("book directory not found: {}", book_dir.display());
    }
    let ch_re = Regex::new(r"^(\d+)\s*-\s*(.+)\.md$")?;
    let mut chapters: Vec<(u32, std::path::PathBuf)> = Vec::new();
    for entry in fs::read_dir(book_dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_file() {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if let Some(caps) = ch_re.captures(name) {
                    let nn: u32 = caps[1].parse()?;
                    chapters.push((nn, p));
                }
            }
        }
    }
    chapters.sort_by_key(|(nn, _)| *nn);
    if chapters.is_empty() {
        bail!("no chapter files (NN - Title.md) found in {}", book_dir.display());
    }

    let book_name = book_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Book".to_string());
    let mut parts = vec![format!("# {book_name}\n")];
    let mut total_words = 0usize;
    for (nn, p) in &chapters {
        let raw = fs::read_to_string(p)?;
        let (title, body) = split_title_and_body(&raw);
        total_words += body.split_whitespace().count();
        let heading = if title.is_empty() {
            format!("## Chapter {nn}")
        } else {
            format!("## Chapter {nn}: {title}")
        };
        parts.push(format!("{heading}\n\n{body}\n"));
    }

    Ok((parts.join("\n---\n\n"), chapters.len(), total_words))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn catches_duplicate_sentence_and_title_echo() {
        let mut f = NamedTempFile::new().unwrap();
        writeln!(
            f,
            "# Silver Harbor\n\n\
             She walked into Silver Harbor before dawn carrying a brass lantern.\n\n\
             The wind rattled the shutters along the empty stone quay for hours.\n\n\
             The wind rattled the shutters along the empty stone quay for hours."
        )
        .unwrap();
        let report = check_chapter(f.path(), None).unwrap();
        assert!(!report.ok);
        assert!(report.fails.iter().any(|x| x.contains("echoed verbatim")));
        assert!(report.fails.iter().any(|x| x.contains("duplicate")));
    }

    #[test]
    fn clean_prose_passes() {
        let mut f = NamedTempFile::new().unwrap();
        writeln!(
            f,
            "# First Crossing\n\n\
             The ferry left the pier in thin rain. Kessin leaned over the wet iron rail and counted the harbor buoys as they slipped into the fog.\n\n\
             Below deck, the diesel thrummed unevenly against the timber ribs."
        )
        .unwrap();
        let report = check_chapter(f.path(), Some(20)).unwrap();
        assert!(report.ok, "unexpected fails: {:?}", report.fails);
        assert!(report.words >= 20);
    }
}
