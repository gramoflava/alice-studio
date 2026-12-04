use alice_core::lint;
use alice_core::{Config, Engine, EngineEvent, LlmClient, Persona, PersonaConfig, PersonasConfig, Session};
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
#[command(name = "alice-studio", about = "Local agentic fiction workshop driven by Alice & crew")]
struct Cli {
    /// Run interactive endpoint + model setup wizard
    #[arg(long)]
    setup: bool,

    /// Resume the most recent chat session
    #[arg(long)]
    last: bool,

    /// Resume a specific session ID
    #[arg(long)]
    resume: Option<String>,

    /// Path to the alice-studio workspace root (auto-detected from cwd if omitted)
    #[arg(long)]
    root: Option<PathBuf>,

    /// Send a single prompt non-interactively (combine with --last / --resume for multi-turn)
    #[arg(short, long)]
    prompt: Option<String>,

    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Run deterministic prose linter on a chapter file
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
    /// List saved chat sessions
    Sessions,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    if let Some(cmd) = cli.cmd {
        return run_subcommand(cmd);
    }

    if cli.setup {
        run_setup().await?;
        return Ok(());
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

    let workspace = match cli.root {
        Some(r) => r,
        None => find_workspace_root(&std::env::current_dir()?)?,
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

fn run_subcommand(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Lint { file, min_words } => {
            let report = lint::check_chapter(&file, min_words)?;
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

    let default_ctx = existing.as_ref().map(|c| c.context_window).unwrap_or(64_000);
    let context_window: usize = CustomType::new("Context window budget (tokens, for auto-compaction):")
        .with_default(default_ctx)
        .prompt()?;

    let cfg = Config {
        endpoint: endpoint.trim_end_matches('/').to_string(),
        api_key,
        context_window,
        compact_ratio: 0.65,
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
    println!(
        "  {}",
        "Commands: /help  /status  /compact  /sessions  /resume <id>  /new  /quit".dimmed()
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
                 \x20 /compact          Compact earlier chat turns now\n\
                 \x20 /sessions         List saved sessions\n\
                 \x20 /resume <id>      Switch to a saved session\n\
                 \x20 /new              Start a fresh session\n\
                 \x20 /quit             Exit Alice Studio"
            );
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

fn find_workspace_root(start: &Path) -> Result<PathBuf> {
    let mut cur = start.to_path_buf();
    loop {
        if cur.join("AGENTS.md").exists() && cur.join("studio").is_dir() {
            return Ok(cur);
        }
        if !cur.pop() {
            bail!(
                "Could not find alice-studio workspace (AGENTS.md + studio/) above {}. Pass --root <path>.",
                start.display()
            );
        }
    }
}
