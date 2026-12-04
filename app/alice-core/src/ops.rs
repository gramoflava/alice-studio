use anyhow::{bail, Context, Result};
use chrono::Utc;
use std::fs;
use std::path::Path;

use crate::config::{Config, Persona};
use crate::custom::CustomLayer;
use crate::llm::{ChatRequest, LlmClient, Message};
use crate::tools;

pub fn sanitize_filename_stem(raw: &str, fallback: &str) -> String {
    let s: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = s.trim_matches('-').to_string();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    }
}

/// Runs the Seven crew persona on a selected passage, anchored to Bible.md and State.md.
pub async fn generate_image_prompt(
    workspace: &Path,
    config: &Config,
    book: Option<&str>,
    passage: &str,
    note: Option<&str>,
) -> Result<String> {
    let custom = CustomLayer::load(workspace).unwrap_or_default();
    let mut role_prompt = fs::read_to_string(workspace.join("studio/crew/seven.md"))
        .context("missing studio/crew/seven.md")?;
    if let Some(extra) = custom.crew_addition("seven") {
        role_prompt.push_str(&format!(
            "\n\n---\n\n## User Custom Instructions\n\n{extra}\n"
        ));
    }

    let mut user_payload = String::new();
    user_payload.push_str("Create a canon-accurate image-generation prompt and Markdown image placeholder for the selected passage below.\n");
    if let Some(n) = note {
        if !n.trim().is_empty() {
            user_payload.push_str(&format!("\nAuthor framing note: {}\n", n.trim()));
        }
    }
    user_payload.push_str(&format!("\n--- SELECTED PASSAGE ---\n{}\n--- END PASSAGE ---\n", passage.trim()));

    if let Some(b) = book {
        if !b.trim().is_empty() {
            for mf in ["Bible.md", "State.md"] {
                let rel = format!("Books/{b}/{mf}");
                if let Ok(p) = tools::resolve_safe_path(workspace, &rel) {
                    if let Ok(body) = fs::read_to_string(&p) {
                        user_payload.push_str(&format!("\n--- FILE: {rel} ---\n{body}\n--- END FILE ---\n"));
                    }
                }
            }
        }
    }

    let client = LlmClient::new(&config.endpoint, &config.api_key);
    let pcfg = config.persona(Persona::Seven);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![Message::system(role_prompt), Message::user(user_payload)],
        tools: Vec::new(),
        temperature: pcfg.temperature,
        max_tokens: pcfg.max_tokens,
    };
    let resp = client.chat_once(&req).await?;
    Ok(resp.content)
}

/// Saves raw image bytes into `Books/<book>/images/<stem>.<ext>`.
/// Returns `(workspace_rel_path, book_rel_path)` e.g. `("Books/Foo/images/scene.png", "images/scene.png")`.
pub fn attach_image_bytes(
    workspace: &Path,
    book: &str,
    filename_hint: Option<&str>,
    ext_hint: Option<&str>,
    bytes: &[u8],
) -> Result<(String, String)> {
    if book.trim().is_empty() {
        bail!("book name is required to attach an image");
    }
    let ext = ext_hint
        .map(|e| e.trim_start_matches('.').to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .unwrap_or_else(|| "png".to_string());

    let default_stem = format!("scene-{}", Utc::now().format("%Y%m%d-%H%M%S"));
    let stem = filename_hint
        .map(|h| {
            let p = Path::new(h);
            let s = p.file_stem().and_then(|x| x.to_str()).unwrap_or(h);
            sanitize_filename_stem(s, &default_stem)
        })
        .unwrap_or(default_stem);

    let book_rel = format!("images/{stem}.{ext}");
    let ws_rel = format!("Books/{book}/{book_rel}");
    let dest = tools::resolve_safe_path(workspace, &ws_rel)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&dest, bytes)
        .with_context(|| format!("failed to save image to {}", dest.display()))?;
    Ok((ws_rel, book_rel))
}

