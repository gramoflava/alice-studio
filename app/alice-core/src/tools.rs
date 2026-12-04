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
