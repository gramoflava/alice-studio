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
    generate_image_prompt_with_style(workspace, config, book, passage, note, None).await
}

/// Runs Seven with an optional stored illustration style pre-prompt prepended to the frame description.
pub async fn generate_image_prompt_with_style(
    workspace: &Path,
    config: &Config,
    book: Option<&str>,
    passage: &str,
    note: Option<&str>,
    style_preprompt: Option<&str>,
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
    if let Some(sp) = style_preprompt {
        if !sp.trim().is_empty() {
            user_payload.push_str(&format!(
                "\nMandatory Art Style Pre-prompt (MUST be woven/prepended at the very start of the ```image-prompt block verbatim or seamlessly):\n{}\n",
                sp.trim()
            ));
        }
    }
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
        max_tokens: pcfg.max_tokens.max(2048),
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

#[derive(Debug, Clone, serde::Serialize)]
pub struct DetailedGeneration {
    pub content: String,
    pub reasoning: String,
    pub finish_reason: Option<String>,
    pub model: String,
    pub gateway: String,
}

/// Generates 2–3 sample paragraphs demonstrating `voice_rules` applied to `sample_prompt`.
pub async fn generate_voice_sample(
    workspace: &Path,
    config: &Config,
    voice_rules: &str,
    sample_prompt: &str,
) -> Result<String> {
    let res = generate_voice_sample_detailed(workspace, config, voice_rules, sample_prompt).await?;
    Ok(res.content)
}

/// Detailed voice sample generator that preserves reasoning tokens and uses enough token budget
/// so thinking/reasoning models do not exhaust `max_tokens` before emitting prose.
pub async fn generate_voice_sample_detailed(
    workspace: &Path,
    config: &Config,
    voice_rules: &str,
    sample_prompt: &str,
) -> Result<DetailedGeneration> {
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
    let gw = config.gateway_for(Persona::Writer);
    let pcfg = config.persona(Persona::Writer);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![
            Message::system(sys),
            Message::user(format!("Scene prompt: {}", sample_prompt.trim())),
        ],
        tools: Vec::new(),
        temperature: config.effective_temperature(Persona::Writer),
        // High budget so reasoning models can think AND still emit the 2-3 prose paragraphs
        max_tokens: pcfg.max_tokens.max(4096),
    };
    let resp = client.chat_once(&req).await?;
    Ok(DetailedGeneration {
        content: resp.content,
        reasoning: resp.reasoning,
        finish_reason: resp.finish_reason,
        model: pcfg.model.clone(),
        gateway: gw.name,
    })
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
    if persona == Persona::WhiteRabbit {
        let resp = run_white_rabbit_loop(
            &client,
            &pcfg.model,
            role_prompt,
            user_payload,
            config.effective_temperature(persona),
            pcfg.max_tokens.max(3072),
            None,
        )
        .await?;
        return Ok(resp.content);
    }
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

/// Runs White Rabbit with live `web_search` and `fetch_page` tool calling (up to 5 rounds).
pub async fn run_white_rabbit_loop(
    client: &crate::llm::LlmClient,
    model: &str,
    system_prompt: String,
    user_payload: String,
    temperature: f32,
    max_tokens: u32,
    trace_tx: Option<&tokio::sync::mpsc::UnboundedSender<crate::engine::EngineEvent>>,
) -> Result<crate::llm::ChatResponse> {
    let tools = tools::white_rabbit_tool_definitions();
    let mut messages = vec![
        Message::system(format!(
            "{system_prompt}\n\n---\n\nYou have live web access via `web_search` and `fetch_page`. \
             Use `web_search` to ground facts, then brief the author like a concise subject-matter expert (<=250 words): \
             state each fact once without repetition, and omit raw URLs from your final reply."
        )),
        Message::user(user_payload),
    ];

    let mut all_reasoning = Vec::new();
    for _round in 0..4 {
        let req = ChatRequest {
            model: model.to_string(),
            messages: messages.clone(),
            tools: tools.clone(),
            temperature,
            max_tokens: max_tokens.max(4096),
        };
        let mut resp = client.chat_once(&req).await?;
        if !resp.reasoning.trim().is_empty() {
            all_reasoning.push(resp.reasoning.clone());
        }

        messages.push(Message::assistant(
            if resp.content.is_empty() {
                None
            } else {
                Some(resp.content.clone())
            },
            if resp.tool_calls.is_empty() {
                None
            } else {
                Some(resp.tool_calls.clone())
            },
        ));

        if resp.tool_calls.is_empty() && !resp.content.trim().is_empty() {
            resp.reasoning = all_reasoning.join("\n\n---\n\n");
            return Ok(resp);
        }

        if resp.tool_calls.is_empty() {
            break;
        }

        for tc in &resp.tool_calls {
            let name = tc.function.name.as_str();
            let args: serde_json::Value = serde_json::from_str(&tc.function.arguments)
                .unwrap_or_else(|_| serde_json::Value::Object(Default::default()));
            let summary = args
                .get("query")
                .or_else(|| args.get("url"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or(name)
                .to_string();

            if let Some(tx) = trace_tx {
                let _ = tx.send(crate::engine::EngineEvent::ToolStart {
                    name: format!("white-rabbit:{name}"),
                    summary: summary.clone(),
                });
            }

            let exec = match name {
                "web_search" => tools::exec_web_search(&args).await,
                "fetch_page" => tools::exec_fetch_page(&args).await,
                other => Err(anyhow::anyhow!("unknown white-rabbit tool: {other}")),
            };

            let req_preview = serde_json::to_string_pretty(&args).ok();
            let result_text = match exec {
                Ok(out) => {
                    if let Some(tx) = trace_tx {
                        let _ = tx.send(crate::engine::EngineEvent::ToolDone {
                            name: format!("white-rabbit:{name}"),
                            summary: summary.clone(),
                            ok: true,
                            request: req_preview,
                            response: Some(out.chars().take(1800).collect()),
                        });
                    }
                    out
                }
                Err(e) => {
                    let msg = format!("Tool error: {e}");
                    if let Some(tx) = trace_tx {
                        let _ = tx.send(crate::engine::EngineEvent::ToolDone {
                            name: format!("white-rabbit:{name}"),
                            summary: msg.clone(),
                            ok: false,
                            request: req_preview,
                            response: Some(msg.clone()),
                        });
                    }
                    msg
                }
            };
            messages.push(Message::tool_result(tc.id.clone(), result_text));
        }
    }

    // Guaranteed final tool-free synthesis turn so White Rabbit NEVER returns an empty response
    messages.push(Message::user(
        "You have completed your searches. Now brief the author like a concise subject-matter expert (<=250 words): \
         give the direct answer, concrete physical/sensory details usable on the page, and 1–2 common traps to avoid. \
         Never repeat the same number twice, omit raw URLs/link lists, and briefly flag anything you could not verify. \
         Do not call any more tools.",
    ));
    let final_req = ChatRequest {
        model: model.to_string(),
        messages,
        tools: Vec::new(),
        temperature,
        max_tokens: max_tokens.max(4096),
    };
    let mut final_resp = client.chat_once(&final_req).await?;
    if !final_resp.reasoning.trim().is_empty() {
        all_reasoning.push(final_resp.reasoning.clone());
    }
    final_resp.reasoning = all_reasoning.join("\n\n---\n\n");
    Ok(final_resp)
}

/// Tests any persona (including Alice) with optional gateway/model/override overrides.
pub async fn test_persona(
    workspace: &Path,
    config: &Config,
    persona: Persona,
    gateway_override: Option<&str>,
    model_override: Option<&str>,
    custom_override_text: Option<&str>,
    sample_prompt: &str,
) -> Result<DetailedGeneration> {
    let custom = CustomLayer::load(workspace).unwrap_or_default();
    let mut sys = if persona == Persona::Alice {
        fs::read_to_string(workspace.join("AGENTS.md")).unwrap_or_else(|_| {
            "You are Alice, the writer's creative partner and studio lead.".into()
        })
    } else {
        let role_file = workspace
            .join("studio")
            .join("crew")
            .join(format!("{}.md", persona.as_str()));
        fs::read_to_string(&role_file)
            .with_context(|| format!("missing {}", role_file.display()))?
    };

    let override_body = custom_override_text
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| custom.crew_addition(persona.as_str()));
    if let Some(extra) = override_body {
        sys.push_str(&format!("\n\n---\n\n## User Custom Instructions\n\n{extra}\n"));
    }

    let pcfg = config.persona(persona);
    let gw_name = gateway_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.gateway);
    let gw = config.resolve_gateway(gw_name);
    let model = model_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.model)
        .to_string();
    let client = crate::llm::LlmClient::new(gw.normalized_endpoint(), gw.api_key.clone());

    let resp = if persona == Persona::WhiteRabbit {
        run_white_rabbit_loop(
            &client,
            &model,
            sys,
            sample_prompt.trim().to_string(),
            config.effective_temperature(persona),
            pcfg.max_tokens.max(3072),
            None,
        )
        .await?
    } else {
        let req = ChatRequest {
            model: model.clone(),
            messages: vec![Message::system(sys), Message::user(sample_prompt.trim())],
            tools: Vec::new(),
            temperature: config.effective_temperature(persona),
            max_tokens: pcfg.max_tokens.max(3072),
        };
        client.chat_once(&req).await?
    };
    Ok(DetailedGeneration {
        content: resp.content,
        reasoning: resp.reasoning,
        finish_reason: resp.finish_reason,
        model,
        gateway: gw.name,
    })
}