/// Copies a local image file into `Books/<book>/images/`.
pub fn attach_image_file(
    workspace: &Path,
    book: &str,
    src_path: &Path,
    name_override: Option<&str>,
) -> Result<(String, String)> {
    let bytes = fs::read(src_path)
        .with_context(|| format!("failed to read image file {}", src_path.display()))?;
    let ext = src_path.extension().and_then(|e| e.to_str());
    let hint = name_override.or_else(|| src_path.file_name().and_then(|n| n.to_str()));
    attach_image_bytes(workspace, book, hint, ext, &bytes)
}

/// Generates 2–3 sample paragraphs demonstrating `voice_rules` applied to `sample_prompt`.
pub async fn generate_voice_sample(
    workspace: &Path,
    config: &Config,
    voice_rules: &str,
    sample_prompt: &str,
) -> Result<String> {
    let craft = fs::read_to_string(workspace.join("studio/craft.md")).unwrap_or_default();
    let custom = CustomLayer::load(workspace).unwrap_or_default();
    let mut sys = format!(
        "You are Alice, testing a narrative voice in fitting-room mode.\n\
         Write 2–3 vivid paragraphs (180–320 words) that strictly obey the Voice Rules below \
         and the Core Fiction Craft rules. Output ONLY the sample prose — no title, no intro, no commentary.\n\n\
         --- CORE CRAFT ---\n{craft}\n"
    );
    if let Some(extra) = &custom.craft_extra {
        sys.push_str(&format!("\n--- USER CUSTOM CRAFT ---\n{extra}\n"));
    }
    sys.push_str(&format!("\n--- VOICE RULES ---\n{}\n", voice_rules.trim()));

    let client = LlmClient::new(&config.endpoint, &config.api_key);
    let pcfg = config.persona(Persona::Alice);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![
            Message::system(sys),
            Message::user(format!("Scene prompt: {}", sample_prompt.trim())),
        ],
        tools: Vec::new(),
        temperature: pcfg.temperature,
        max_tokens: 1024,
    };
    let resp = client.chat_once(&req).await?;
    Ok(resp.content)
}

/// Analyzes reference prose and extracts a reusable Voice Pack (never copying proper nouns or plot).
pub async fn extract_voice_from_text(
    config: &Config,
    source_text: &str,
    voice_name: &str,
) -> Result<String> {
    // Bound sample to ~3,000 words so local context stays lean
    let words: Vec<&str> = source_text.split_whitespace().collect();
    let excerpt = if words.len() > 3000 {
        words[..3000].join(" ")
    } else {
        source_text.to_string()
    };

    let sys = "\
You are Alice, a literary style analyst extracting a reusable Voice Pack from reference prose.
Derive concrete, imitable rules — NEVER vibe-words ('lyrical, haunting, evocative') and NEVER copy
the source's proper nouns, character names, subject matter, or sentences. The resulting voice must
work for a completely different story.

Output ONLY clean markdown in this exact template:

# Voice: <Name>

- **POV & tense:** <e.g. close third, past>
- **Rhythm:** <sentence length habits and when they break>
- **Paragraphs:** <shape and length habits>
- **Dialogue / Format:** <how dialogue or structure is carried>
- **Attention:** <what this voice notices; what it skips>
- **Does:** <3–5 concrete stylistic moves>
- **Never:** <3–5 concrete prohibitions>";

    let client = LlmClient::new(&config.endpoint, &config.api_key);
    let pcfg = config.persona(Persona::Alice);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![
            Message::system(sys),
            Message::user(format!(
                "Voice name: {voice_name}\n\n--- REFERENCE TEXT ---\n{excerpt}\n--- END REFERENCE ---"
            )),
        ],
        tools: Vec::new(),
        temperature: 0.3,
        max_tokens: 1200,
    };
    let resp = client.chat_once(&req).await?;
    Ok(resp.content)
}
