use alice_core::{custom, epub, lint, ops};
use alice_core::{
    Config, CustomLayer, Engine, EngineEvent, LlmClient, Persona, PersonaConfig, PersonasConfig,
    Session,
};
use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use inquire::{Confirm, CustomType, Password, Select, Text};
use owo_colors::OwoColorize;
use rustyline::error::ReadlineError;
use rustyline::DefaultEditor;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;

#[derive(Parser, Debug)]
#[command(
    name = "alice-studio",
    about = "Local agentic fiction workshop driven by Alice & crew (launches Studio UI by default; use `cli` for terminal REPL)"
)]
struct Cli {
    /// Run interactive endpoint + model setup wizard
    #[arg(long)]
    setup: bool,

    /// Port for the Studio UI (default action when no subcommand is given)
    #[arg(long, default_value_t = 4173)]
    port: u16,

    /// Do not auto-open the browser when launching the Studio UI
    #[arg(long)]
    no_open: bool,

    /// Resume the most recent terminal chat session (implies CLI mode)
    #[arg(long)]
    last: bool,

    /// Resume a specific terminal session ID (implies CLI mode)
    #[arg(long)]
    resume: Option<String>,

    /// Path to the alice-studio workspace root (auto-detected from cwd if omitted)
    #[arg(long)]
    root: Option<PathBuf>,

