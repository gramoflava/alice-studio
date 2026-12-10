use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use tokio::sync::mpsc::UnboundedSender;

use crate::config::{Config, Persona};
use crate::custom::CustomLayer;
use crate::llm::{ChatRequest, LlmClient, Message};
use crate::session::Session;
use crate::tools;

const MAX_TOOL_ROUNDS: usize = 14;

#[derive(Debug, Clone)]
pub enum EngineEvent {
    AgentStart {
        agent: String,
        model: String,
    },
    Token(String),
    ToolStart {
        name: String,
        summary: String,
    },
    ToolDone {
        name: String,
        summary: String,
        ok: bool,
        request: Option<String>,
        response: Option<String>,
    },
    CrewStart {
        role: String,
        model: String,
        detail: String,
    },
    CrewDone {
        role: String,
        model: String,
        summary: String,
        request: Option<String>,
        response: Option<String>,
    },
    ModelUnavailable {
        persona: String,
        gateway: String,
        model: String,
        error: String,
    },
    Compacted {
        before_messages: usize,
        after_messages: usize,
        est_tokens: usize,
    },
    Warning(String),
    TurnComplete {
        est_tokens: usize,
    },
}

pub struct Engine {
    pub workspace_root: PathBuf,
    pub config: Config,
    pub custom: CustomLayer,
    pub client: LlmClient,
    pub session: Session,
    system_prompt: String,
}

impl Engine {
    pub fn new(workspace_root: PathBuf, config: Config, session: Session) -> Result<Self> {
        let client = config.client_for(Persona::Alice);
        let custom = CustomLayer::load(&workspace_root)?;
        let system_prompt = build_alice_system_prompt(&workspace_root, &custom)?;
        Ok(Self {
            workspace_root,
            config,
            custom,
            client,
            session,
            system_prompt,
        })
    }

    pub fn estimated_total_tokens(&self) -> usize {
        self.system_prompt.len() / 4 + self.session.estimated_tokens()
    }

    pub async fn send_user_message(
        &mut self,
        user_text: &str,
        tx: UnboundedSender<EngineEvent>,
    ) -> Result<String> {
        self.session.push(Message::user(user_text))?;

        // Auto-compact if approaching context budget
        let ctx_win = self.config.effective_context_window(Persona::Alice);
        let threshold = (ctx_win as f32 * self.config.compact_ratio) as usize;
        if self.estimated_total_tokens() > threshold && self.session.messages.len() > 6 {
            self.compact_now(tx.clone()).await?;
        }

        let alice_cfg = self.config.persona(Persona::Alice).clone();
        let alice_temp = self.config.effective_temperature(Persona::Alice);
        let tool_defs = tools::alice_tool_definitions();
        let mut final_reply = String::new();
        let mut last_write_path: Option<String> = None;
        let mut consecutive_same_write: usize = 0;

        for _round in 0..MAX_TOOL_ROUNDS {
            let _ = tx.send(EngineEvent::AgentStart {
                agent: "Alice".into(),
                model: alice_cfg.model.clone(),
            });

            let mut wire_messages = Vec::with_capacity(self.session.messages.len() + 1);
            wire_messages.push(Message::system(self.system_prompt.clone()));
            wire_messages.extend(prune_old_tool_payloads(&self.session.messages));

            let req = ChatRequest {
                model: alice_cfg.model.clone(),
                messages: wire_messages,
                tools: tool_defs.clone(),
                temperature: alice_temp,
                max_tokens: alice_cfg.max_tokens,
            };

            let tx_tok = tx.clone();
            let resp = match self
                .client
                .chat_stream(&req, move |tok| {
                    let _ = tx_tok.send(EngineEvent::Token(tok));
                })
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    let msg = e.to_string();
                    if crate::llm::is_model_unavailable_error(&msg) {
                        let gw = self.config.gateway_for(Persona::Alice);
                        let _ = tx.send(EngineEvent::ModelUnavailable {
                            persona: "alice".into(),
                            gateway: gw.name,
                            model: alice_cfg.model.clone(),
                            error: msg.clone(),
                        });
                    }
                    return Err(e);
                }
            };

