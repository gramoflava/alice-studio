use alice_core::{
    custom, default_canvas_orientation, default_seven_styles, epub, is_model_unavailable_error,
    lint, ops, BeatBlock, ChapterTake, Config, CustomLayer, Engine, EngineEvent, GatewayConfig,
    LlmClient, Persona, PersonaConfig, PersonasConfig, Session, SevenStylePreset, StudioSpace,
};
use anyhow::Result;
use axum::{
    extract::{DefaultBodyLimit, Query, State},
    http::{header, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        Html, IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use base64::Engine as _;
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
const SITE_CSS: &str = include_str!("../assets/site.css");
const GRAMOF_CSS: &str = include_str!("../assets/gramofdesign/gramof.css");
const GRAMOF_THEME_JS: &str = include_str!("../assets/gramofdesign/theme.js");
const GRAMOF_TOOLS_JS: &str = include_str!("../assets/gramofdesign/tools.js");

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
struct BookCreateInput {
    title: String,
    premise: Option<String>,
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
struct SelectionInput {
    path: String,
    text: String,
}

#[derive(Deserialize)]
struct ChatInput {
    message: String,
    book: Option<String>,
    #[serde(default)]
    voices: Vec<String>,
    #[serde(default)]
    selection: Option<SelectionInput>,
    #[serde(default)]
    attached_images: Vec<String>,
}

#[derive(Deserialize)]
struct FileSaveInput {
    path: String,
    content: String,
    #[serde(default)]
    lint: bool,
}

#[derive(Deserialize)]
struct LintTextInput {
    content: String,
}

#[derive(Deserialize)]
struct ImageUploadInput {
    book: String,
    filename: Option<String>,
    data_url: String,
}

#[derive(Deserialize)]
struct AssetQuery {
    path: String,
}

#[derive(Deserialize)]
struct VoiceSampleInput {
    voice_rules: String,
    sample_prompt: String,
}

#[derive(Deserialize)]
struct VoiceExtractInput {
    source_text: String,
    name: String,
}

#[derive(Deserialize)]
struct VoiceTuneInput {
    #[serde(default)]
    current_rules: String,
    instruction: String,
}

#[derive(Deserialize)]
struct ResumeSessionInput {
    id: String,
}

#[derive(Deserialize)]
struct ExportSessionQuery {
    id: Option<String>,
    #[serde(default)]
    format: Option<String>,
}

#[derive(Serialize)]
struct UiChatItem {
    role: String, // "user" | "alice" | "tool" | "crew"
    text: String,
}

#[derive(Serialize)]
struct SessionView {
    id: String,
    est_tokens: usize,
    items: Vec<UiChatItem>,
}

#[derive(Serialize)]
struct VoiceInfo {
    slug: String,
    title: String,
    scope: String, // "book" | "personal" | "system"
    rel_path: String,
}

#[derive(Serialize)]
struct VoicesCatalog {
    book: Vec<VoiceInfo>,
    personal: Vec<VoiceInfo>,
    system: Vec<VoiceInfo>,
}

#[derive(Deserialize)]
struct VoicesQuery {
    book: Option<String>,
}

#[derive(Deserialize)]
struct VoiceImportInput {
    book: String,
    source_path: String,
    slug: Option<String>,
}

#[derive(Deserialize)]
struct VoiceCreateInput {
    book: String,
    slug: String,
    content: Option<String>,
}

#[derive(Deserialize)]
struct VoiceSaveInput {
    path: String,
    content: String,
}

#[derive(Deserialize)]
struct VoicePromoteInput {
    source_path: String,
    slug: Option<String>,
}

#[derive(Deserialize)]
struct ModelsFetchInput {
    #[serde(default)]
    gateway_name: String,
    endpoint: String,
    #[serde(default)]
    api_key: String,
}

#[derive(Deserialize)]
struct GatewayInput {
    name: String,
    endpoint: String,
    #[serde(default)]
    api_key: String,
}

#[derive(Deserialize)]
struct PersonaInput {
    #[serde(default)]
    gateway: String,
    model: String,
    #[serde(default)]
    context_window: Option<usize>,
    #[serde(default)]
    temperature: Option<f32>,
}

#[derive(Deserialize)]
struct SaveConfigInput {
    gateways: Vec<GatewayInput>,
    #[serde(default = "default_true")]
    show_samples: bool,
    #[serde(default = "default_canvas_orientation")]
    canvas_orientation: String,
    #[serde(default)]
    seven_styles: Vec<SevenStylePreset>,
    alice: PersonaInput,
    writer: PersonaInput,
    cheshire: PersonaInput,
    caterpillar: PersonaInput,
    white_rabbit: PersonaInput,
    seven: PersonaInput,
}

fn default_true() -> bool {
    true
}

#[derive(Serialize)]
struct GatewayView {
    name: String,
    endpoint: String,
    has_api_key: bool,
}

#[derive(Serialize)]
struct PersonaView {
    id: String,
    name: String,
    role: String,
    gateway: String,
    model: String,
    context_window: Option<usize>,
    temperature: Option<f32>,
    default_temperature: f32,
}

#[derive(Serialize)]
struct ConfigView {
    configured: bool,
    gateways: Vec<GatewayView>,
    personas: Vec<PersonaView>,
    context_window: usize,
    show_samples: bool,
    canvas_orientation: String,
    seven_styles: Vec<SevenStylePreset>,
    alice_model: String,
    writer_model: String,
    custom_exists: bool,
    custom_voices: usize,
    session_id: Option<String>,
    est_tokens: usize,
}

#[derive(Serialize, Default)]
struct SsePayload {
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gateway: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    request: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ok: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    est_tokens: Option<usize>,
}

#[derive(Deserialize)]
struct SaveSpaceInput {
    book: String,
    space: StudioSpace,
}

#[derive(Deserialize)]
struct ChapterTakeInput {
    book: String,
    chapter_id: String,
    chapter_title: String,
    brief_or_source: String,
    #[serde(default)]
    optional_facts: Vec<String>,
    #[serde(default)]
    voice_rel_path: Option<String>,
    #[serde(default)]
    gateway: Option<String>,
    #[serde(default)]
    model: Option<String>,
}

#[derive(Deserialize)]
struct ChapterPromoteInput {
    book: String,
    chapter_id: String,
    take_id: String,
}

#[derive(Deserialize)]
struct ChapterReworkInput {
    book: String,
    paragraph: String,
    selected_text: String,
    instruction: String,
    #[serde(default)]
    optional_facts: Vec<String>,
    #[serde(default)]
    gateway: Option<String>,
    #[serde(default)]
    model: Option<String>,
}

#[derive(Deserialize)]
struct PredraftIterateInput {
    book: String,
    chapter_title: String,
    beats: Vec<BeatBlock>,
}

#[derive(Deserialize)]
struct SevenPromptInput {
    book: String,
    passage: String,
    #[serde(default)]
    style_id: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize)]
struct PersonaPromptSaveInput {
    persona: String,
    custom_override: String,
}

#[derive(Deserialize)]
struct PersonaTestInput {
    persona: String,
    #[serde(default)]
    gateway: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    custom_override: Option<String>,
    sample_prompt: String,
}

#[derive(Deserialize)]
struct ModelRecoverInput {
    persona: String,
    gateway: String,
    model: String,
    #[serde(default)]
    set_as_default: bool,
}

pub async fn serve(workspace: PathBuf, port: u16, open_browser: bool) -> Result<()> {
    let initial_engine = match Config::load()? {
        Some(cfg) => {
            let session = match Session::list_all().ok().and_then(|v| v.into_iter().next()) {
                Some(meta) => Session::load(&meta.id)
                    .unwrap_or_else(|_| Session::create("Studio UI session").expect("session")),
                None => Session::create("Studio UI session")?,
            };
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
        .route("/site.css", get(serve_site_css))
        .route("/gramofdesign/gramof.css", get(serve_gramof_css))
        .route("/gramofdesign/theme.js", get(serve_gramof_theme_js))
        .route("/gramofdesign/tools.js", get(serve_gramof_tools_js))
        .route("/api/books", get(api_list_books))
        .route("/api/books/create", post(api_create_book))
        .route("/api/book", get(api_book_detail))
        .route("/api/file", get(api_read_file))
        .route("/api/file/save", post(api_save_file))
        .route("/api/lint", post(api_lint_content))
        .route("/api/asset", get(api_serve_asset))
        .route("/api/images/upload", post(api_upload_image))
        .route("/api/compile", get(api_compile_book))
        .route("/api/epub", get(api_compile_epub))
        .route("/api/voices", get(api_list_voices))
        .route("/api/voices/import", post(api_import_voice))
        .route("/api/voices/create", post(api_create_voice))
        .route("/api/voices/save", post(api_save_voice))
        .route("/api/voices/promote", post(api_promote_voice))
        .route("/api/voice/sample", post(api_voice_sample))
        .route("/api/voice/extract", post(api_voice_extract))
        .route("/api/voice/tune", post(api_voice_tune))
        .route("/api/config", get(api_get_config).post(api_save_config))
        .route("/api/models", post(api_fetch_models))
        .route("/api/doctor", get(api_doctor))
        .route("/api/sessions", get(api_list_sessions))
        .route("/api/session", get(api_get_session))
        .route("/api/session/resume", post(api_resume_session))
        .route("/api/session/new", post(api_new_session))
        .route("/api/session/delete", post(api_delete_session))
        .route("/api/session/export", get(api_export_session))
        .route("/api/compact", post(api_compact))
        .route("/api/chat", post(api_chat_stream))
        .route("/api/space", get(api_get_space))
        .route("/api/space/save", post(api_save_space))
        .route("/api/book/reconstruct", post(api_reconstruct_book))
        .route("/api/chapter/take", post(api_chapter_take))
        .route("/api/chapter/promote", post(api_chapter_promote))
        .route("/api/chapter/rework", post(api_chapter_rework))
        .route("/api/chapter/predraft/iterate", post(api_predraft_iterate))
        .route("/api/seven/prompt", post(api_seven_prompt))
        .route("/api/personas/prompts", get(api_get_persona_prompts))
        .route("/api/personas/prompt", post(api_save_persona_prompt))
        .route("/api/personas/test", post(api_test_persona))
        .route("/api/config/recover", post(api_recover_model))
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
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

async fn serve_site_css() -> Response {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], SITE_CSS).into_response()
}

async fn serve_gramof_css() -> Response {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], GRAMOF_CSS).into_response()
}

async fn serve_gramof_theme_js() -> Response {
    ([(header::CONTENT_TYPE, "application/javascript; charset=utf-8")], GRAMOF_THEME_JS).into_response()
}

async fn serve_gramof_tools_js() -> Response {
    ([(header::CONTENT_TYPE, "application/javascript; charset=utf-8")], GRAMOF_TOOLS_JS).into_response()
}

async fn api_list_books(State(state): State<Arc<AppState>>) -> Json<Vec<BookSummary>> {
    let show_samples = Config::load()
        .ok()
        .flatten()
        .map(|c| c.show_samples)
        .unwrap_or(true);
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
            if !show_samples && alice_core::config::is_sample_book(&name) {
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

async fn api_create_book(
    State(state): State<Arc<AppState>>,
    Json(input): Json<BookCreateInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let created = ops::create_book(&state.workspace, &input.title, input.premise.as_deref())
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "name": created })))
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