    /// Send a single prompt non-interactively in CLI mode (combine with --last / --resume)
    #[arg(short, long)]
    prompt: Option<String>,

    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Start the interactive terminal REPL instead of the Studio UI
    Cli,
    /// Create a new book folder under Books/<title>/ with starter Bible, State, and Timeline
    NewBook {
        title: String,
        #[arg(long)]
        premise: Option<String>,
    },
    /// Scaffold a user-owned `custom/` folder (voices, crew rules, lint thresholds)
    InitCustom,
    /// Check workspace, endpoint, and `custom/` schema compatibility (guided upgrades)
    Doctor,
    /// Run deterministic prose linter on a chapter file (respects custom/studio.toml)
    Lint {
        file: PathBuf,
        #[arg(long)]
        min_words: Option<usize>,
    },
    /// Compile all chapters of a book into a single markdown manuscript
    Compile {
        book_dir: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Export a book (chapters + embedded images) to a standard .epub file
    Epub {
        book_dir: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// List saved chat sessions
    Sessions,
    /// Ask Seven to generate a canon-accurate image prompt + Markdown insert for a passage
    ImagePrompt {
        /// Book name under Books/
        book: String,
        /// Passage text (or pass --file to read a passage from a file)
        #[arg(long)]
        text: Option<String>,
        /// Optional file to read passage from
        #[arg(long)]
        file: Option<PathBuf>,
        /// Optional framing/mood note
        #[arg(long)]
        note: Option<String>,
    },
    /// Attach a local image into Books/<book>/images/ and print the Markdown insert
    AttachImage {
        book: String,
        image: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    /// Generate a 2–3 paragraph prose sample using a voice file
    VoiceSample {
        voice_file: PathBuf,
        #[arg(
            long,
            default_value = "A traveler steps off a night train into an unfamiliar harbor town during light rain."
        )]
        prompt: String,
    },
    /// Extract a reusable voice pack from a reference prose file
    VoiceExtract {
        source_file: PathBuf,
        #[arg(long, default_value = "Extracted Voice")]
        name: String,
        /// Optional output path (prints to stdout if omitted)
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Create or adjust a voice pack with Alice from a plain-language instruction
    VoiceTune {
        /// Plain-language instruction (e.g. "too dense, shorter sentences")
        #[arg(long)]
        instruction: String,
        /// Existing voice file to adjust (omit to create from scratch)
        #[arg(long)]
        file: Option<PathBuf>,
        /// Optional output path (overwrites --file if omitted and --file was given, else stdout)
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    if cli.setup {
        run_setup().await?;
        return Ok(());
    }

    let force_cli = matches!(cli.cmd, Some(Cmd::Cli))
        || cli.prompt.is_some()
        || cli.last
        || cli.resume.is_some();

    if let Some(cmd) = cli.cmd {
        if !matches!(cmd, Cmd::Cli) {
            return run_subcommand(cmd, cli.root).await;
        }
    }

    let workspace = match cli.root {
        Some(r) => r,
        None => find_workspace_root(&std::env::current_dir()?)?,
    };

    if !force_cli {
        return alice_ui::serve(workspace, cli.port, !cli.no_open).await;
    }

    let config = match Config::load()? {
        Some(c) => c,
        None => {
            println!(
                "{}",
                "No Alice Studio configuration found yet. Launching --setup...".yellow()
            );
            run_setup().await?
        }
    };

    let session = if let Some(id) = cli.resume {
        Session::load(&id)?
    } else if cli.last {
        let all = Session::list_all()?;
        match all.first() {
            Some(meta) => Session::load(&meta.id)?,
            None => Session::create("Workshop session")?,
        }
    } else {
        Session::create("Workshop session")?
    };

    if let Some(prompt_text) = cli.prompt {
        return run_single_turn(workspace, config, session, &prompt_text).await;
    }

    run_repl(workspace, config, session).await
}

async fn run_single_turn(
    workspace: PathBuf,
    config: Config,
    session: Session,
    prompt_text: &str,
) -> Result<()> {
    let mut engine = Engine::new(workspace, config, session)?;
    println!("{}", format!("[session {}]", engine.session.id).dimmed());
    let (tx, rx) = mpsc::unbounded_channel::<EngineEvent>();
    let printer = spawn_event_printer(rx);
    let res = engine.send_user_message(prompt_text, tx).await;
    let _ = printer.await;
    res?;
    Ok(())
}

fn spawn_event_printer(mut rx: mpsc::UnboundedReceiver<EngineEvent>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut in_text = false;
        let mut pending_agent_header: Option<(String, String)> = None;
        while let Some(ev) = rx.recv().await {
            match ev {
                EngineEvent::AgentStart { agent, model } => {
                    pending_agent_header = Some((agent, model));
                }
                EngineEvent::Token(tok) => {
                    if let Some((agent, model)) = pending_agent_header.take() {
                        if in_text {
                            println!();
                        }
                        println!(
                            "{} {}",
                            format!("● {agent}").bold().magenta(),
                            format!("({model})").dimmed()
                        );
                    }
                    print!("{tok}");
                    let _ = io::stdout().flush();
                    in_text = true;
                }
                EngineEvent::ToolStart { name, summary } => {
                    if in_text {
                        println!();
                        in_text = false;
                    }
                    println!("  {} {} {}", "▸".cyan(), name.cyan(), summary.dimmed());
                }
                EngineEvent::ToolDone { name, summary, ok } => {
                    let mark = if ok {
                        "✓".green().to_string()
                    } else {
                        "✗".red().to_string()
                    };
                    println!("  {mark} {} {}", name.dimmed(), summary.dimmed());
                }
                EngineEvent::CrewStart { role, model, detail } => {
                    if in_text {
                        println!();
                        in_text = false;
                    }
                    println!(
                        "  {} {} {} {}",
                        "★ Crew:".bold().yellow(),
                        role.bold().yellow(),
                        format!("({model})").dimmed(),
                        detail.dimmed()
                    );
                }
                EngineEvent::CrewDone { role, summary } => {
                    println!("  {} {} {}", "✓".green(), role.yellow(), summary.dimmed());
                }
                EngineEvent::Compacted {
                    before_messages,
                    after_messages,
                    est_tokens,
                } => {
                    if in_text {
                        println!();
                        in_text = false;
                    }
                    println!(
                        "  {} {} → {} msgs (~{} tokens)",
                        "⟳ Compacted:".blue(),
                        before_messages,
                        after_messages,
                        est_tokens
                    );
                }
                EngineEvent::Warning(w) => {
                    if in_text {
                        println!();
                        in_text = false;
                    }
                    println!("  {} {}", "⚠".yellow(), w.yellow());
                }
                EngineEvent::TurnComplete { est_tokens } => {
                    if in_text {
                        println!();
                        in_text = false;
                    }
                    println!("{}\n", format!("  [~{est_tokens} ctx tokens]").dimmed());
                }
            }
        }
    })
}

async fn run_subcommand(cmd: Cmd, root_arg: Option<PathBuf>) -> Result<()> {
    match cmd {
        Cmd::Cli => unreachable!(),
        Cmd::NewBook { title, premise } => {
            let workspace = match root_arg {
                Some(r) => r,
                None => find_workspace_root(&std::env::current_dir()?)?,
            };
            let created = ops::create_book(&workspace, &title, premise.as_deref())?;
            println!("Created book: Books/{created}/ (Bible.md, State.md, Timeline.md)");
            Ok(())
        }
        Cmd::InitCustom => {
            let workspace = match root_arg {
                Some(r) => r,
                None => find_workspace_root(&std::env::current_dir()?)?,
            };
            let created = custom::init_custom(&workspace)?;
            if created.is_empty() {
                println!(
                    "{} All starter files already exist in {}/custom/ (nothing overwritten).",
                    "OK".green().bold(),
                    workspace.display()
                );
            } else {
                println!(
                    "{} Created user customization folder at {}/custom/:",
                    "OK".green().bold(),
                    workspace.display()
                );
                for p in created {
                    println!("  + {}", p.display());
                }
                println!(
                    "\nEdit these files freely — `custom/` is gitignored and never overwritten by alice-studio updates.\n\
                     Run {} anytime to verify compatibility.",
                    "alice-studio doctor".cyan()
                );
            }
            Ok(())
        }
        Cmd::Doctor => {
            let workspace = match root_arg {
                Some(r) => r,
                None => find_workspace_root(&std::env::current_dir()?)?,
            };
            print_doctor_report(&workspace).await;
            Ok(())
        }
        Cmd::Lint { file, min_words } => {
            let workspace = root_arg
                .or_else(|| find_workspace_root(&std::env::current_dir().ok()?).ok());
            let mut lint_cfg = workspace
                .as_deref()
                .and_then(|w| CustomLayer::load(w).ok())
                .map(|c| c.toml.lint)
                .unwrap_or_default();
            if let Some(m) = min_words {
                lint_cfg.min_words = Some(m);
            }
            let report = lint::check_chapter_with_config(&file, &lint_cfg)?;
            println!("{}", report.format_human());
            if !report.ok {
                std::process::exit(1);
            }
            Ok(())
        }
        Cmd::Compile { book_dir, output } => {
            let (compiled, chapters, words) = lint::compile_book(&book_dir)?;
            if let Some(out) = output {
                if let Some(p) = out.parent() {
                    std::fs::create_dir_all(p)?;
                }
                std::fs::write(&out, compiled)?;
                println!("Compiled {chapters} chapters ({words} words) -> {}", out.display());
            } else {
                print!("{compiled}");
            }
            Ok(())
        }
        Cmd::Epub { book_dir, output } => {
            let res = epub::compile_epub(&book_dir)?;
            if let Some(p) = output.parent() {
                if !p.as_os_str().is_empty() {
                    std::fs::create_dir_all(p)?;
                }
            }
            std::fs::write(&output, &res.bytes)?;
            println!(
                "Exported EPUB: {} chapters, {} words, {} image(s) -> {}",
                res.chapters,
                res.words,
                res.images,
                output.display()
            );
            Ok(())
        }
        Cmd::Sessions => {
            let items = Session::list_all()?;
            if items.is_empty() {
                println!("No saved sessions yet.");
            } else {
                for s in items {
                    println!(
                        "{}  ({} msgs, updated {})  {}",
                        s.id.cyan(),
                        s.message_count,
                        s.updated_at.format("%Y-%m-%d %H:%M"),
                        s.title.dimmed()
                    );
                }
            }
            Ok(())
        }
        Cmd::ImagePrompt {
            book,
            text,
            file,
            note,
        } => {
            let workspace = match root_arg {
                Some(r) => r,
                None => find_workspace_root(&std::env::current_dir()?)?,
            };
            let cfg = Config::load()?
                .ok_or_else(|| anyhow::anyhow!("No config found; run `alice-studio --setup`."))?;
            let passage = match (text, file) {
                (Some(t), _) => t,
                (None, Some(f)) => std::fs::read_to_string(&f)?,
                (None, None) => bail!("Provide --text \"...\" or --file <path>"),
            };
            let out =
                ops::generate_image_prompt(&workspace, &cfg, Some(&book), &passage, note.as_deref())
                    .await?;
            println!("{out}");
            Ok(())
        }
        Cmd::AttachImage { book, image, name } => {
            let workspace = match root_arg {
                Some(r) => r,
                None => find_workspace_root(&std::env::current_dir()?)?,
            };
            let (ws_rel, book_rel) =
                ops::attach_image_file(&workspace, &book, &image, name.as_deref())?;
            println!("Saved: {ws_rel}");
            println!("Markdown: ![caption]({book_rel})");
            Ok(())
        }
        Cmd::VoiceSample { voice_file, prompt } => {
            let workspace = match root_arg {
                Some(r) => r,
                None => find_workspace_root(&std::env::current_dir()?)?,
            };
            let cfg = Config::load()?
                .ok_or_else(|| anyhow::anyhow!("No config found; run `alice-studio --setup`."))?;
            let rules = std::fs::read_to_string(&voice_file)?;
            let sample = ops::generate_voice_sample(&workspace, &cfg, &rules, &prompt).await?;
            println!("{sample}");
            Ok(())
        }
        Cmd::VoiceExtract {
            source_file,
            name,
            out,
        } => {
            let cfg = Config::load()?
                .ok_or_else(|| anyhow::anyhow!("No config found; run `alice-studio --setup`."))?;
            let src = std::fs::read_to_string(&source_file)?;
            let pack = ops::extract_voice_from_text(&cfg, &src, &name).await?;
            if let Some(p) = out {
                if let Some(parent) = p.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&p, &pack)?;
                println!("Extracted voice saved to {}", p.display());
            } else {
                println!("{pack}");
            }
            Ok(())
        }
        Cmd::VoiceTune {
            instruction,
            file,
            out,
        } => {
            let cfg = Config::load()?
                .ok_or_else(|| anyhow::anyhow!("No config found; run `alice-studio --setup`."))?;
            let current = match &file {
                Some(f) => std::fs::read_to_string(f)?,
                None => String::new(),
            };
            let updated = ops::tune_voice(&cfg, &current, &instruction).await?;
            let target = out.or(file);
            if let Some(p) = target {
                if let Some(parent) = p.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                std::fs::write(&p, &updated)?;
                println!("Tuned voice saved to {}", p.display());
            } else {
                println!("{updated}");
            }
            Ok(())
        }
    }
}

