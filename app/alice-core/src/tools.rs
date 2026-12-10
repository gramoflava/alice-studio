use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::custom::{CheshireConfig, LintConfig};
use crate::lint;

pub fn alice_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "list_files",
                "description": "List files and directories inside a relative path in the studio workspace (e.g. 'Books', 'studio/playbooks', 'Books/My Book').",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative directory path (empty or '.' for repo root)" }
                    },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read a text file in the studio workspace. Optionally pass start_line and end_line (1-based) to read a slice (e.g. tail of previous chapter).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative path to file" },
                        "start_line": { "type": "integer", "description": "Optional 1-based start line" },
                        "end_line": { "type": "integer", "description": "Optional 1-based end line (inclusive)" }
                    },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Create or overwrite a file in the studio workspace (e.g. Books/<Book>/Bible.md, State.md, Timeline.md, or NN - Title.md). Parent directories are created automatically.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative path to write" },
                        "content": { "type": "string", "description": "Full file contents" }
                    },
                    "required": ["path", "content"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "edit_file",
                "description": "Replace an exact target string with replacement in an existing file. Target must match uniquely.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative path to file" },
                        "target": { "type": "string", "description": "Exact existing text to replace" },
                        "replacement": { "type": "string", "description": "Replacement text" }
                    },
                    "required": ["path", "target", "replacement"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "run_lint",
                "description": "Run the built-in deterministic prose linter on a chapter file (word count, duplicate sentences, meta leakage, title echo, repetition, watch-verbs, rhythm).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative path to chapter markdown file" },
                        "min_words": { "type": "integer", "description": "Optional minimum word count" }
                    },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "call_crew",
                "description": "Dispatch an isolated crew member with a fresh, unpoisoned context window. Roles: 'writer' (dedicated prose novelist — delegate full chapter drafting and major prose rewrites to Writer, passing Bible.md, State.md, optional previous chapter/voice file, and the beat sheet in instruction; returns pure prose for Alice to write to disk), 'cheshire' (unbiased cold-reader; ONLY chapter prose files allowed — Bible/State/Timeline are blocked by firewall), 'caterpillar' (continuity keeper; pass Bible.md, State.md, Timeline.md, and chapter file), 'white-rabbit' (narrow real-world fact scout; no files required), 'seven' (visual scene & image-prompt designer; pass Bible.md, State.md, and the selected passage in instruction).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "role": { "type": "string", "enum": ["writer", "cheshire", "caterpillar", "white-rabbit", "seven"] },
                        "instruction": { "type": "string", "description": "Task or question for the crew member" },
                        "files": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "Relative file paths to attach to the crew member's isolated prompt"
                        }
                    },
                    "required": ["role", "instruction"]
                }
            }
        }),
    ]
}

/// Safely resolves a relative path inside `workspace_root`, rejecting `..` escapes or absolute paths.
pub fn resolve_safe_path(workspace_root: &Path, rel: &str) -> Result<PathBuf> {
    let trimmed = rel.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Ok(workspace_root.to_path_buf());
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        bail!("absolute paths are not allowed: {trimmed}");
    }
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(c) => clean.push(c),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("path escapes workspace root: {trimmed}");
            }
        }
    }
    Ok(workspace_root.join(clean))
}

/// Enforces Cheshire's strict context firewall: never allow Bible.md, State.md, Timeline.md,
/// or anything outside configured prose extensions to poison the unbiased cold-read.
pub fn validate_cheshire_files(files: &[String]) -> Result<()> {
    validate_cheshire_files_with_config(files, &CheshireConfig::default())
}