async fn api_compile_epub(
    State(state): State<Arc<AppState>>,
    Query(q): Query<BookQuery>,
) -> Response {
    let rel = format!("Books/{}", q.name);
    let Ok(dir) = alice_core::tools::resolve_safe_path(&state.workspace, &rel) else {
        return (StatusCode::BAD_REQUEST, "invalid book name").into_response();
    };
    match epub::compile_epub(&dir) {
        Ok(res) => {
            let safe_name = q.name.replace('"', "");
            let disp = format!("attachment; filename=\"{safe_name}.epub\"");
            (
                [
                    (header::CONTENT_TYPE, "application/epub+zip".to_string()),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                res.bytes,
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
        Some(cfg) => {
            let gateways = cfg
                .gateways
                .iter()
                .map(|g| GatewayView {
                    name: g.name.clone(),
                    endpoint: g.endpoint.clone(),
                    has_api_key: !g.api_key.is_empty(),
                })
                .collect();
            let personas = Persona::ALL
                .iter()
                .map(|&p| {
                    let pc = cfg.persona(p);
                    PersonaView {
                        id: p.as_str().to_string(),
                        name: p.display_name().to_string(),
                        role: p.role_label().to_string(),
                        gateway: if pc.gateway.is_empty() {
                            cfg.default_gateway_name()
                        } else {
                            pc.gateway.clone()
                        },
                        model: pc.model.clone(),
                        context_window: pc.context_window,
                        temperature: pc.temperature,
                        default_temperature: p.default_temperature(),
                    }
                })
                .collect();
            Json(ConfigView {
                configured: true,
                gateways,
                personas,
                context_window: cfg.effective_context_window(Persona::Alice),
                show_samples: cfg.show_samples,
                canvas_orientation: cfg.canvas_orientation.clone(),
                seven_styles: cfg.seven_styles.clone(),
                alice_model: cfg.persona(Persona::Alice).model.clone(),
                writer_model: cfg.persona(Persona::Writer).model.clone(),
                custom_exists: custom.exists,
                custom_voices: custom.custom_voices.len(),
                session_id,
                est_tokens,
            })
        }
        None => {
            let personas = Persona::ALL
                .iter()
                .map(|&p| PersonaView {
                    id: p.as_str().to_string(),
                    name: p.display_name().to_string(),
                    role: p.role_label().to_string(),
                    gateway: "local".into(),
                    model: String::new(),
                    context_window: None,
                    temperature: None,
                    default_temperature: p.default_temperature(),
                })
                .collect();
            Json(ConfigView {
                configured: false,
                gateways: vec![GatewayView {
                    name: "local".into(),
                    endpoint: "http://127.0.0.1:1114/v1".into(),
                    has_api_key: false,
                }],
                personas,
                context_window: 64_000,
                show_samples: true,
                canvas_orientation: default_canvas_orientation(),
                seven_styles: default_seven_styles(),
                alice_model: String::new(),
                writer_model: String::new(),
                custom_exists: custom.exists,
                custom_voices: custom.custom_voices.len(),
                session_id,
                est_tokens,
            })
        }
    }
}

async fn api_fetch_models(
    Json(input): Json<ModelsFetchInput>,
) -> Result<Json<Vec<String>>, (StatusCode, String)> {
    let api_key = if !input.api_key.trim().is_empty() {
        input.api_key
    } else if !input.gateway_name.trim().is_empty() {
        Config::load()
            .ok()
            .flatten()
            .and_then(|c| c.find_gateway(&input.gateway_name).map(|g| g.api_key.clone()))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let client = LlmClient::new(&input.endpoint, &api_key);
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
    let existing = Config::load().ok().flatten();
    let mut gateways: Vec<GatewayConfig> = Vec::new();
    for g in input.gateways {
        let name = g.name.trim().to_string();
        let endpoint = g.endpoint.trim().trim_end_matches('/').to_string();
        if name.is_empty() || endpoint.is_empty() {
            continue;
        }
        let api_key = if !g.api_key.is_empty() {
            g.api_key
        } else {
            existing
                .as_ref()
                .and_then(|c| c.find_gateway(&name))
                .map(|old| old.api_key.clone())
                .unwrap_or_default()
        };
        gateways.push(GatewayConfig {
            name,
            endpoint,
            api_key,
        });
    }
    if gateways.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "At least one gateway with a name and endpoint URL is required.".into(),
        ));
    }

    let default_gw = gateways[0].name.clone();
    let to_pcfg = |p: Persona, inp: PersonaInput, fallback_model: &str| PersonaConfig {
        gateway: if inp.gateway.trim().is_empty() {
            default_gw.clone()
        } else {
            inp.gateway.trim().to_string()
        },
        model: if inp.model.trim().is_empty() {
            fallback_model.to_string()
        } else {
            inp.model.trim().to_string()
        },
        temperature: inp.temperature,
        context_window: inp.context_window.filter(|&n| n > 0),
        max_tokens: p.default_max_tokens(),
    };

    let alice_model = input.alice.model.trim().to_string();
    let alice = to_pcfg(Persona::Alice, input.alice, &alice_model);
    let fallback = alice.model.clone();
    let writer = to_pcfg(Persona::Writer, input.writer, &fallback);
    let cheshire = to_pcfg(Persona::Cheshire, input.cheshire, &fallback);
    let caterpillar = to_pcfg(Persona::Caterpillar, input.caterpillar, &fallback);
    let white_rabbit = to_pcfg(Persona::WhiteRabbit, input.white_rabbit, &fallback);
    let seven = to_pcfg(Persona::Seven, input.seven, &fallback);

    let seven_styles = if input.seven_styles.is_empty() {
        existing
            .as_ref()
            .map(|c| c.seven_styles.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(default_seven_styles)
    } else {
        input.seven_styles
    };

    let cfg = Config {
        endpoint: String::new(),
        api_key: String::new(),
        gateways,
        context_window: existing.as_ref().map(|c| c.context_window).unwrap_or(64_000),
        compact_ratio: 0.65,
        show_samples: input.show_samples,
        canvas_orientation: input.canvas_orientation,
        seven_styles,
        personas: PersonasConfig {
            alice,
            writer: Some(writer),
            cheshire,
            caterpillar,
            white_rabbit,
            seven: Some(seven),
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

fn build_session_view(eng: &Engine) -> SessionView {
    let mut items = Vec::new();
    for m in &eng.session.messages {
        match m.role.as_str() {
            "user" => {
                if let Some(c) = &m.content {
                    if c.starts_with("[Earlier session summary]") {
                        items.push(UiChatItem {
                            role: "tool".into(),
                            text: "compacted · earlier turns summarized".into(),
                        });
                    } else {
                        // Strip internal UI prefix headers when displaying back to the user
                        let clean = strip_ui_prompt_headers(c);
                        if !clean.is_empty() {
                            items.push(UiChatItem {
                                role: "user".into(),
                                text: clean,
                            });
                        }
                    }
                }
            }
            "assistant" => {
                if let Some(c) = &m.content {
                    if !c.trim().is_empty() {
                        items.push(UiChatItem {
                            role: "alice".into(),
                            text: c.clone(),
                        });
                    }
                }
                if let Some(tcs) = &m.tool_calls {
                    for tc in tcs {
                        items.push(UiChatItem {
                            role: if tc.function.name == "call_crew" {
                                "crew".into()
                            } else {
                                "tool".into()
                            },
                            text: format!("{} {}", tc.function.name, tc.function.arguments.chars().take(80).collect::<String>()),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    SessionView {
        id: eng.session.id.clone(),
        est_tokens: eng.estimated_total_tokens(),
        items,
    }
}

fn strip_ui_prompt_headers(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix("[Active book in UI:") {
        if let Some((_, after)) = rest.split_once('\n') {
            s = after.trim_start();
        }
    }
    if let Some(idx) = s.rfind("\n---\n\n") {
        if s.starts_with("[Active Voice Skill") || s.starts_with("[Selected passage") {
            return s[idx + 6..].trim().to_string();
        }
    }
    s.to_string()
}

async fn api_list_sessions() -> Json<Vec<alice_core::SessionMeta>> {
    Json(Session::list_all().unwrap_or_default())
}

async fn api_get_session(
    State(state): State<Arc<AppState>>,
) -> Result<Json<SessionView>, (StatusCode, String)> {
    let guard = state.engine.lock().await;
    let Some(eng) = guard.as_ref() else {
        return Ok(Json(SessionView {
            id: String::new(),
            est_tokens: 0,
            items: Vec::new(),
        }));
    };
    Ok(Json(build_session_view(eng)))
}

async fn api_resume_session(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ResumeSessionInput>,
) -> Result<Json<SessionView>, (StatusCode, String)> {
    let loaded = Session::load(&input.id)
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    let mut guard = state.engine.lock().await;
    let Some(eng) = guard.as_mut() else {
        return Err((StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()));
    };
    eng.session = loaded;
    Ok(Json(build_session_view(eng)))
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

async fn api_delete_session(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ResumeSessionInput>,
) -> Result<Json<SessionView>, (StatusCode, String)> {
    Session::delete(&input.id).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let mut guard = state.engine.lock().await;
    let Some(eng) = guard.as_mut() else {
        return Ok(Json(SessionView {
            id: String::new(),
            est_tokens: 0,
            items: Vec::new(),
        }));
    };
    if eng.session.id == input.id {
        let replacement = Session::list_all()
            .ok()
            .and_then(|mut list| list.drain(..).next())
            .and_then(|meta| Session::load(&meta.id).ok())
            .unwrap_or_else(|| {
                Session::create("Studio UI session").expect("failed to create fresh session")
            });
        eng.session = replacement;
    }
    Ok(Json(build_session_view(eng)))
}

async fn api_export_session(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ExportSessionQuery>,
) -> Response {
    let format = q.format.as_deref().unwrap_or("md").to_ascii_lowercase();
    let target_id = q.id.as_deref().map(str::trim).filter(|s| !s.is_empty());

    let session = match target_id {
        Some(id) => match Session::load(id) {
            Ok(s) => s,
            Err(_) => {
                let guard = state.engine.lock().await;
                match guard.as_ref() {
                    Some(eng) if eng.session.id == id => eng.session.clone(),
                    _ => return (StatusCode::NOT_FOUND, format!("Session not found: {id}")).into_response(),
                }
            }
        },
        None => {
            let guard = state.engine.lock().await;
            match guard.as_ref() {
                Some(eng) => eng.session.clone(),
                None => return (StatusCode::BAD_REQUEST, "No active session").into_response(),
            }
        }
    };

    if format == "jsonl" {
        let body = Session::raw_jsonl(&session.id).unwrap_or_else(|_| {
            session
                .messages
                .iter()
                .filter_map(|m| serde_json::to_string(m).ok())
                .collect::<Vec<_>>()
                .join("\n")
        });
        let disp = format!("attachment; filename=\"alice-session-{}.jsonl\"", session.id);
        return (
            [
                (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8".to_string()),
                (header::CONTENT_DISPOSITION, disp),
            ],
            body,
        )
            .into_response();
    }

    let mut md = format!(
        "# Alice Studio Session — {}\n\n- **Created:** {}\n- **Messages:** {}\n\n---\n\n",
        session.id,
        session.created_at.format("%Y-%m-%d %H:%M UTC"),
        session.messages.len()
    );
    for m in &session.messages {
        match m.role.as_str() {
            "user" => {
                if let Some(c) = &m.content {
                    if c.starts_with("[Earlier session summary]") {
                        md.push_str(&format!("> *{}*\n\n", c.trim()));
                    } else {
                        let clean = strip_ui_prompt_headers(c);
                        if !clean.is_empty() {
                            md.push_str(&format!("## You\n\n{}\n\n", clean));
                        }
                    }
                }
            }
            "assistant" => {
                if let Some(c) = &m.content {
                    if !c.trim().is_empty() {
                        md.push_str(&format!("## Alice\n\n{}\n\n", c.trim()));
                    }
                }
            }
            _ => {}
        }
    }
    let disp = format!("attachment; filename=\"alice-session-{}.md\"", session.id);
    (
        [
            (header::CONTENT_TYPE, "text/markdown; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, disp),
        ],
        md,
    )
        .into_response()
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

    let mut voice_blocks = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    // 1. Explicitly attached voice skills from UI chips
    for vp in &input.voices {
        if seen_paths.insert(vp.clone()) {
            if let Ok(full) = alice_core::tools::resolve_safe_path(&state.workspace, vp) {
                if let Ok(body) = fs::read_to_string(&full) {
                    voice_blocks.push(format!("[Voice Skill: {vp}]\n{}", body.trim()));
                }
            }
        }
    }

    // 2. Inline @voice:<slug> mentions in the user's prompt
    let mention_re = Regex::new(r"@voice:([a-zA-Z0-9_-]+)").unwrap();
    for caps in mention_re.captures_iter(&input.message) {
        let slug = caps[1].to_ascii_lowercase();
        let candidates = [
            input
                .book
                .as_deref()
                .map(|b| format!("Books/{b}/voices/{slug}.md")),
            Some(format!("custom/voices/{slug}.md")),
            Some(format!("studio/voices/{slug}.md")),
        ];
        for cand in candidates.into_iter().flatten() {
            if seen_paths.contains(&cand) {
                break;
            }
            if let Ok(full) = alice_core::tools::resolve_safe_path(&state.workspace, &cand) {
                if full.is_file() {
                    if let Ok(body) = fs::read_to_string(&full) {
                        seen_paths.insert(cand.clone());
                        voice_blocks.push(format!("[Voice Skill: {cand}]\n{}", body.trim()));
                        break;
                    }
                }
            }
        }
    }

    let mut prompt = String::new();
    if let Some(ref b) = input.book {
        if !b.trim().is_empty() {
            prompt.push_str(&format!("[Active book in UI: Books/{b}]\n"));
        }
    }
    if let Some(ref sel) = input.selection {
        if !sel.text.trim().is_empty() {
            prompt.push_str(&format!(
                "[Selected passage in {}]\n\"\"\"\n{}\n\"\"\"\n\n",
                sel.path,
                sel.text.trim()
            ));
        }
    }
    if !input.attached_images.is_empty() {
        prompt.push_str("[Uploaded image(s) saved in the book's images/ folder — insert them into the chapter with Markdown when asked:]\n");
        for img in &input.attached_images {
            prompt.push_str(&format!("- `{img}`\n"));
        }
        prompt.push('\n');
    }
    if !voice_blocks.is_empty() {
        prompt.push_str(
            "[Active Voice Skill(s) for this turn — apply to the requested passage/insert (or edit the voice file if asked):]\n\n",
        );
        prompt.push_str(&voice_blocks.join("\n\n---\n\n"));
        prompt.push_str("\n\n---\n\n");
    }
    prompt.push_str(&input.message);

    tokio::spawn(async move {
        let mut guard = state.engine.lock().await;
        let Some(eng) = guard.as_mut() else {
            let _ = sse_tx.send(SsePayload {
                kind: "error".into(),
                text: Some("No endpoint configured yet. Open Settings to pick your endpoint and models.".into()),
                ..Default::default()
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
                        ..Default::default()
                    },
                    EngineEvent::Token(t) => SsePayload {
                        kind: "token".into(),
                        text: Some(t),
                        ..Default::default()
                    },
                    EngineEvent::ToolStart { name, summary } => SsePayload {
                        kind: "tool_start".into(),
                        name: Some(name),
                        summary: Some(summary),
                        ..Default::default()
                    },
                    EngineEvent::ToolDone {
                        name,
                        summary,
                        ok,
                        request,
                        response,
                    } => SsePayload {
                        kind: "tool_done".into(),
                        name: Some(name),
                        summary: Some(summary),
                        request,
                        response,
                        ok: Some(ok),
                        ..Default::default()
                    },
                    EngineEvent::CrewStart {
                        role,
                        model,
                        detail,
                    } => SsePayload {
                        kind: "crew_start".into(),
                        agent: Some(role),
                        model: Some(model),
                        summary: Some(detail),
                        ..Default::default()
                    },
                    EngineEvent::CrewDone {
                        role,
                        model,
                        summary,
                        request,
                        response,
                    } => SsePayload {
                        kind: "crew_done".into(),
                        agent: Some(role),
                        model: Some(model),
                        summary: Some(summary),
                        request,
                        response,
                        ok: Some(true),
                        ..Default::default()
                    },
                    EngineEvent::ModelUnavailable {
                        persona,
                        gateway,
                        model,
                        error,
                    } => SsePayload {
                        kind: "model_unavailable".into(),
                        agent: Some(persona),
                        gateway: Some(gateway),
                        model: Some(model),
                        text: Some(error),
                        ..Default::default()
                    },
                    EngineEvent::Compacted {
                        before_messages,
                        after_messages,
                        est_tokens,
                    } => SsePayload {
                        kind: "compacted".into(),
                        summary: Some(format!("{before_messages} → {after_messages} messages")),
                        ok: Some(true),
                        est_tokens: Some(est_tokens),
                        ..Default::default()
                    },
                    EngineEvent::Warning(w) => SsePayload {
                        kind: "warning".into(),
                        text: Some(w),
                        ..Default::default()
                    },
                    EngineEvent::TurnComplete { est_tokens } => SsePayload {
                        kind: "done".into(),
                        ok: Some(true),
                        est_tokens: Some(est_tokens),
                        ..Default::default()
                    },
                };
                let _ = forward_tx.send(payload);
            }
        });

        if let Err(e) = eng.send_user_message(&prompt, ev_tx).await {
            let _ = sse_tx.send(SsePayload {
                kind: "error".into(),
                text: Some(e.to_string()),
                ..Default::default()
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

fn sanitize_slug(raw: &str) -> String {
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
        "custom-voice".to_string()
    } else {
        trimmed
    }
}

fn scan_voices_dir(dir: &Path, rel_prefix: &str, scope: &str) -> Vec<VoiceInfo> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return out;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_file() || p.extension().and_then(|x| x.to_str()) != Some("md") {
                continue;
            }
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let slug = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| fname.to_string());
            let title = fs::read_to_string(&p)
                .ok()
                .and_then(|r| {
                    r.lines()
                        .find(|l| l.starts_with('#'))
                        .map(|h| h.trim_start_matches('#').trim().trim_start_matches("Voice:").trim().to_string())
                })
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| slug.clone());
            out.push(VoiceInfo {
                slug,
                title,
                scope: scope.to_string(),
                rel_path: format!("{rel_prefix}/{fname}"),
            });
        }
    }
    out.sort_by(|a, b| a.slug.cmp(&b.slug));
    out
}

async fn api_list_voices(
    State(state): State<Arc<AppState>>,
    Query(q): Query<VoicesQuery>,
) -> Json<VoicesCatalog> {
    let book = match q.book.as_deref() {
        Some(b) if !b.trim().is_empty() => {
            let rel = format!("Books/{b}/voices");
            alice_core::tools::resolve_safe_path(&state.workspace, &rel)
                .map(|p| scan_voices_dir(&p, &rel, "book"))
                .unwrap_or_default()
        }
        _ => Vec::new(),
    };
    let personal = scan_voices_dir(
        &state.workspace.join("custom").join("voices"),
        "custom/voices",
        "personal",
    );
    let show_samples = Config::load()
        .ok()
        .flatten()
        .map(|c| c.show_samples)
        .unwrap_or(true);
    let system = if show_samples {
        scan_voices_dir(
            &state.workspace.join("studio").join("voices"),
            "studio/voices",
            "system",
        )
    } else {
        Vec::new()
    };
    Json(VoicesCatalog {
        book,
        personal,
        system,
    })
}

async fn api_import_voice(
    State(state): State<Arc<AppState>>,
    Json(input): Json<VoiceImportInput>,
) -> Result<Json<VoiceInfo>, (StatusCode, String)> {
    let src = alice_core::tools::resolve_safe_path(&state.workspace, &input.source_path)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let content = fs::read_to_string(&src)
        .map_err(|e| (StatusCode::NOT_FOUND, format!("Cannot read source voice: {e}")))?;
    let raw_slug = input.slug.unwrap_or_else(|| {
        src.file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "voice".into())
    });
    let slug = sanitize_slug(&raw_slug);
    let dest_rel = format!("Books/{}/voices/{slug}.md", input.book);
    let dest = alice_core::tools::resolve_safe_path(&state.workspace, &dest_rel)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    fs::write(&dest, &content)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let title = content
        .lines()
        .find(|l| l.starts_with('#'))
        .map(|h| h.trim_start_matches('#').trim().trim_start_matches("Voice:").trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| slug.clone());
    Ok(Json(VoiceInfo {
        slug,
        title,
        scope: "book".into(),
        rel_path: dest_rel,
    }))
}

async fn api_create_voice(
    State(state): State<Arc<AppState>>,
    Json(input): Json<VoiceCreateInput>,
) -> Result<Json<VoiceInfo>, (StatusCode, String)> {
    let slug = sanitize_slug(&input.slug);
    let dest_rel = format!("Books/{}/voices/{slug}.md", input.book);
    let dest = alice_core::tools::resolve_safe_path(&state.workspace, &dest_rel)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    let content = input.content.unwrap_or_else(|| {
        format!(
            "# Voice: {slug}\n\n\
             - **POV & tense:** \n\
             - **Rhythm:** \n\
             - **Dialogue / Format:** \n\
             - **Attention:** \n\
             - **Does:** \n\
             - **Never:** \n"
        )
    });
    fs::write(&dest, &content)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(VoiceInfo {
        slug: slug.clone(),
        title: slug,
        scope: "book".into(),
        rel_path: dest_rel,
    }))
}

async fn api_save_voice(
    State(state): State<Arc<AppState>>,
    Json(input): Json<VoiceSaveInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let norm = input.path.replace('\\', "/");
    if norm.starts_with("studio/") {
        return Err((
            StatusCode::FORBIDDEN,
            "System voices in studio/voices/ are read-only; import into the book first.".into(),
        ));
    }
    if !(norm.contains("/voices/") && norm.ends_with(".md")) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Only voice files under Books/<Book>/voices/ or custom/voices/ may be saved here.".into(),
        ));
    }
    let dest = alice_core::tools::resolve_safe_path(&state.workspace, &norm)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    fs::write(&dest, &input.content)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true, "path": norm })))
}

async fn api_promote_voice(
    State(state): State<Arc<AppState>>,
    Json(input): Json<VoicePromoteInput>,
) -> Result<Json<VoiceInfo>, (StatusCode, String)> {
    let src = alice_core::tools::resolve_safe_path(&state.workspace, &input.source_path)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let content = fs::read_to_string(&src)
        .map_err(|e| (StatusCode::NOT_FOUND, format!("Cannot read source voice: {e}")))?;
    let raw_slug = input.slug.unwrap_or_else(|| {
        src.file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "voice".into())
    });
    let slug = sanitize_slug(&raw_slug);
    let dest_rel = format!("custom/voices/{slug}.md");
    let dest = alice_core::tools::resolve_safe_path(&state.workspace, &dest_rel)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    fs::write(&dest, &content)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let title = content
        .lines()
        .find(|l| l.starts_with('#'))
        .map(|h| h.trim_start_matches('#').trim().trim_start_matches("Voice:").trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| slug.clone());
    Ok(Json(VoiceInfo {
        slug,
        title,
        scope: "personal".into(),
        rel_path: dest_rel,
    }))
}

async fn api_save_file(
    State(state): State<Arc<AppState>>,
    Json(input): Json<FileSaveInput>,
) -> Result<Json<FilePayload>, (StatusCode, String)> {
    let norm = input.path.replace('\\', "/");
    if norm.starts_with("studio/") || norm == "AGENTS.md" || norm.starts_with("app/") {
        return Err((
            StatusCode::FORBIDDEN,
            "Upstream studio/ files are read-only from the editor.".into(),
        ));
    }
    let path = alice_core::tools::resolve_safe_path(&state.workspace, &norm)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    fs::write(&path, &input.content)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let (_, body) = lint::split_title_and_body(&input.content);
    let words = body.split_whitespace().count();
    let lint_report = if input.lint {
        let cfg = CustomLayer::load(&state.workspace)
            .map(|c| c.toml.lint)
            .unwrap_or_default();
        lint::check_chapter_with_config(&path, &cfg).ok()
    } else {
        None
    };
    Ok(Json(FilePayload {
        path: norm,
        content: input.content,
        words,
        lint: lint_report,
    }))
}

async fn api_lint_content(
    State(state): State<Arc<AppState>>,
    Json(input): Json<LintTextInput>,
) -> Json<lint::LintReport> {
    let cfg = CustomLayer::load(&state.workspace)
        .map(|c| c.toml.lint)
        .unwrap_or_default();
    Json(lint::check_str_with_config(&input.content, &cfg))
}

async fn api_upload_image(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ImageUploadInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // Parse `data:image/png;base64,...`
    let (ext_hint, b64) = if let Some(rest) = input.data_url.strip_prefix("data:") {
        let Some((meta, data)) = rest.split_once(',') else {
            return Err((StatusCode::BAD_REQUEST, "Invalid data URL".into()));
        };
        let ext = meta
            .split(';')
            .next()
            .and_then(|mime| mime.split('/').nth(1))
            .map(|e| if e == "jpeg" { "jpg" } else { e });
        (ext, data)
    } else {
        (Some("png"), input.data_url.as_str())
    };

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid base64 image: {e}")))?;

    let (ws_rel, book_rel) = ops::attach_image_bytes(
        &state.workspace,
        &input.book,
        input.filename.as_deref(),
        ext_hint,
        &bytes,
    )
    .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    Ok(Json(serde_json::json!({
        "workspace_path": ws_rel,
        "book_rel_path": book_rel,
        "markdown": format!("![illustration]({book_rel})")
    })))
}

async fn api_serve_asset(
    State(state): State<Arc<AppState>>,
    Query(q): Query<AssetQuery>,
) -> Response {
    let Ok(path) = alice_core::tools::resolve_safe_path(&state.workspace, &q.path) else {
        return (StatusCode::BAD_REQUEST, "invalid path").into_response();
    };
    let Ok(bytes) = fs::read(&path) else {
        return (StatusCode::NOT_FOUND, "asset not found").into_response();
    };
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    ([(header::CONTENT_TYPE, mime)], bytes).into_response()
}

fn llm_error_response(persona: Persona, gateway: &str, model: &str, err: anyhow::Error) -> (StatusCode, String) {
    let msg = err.to_string();
    if is_model_unavailable_error(&msg) {
        let payload = serde_json::json!({
            "kind": "model_unavailable",
            "persona": persona.as_str(),
            "gateway": gateway,
            "model": model,
            "error": msg,
        });
        (StatusCode::UNPROCESSABLE_ENTITY, payload.to_string())
    } else {
        (StatusCode::BAD_GATEWAY, msg)
    }
}

async fn api_voice_sample(
    State(state): State<Arc<AppState>>,
    Json(input): Json<VoiceSampleInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;
    let pcfg = cfg.persona(Persona::Writer);
    let gw = cfg.gateway_for(Persona::Writer);
    let res = ops::generate_voice_sample_detailed(
        &state.workspace,
        &cfg,
        &input.voice_rules,
        &input.sample_prompt,
    )
    .await
    .map_err(|e| llm_error_response(Persona::Writer, &gw.name, &pcfg.model, e))?;
    let warning = if res.content.trim().is_empty() {
        Some(format!(
            "Model '{}' produced reasoning tokens but empty prose (finish_reason: {:?}). Try increasing Writer max_tokens or switching models.",
            res.model, res.finish_reason
        ))
    } else {
        None
    };
    Ok(Json(serde_json::json!({
        "sample": res.content,
        "reasoning": res.reasoning,
        "model": res.model,
        "gateway": res.gateway,
        "warning": warning
    })))
}

async fn api_get_space(
    State(state): State<Arc<AppState>>,
    Query(q): Query<BookQuery>,
) -> Result<Json<StudioSpace>, (StatusCode, String)> {
    let space = StudioSpace::load_or_init(&state.workspace, &q.name)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(space))
}

async fn api_save_space(
    State(state): State<Arc<AppState>>,
    Json(input): Json<SaveSpaceInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    input
        .space
        .save(&state.workspace, &input.book)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ReconstructBookInput {
    name: String,
    #[serde(default)]
    preview: bool,
}

async fn api_reconstruct_book(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ReconstructBookInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;
    let pcfg = cfg.persona(Persona::Alice);
    let gw = cfg.gateway_for(Persona::Alice);
    let (proposal, gen) = ops::propose_bible_reconstruction(&state.workspace, &cfg, &input.name)
        .await
        .map_err(|e| llm_error_response(Persona::Alice, &gw.name, &pcfg.model, e))?;

    if input.preview {
        return Ok(Json(serde_json::json!({
            "proposal": proposal,
            "model": gen.model,
            "gateway": gen.gateway
        })));
    }

    let space = ops::apply_bible_reconstruction(&state.workspace, &input.name, &proposal)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "space": space,
        "proposal": proposal,
        "model": gen.model,
        "gateway": gen.gateway
    })))
}