async fn run_setup() -> Result<Config> {
    println!("\n{}\n", "Alice Studio — Setup".bold().cyan());
    let existing = Config::load().ok().flatten();

    let default_endpoint = existing
        .as_ref()
        .map(|c| c.endpoint.clone())
        .unwrap_or_else(|| "http://127.0.0.1:1114/v1".to_string());

    let endpoint = Text::new("OpenAI-compatible endpoint URL:")
        .with_default(&default_endpoint)
        .prompt()?;

    let api_key = Password::new("API key (leave blank if local server needs none):")
        .without_confirmation()
        .prompt()
        .unwrap_or_default();

    let api_key = if api_key.is_empty() {
        existing.as_ref().map(|c| c.api_key.clone()).unwrap_or_default()
    } else {
        api_key
    };

    print!("Fetching available models from {} ... ", endpoint.trim_end_matches('/'));
    io::stdout().flush()?;

    let client = LlmClient::new(&endpoint, &api_key);
    let models = match client.fetch_models().await {
        Ok(m) if !m.is_empty() => {
            println!("{} ({} found)", "OK".green(), m.len());
            m
        }
        Ok(_) => {
            println!("{}", "no models listed; you can enter model IDs manually.".yellow());
            Vec::new()
        }
        Err(e) => {
            println!("{} ({e})", "failed".red());
            let proceed = Confirm::new("Continue and type model IDs manually?")
                .with_default(true)
                .prompt()?;
            if !proceed {
                bail!("Setup cancelled.");
            }
            Vec::new()
        }
    };

    let pick_model = |label: &str, default_val: Option<&str>| -> Result<String> {
        if !models.is_empty() {
            let mut choices = models.clone();
            choices.push("[Enter custom model ID]".into());
            let mut sel = Select::new(label, choices);
            if let Some(d) = default_val {
                if let Some(idx) = models.iter().position(|m| m == d) {
                    sel = sel.with_starting_cursor(idx);
                }
            }
            let picked = sel.prompt()?;
            if picked == "[Enter custom model ID]" {
                Ok(Text::new("Model ID:").prompt()?)
            } else {
                Ok(picked)
            }
        } else {
            let mut t = Text::new(label);
            if let Some(d) = default_val {
                t = t.with_default(d);
            }
            Ok(t.prompt()?)
        }
    };

    let alice_model = pick_model(
        "Model for Alice (primary ghostwriter & chat):",
        existing.as_ref().map(|c| c.personas.alice.model.as_str()),
    )?;
    let cheshire_model = pick_model(
        "Model for Cheshire (unbiased cold-reader / editor):",
        existing
            .as_ref()
            .map(|c| c.personas.cheshire.model.as_str())
            .or(Some(alice_model.as_str())),
    )?;
    let caterpillar_model = pick_model(
        "Model for Caterpillar (continuity & state distiller):",
        existing
            .as_ref()
            .map(|c| c.personas.caterpillar.model.as_str())
            .or(Some(alice_model.as_str())),
    )?;
    let rabbit_model = pick_model(
        "Model for White Rabbit (fact scout):",
        existing
            .as_ref()
            .map(|c| c.personas.white_rabbit.model.as_str())
            .or(Some(alice_model.as_str())),
    )?;
    let seven_model = pick_model(
        "Model for Seven (visual scene & image prompts):",
        existing
            .as_ref()
            .and_then(|c| c.personas.seven.as_ref().map(|p| p.model.as_str()))
            .or(Some(alice_model.as_str())),
    )?;

    let default_ctx = existing.as_ref().map(|c| c.context_window).unwrap_or(64_000);
    let context_window: usize = CustomType::new("Context window budget (tokens, for auto-compaction):")
        .with_default(default_ctx)
        .prompt()?;

    let default_samples = existing.as_ref().map(|c| c.show_samples).unwrap_or(true);
    let show_samples = Confirm::new("Show shipped sample books & voices?")
        .with_default(default_samples)
        .prompt()?;

    let cfg = Config {
        endpoint: endpoint.trim_end_matches('/').to_string(),
        api_key,
        context_window,
        compact_ratio: 0.65,
        show_samples,
        personas: PersonasConfig {
            alice: PersonaConfig {
                model: alice_model,
                temperature: 0.75,
                max_tokens: 8192,
            },
            cheshire: PersonaConfig {
                model: cheshire_model,
                temperature: 0.4,
                max_tokens: 2048,
            },
            caterpillar: PersonaConfig {
                model: caterpillar_model,
                temperature: 0.1,
                max_tokens: 2048,
            },
            white_rabbit: PersonaConfig {
                model: rabbit_model,
                temperature: 0.2,
                max_tokens: 1536,
            },
            seven: Some(PersonaConfig {
                model: seven_model,
                temperature: 0.7,
                max_tokens: 1536,
            }),
        },
    };

    let path = cfg.save()?;
    println!("\n{} {}", "Saved config to".green().bold(), path.display());
    print_persona_summary(&cfg);
    println!("\nRun {} to start chatting with Alice.\n", "alice-studio".cyan());
    Ok(cfg)
}