/// Reworks a single selected passage/paragraph in place using Writer, anchored to Bible, State,
/// and any active optional texture facts.
pub async fn rework_passage(
    workspace: &Path,
    config: &Config,
    book: &str,
    paragraph: &str,
    selected_text: &str,
    instruction: &str,
    optional_facts: &[String],
    gateway_override: Option<&str>,
    model_override: Option<&str>,
) -> Result<DetailedGeneration> {
    let custom = CustomLayer::load(workspace).unwrap_or_default();
    let craft = fs::read_to_string(workspace.join("studio/craft.md")).unwrap_or_default();
    let writer_role = fs::read_to_string(workspace.join("studio/crew/writer.md")).unwrap_or_default();

    let mut sys = format!(
        "{writer_role}\n\n---\n\n{craft}\n\n\
         TASK: You are performing a surgical in-place rewrite of ONE paragraph from an existing chapter.\n\
         Return ONLY the revised replacement paragraph (no heading, no commentary, no quotes around the whole paragraph)."
    );
    if let Some(extra) = custom.crew_addition("writer") {
        sys.push_str(&format!("\n\n## User Writer Overrides\n{extra}"));
    }

    let mut user = String::new();
    for mf in ["Bible.md", "State.md"] {
        let rel = format!("Books/{book}/{mf}");
        if let Ok(p) = tools::resolve_safe_path(workspace, &rel) {
            if let Ok(body) = fs::read_to_string(&p) {
                user.push_str(&format!("--- {mf} ---\n{body}\n\n"));
            }
        }
    }
    if !optional_facts.is_empty() {
        user.push_str("--- OPTIONAL AMBIENT TEXTURE FACTS (weave naturally ONLY if a beat invites it; never dump as exposition) ---\n");
        for f in optional_facts {
            user.push_str(&format!("- {f}\n"));
        }
        user.push('\n');
    }
    user.push_str(&format!(
        "--- FULL PARAGRAPH ---\n{paragraph}\n\n\
         --- HIGHLIGHTED EXCERPT ---\n{selected_text}\n\n\
         --- AUTHOR REWORK INSTRUCTION ---\n{instruction}\n\n\
         Output ONLY the revised replacement paragraph:"
    ));

    let pcfg = config.persona(Persona::Writer);
    let gw_name = gateway_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.gateway);
    let gw = config.resolve_gateway(gw_name);
    let model = model_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.model)
        .to_string();
    let client = crate::llm::LlmClient::new(gw.normalized_endpoint(), gw.api_key.clone());

    let req = ChatRequest {
        model: model.clone(),
        messages: vec![Message::system(sys), Message::user(user)],
        tools: Vec::new(),
        temperature: config.effective_temperature(Persona::Writer),
        max_tokens: 3072,
    };
    let resp = client.chat_once(&req).await?;
    Ok(DetailedGeneration {
        content: resp.content,
        reasoning: resp.reasoning,
        finish_reason: resp.finish_reason,
        model,
        gateway: gw.name,
    })
}