async fn api_chapter_take(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ChapterTakeInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;
    let pcfg = cfg.persona(Persona::Writer);
    let gw_name = input
        .gateway
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.gateway);
    let model_name = input
        .model
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.model);

    let res = ops::generate_chapter_take(
        &state.workspace,
        &cfg,
        &input.book,
        &input.chapter_title,
        &input.brief_or_source,
        &input.optional_facts,
        input.voice_rel_path.as_deref(),
        Some(gw_name),
        Some(model_name),
    )
    .await
    .map_err(|e| llm_error_response(Persona::Writer, gw_name, model_name, e))?;

    let words = res.content.split_whitespace().count();
    let voice_label = input
        .voice_rel_path
        .as_deref()
        .and_then(|p| Path::new(p).file_stem().and_then(|s| s.to_str()))
        .unwrap_or("book-default")
        .to_string();
    let take = ChapterTake {
        id: format!("tk-{}", chrono::Utc::now().timestamp_millis()),
        model: res.model.clone(),
        gateway: res.gateway.clone(),
        voice: voice_label,
        temperature: cfg.effective_temperature(Persona::Writer),
        words,
        created_at: chrono::Local::now().format("%H:%M").to_string(),
        is_canon: false,
        thinking: res.reasoning.clone(),
        prose: res.content.clone(),
    };

    if let Ok(mut space) = StudioSpace::load_or_init(&state.workspace, &input.book) {
        if let Some(node) = space.nodes.iter_mut().find(|n| n.id == input.chapter_id) {
            node.takes.push(take.clone());
            let _ = space.save(&state.workspace, &input.book);
        }
    }

    Ok(Json(serde_json::json!({ "take": take })))
}