async fn run_repl(workspace: PathBuf, config: Config, session: Session) -> Result<()> {
    let mut engine = Engine::new(workspace.clone(), config.clone(), session)?;

    println!("\n{}", "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".dimmed());
    println!(
        "  {}  {}",
        "Alice Studio".bold().cyan(),
        format!("(session {})", engine.session.id).dimmed()
    );
    println!("  {} {}", "Workspace:".dimmed(), workspace.display());
    print_persona_summary(&engine.config);
    if engine.custom.exists {
        let issues = !engine.custom.unknown_keys.is_empty()
            || engine.custom.toml.schema_version != alice_core::CURRENT_CUSTOM_SCHEMA;
        if issues {
            println!(
                "  {} {}",
                "⚠ Custom:".yellow().bold(),
                "custom/ needs attention — run `alice-studio doctor` or `/doctor`.".yellow()
            );
        } else {
            println!(
                "  {} {}",
                "Custom:".dimmed(),
                format!(
                    "loaded custom/ (schema v{}, {} custom voice(s))",
                    engine.custom.toml.schema_version,
                    engine.custom.custom_voices.len()
                )
                .green()
            );
        }
    }
    println!(
        "  {}",
        "Commands: /help  /status  /doctor  /compact  /sessions  /resume <id>  /new  /quit".dimmed()
    );
    println!("{}\n", "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".dimmed());

    let mut rl = DefaultEditor::new()?;

    loop {
        let prompt = format!("{} ", "you ›".bold().green());
        let line = match rl.readline(&prompt) {
            Ok(l) => l,
            Err(ReadlineError::Interrupted) | Err(ReadlineError::Eof) => {
                println!("{}", "\nGoodbye.".dimmed());
                break;
            }
            Err(e) => return Err(e.into()),
        };

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let _ = rl.add_history_entry(trimmed);

        if trimmed.starts_with('/') {
            if handle_slash_command(trimmed, &mut engine).await? {
                break;
            }
            continue;
        }

        let (tx, rx) = mpsc::unbounded_channel::<EngineEvent>();
        let printer = spawn_event_printer(rx);

        let turn_res = tokio::select! {
            res = engine.send_user_message(trimmed, tx) => Some(res),
            _ = tokio::signal::ctrl_c() => {
                println!("\n{}", "Cancelled current turn.".yellow());
                None
            }
        };

        let _ = printer.await;

        if let Some(Err(e)) = turn_res {
            println!("{} {e}\n", "Error:".red().bold());
        }
    }

    Ok(())
}