            if resp.finish_reason.as_deref() == Some("length") {
                let _ = tx.send(EngineEvent::Warning(
                    "Model hit max_tokens limit; output may be truncated.".into(),
                ));
            }

            let assistant_msg = Message::assistant(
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
            );
            self.session.push(assistant_msg)?;

            if resp.tool_calls.is_empty() {
                final_reply = resp.content;
                break;
            }

            for tc in &resp.tool_calls {
                let name = tc.function.name.as_str();
                let args: Value = serde_json::from_str(&tc.function.arguments)
                    .unwrap_or_else(|_| Value::Object(Default::default()));

                let result_text = if name == "call_crew" {
                    consecutive_same_write = 0;
                    last_write_path = None;
                    self.dispatch_crew(&args, &tx).await
                } else {
                    let summary = summarize_tool_call(name, &args);
                    if name == "write_file" {
                        if last_write_path.as_deref() == Some(summary.as_str()) {
                            consecutive_same_write += 1;
                        } else {
                            last_write_path = Some(summary.clone());
                            consecutive_same_write = 1;
                        }
                    } else {
                        consecutive_same_write = 0;
                        last_write_path = None;
                    }

                    let _ = tx.send(EngineEvent::ToolStart {
                        name: name.to_string(),
                        summary: summary.clone(),
                    });
                    let exec_res = if name == "write_file" && consecutive_same_write >= 3 {
                        Err(anyhow::anyhow!(
                            "Loop guard: you already overwrote {summary} twice in a row without running another tool. Stop rewriting; either call run_lint to check the exact failure or reply to the user."
                        ))
                    } else {
                        match name {
                            "list_files" => tools::exec_list_files(&self.workspace_root, &args),
                            "read_file" => tools::exec_read_file(&self.workspace_root, &args),
                            "write_file" => tools::exec_write_file(&self.workspace_root, &args),
                            "edit_file" => tools::exec_edit_file(&self.workspace_root, &args),
                            "run_lint" => tools::exec_run_lint(
                                &self.workspace_root,
                                &args,
                                &self.custom.toml.lint,
                            ),
                            other => Err(anyhow::anyhow!("unknown tool: {other}")),
                        }
                    };
                    let req_preview = serde_json::to_string_pretty(&args).ok();
                    match exec_res {
                        Ok(out) => {
                            let brief = first_line_preview(&out, 100);
                            let resp_preview: String = out.chars().take(1800).collect();
                            let _ = tx.send(EngineEvent::ToolDone {
                                name: name.to_string(),
                                summary: brief,
                                ok: true,
                                request: req_preview,
                                response: Some(resp_preview),
                            });
                            out
                        }
                        Err(e) => {
                            let msg = format!("Tool error: {e}");
                            let _ = tx.send(EngineEvent::ToolDone {
                                name: name.to_string(),
                                summary: msg.clone(),
                                ok: false,
                                request: req_preview,
                                response: Some(msg.clone()),
                            });
                            msg
                        }
                    }
                };

                self.session
                    .push(Message::tool_result(tc.id.clone(), result_text))?;
            }
        }

        let _ = tx.send(EngineEvent::TurnComplete {
            est_tokens: self.estimated_total_tokens(),
        });
        Ok(final_reply)
    }

    async fn dispatch_crew(&self, args: &Value, tx: &UnboundedSender<EngineEvent>) -> String {
        let role_str = args
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let instruction = args
            .get("instruction")
            .and_then(Value::as_str)
            .unwrap_or("");
        let files: Vec<String> = args
            .get("files")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();

        let Some(persona) = Persona::from_role(role_str) else {
            return format!("Crew error: unknown role {role_str:?}");
        };
        if persona == Persona::Alice {
            return "Crew error: Alice cannot call herself as a crew member".into();
        }

        if persona == Persona::Cheshire {
            if let Err(e) =
                tools::validate_cheshire_files_with_config(&files, &self.custom.toml.cheshire)
            {
                return format!("Crew firewall error: {e}");
            }
        }

        let role_file = self
            .workspace_root
            .join("studio")
            .join("crew")
            .join(format!("{}.md", persona.as_str()));
        let mut role_prompt = match fs::read_to_string(&role_file) {
            Ok(s) => s,
            Err(e) => return format!("Crew error: missing {}: {e}", role_file.display()),
        };
        if let Some(extra) = self.custom.crew_addition(persona.as_str()) {
            role_prompt.push_str(&format!(
                "\n\n---\n\n## User Custom Instructions\n\n{extra}\n"
            ));
        }
        if persona == Persona::Writer {
            let craft = fs::read_to_string(self.workspace_root.join("studio").join("craft.md"))
                .unwrap_or_default();
            if !craft.trim().is_empty() {
                role_prompt.push_str(&format!("\n\n---\n\n{craft}\n"));
            }
            if let Some(extra) = &self.custom.craft_extra {
                role_prompt.push_str(&format!(
                    "\n\n---\n\n## User Custom Craft Rules (from custom/craft.md)\n\n{extra}\n"
                ));
            }
        }

        let mut user_payload = String::new();
        user_payload.push_str(instruction);
        for f in &files {
            match tools::resolve_safe_path(&self.workspace_root, f)
                .and_then(|p| fs::read_to_string(&p).with_context(|| format!("failed reading {f}")))
            {
                Ok(body) => {
                    user_payload.push_str(&format!("\n\n--- FILE: {f} ---\n{body}\n--- END FILE ---"));
                }
                Err(e) => return format!("Crew error reading {f}: {e}"),
            }
        }

        let pcfg = self.config.persona(persona);
        let detail = if files.is_empty() {
            first_line_preview(instruction, 70)
        } else {
            format!("{} ({})", files.join(", "), first_line_preview(instruction, 45))
        };
        let _ = tx.send(EngineEvent::CrewStart {
            role: persona.display_name().into(),
            model: pcfg.model.clone(),
            detail,
        });

        let crew_client = self.config.client_for(persona);
        let crew_gw = self.config.gateway_for(persona);
        let req_preview = serde_json::json!({
            "persona": persona.as_str(),
            "gateway": crew_gw.name,
            "model": pcfg.model,
            "files": files,
            "instruction": instruction,
        })
        .to_string();
        let crew_res = if persona == Persona::WhiteRabbit {
            crate::ops::run_white_rabbit_loop(
                &crew_client,
                &pcfg.model,
                role_prompt,
                user_payload,
                self.config.effective_temperature(persona),
                pcfg.max_tokens.max(3072),
                Some(tx),
            )
            .await
        } else {
            let req = ChatRequest {
                model: pcfg.model.clone(),
                messages: vec![Message::system(role_prompt), Message::user(user_payload)],
                tools: Vec::new(),
                temperature: self.config.effective_temperature(persona),
                max_tokens: pcfg.max_tokens,
            };
            crew_client.chat_once(&req).await
        };

        match crew_res {
            Ok(resp) => {
                let preview = first_line_preview(&resp.content, 110);
                let resp_preview: String = resp.content.chars().take(2400).collect();
                let _ = tx.send(EngineEvent::CrewDone {
                    role: persona.display_name().into(),
                    model: pcfg.model.clone(),
                    summary: preview,
                    request: Some(req_preview),
                    response: Some(resp_preview),
                });
                if persona == Persona::Caterpillar {
                    let saved = auto_persist_caterpillar(&self.workspace_root, &files, &resp.content);
                    if !saved.is_empty() {
                        let summary = format!("Auto-saved {}", saved.join(", "));
                        let _ = tx.send(EngineEvent::ToolDone {
                            name: "caterpillar-autosave".into(),
                            summary: summary.clone(),
                            ok: true,
                            request: None,
                            response: Some(summary),
                        });
                        format!(
                            "{}\n\n[Harness auto-persisted: {} — already updated on disk; no need to rewrite unless fixing a contradiction.]",
                            resp.content,
                            saved.join(", ")
                        )
                    } else {
                        format!(
                            "{}\n\n[Harness reminder: actually persist Caterpillar's Timeline.md and State.md updates using write_file before replying to the user.]",
                            resp.content
                        )
                    }
                } else {
                    resp.content
                }
            }
            Err(e) => {
                let err = format!("Crew call failed: {e}");
                if crate::llm::is_model_unavailable_error(&err) {
                    let _ = tx.send(EngineEvent::ModelUnavailable {
                        persona: persona.as_str().into(),
                        gateway: crew_gw.name,
                        model: pcfg.model.clone(),
                        error: err.clone(),
                    });
                }
                let _ = tx.send(EngineEvent::CrewDone {
                    role: persona.display_name().into(),
                    model: pcfg.model.clone(),
                    summary: err.clone(),
                    request: Some(req_preview),
                    response: Some(err.clone()),
                });
                err
            }
        }
    }

    pub async fn compact_now(&mut self, tx: UnboundedSender<EngineEvent>) -> Result<()> {
        let before = self.session.messages.len();
        if before <= 4 {
            return Ok(());
        }

        let keep_count = 4usize.min(before);
        let split_at = before - keep_count;
        let older = &self.session.messages[..split_at];
        let keep_tail = self.session.messages[split_at..].to_vec();

        let mut transcript = String::new();
        for m in older {
            if let Some(c) = &m.content {
                let snippet: String = c.chars().take(600).collect();
                transcript.push_str(&format!("[{}]: {}\n\n", m.role, snippet));
            }
        }

        let pcfg = self.config.persona(Persona::Caterpillar);
        let req = ChatRequest {
            model: pcfg.model.clone(),
            messages: vec![
                Message::system(
                    "Summarize this earlier fiction-workshop conversation in 6-10 concise bullet points. \
                     Focus on active book title, creative decisions, open ideas, and pending next steps. \
                     Do not invent facts; durable canon already lives in Bible.md, State.md, and Timeline.md.",
                ),
                Message::user(transcript),
            ],
            tools: Vec::new(),
            temperature: 0.1,
            max_tokens: 800,
        };

        let cat_client = self.config.client_for(Persona::Caterpillar);
        let summary = cat_client
            .chat_once(&req)
            .await
            .map(|r| r.content)
            .unwrap_or_else(|_| "Earlier workshop turns compacted; check Books/<Book>/State.md and Bible.md.".into());

        self.session.replace_with_compacted(summary, keep_tail)?;
        let est = self.estimated_total_tokens();
        let _ = tx.send(EngineEvent::Compacted {
            before_messages: before,
            after_messages: self.session.messages.len(),
            est_tokens: est,
        });
        Ok(())
    }
}