async fn api_chapter_promote(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ChapterPromoteInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut space = StudioSpace::load_or_init(&state.workspace, &input.book)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let Some(node) = space.nodes.iter_mut().find(|n| n.id == input.chapter_id) else {
        return Err((StatusCode::NOT_FOUND, "Chapter node not found".into()));
    };
    let Some(prose) = node
        .takes
        .iter()
        .find(|t| t.id == input.take_id)
        .map(|t| t.prose.clone())
    else {
        return Err((StatusCode::NOT_FOUND, "Take not found".into()));
    };
    for t in &mut node.takes {
        t.is_canon = t.id == input.take_id;
    }

    // Write promoted prose directly to the real chapter Markdown file on disk!
    let rel_path = match &node.rel_path {
        Some(rp) => rp.clone(),
        None => {
            let clean_title = node.title.replace(['/', '\\'], "-");
            let rp = format!("Books/{}/{:02} - {}.md", input.book, node.number, clean_title);
            node.rel_path = Some(rp.clone());
            rp
        }
    };
    let dest = alice_core::tools::resolve_safe_path(&state.workspace, &rel_path)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    fs::write(&dest, &prose).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    space
        .save(&state.workspace, &input.book)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({ "ok": true, "rel_path": rel_path })))
}

async fn api_chapter_rework(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ChapterReworkInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;
    let pcfg = cfg.persona(Persona::Writer);
    let gw_name = input
        .gateway
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.gateway);
    let model_name = input
        .model
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.model);

    let res = ops::rework_passage(
        &state.workspace,
        &cfg,
        &input.book,
        &input.paragraph,
        &input.selected_text,
        &input.instruction,
        &input.optional_facts,
        Some(gw_name),
        Some(model_name),
    )
    .await
    .map_err(|e| llm_error_response(Persona::Writer, gw_name, model_name, e))?;

    Ok(Json(serde_json::json!({
        "proposed_text": res.content.trim(),
        "reasoning": res.reasoning,
        "model": res.model,
        "gateway": res.gateway
    })))
}