pub fn validate_cheshire_files_with_config(files: &[String], cfg: &CheshireConfig) -> Result<()> {
    if files.is_empty() {
        bail!("Cheshire requires at least one chapter prose file");
    }
    for f in files {
        let lower = f.replace('\\', "/").to_ascii_lowercase();
        if lower.ends_with("bible.md")
            || lower.ends_with("state.md")
            || lower.ends_with("timeline.md")
            || lower.ends_with("notebook.md")
            || lower.contains("studio/")
            || lower.contains("custom/")
        {
            bail!(
                "Cheshire context firewall blocked {f:?}: Cheshire may read ONLY chapter prose, never Bible/State/Timeline or studio/custom files"
            );
        }
        for blocked in &cfg.extra_blocked_names {
            let b = blocked.trim().to_ascii_lowercase();
            if !b.is_empty() && lower.contains(&b) {
                bail!("Cheshire context firewall blocked {f:?} (matched custom rule {blocked:?})");
            }
        }
        if !cfg.prose_extensions.is_empty() {
            let ext = Path::new(f)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let allowed = cfg
                .prose_extensions
                .iter()
                .any(|a| a.trim_start_matches('.').eq_ignore_ascii_case(&ext));
            if !allowed {
                bail!(
                    "Cheshire context firewall blocked {f:?}: extension '.{ext}' is not in configured prose_extensions ({:?})",
                    cfg.prose_extensions
                );
            }
        }
    }
    Ok(())
}

pub fn exec_list_files(root: &Path, args: &Value) -> Result<String> {
    let rel = args.get("path").and_then(Value::as_str).unwrap_or(".");
    let dir = resolve_safe_path(root, rel)?;
    if !dir.is_dir() {
        bail!("not a directory: {rel}");
    }
    let mut entries = Vec::new();
    for e in fs::read_dir(&dir)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let suffix = if e.file_type()?.is_dir() { "/" } else { "" };
        entries.push(format!("{name}{suffix}"));
    }
    entries.sort();
    Ok(entries.join("\n"))
}

pub fn exec_read_file(root: &Path, args: &Value) -> Result<String> {
    let rel = args
        .get("path")
        .and_then(Value::as_str)
        .context("missing 'path'")?;
    let path = resolve_safe_path(root, rel)?;
    let raw = fs::read_to_string(&path).with_context(|| format!("failed to read {rel}"))?;
    let start = args.get("start_line").and_then(Value::as_u64).map(|n| n.max(1) as usize);
    let end = args.get("end_line").and_then(Value::as_u64).map(|n| n as usize);
    if start.is_none() && end.is_none() {
        return Ok(raw);
    }
    let lines: Vec<&str> = raw.lines().collect();
    let s = start.unwrap_or(1).saturating_sub(1).min(lines.len());
    let e = end.unwrap_or(lines.len()).min(lines.len());
    if s >= e {
        return Ok(String::new());
    }
    Ok(lines[s..e].join("\n"))
}

pub fn exec_write_file(root: &Path, args: &Value) -> Result<String> {
    let rel = args
        .get("path")
        .and_then(Value::as_str)
        .context("missing 'path'")?;
    let content = args
        .get("content")
        .and_then(Value::as_str)
        .context("missing 'content'")?;
    let path = resolve_safe_path(root, rel)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, content).with_context(|| format!("failed to write {rel}"))?;
    let words = content.split_whitespace().count();
    Ok(format!("Wrote {rel} ({words} words, {} bytes).", content.len()))
}

pub fn exec_edit_file(root: &Path, args: &Value) -> Result<String> {
    let rel = args
        .get("path")
        .and_then(Value::as_str)
        .context("missing 'path'")?;
    let target = args
        .get("target")
        .and_then(Value::as_str)
        .context("missing 'target'")?;
    let replacement = args
        .get("replacement")
        .and_then(Value::as_str)
        .context("missing 'replacement'")?;
    let path = resolve_safe_path(root, rel)?;
    let raw = fs::read_to_string(&path).with_context(|| format!("failed to read {rel}"))?;
    let matches = raw.matches(target).count();
    if matches == 0 {
        bail!("target text not found in {rel}");
    }
    if matches > 1 {
        bail!("target text matched {matches} times in {rel}; provide more surrounding context");
    }
    let updated = raw.replacen(target, replacement, 1);
    fs::write(&path, &updated)?;
    Ok(format!("Edited {rel} cleanly."))
}

pub fn exec_run_lint(root: &Path, args: &Value, base_cfg: &LintConfig) -> Result<String> {
    let rel = args
        .get("path")
        .and_then(Value::as_str)
        .context("missing 'path'")?;
    let mut cfg = base_cfg.clone();
    if let Some(n) = args.get("min_words").and_then(Value::as_u64) {
        cfg.min_words = Some(n as usize);
    }
    let path = resolve_safe_path(root, rel)?;
    let report = lint::check_chapter_with_config(&path, &cfg)?;
    Ok(report.format_human())
}