fn build_alice_system_prompt(root: &PathBuf, custom: &CustomLayer) -> Result<String> {
    let agents_path = root.join("AGENTS.md");
    if !agents_path.exists() {
        bail!(
            "AGENTS.md not found in workspace root {}. Run alice-studio from your alice-studio repository.",
            root.display()
        );
    }
    let agents = fs::read_to_string(&agents_path)?;
    let craft = fs::read_to_string(root.join("studio").join("craft.md")).unwrap_or_default();
    let mut prompt = format!("{agents}\n\n---\n\n{craft}");

    if let Some(extra) = &custom.craft_extra {
        prompt.push_str(&format!(
            "\n\n---\n\n## User Custom Craft Rules (from custom/craft.md)\n\n{extra}"
        ));
    }

    if !custom.custom_voices.is_empty() {
        let list = custom
            .custom_voices
            .iter()
            .filter_map(|p| p.file_name().map(|n| format!("- `custom/voices/{}`", n.to_string_lossy())))
            .collect::<Vec<_>>()
            .join("\n");
        prompt.push_str(&format!(
            "\n\n---\n\n## User Custom Voices Available\n\nRead these with `read_file` when the writer asks for one:\n{list}"
        ));
    }

    prompt.push_str(
        "\n\n---\n\n\
         ## Harness Notes\n\
         - Use your file tools (`list_files`, `read_file`, `write_file`, `edit_file`) to manage `Books/<Book>/`.\n\
         - Use `run_lint` after writing or revising any chapter (respects `custom/studio.toml` thresholds automatically).\n\
         - Use `call_crew` to dispatch `cheshire` (chapter prose ONLY — firewall enforced), `caterpillar`, `white-rabbit`, and `seven` (for image-generation prompts).\n",
    );
    Ok(prompt)
}