async fn api_predraft_iterate(
    State(state): State<Arc<AppState>>,
    Json(input): Json<PredraftIterateInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;
    let pcfg = cfg.persona(Persona::Alice);
    let gw = cfg.gateway_for(Persona::Alice);
    let beats_json = serde_json::to_string_pretty(&input.beats).unwrap_or_else(|_| "[]".into());
    let res = ops::iterate_predraft_beats(
        &state.workspace,
        &cfg,
        &input.book,
        &input.chapter_title,
        &beats_json,
    )
    .await
    .map_err(|e| llm_error_response(Persona::Alice, &gw.name, &pcfg.model, e))?;

    // Extract JSON array cleanly even if wrapped in code fences
    let raw = res.content.trim();
    let json_slice = raw
        .find('[')
        .and_then(|start| raw.rfind(']').map(|end| &raw[start..=end]))
        .unwrap_or(raw);
    let updated: Vec<BeatBlock> = serde_json::from_str(json_slice).map_err(|e| {
        (
            StatusCode::BAD_GATEWAY,
            format!("Alice did not return valid beat JSON ({e}): {raw}"),
        )
    })?;
    Ok(Json(serde_json::json!({
        "beats": updated,
        "reasoning": res.reasoning,
        "model": res.model
    })))
}

async fn api_seven_prompt(
    State(state): State<Arc<AppState>>,
    Json(input): Json<SevenPromptInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;
    let pcfg = cfg.persona(Persona::Seven);
    let gw = cfg.gateway_for(Persona::Seven);
    let style = input
        .style_id
        .as_deref()
        .and_then(|id| cfg.find_seven_style(id));
    let prompt_out = ops::generate_image_prompt_with_style(
        &state.workspace,
        &cfg,
        Some(&input.book),
        &input.passage,
        input.note.as_deref(),
        style.map(|s| s.preprompt.as_str()),
    )
    .await
    .map_err(|e| llm_error_response(Persona::Seven, &gw.name, &pcfg.model, e))?;

    Ok(Json(serde_json::json!({
        "result": prompt_out,
        "style_name": style.map(|s| s.name.clone()).unwrap_or_else(|| "Default".into()),
        "swatch": style.map(|s| s.swatch.clone()).unwrap_or_default()
    })))
}