async fn handle_slash_command(cmd: &str, engine: &mut Engine) -> Result<bool> {
    let mut parts = cmd.split_whitespace();
    let head = parts.next().unwrap_or("");
    match head {
        "/quit" | "/exit" => {
            println!("{}", "Goodbye.".dimmed());
            return Ok(true);
        }
        "/help" => {
            println!(
                "  /status           Show session, token estimate, and assigned models\n\
                 \x20 /doctor           Check custom/ overrides and schema compatibility\n\
                 \x20 /compact          Compact earlier chat turns now\n\
                 \x20 /sessions         List saved sessions\n\
                 \x20 /resume <id>      Switch to a saved session\n\
                 \x20 /new              Start a fresh session\n\
                 \x20 /quit             Exit Alice Studio"
            );
        }
        "/doctor" => {
            print_doctor_report(&engine.workspace_root).await;
        }
        "/status" => {
            println!(
                "  Session: {} ({} messages, ~{} / {} tokens)",
                engine.session.id.cyan(),
                engine.session.messages.len(),
                engine.estimated_total_tokens(),
                engine.config.context_window
            );
            print_persona_summary(&engine.config);
        }
        "/compact" => {
            let (tx, mut rx) = mpsc::unbounded_channel();
            engine.compact_now(tx).await?;
            while let Ok(ev) = rx.try_recv() {
                if let EngineEvent::Compacted {
                    before_messages,
                    after_messages,
                    est_tokens,
                } = ev
                {
                    println!(
                        "  {} {} → {} msgs (~{} tokens)",
                        "⟳ Compacted:".blue(),
                        before_messages,
                        after_messages,
                        est_tokens
                    );
                }
            }
        }
        "/sessions" => {
            for s in Session::list_all()? {
                println!(
                    "  {}  ({} msgs, {})",
                    s.id.cyan(),
                    s.message_count,
                    s.updated_at.format("%Y-%m-%d %H:%M")
                );
            }
        }
        "/resume" => {
            if let Some(id) = parts.next() {
                match Session::load(id) {
                    Ok(s) => {
                        engine.session = s;
                        println!("  Resumed session {}", engine.session.id.cyan());
                    }
                    Err(e) => println!("  {} {e}", "Error:".red()),
                }
            } else {
                println!("  Usage: /resume <session-id>");
            }
        }
        "/new" => {
            engine.session = Session::create("Workshop session")?;
            println!("  Started fresh session {}", engine.session.id.cyan());
        }
        _ => {
            println!("  Unknown command: {head} (try /help)");
        }
    }
    Ok(false)
}