/// Keeps the last 6 messages verbatim and trims huge older tool results (like full file reads)
/// into short stubs so context stays lean without losing conversational continuity.
fn prune_old_tool_payloads(messages: &[Message]) -> Vec<Message> {
    let len = messages.len();
    let keep_full_from = len.saturating_sub(6);
    messages
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            if idx < keep_full_from && m.role == "tool" {
                if let Some(c) = &m.content {
                    if c.len() > 400 {
                        let preview = first_line_preview(c, 160);
                        let mut stub = m.clone();
                        stub.content = Some(format!(
                            "[pruned earlier tool output ({} chars): {preview}]",
                            c.len()
                        ));
                        return stub;
                    }
                }
            }
            m.clone()
        })
        .collect()
}

fn summarize_tool_call(name: &str, args: &Value) -> String {
    match name {
        "read_file" | "write_file" | "edit_file" | "list_files" | "run_lint" => args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or(".")
            .to_string(),
        _ => first_line_preview(&args.to_string(), 60),
    }
}

fn first_line_preview(s: &str, max_chars: usize) -> String {
    let line = s.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut out: String = line.chars().take(max_chars).collect();
    if line.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn infer_book_dir_from_files(files: &[String]) -> Option<String> {
    for f in files {
        let norm = f.replace('\\', "/");
        if let Some(rest) = norm.strip_prefix("Books/") {
            if let Some((book, _)) = rest.split_once('/') {
                if !book.trim().is_empty() {
                    return Some(format!("Books/{book}"));
                }
            }
        }
    }
    None
}

fn extract_fenced_block(text: &str, lang: &str) -> Option<String> {
    let open = format!("```{lang}");
    let mut in_block = false;
    let mut buf = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if !in_block {
            if t.eq_ignore_ascii_case(&open) {
                in_block = true;
            }
        } else if t.starts_with("```") {
            let joined = buf.join("\n").trim().to_string();
            return if joined.is_empty() { None } else { Some(joined) };
        } else {
            buf.push(line);
        }
    }
    None
}

