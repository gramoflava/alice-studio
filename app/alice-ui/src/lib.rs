use alice_core::{
    custom, lint, Config, CustomLayer, Engine, EngineEvent, LlmClient, Persona, PersonaConfig,
    PersonasConfig, Session,
};
use anyhow::Result;
use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        Html, IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use futures_util::StreamExt;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};
use tokio_stream::wrappers::UnboundedReceiverStream;

const INDEX_HTML: &str = include_str!("../assets/index.html");

struct AppState {
    workspace: PathBuf,
    engine: Mutex<Option<Engine>>,
}

#[derive(Serialize)]
struct BookSummary {
    name: String,
    chapters: usize,
    total_words: usize,
    has_bible: bool,
    has_state: bool,
    has_timeline: bool,
}

#[derive(Serialize)]
struct ChapterInfo {
    number: u32,
    filename: String,
    title: String,
    words: usize,
    rel_path: String,
}

#[derive(Serialize)]
struct BookDetail {
    name: String,
    total_words: usize,
    chapters: Vec<ChapterInfo>,
    meta_files: Vec<String>,
}

#[derive(Deserialize)]
struct BookQuery {
    name: String,
}

#[derive(Deserialize)]
struct FileQuery {
    path: String,
    #[serde(default)]
    lint: bool,
}

#[derive(Serialize)]
struct FilePayload {
    path: String,
    content: String,
    words: usize,
    lint: Option<lint::LintReport>,
}

#[derive(Deserialize)]
struct ChatInput {
    message: String,
    book: Option<String>,
}

#[derive(Deserialize)]
struct ModelsFetchInput {
    endpoint: String,
    #[serde(default)]
    api_key: String,
}

#[derive(Deserialize)]
struct SaveConfigInput {
    endpoint: String,
    #[serde(default)]
    api_key: String,
    context_window: usize,
    alice_model: String,
    cheshire_model: String,
    caterpillar_model: String,
    white_rabbit_model: String,
}

#[derive(Serialize)]
struct ConfigView {
    configured: bool,
    endpoint: String,
    has_api_key: bool,
    context_window: usize,
    alice_model: String,
    cheshire_model: String,
    caterpillar_model: String,
    white_rabbit_model: String,
    custom_exists: bool,
    custom_voices: usize,
    session_id: Option<String>,
    est_tokens: usize,
}

#[derive(Serialize)]
struct SsePayload {
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ok: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    est_tokens: Option<usize>,
}

pub async fn serve(workspace: PathBuf, port: u16, open_browser: bool) -> Result<()> {
    let initial_engine = match Config::load()? {
        Some(cfg) => {
            let session = Session::create("Studio UI session")?;
            Engine::new(workspace.clone(), cfg, session).ok()
        }
        None => None,
    };

    let state = Arc::new(AppState {
        workspace,
        engine: Mutex::new(initial_engine),
    });

    let app = Router::new()
        .route("/", get(serve_index))
        .route("/api/books", get(api_list_books))
        .route("/api/book", get(api_book_detail))
        .route("/api/file", get(api_read_file))
        .route("/api/compile", get(api_compile_book))
        .route("/api/config", get(api_get_config).post(api_save_config))
        .route("/api/models", post(api_fetch_models))
        .route("/api/doctor", get(api_doctor))
        .route("/api/session/new", post(api_new_session))
        .route("/api/compact", post(api_compact))
        .route("/api/chat", post(api_chat_stream))
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let url = format!("http://127.0.0.1:{port}");
    println!("Alice Studio UI running at {url}  (Ctrl-C to stop)");

    if open_browser {
        let _ = open_in_browser(&url);
    }

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            println!("\nShutting down Alice Studio UI.");
        })
        .await?;
    Ok(())
}

fn open_in_browser(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(url).spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(url).spawn()?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", url])
            .spawn()?;
    }
    Ok(())
}