/// Generates a full chapter prose take using a chosen gateway/model/voice, either compiling
/// from Pre-Draft beats/facts or re-drafting an existing chapter with a fresh model/voice.
#[allow(clippy::too_many_arguments)]
pub async fn generate_chapter_take(
    workspace: &Path,
    config: &Config,
    book: &str,
    chapter_title: &str,
    brief_or_source: &str,
    optional_facts: &[String],
    voice_rel_path: Option<&str>,
    gateway_override: Option<&str>,
    model_override: Option<&str>,
) -> Result<DetailedGeneration> {
    let custom = CustomLayer::load(workspace).unwrap_or_default();
    let craft = fs::read_to_string(workspace.join("studio/craft.md")).unwrap_or_default();
    let writer_role = fs::read_to_string(workspace.join("studio/crew/writer.md")).unwrap_or_default();

    let mut sys = format!("{writer_role}\n\n---\n\n{craft}\n");
    if let Some(extra) = &custom.craft_extra {
        sys.push_str(&format!("\n---\n\n{extra}\n"));
    }
    if let Some(extra) = custom.crew_addition("writer") {
        sys.push_str(&format!("\n---\n\n{extra}\n"));
    }
    if let Some(vp) = voice_rel_path {
        if !vp.trim().is_empty() && vp != "book-default" {
            if let Ok(p) = tools::resolve_safe_path(workspace, vp) {
                if let Ok(vbody) = fs::read_to_string(&p) {
                    sys.push_str(&format!("\n---\n\n## Active Voice Pack\n\n{vbody}\n"));
                }
            }
        }
    }

    let mut user = String::new();
    for mf in ["Bible.md", "State.md"] {
        let rel = format!("Books/{book}/{mf}");
        if let Ok(p) = tools::resolve_safe_path(workspace, &rel) {
            if let Ok(body) = fs::read_to_string(&p) {
                user.push_str(&format!("--- {mf} ---\n{body}\n\n"));
            }
        }
    }
    if !optional_facts.is_empty() {
        user.push_str("--- OPTIONAL AMBIENT TEXTURE FACTS (use subtly when a scene moment invites it; never force as exposition) ---\n");
        for f in optional_facts {
            user.push_str(&format!("- {f}\n"));
        }
        user.push('\n');
    }
    user.push_str(&format!(
        "Write the full chapter titled `# {chapter_title}` in clean Markdown prose (no meta commentary).\n\n\
         --- CHAPTER BRIEF / PRE-DRAFT / REFERENCE ---\n{brief_or_source}"
    ));

    let pcfg = config.persona(Persona::Writer);
    let gw_name = gateway_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.gateway);
    let gw = config.resolve_gateway(gw_name);
    let model = model_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.model)
        .to_string();
    let client = crate::llm::LlmClient::new(gw.normalized_endpoint(), gw.api_key.clone());

    let req = ChatRequest {
        model: model.clone(),
        messages: vec![Message::system(sys), Message::user(user)],
        tools: Vec::new(),
        temperature: config.effective_temperature(Persona::Writer),
        max_tokens: pcfg.max_tokens.max(6144),
    };
    let resp = client.chat_once(&req).await?;
    Ok(DetailedGeneration {
        content: resp.content,
        reasoning: resp.reasoning,
        finish_reason: resp.finish_reason,
        model,
        gateway: gw.name,
    })
}