/// Live web research tool definitions exposed to White Rabbit (Fact Scout).
pub fn white_rabbit_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "web_search",
                "description": "Search the live web and Wikipedia for factual real-world information (numbers, history, physics, biology, technical specs). Returns titled results with snippets and URLs.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Targeted factual search query" }
                    },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "fetch_page",
                "description": "Fetch and extract readable plain text from a specific HTTP/HTTPS URL returned by web_search to verify details.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "Full http:// or https:// URL to fetch" }
                    },
                    "required": ["url"]
                }
            }
        }),
    ]
}

fn strip_html_tags(raw: &str) -> String {
    let script_re = regex::Regex::new(r"(?is)<(script|style|noscript|svg)[^>]*>.*?</(script|style|noscript|svg)>").unwrap();
    let no_scripts = script_re.replace_all(raw, " ");
    let tag_re = regex::Regex::new(r"(?is)<[^>]+>").unwrap();
    let plain = tag_re.replace_all(&no_scripts, " ");
    let decoded = plain
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    let ws_re = regex::Regex::new(r"\s+").unwrap();
    ws_re.replace_all(decoded.trim(), " ").to_string()
}

pub async fn exec_web_search(args: &Value) -> Result<String> {
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context("missing 'query'")?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("alice-studio-white-rabbit/0.1 (fact-scout; +https://gramoflava.xyz)")
        .build()?;

    let mut sections: Vec<String> = Vec::new();
    let has_cyrillic = query.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    let wiki_hosts: &[&str] = if has_cyrillic {
        &["ru.wikipedia.org", "en.wikipedia.org"]
    } else {
        &["en.wikipedia.org"]
    };

    // 1. Optional Tavily or Brave Search API if user set env vars (TAVILY_API_KEY / BRAVE_API_KEY)
    if let Ok(tavily_key) = std::env::var("TAVILY_API_KEY") {
        if !tavily_key.trim().is_empty() {
            if let Ok(resp) = client
                .post("https://api.tavily.com/search")
                .json(&json!({
                    "api_key": tavily_key.trim(),
                    "query": query,
                    "max_results": 5,
                    "include_answer": true
                }))
                .send()
                .await
            {
                if let Ok(val) = resp.json::<Value>().await {
                    let mut out = String::from("### Web Search (Tavily)\n");
                    if let Some(ans) = val.get("answer").and_then(Value::as_str) {
                        if !ans.trim().is_empty() {
                            out.push_str(&format!("Summary: {ans}\n\n"));
                        }
                    }
                    if let Some(arr) = val.get("results").and_then(Value::as_array) {
                        for r in arr {
                            let title = r.get("title").and_then(Value::as_str).unwrap_or("");
                            let url = r.get("url").and_then(Value::as_str).unwrap_or("");
                            let content = r.get("content").and_then(Value::as_str).unwrap_or("");
                            out.push_str(&format!("- **{title}** ({url})\n  {content}\n"));
                        }
                    }
                    sections.push(out);
                }
            }
        }
    }

    if let Ok(brave_key) = std::env::var("BRAVE_API_KEY") {
        if !brave_key.trim().is_empty() {
            if let Ok(resp) = client
                .get("https://api.search.brave.com/res/v1/web/search")
                .header("X-Subscription-Token", brave_key.trim())
                .header("Accept", "application/json")
                .query(&[("q", query), ("count", "5")])
                .send()
                .await
            {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(arr) = val
                        .get("web")
                        .and_then(|w| w.get("results"))
                        .and_then(Value::as_array)
                    {
                        if !arr.is_empty() {
                            let mut out = String::from("### Web Search (Brave)\n");
                            for r in arr {
                                let title = r.get("title").and_then(Value::as_str).unwrap_or("");
                                let url = r.get("url").and_then(Value::as_str).unwrap_or("");
                                let desc = r.get("description").and_then(Value::as_str).unwrap_or("");
                                out.push_str(&format!("- **{title}** ({url})\n  {desc}\n"));
                            }
                            sections.push(out);
                        }
                    }
                }
            }
        }
    }

    // 2. Official Wikipedia Search + Intro Extracts (reliable, zero bot blocks, rich factual text)
    for host in wiki_hosts {
        let api_url = format!("https://{host}/w/api.php");
        if let Ok(resp) = client
            .get(&api_url)
            .query(&[
                ("action", "query"),
                ("generator", "search"),
                ("gsrsearch", query),
                ("gsrlimit", "4"),
                ("prop", "extracts"),
                ("exintro", "1"),
                ("explaintext", "1"),
                ("exchars", "900"),
                ("format", "json"),
                ("utf8", "1"),
            ])
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(pages) = val
                        .get("query")
                        .and_then(|q| q.get("pages"))
                        .and_then(Value::as_object)
                    {
                        let mut sorted: Vec<&Value> = pages.values().collect();
                        sorted.sort_by_key(|v| v.get("index").and_then(Value::as_u64).unwrap_or(99));
                        if !sorted.is_empty() {
                            let mut out = format!("### Wikipedia ({host})\n");
                            for page in sorted {
                                let title = page.get("title").and_then(Value::as_str).unwrap_or("");
                                let extract = page.get("extract").and_then(Value::as_str).unwrap_or("").trim();
                                let slug = title.replace(' ', "_");
                                out.push_str(&format!(
                                    "- **{title}** (https://{host}/wiki/{slug})\n  {extract}\n\n"
                                ));
                            }
                            sections.push(out);
                        }
                    }
                }
            }
        }
    }

    if sections.is_empty() {
        Ok(format!(
            "No live results returned for '{query}'. Try shorter keywords (e.g. the main noun/topic) or fetch a specific Wikipedia article URL."
        ))
    } else {
        Ok(sections.join("\n"))
    }
}