async fn serve_index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn api_list_books(State(state): State<Arc<AppState>>) -> Json<Vec<BookSummary>> {
    let books_dir = state.workspace.join("Books");
    let ch_re = Regex::new(r"^(\d+)\s*-\s*(.+)\.md$").unwrap();
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(&books_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let mut chapters = 0usize;
            let mut total_words = 0usize;
            if let Ok(files) = fs::read_dir(&p) {
                for f in files.flatten() {
                    let fp = f.path();
                    if let Some(fname) = fp.file_name().and_then(|n| n.to_str()) {
                        if ch_re.is_match(fname) {
                            chapters += 1;
                            if let Ok(raw) = fs::read_to_string(&fp) {
                                let (_, body) = lint::split_title_and_body(&raw);
                                total_words += body.split_whitespace().count();
                            }
                        }
                    }
                }
            }
            out.push(BookSummary {
                name,
                chapters,
                total_words,
                has_bible: p.join("Bible.md").is_file(),
                has_state: p.join("State.md").is_file(),
                has_timeline: p.join("Timeline.md").is_file(),
            });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Json(out)
}

async fn api_book_detail(
    State(state): State<Arc<AppState>>,
    Query(q): Query<BookQuery>,
) -> Result<Json<BookDetail>, (StatusCode, String)> {
    let rel = format!("Books/{}", q.name);
    let dir = alice_core::tools::resolve_safe_path(&state.workspace, &rel)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    if !dir.is_dir() {
        return Err((StatusCode::NOT_FOUND, format!("Book not found: {}", q.name)));
    }
    let ch_re = Regex::new(r"^(\d+)\s*-\s*(.+)\.md$").unwrap();
    let mut chapters = Vec::new();
    let mut total_words = 0usize;

    if let Ok(files) = fs::read_dir(&dir) {
        for f in files.flatten() {
            let fp = f.path();
            if !fp.is_file() {
                continue;
            }
            let Some(fname) = fp.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if let Some(caps) = ch_re.captures(fname) {
                let number: u32 = caps[1].parse().unwrap_or(0);
                let title = caps[2].trim().to_string();
                let words = fs::read_to_string(&fp)
                    .map(|r| lint::split_title_and_body(&r).1.split_whitespace().count())
                    .unwrap_or(0);
                total_words += words;
                chapters.push(ChapterInfo {
                    number,
                    filename: fname.to_string(),
                    title,
                    words,
                    rel_path: format!("Books/{}/{fname}", q.name),
                });
            }
        }
    }
    chapters.sort_by_key(|c| c.number);

    let mut meta_files = Vec::new();
    for m in ["Bible.md", "State.md", "Timeline.md"] {
        if dir.join(m).is_file() {
            meta_files.push(format!("Books/{}/{m}", q.name));
        }
    }

    Ok(Json(BookDetail {
        name: q.name,
        total_words,
        chapters,
        meta_files,
    }))
}

async fn api_read_file(
    State(state): State<Arc<AppState>>,
    Query(q): Query<FileQuery>,
) -> Result<Json<FilePayload>, (StatusCode, String)> {
    let path = alice_core::tools::resolve_safe_path(&state.workspace, &q.path)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let content = fs::read_to_string(&path)
        .map_err(|e| (StatusCode::NOT_FOUND, format!("Cannot read {}: {e}", q.path)))?;
    let (_, body) = lint::split_title_and_body(&content);
    let words = body.split_whitespace().count();
    let lint_report = if q.lint {
        let cfg = CustomLayer::load(&state.workspace)
            .map(|c| c.toml.lint)
            .unwrap_or_default();
        lint::check_chapter_with_config(&path, &cfg).ok()
    } else {
        None
    };

    Ok(Json(FilePayload {
        path: q.path,
        content,
        words,
        lint: lint_report,
    }))
}

async fn api_compile_book(
    State(state): State<Arc<AppState>>,
    Query(q): Query<BookQuery>,
) -> Response {
    let rel = format!("Books/{}", q.name);
    let Ok(dir) = alice_core::tools::resolve_safe_path(&state.workspace, &rel) else {
        return (StatusCode::BAD_REQUEST, "invalid book name").into_response();
    };
    match lint::compile_book(&dir) {
        Ok((compiled, _, _)) => {
            let safe_name = q.name.replace('"', "");
            let disp = format!("attachment; filename=\"{safe_name}.md\"");
            (
                [
                    (header::CONTENT_TYPE, "text/markdown; charset=utf-8".to_string()),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                compiled,
            )
                .into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn api_get_config(State(state): State<Arc<AppState>>) -> Json<ConfigView> {
    let custom = CustomLayer::load(&state.workspace).unwrap_or_default();
    let guard = state.engine.lock().await;
    let session_id = guard.as_ref().map(|e| e.session.id.clone());
    let est_tokens = guard
        .as_ref()
        .map(|e| e.estimated_total_tokens())
        .unwrap_or(0);

    match Config::load().ok().flatten() {
        Some(cfg) => Json(ConfigView {
            configured: true,
            endpoint: cfg.endpoint.clone(),
            has_api_key: !cfg.api_key.is_empty(),
            context_window: cfg.context_window,
            alice_model: cfg.persona(Persona::Alice).model.clone(),
            cheshire_model: cfg.persona(Persona::Cheshire).model.clone(),
            caterpillar_model: cfg.persona(Persona::Caterpillar).model.clone(),
            white_rabbit_model: cfg.persona(Persona::WhiteRabbit).model.clone(),
            custom_exists: custom.exists,
            custom_voices: custom.custom_voices.len(),
            session_id,
            est_tokens,
        }),
        None => Json(ConfigView {
            configured: false,
            endpoint: "http://127.0.0.1:1114/v1".into(),
            has_api_key: false,
            context_window: 64_000,
            alice_model: String::new(),
            cheshire_model: String::new(),
            caterpillar_model: String::new(),
            white_rabbit_model: String::new(),
            custom_exists: custom.exists,
            custom_voices: custom.custom_voices.len(),
            session_id,
            est_tokens,
        }),
    }
}

async fn api_fetch_models(
    Json(input): Json<ModelsFetchInput>,
) -> Result<Json<Vec<String>>, (StatusCode, String)> {
    let client = LlmClient::new(&input.endpoint, &input.api_key);
    client
        .fetch_models()
        .await
        .map(Json)
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))
}

async fn api_save_config(
    State(state): State<Arc<AppState>>,
    Json(input): Json<SaveConfigInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let existing_key = Config::load()
        .ok()
        .flatten()
        .map(|c| c.api_key)
        .unwrap_or_default();
    let api_key = if input.api_key.is_empty() {
        existing_key
    } else {
        input.api_key
    };
    let cfg = Config {
        endpoint: input.endpoint.trim_end_matches('/').to_string(),
        api_key,
        context_window: input.context_window.max(4096),
        compact_ratio: 0.65,
        personas: PersonasConfig {
            alice: PersonaConfig {
                model: input.alice_model,
                temperature: 0.75,
                max_tokens: 8192,
            },
            cheshire: PersonaConfig {
                model: input.cheshire_model,
                temperature: 0.4,
                max_tokens: 3072,
            },
            caterpillar: PersonaConfig {
                model: input.caterpillar_model,
                temperature: 0.1,
                max_tokens: 3072,
            },
            white_rabbit: PersonaConfig {
                model: input.white_rabbit_model,
                temperature: 0.2,
                max_tokens: 2048,
            },
        },
    };
    cfg.save()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut guard = state.engine.lock().await;
    let session = match guard.as_ref() {
        Some(e) => e.session.clone(),
        None => Session::create("Studio UI session")
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?,
    };
    let eng = Engine::new(state.workspace.clone(), cfg, session)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    *guard = Some(eng);

    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn api_doctor(State(state): State<Arc<AppState>>) -> Json<Vec<serde_json::Value>> {
    let items: Vec<serde_json::Value> = custom::run_doctor(&state.workspace)
        .into_iter()
        .map(|c| serde_json::json!({ "level": c.level, "title": c.title, "detail": c.detail }))
        .collect();
    Json(items)
}

async fn api_new_session(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut guard = state.engine.lock().await;
    let session = Session::create("Studio UI session")
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let id = session.id.clone();
    if let Some(eng) = guard.as_mut() {
        eng.session = session;
    }
    Ok(Json(serde_json::json!({ "session_id": id })))
}

async fn api_compact(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut guard = state.engine.lock().await;
    let Some(eng) = guard.as_mut() else {
        return Err((StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()));
    };
    let (tx, _rx) = mpsc::unbounded_channel();
    eng.compact_now(tx)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "messages": eng.session.messages.len(),
        "est_tokens": eng.estimated_total_tokens()
    })))
}