fn print_persona_summary(cfg: &Config) {
    for p in [
        Persona::Alice,
        Persona::Cheshire,
        Persona::Caterpillar,
        Persona::WhiteRabbit,
        Persona::Seven,
    ] {
        let pc = cfg.persona(p);
        println!(
            "  {} {} {}",
            format!("{:<13}", p.display_name()).dimmed(),
            pc.model.white(),
            format!("(temp {}, max {})", pc.temperature, pc.max_tokens).dimmed()
        );
    }
}

async fn print_doctor_report(workspace: &Path) {
    println!("\n{}\n", "Alice Studio — Doctor".bold().cyan());
    for c in custom::run_doctor(workspace) {
        let badge = match c.level {
            "OK" => "[OK]".green().bold().to_string(),
            "WARN" => "[WARN]".yellow().bold().to_string(),
            _ => "[ACTION]".red().bold().to_string(),
        };
        println!("  {badge} {}", c.title.bold());
        println!("       {}", c.detail.dimmed());
    }
    match Config::load() {
        Ok(Some(cfg)) => {
            let client = LlmClient::new(&cfg.endpoint, &cfg.api_key);
            match client.fetch_models().await {
                Ok(m) => {
                    println!("  {} {}", "[OK]".green().bold(), "Endpoint reachable".bold());
                    println!(
                        "       {} ({} models available)",
                        cfg.endpoint.dimmed(),
                        m.len()
                    );
                }
                Err(e) => {
                    println!("  {} {}", "[WARN]".yellow().bold(), "Endpoint unreachable".bold());
                    println!("       {} ({e})", cfg.endpoint.dimmed());
                }
            }
        }
        Ok(None) => {
            println!(
                "  {} {}",
                "[ACTION]".red().bold(),
                "No endpoint configured yet".bold()
            );
            println!("       {}", "Run `alice-studio --setup`.".dimmed());
        }
        Err(e) => {
            println!(
                "  {} {}",
                "[ACTION]".red().bold(),
                "Config parse error".bold()
            );
            println!("       {e}");
        }
    }
    println!();
}

fn walk_up_for_workspace(start: &Path) -> Option<PathBuf> {
    let mut cur = start.to_path_buf();
    loop {
        if cur.join("AGENTS.md").exists() && cur.join("studio").is_dir() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn find_workspace_root(start: &Path) -> Result<PathBuf> {
    if let Some(found) = walk_up_for_workspace(start) {
        return Ok(found);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if let Some(found) = walk_up_for_workspace(exe_dir) {
                return Ok(found);
            }
        }
    }
    bail!(
        "Could not find alice-studio workspace (AGENTS.md + studio/) above {} or next to the binary. Pass --root <path>.",
        start.display()
    );
}