async fn api_get_persona_prompts(
    State(state): State<Arc<AppState>>,
) -> Json<Vec<serde_json::Value>> {
    let items: Vec<serde_json::Value> = Persona::ALL
        .iter()
        .map(|&p| {
            let base_path = if p == Persona::Alice {
                state.workspace.join("AGENTS.md")
            } else {
                state
                    .workspace
                    .join("studio")
                    .join("crew")
                    .join(format!("{}.md", p.as_str()))
            };
            let custom_path = state
                .workspace
                .join("custom")
                .join("crew")
                .join(format!("{}.md", p.as_str()));
            serde_json::json!({
                "id": p.as_str(),
                "name": p.display_name(),
                "role": p.role_label(),
                "base_prompt": fs::read_to_string(&base_path).unwrap_or_default(),
                "custom_override": fs::read_to_string(&custom_path).unwrap_or_default()
            })
        })
        .collect();
    Json(items)
}

async fn api_save_persona_prompt(
    State(state): State<Arc<AppState>>,
    Json(input): Json<PersonaPromptSaveInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let Some(p) = Persona::from_role(&input.persona) else {
        return Err((StatusCode::BAD_REQUEST, "Unknown persona".into()));
    };
    let dir = state.workspace.join("custom").join("crew");
    fs::create_dir_all(&dir).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let path = dir.join(format!("{}.md", p.as_str()));
    fs::write(&path, &input.custom_override)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Refresh engine custom layer if active
    let mut guard = state.engine.lock().await;
    if let Some(eng) = guard.as_mut() {
        if let Ok(fresh) = CustomLayer::load(&state.workspace) {
            eng.custom = fresh;
        }
    }
    Ok(Json(serde_json::json!({ "ok": true, "path": format!("custom/crew/{}.md", p.as_str()) })))
}