async fn api_chat_stream(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ChatInput>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let (sse_tx, sse_rx) = mpsc::unbounded_channel::<SsePayload>();

    let prompt = match input.book {
        Some(ref b) if !b.trim().is_empty() => {
            format!("[Active book in UI: Books/{b}]\n\n{}", input.message)
        }
        _ => input.message,
    };

    tokio::spawn(async move {
        let mut guard = state.engine.lock().await;
        let Some(eng) = guard.as_mut() else {
            let _ = sse_tx.send(SsePayload {
                kind: "error".into(),
                agent: None,
                model: None,
                text: Some("No endpoint configured yet. Open Settings (⚙) to pick your endpoint and models.".into()),
                name: None,
                summary: None,
                ok: None,
                est_tokens: None,
            });
            return;
        };

        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<EngineEvent>();
        let forward_tx = sse_tx.clone();
        let forwarder = tokio::spawn(async move {
            while let Some(ev) = ev_rx.recv().await {
                let payload = match ev {
                    EngineEvent::AgentStart { agent, model } => SsePayload {
                        kind: "agent_start".into(),
                        agent: Some(agent),
                        model: Some(model),
                        text: None,
                        name: None,
                        summary: None,
                        ok: None,
                        est_tokens: None,
                    },
                    EngineEvent::Token(t) => SsePayload {
                        kind: "token".into(),
                        agent: None,
                        model: None,
                        text: Some(t),
                        name: None,
                        summary: None,
                        ok: None,
                        est_tokens: None,
                    },
                    EngineEvent::ToolStart { name, summary } => SsePayload {
                        kind: "tool_start".into(),
                        agent: None,
                        model: None,
                        text: None,
                        name: Some(name),
                        summary: Some(summary),
                        ok: None,
                        est_tokens: None,
                    },
                    EngineEvent::ToolDone { name, summary, ok } => SsePayload {
                        kind: "tool_done".into(),
                        agent: None,
                        model: None,
                        text: None,
                        name: Some(name),
                        summary: Some(summary),
                        ok: Some(ok),
                        est_tokens: None,
                    },
                    EngineEvent::CrewStart {
                        role,
                        model,
                        detail,
                    } => SsePayload {
                        kind: "crew_start".into(),
                        agent: Some(role),
                        model: Some(model),
                        text: None,
                        name: None,
                        summary: Some(detail),
                        ok: None,
                        est_tokens: None,
                    },
                    EngineEvent::CrewDone { role, summary } => SsePayload {
                        kind: "crew_done".into(),
                        agent: Some(role),
                        model: None,
                        text: None,
                        name: None,
                        summary: Some(summary),
                        ok: Some(true),
                        est_tokens: None,
                    },
                    EngineEvent::Compacted {
                        before_messages,
                        after_messages,
                        est_tokens,
                    } => SsePayload {
                        kind: "compacted".into(),
                        agent: None,
                        model: None,
                        text: None,
                        name: None,
                        summary: Some(format!("{before_messages} → {after_messages} messages")),
                        ok: Some(true),
                        est_tokens: Some(est_tokens),
                    },
                    EngineEvent::Warning(w) => SsePayload {
                        kind: "warning".into(),
                        agent: None,
                        model: None,
                        text: Some(w),
                        name: None,
                        summary: None,
                        ok: None,
                        est_tokens: None,
                    },
                    EngineEvent::TurnComplete { est_tokens } => SsePayload {
                        kind: "done".into(),
                        agent: None,
                        model: None,
                        text: None,
                        name: None,
                        summary: None,
                        ok: Some(true),
                        est_tokens: Some(est_tokens),
                    },
                };
                let _ = forward_tx.send(payload);
            }
        });

        if let Err(e) = eng.send_user_message(&prompt, ev_tx).await {
            let _ = sse_tx.send(SsePayload {
                kind: "error".into(),
                agent: None,
                model: None,
                text: Some(e.to_string()),
                name: None,
                summary: None,
                ok: None,
                est_tokens: None,
            });
        }
        let _ = forwarder.await;
    });

    let stream = UnboundedReceiverStream::new(sse_rx).map(|payload| {
        let json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
        Ok(Event::default().data(json))
    });

    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[allow(dead_code)]
fn _is_markdown(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()) == Some("md")
}