fn auto_persist_caterpillar(workspace_root: &PathBuf, files: &[String], reply: &str) -> Vec<String> {
    let Some(book_rel) = infer_book_dir_from_files(files) else {
        return Vec::new();
    };
    let mut saved = Vec::new();

    if let Some(tl_block) = extract_fenced_block(reply, "timeline-append") {
        let rel = format!("{book_rel}/Timeline.md");
        if let Ok(dest) = tools::resolve_safe_path(workspace_root, &rel) {
            let existing = fs::read_to_string(&dest).unwrap_or_default();
            let sep = if existing.ends_with('\n') || existing.is_empty() {
                "\n"
            } else {
                "\n\n"
            };
            let updated = format!("{existing}{sep}{tl_block}\n");
            if fs::write(&dest, updated).is_ok() {
                saved.push(rel);
            }
        }
    }

    if let Some(state_block) = extract_fenced_block(reply, "state-replace") {
        let rel = format!("{book_rel}/State.md");
        if let Ok(dest) = tools::resolve_safe_path(workspace_root, &rel) {
            if fs::write(&dest, format!("{state_block}\n")).is_ok() {
                saved.push(rel);
            }
        }
    }

    saved
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn auto_persists_caterpillar_fenced_blocks() {
        let tmp = TempDir::new().unwrap();
        let book_dir = tmp.path().join("Books/Demo");
        fs::create_dir_all(&book_dir).unwrap();
        fs::write(book_dir.join("Timeline.md"), "# Timeline\n\n- Seed\n").unwrap();
        fs::write(book_dir.join("State.md"), "# State\nold\n").unwrap();

        let reply = "Audit: Clean.\n\n```timeline-append\n## Chapter 01 — Dawn [Day 1]\n- Radio broke.\n```\n\n```state-replace\n# Demo — Living State\n- Radio broken since C1.\n```\n";
        let files = vec!["Books/Demo/State.md".into(), "Books/Demo/01 - Dawn.md".into()];
        let saved = auto_persist_caterpillar(&tmp.path().to_path_buf(), &files, reply);
        assert_eq!(saved.len(), 2);

        let tl = fs::read_to_string(book_dir.join("Timeline.md")).unwrap();
        assert!(tl.contains("Radio broke."));
        let st = fs::read_to_string(book_dir.join("State.md")).unwrap();
        assert!(st.contains("Radio broken since C1."));
        assert!(!st.contains("old"));
    }
}