/// Refines a chapter's pre-draft beat blocks using the author's marginal notes and book Bible/State.
pub async fn iterate_predraft_beats(
    workspace: &Path,
    config: &Config,
    book: &str,
    chapter_title: &str,
    beats_json: &str,
) -> Result<DetailedGeneration> {
    let sys = "\
You are Alice, refining a chapter's Pre-Draft beat structure before prose is written.
Given the book's Bible/State and the current JSON array of beat blocks (each with title, picked A/B, var_a, var_b, note, facts),
incorporate every author `note` into a sharper next-iteration beat list.
Keep the exact JSON array schema:
[{\"id\":\"...\",\"title\":\"...\",\"entities\":[...],\"picked\":\"A\",\"var_a\":\"...\",\"var_b\":\"...\",\"note\":\"\",\"facts\":[{\"text\":\"...\",\"checked\":true,\"by\":\"auto\",\"optional\":false}]}]
Output ONLY valid JSON (no markdown fences, no commentary).";

    let mut user = String::new();
    for mf in ["Bible.md", "State.md"] {
        let rel = format!("Books/{book}/{mf}");
        if let Ok(p) = tools::resolve_safe_path(workspace, &rel) {
            if let Ok(body) = fs::read_to_string(&p) {
                user.push_str(&format!("--- {mf} ---\n{body}\n\n"));
            }
        }
    }
    user.push_str(&format!(
        "Chapter: {chapter_title}\n\nCurrent Pre-Draft Beats JSON:\n{beats_json}"
    ));

    let client = config.client_for(Persona::Alice);
    let gw = config.gateway_for(Persona::Alice);
    let pcfg = config.persona(Persona::Alice);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![Message::system(sys), Message::user(user)],
        tools: Vec::new(),
        temperature: 0.5,
        max_tokens: pcfg.max_tokens.max(4096),
    };
    let resp = client.chat_once(&req).await?;
    Ok(DetailedGeneration {
        content: resp.content,
        reasoning: resp.reasoning,
        finish_reason: resp.finish_reason,
        model: pcfg.model.clone(),
        gateway: gw.name,
    })
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ReconstructedChar {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub arc: String,
    #[serde(default)]
    pub optional_facts: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ReconstructedArtifact {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub start_pct: u8,
    #[serde(default)]
    pub end_pct: u8,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ReconstructedChapterMeta {
    pub number: u32,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub day_label: String,
    #[serde(default)]
    pub primary_char: String,
    #[serde(default)]
    pub entities: Vec<String>,
    #[serde(default)]
    pub summary_beat: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ReconstructedBookPayload {
    #[serde(default)]
    pub premise: String,
    #[serde(default)]
    pub voice_summary: String,
    #[serde(default)]
    pub characters: Vec<ReconstructedChar>,
    #[serde(default)]
    pub artifacts: Vec<ReconstructedArtifact>,
    #[serde(default)]
    pub chapters: Vec<ReconstructedChapterMeta>,
}

/// Analyzes existing book chapters and returns a structured reconstruction proposal WITHOUT writing to disk.
pub async fn propose_bible_reconstruction(
    workspace: &Path,
    config: &Config,
    book: &str,
) -> Result<(ReconstructedBookPayload, DetailedGeneration)> {
    let space = crate::studio_state::StudioSpace::load_or_init(workspace, book)?;
    let mut chapters_digest = String::new();
    for node in &space.nodes {
        let prose = node
            .takes
            .iter()
            .find(|t| t.is_canon)
            .or_else(|| node.takes.first())
            .map(|t| t.prose.as_str())
            .unwrap_or("");
        if prose.trim().is_empty() {
            continue;
        }
        let words: Vec<&str> = prose.split_whitespace().collect();
        let excerpt = if words.len() > 600 {
            format!(
                "{}\n[...]\n{}",
                words[..360].join(" "),
                words[words.len() - 200..].join(" ")
            )
        } else {
            prose.to_string()
        };
        chapters_digest.push_str(&format!(
            "\n=== CHAPTER {:02}: {} ===\n{}\n",
            node.number, node.title, excerpt
        ));
    }

    if chapters_digest.trim().is_empty() {
        bail!("No chapter prose found in Books/{book} to reconstruct a Bible from.");
    }

    let sys = "\
You are Alice, a literary analyst reconstructing a Living Bible and Story Map from existing book chapters.
Extract concrete, grounded facts ONLY from the supplied chapters — never invent characters or events not present.
Output ONLY valid JSON (no markdown fences, no commentary) matching this exact schema:
{
  \"premise\": \"2-3 sentence premise of the story\",
  \"voice_summary\": \"1-2 sentence concrete summary of POV, tense, and prose voice\",
  \"characters\": [
    { \"id\": \"slug\", \"name\": \"Full Name\", \"arc\": \"Ch 1 -> Ch N concise arc\", \"optional_facts\": [\"1-2 subtle physical/wardrobe/habit details\"] }
  ],
  \"artifacts\": [
    { \"id\": \"art-slug\", \"name\": \"Key Object or Place-Rule\", \"start_pct\": 5, \"end_pct\": 95, \"note\": \"Ch 1 enters -> Ch N fate\" }
  ],
  \"chapters\": [
    { \"number\": 1, \"location\": \"Specific Primary Location\", \"day_label\": \"Day 1 · Morning\", \"primary_char\": \"character-slug\", \"entities\": [\"char-slug\", \"art-slug\"], \"summary_beat\": \"1-2 sentence summary of what happens\" }
  ]
}";

    let client = config.client_for(Persona::Alice);
    let gw = config.gateway_for(Persona::Alice);
    let pcfg = config.persona(Persona::Alice);
    let req = ChatRequest {
        model: pcfg.model.clone(),
        messages: vec![
            Message::system(sys),
            Message::user(format!("Book title: {book}\n{chapters_digest}")),
        ],
        tools: Vec::new(),
        temperature: 0.25,
        max_tokens: pcfg.max_tokens.max(4096),
    };
    let resp = client.chat_once(&req).await?;
    let raw = resp.content.trim();
    let json_slice = raw
        .find('{')
        .and_then(|s| raw.rfind('}').map(|e| &raw[s..=e]))
        .unwrap_or(raw);
    let parsed: ReconstructedBookPayload = serde_json::from_str(json_slice)
        .with_context(|| format!("Alice did not return valid JSON while reconstructing Bible: {raw}"))?;

    Ok((
        parsed,
        DetailedGeneration {
            content: resp.content,
            reasoning: resp.reasoning,
            finish_reason: resp.finish_reason,
            model: pcfg.model.clone(),
            gateway: gw.name,
        },
    ))
}

/// Applies a reconstruction proposal directly to `.alice-space.json` (and creates `Bible.md` if absent).
pub fn apply_bible_reconstruction(
    workspace: &Path,
    book: &str,
    parsed: &ReconstructedBookPayload,
) -> Result<crate::studio_state::StudioSpace> {
    let mut space = crate::studio_state::StudioSpace::load_or_init(workspace, book)?;
    let palette = ["#be185d", "#0f766e", "#b45309", "#6d28d9", "#1d4ed8", "#c2410c", "#15803d"];
    if !parsed.premise.trim().is_empty() {
        space.bible.premise = parsed.premise.trim().to_string();
    }
    if !parsed.characters.is_empty() {
        space.bible.characters = parsed
            .characters
            .iter()
            .enumerate()
            .map(|(i, c)| crate::studio_state::BibleCharacter {
                id: if c.id.trim().is_empty() {
                    sanitize_filename_stem(&c.name, &format!("char-{i}"))
                } else {
                    c.id.trim().to_string()
                },
                name: c.name.trim().to_string(),
                color: palette[i % palette.len()].to_string(),
                arc: c.arc.trim().to_string(),
                optional_facts: c.optional_facts.clone(),
            })
            .collect();
    }
    if !parsed.artifacts.is_empty() {
        space.bible.artifacts = parsed
            .artifacts
            .iter()
            .enumerate()
            .map(|(i, a)| crate::studio_state::BibleArtifact {
                id: if a.id.trim().is_empty() {
                    format!("art-{}", i + 1)
                } else {
                    a.id.trim().to_string()
                },
                name: a.name.trim().to_string(),
                color: palette[(i + 3) % palette.len()].to_string(),
                start_pct: a.start_pct.min(95),
                end_pct: a.end_pct.max(a.start_pct.saturating_add(10)).min(100),
                note: a.note.trim().to_string(),
            })
            .collect();
    }

    for meta in &parsed.chapters {
        if let Some(node) = space.nodes.iter_mut().find(|n| n.number == meta.number) {
            if !meta.location.trim().is_empty() {
                node.location = meta.location.trim().to_string();
            }
            if !meta.day_label.trim().is_empty() {
                node.day_label = meta.day_label.trim().to_string();
            }
            if !meta.primary_char.trim().is_empty() {
                node.primary_char = meta.primary_char.trim().to_string();
            }
            if !meta.entities.is_empty() {
                node.entities = meta.entities.clone();
            }
            if !meta.summary_beat.trim().is_empty() {
                if let Some(first) = node.beats.first_mut() {
                    first.var_a = meta.summary_beat.trim().to_string();
                    first.entities = node.entities.clone();
                }
            }
        }
    }

    space.save(workspace, book)?;
    let bible_rel = format!("Books/{book}/Bible.md");
    if let Ok(bible_path) = tools::resolve_safe_path(workspace, &bible_rel) {
        if !bible_path.exists() {
            let mut md = format!("# {book} — Bible\n\n## Premise\n{}\n\n", space.bible.premise);
            if !parsed.voice_summary.trim().is_empty() {
                md.push_str(&format!("## Voice\n{}\n\n", parsed.voice_summary.trim()));
            }
            md.push_str("## Characters\n");
            for c in &space.bible.characters {
                md.push_str(&format!("- **{}** — {}\n", c.name, c.arc));
                if !c.optional_facts.is_empty() {
                    md.push_str(&format!("  - *Optional details:* {}\n", c.optional_facts.join("; ")));
                }
            }
            if !space.bible.artifacts.is_empty() {
                md.push_str("\n## Key Artifacts & World Rules\n");
                for a in &space.bible.artifacts {
                    md.push_str(&format!("- **{}** — {}\n", a.name, a.note));
                }
            }
            let _ = fs::write(&bible_path, md);
        }
    }
    Ok(space)
}

/// Reconstructs and immediately persists `Bible.md` and Story Space metadata.
pub async fn reconstruct_bible_and_space(
    workspace: &Path,
    config: &Config,
    book: &str,
) -> Result<(crate::studio_state::StudioSpace, DetailedGeneration)> {
    let (parsed, gen) = propose_bible_reconstruction(workspace, config, book).await?;
    let space = apply_bible_reconstruction(workspace, book, &parsed)?;
    Ok((space, gen))
}