pub async fn exec_fetch_page(args: &Value) -> Result<String> {
    let url = args
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context("missing 'url'")?;
    if !url.starts_with("http://") && !url.starts_with("https://") {
        bail!("fetch_page only accepts http:// or https:// URLs");
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("alice-studio-white-rabbit/0.1 (fact-scout; +https://gramoflava.xyz)")
        .build()?;

    // Clean full plain-text extract for Wikipedia URLs via official MediaWiki API
    if let Some(idx) = url.find(".wikipedia.org/wiki/") {
        let host = url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or("en.wikipedia.org");
        let raw_title = &url[idx + ".wikipedia.org/wiki/".len()..];
        let title = urlencoding_decode(raw_title.split('#').next().unwrap_or(raw_title)).replace('_', " ");
        let api_url = format!("https://{host}/w/api.php");
        if let Ok(resp) = client
            .get(&api_url)
            .query(&[
                ("action", "query"),
                ("titles", title.as_str()),
                ("prop", "extracts"),
                ("explaintext", "1"),
                ("exchars", "6500"),
                ("redirects", "1"),
                ("format", "json"),
                ("utf8", "1"),
            ])
            .send()
            .await
        {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(pages) = val.get("query").and_then(|q| q.get("pages")).and_then(Value::as_object) {
                    if let Some(extract) = pages.values().find_map(|p| p.get("extract").and_then(Value::as_str)) {
                        if !extract.trim().is_empty() {
                            return Ok(format!("URL: {url}\n\n{}", extract.trim()));
                        }
                    }
                }
            }
        }
    }

    let resp = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("failed fetching {url}"))?;
    let status = resp.status();
    if !status.is_success() {
        bail!("GET {url} returned HTTP {status}");
    }
    let html = resp.text().await?;
    let plain = strip_html_tags(&html);
    let truncated: String = plain.chars().take(6000).collect();
    Ok(format!("URL: {url}\n\n{truncated}"))
}

fn urlencoding_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cheshire_firewall_blocks_bible_and_state() {
        assert!(validate_cheshire_files(&["Books/Demo/Bible.md".into()]).is_err());
        assert!(validate_cheshire_files(&["Books/Demo/State.md".into()]).is_err());
        assert!(validate_cheshire_files(&["Books/Demo/Timeline.md".into()]).is_err());
        assert!(validate_cheshire_files(&["Books/Demo/01 - Dawn.md".into()]).is_ok());
    }

    #[test]
    fn safe_path_rejects_traversal() {
        let root = Path::new("/tmp/workspace");
        assert!(resolve_safe_path(root, "../secret").is_err());
        assert!(resolve_safe_path(root, "/etc/passwd").is_err());
        assert_eq!(
            resolve_safe_path(root, "Books/Demo/State.md").unwrap(),
            PathBuf::from("/tmp/workspace/Books/Demo/State.md")
        );
    }
}