async fn api_test_persona(
    State(state): State<Arc<AppState>>,
    Json(input): Json<PersonaTestInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;
    let Some(persona) = Persona::from_role(&input.persona) else {
        return Err((StatusCode::BAD_REQUEST, "Unknown persona".into()));
    };
    let pcfg = cfg.persona(persona);
    let gw_name = input
        .gateway
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.gateway);
    let model_name = input
        .model
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pcfg.model);

    let res = ops::test_persona(
        &state.workspace,
        &cfg,
        persona,
        Some(gw_name),
        Some(model_name),
        input.custom_override.as_deref(),
        &input.sample_prompt,
    )
    .await
    .map_err(|e| llm_error_response(persona, gw_name, model_name, e))?;

    Ok(Json(serde_json::json!({
        "output": res.content,
        "reasoning": res.reasoning,
        "model": res.model,
        "gateway": res.gateway,
        "finish_reason": res.finish_reason
    })))
}

async fn api_recover_model(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ModelRecoverInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let Some(persona) = Persona::from_role(&input.persona) else {
        return Err((StatusCode::BAD_REQUEST, "Unknown persona".into()));
    };
    let mut cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;

    cfg.set_persona_model(persona, input.gateway.clone(), input.model.clone());
    if input.set_as_default {
        cfg.save()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }

    // Update live engine config immediately so retries succeed on the next turn
    let mut guard = state.engine.lock().await;
    if let Some(eng) = guard.as_mut() {
        let session = eng.session.clone();
        if let Ok(rebuilt) = Engine::new(state.workspace.clone(), cfg, session) {
            *eng = rebuilt;
        }
    }
    Ok(Json(serde_json::json!({ "ok": true, "saved": input.set_as_default })))
}

async fn api_voice_extract(
    Json(input): Json<VoiceExtractInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;
    let rules = ops::extract_voice_from_text(&cfg, &input.source_text, &input.name)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json(serde_json::json!({ "voice_rules": rules })))
}

async fn api_voice_tune(
    Json(input): Json<VoiceTuneInput>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::load()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Configure an endpoint first.".into()))?;
    let rules = ops::tune_voice(&cfg, &input.current_rules, &input.instruction)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    let suggested = rules
        .lines()
        .find(|l| l.starts_with('#'))
        .map(|h| {
            h.trim_start_matches('#')
                .trim()
                .trim_start_matches("Voice:")
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    Ok(Json(serde_json::json!({
        "voice_rules": rules,
        "suggested_name": suggested
    })))
}

#[allow(dead_code)]
fn _is_markdown(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()) == Some("md")
}
