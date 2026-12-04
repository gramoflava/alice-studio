use anyhow::{bail, Context, Result};
use chrono::Utc;
use std::fs;
use std::path::Path;

use crate::config::{Config, Persona};
use crate::custom::CustomLayer;
use crate::llm::{ChatRequest, Message};
use crate::tools;

/// Scaffolds a new book folder under `Books/<title>/` with `Bible.md`, `State.md`, and `Timeline.md`.
pub fn create_book(workspace: &Path, title: &str, premise: Option<&str>) -> Result<String> {
    let clean = title.trim();
    if clean.is_empty() {
        bail!("book title cannot be empty");
    }
    if clean.contains('/') || clean.contains('\\') || clean.contains("..") {
        bail!("book title cannot contain path separators");
    }
    let rel = format!("Books/{clean}");
    let dir = tools::resolve_safe_path(workspace, &rel)?;
    if dir.exists() {
        bail!("book already exists: {clean}");
    }
    fs::create_dir_all(&dir)?;

    let premise_text = premise
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("(Describe your premise in chat with Alice or edit this file directly.)");

    let bible = format!(
        "# {clean} — Bible\n\n\
         ## Premise\n\
         {premise_text}\n\n\
         ## Target\n\
         - Chapter length: ~2,000–2,500 words\n\n\
         ## Voice\n\
         - **POV & tense:** (to be shaped with Alice)\n\n\
         ## Characters\n\
         - (add characters as they emerge)\n\n\
         ## World Rules\n\
         - (add constraints as they emerge)\n\n\
         ## Overarching Horizon (mutable)\n\
         - (loose ideas — free to evolve)\n"
    );
    let state = format!(
        "# {clean} — Living State\n\n\
         ## Where We Are\n\
         - Last chapter: None (ready to spark & workshop Chapter 1)\n\
         - Clock: Day 1\n\
         - Positions: (not yet set)\n\n\
         ## Conditions & Gear\n\
         - None yet.\n\n\
         ## Knowledge & Tension\n\
         - None yet.\n\n\
         ## Open Threads (Soft Hooks)\n\
         - None yet.\n"
    );
    let timeline = format!(
        "# {clean} — Timeline\n\n\
         ## Seed Canon\n\
         - Book created.\n"
    );

    fs::write(dir.join("Bible.md"), bible)?;
    fs::write(dir.join("State.md"), state)?;
    fs::write(dir.join("Timeline.md"), timeline)?;
    Ok(clean.to_string())
}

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

    let client = config.client_for(Persona::Seven);
    let pcfg = config.persona(Persona::Seven);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![Message::system(role_prompt), Message::user(user_payload)],
        tools: Vec::new(),
        temperature: config.effective_temperature(Persona::Seven),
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

    let client = config.client_for(Persona::Writer);
    let pcfg = config.persona(Persona::Writer);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![
            Message::system(sys),
            Message::user(format!("Scene prompt: {}", sample_prompt.trim())),
        ],
        tools: Vec::new(),
        temperature: config.effective_temperature(Persona::Writer),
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

    let client = config.client_for(Persona::Alice);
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

/// Creates a new voice pack or revises an existing one from a plain-language author instruction
/// (e.g. "too dense, shorter sentences and drier humor").
pub async fn tune_voice(
    config: &Config,
    current_rules: &str,
    instruction: &str,
) -> Result<String> {
    let sys = "\
You are Alice, a literary voice designer.
Given optional existing Voice Rules and the writer's direction (either to create a brand-new voice
from scratch or to adjust an existing voice, e.g. 'too dense, more air, drier dialogue'),
return the complete updated Voice Pack in clean markdown.

Rules:
- Keep every line concrete and imitable — never vague vibe-words ('lyrical, haunting, evocative').
- Preserve existing rules that the writer did not ask to change.
- Output ONLY the markdown Voice Pack (no preamble, no explanation) in this shape:

# Voice: <Concise Descriptive Name>

- **POV & tense:** ...
- **Rhythm:** ...
- **Paragraphs:** ...
- **Dialogue / Format:** ...
- **Attention:** ...
- **Does:** ...
- **Never:** ...";

    let user = if current_rules.trim().is_empty() {
        format!("Create a new voice pack from this direction:\n\n{}", instruction.trim())
    } else {
        format!(
            "Current Voice Rules:\n{}\n\nWriter's adjustment:\n{}",
            current_rules.trim(),
            instruction.trim()
        )
    };

    let client = config.client_for(Persona::Alice);
    let pcfg = config.persona(Persona::Alice);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![Message::system(sys), Message::user(user)],
        tools: Vec::new(),
        temperature: 0.45,
        max_tokens: 1200,
    };
    let resp = client.chat_once(&req).await?;
    Ok(resp.content)
}

/// Runs any crew persona (writer, cheshire, caterpillar, white-rabbit, seven) directly with its
/// configured gateway, model, temperature, and isolation rules.
pub async fn run_crew(
    workspace: &Path,
    config: &Config,
    persona: Persona,
    instruction: &str,
    files: &[String],
) -> Result<String> {
    if persona == Persona::Alice {
        bail!("use interactive chat or --prompt for Alice; `crew` is for specialist crew personas");
    }
    let custom = CustomLayer::load(workspace).unwrap_or_default();
    if persona == Persona::Cheshire {
        tools::validate_cheshire_files_with_config(files, &custom.toml.cheshire)?;
    }

    let role_file = workspace
        .join("studio")
        .join("crew")
        .join(format!("{}.md", persona.as_str()));
    let mut role_prompt = fs::read_to_string(&role_file)
        .with_context(|| format!("missing {}", role_file.display()))?;
    if let Some(extra) = custom.crew_addition(persona.as_str()) {
        role_prompt.push_str(&format!(
            "\n\n---\n\n## User Custom Instructions\n\n{extra}\n"
        ));
    }
    if persona == Persona::Writer {
        let craft = fs::read_to_string(workspace.join("studio").join("craft.md")).unwrap_or_default();
        if !craft.trim().is_empty() {
            role_prompt.push_str(&format!("\n\n---\n\n{craft}\n"));
        }
        if let Some(extra) = &custom.craft_extra {
            role_prompt.push_str(&format!(
                "\n\n---\n\n## User Custom Craft Rules (from custom/craft.md)\n\n{extra}\n"
            ));
        }
    }

    let mut user_payload = String::new();
    user_payload.push_str(instruction.trim());
    for f in files {
        let p = tools::resolve_safe_path(workspace, f)?;
        let body = fs::read_to_string(&p).with_context(|| format!("failed reading {f}"))?;
        user_payload.push_str(&format!("\n\n--- FILE: {f} ---\n{body}\n--- END FILE ---"));
    }

    let client = config.client_for(persona);
    let pcfg = config.persona(persona);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![Message::system(role_prompt), Message::user(user_payload)],
        tools: Vec::new(),
        temperature: config.effective_temperature(persona),
        max_tokens: pcfg.max_tokens,
    };
    let resp = client.chat_once(&req).await?;
    Ok(resp.content)
}
