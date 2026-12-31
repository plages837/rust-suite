#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

mod tools;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::{HeaderName, HeaderValue, AUTHORIZATION};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{oneshot, Mutex};

#[derive(Debug, Clone)]
struct ApprovalDecision {
    allow: bool,
    allow_session: bool,
}

struct HarnessState {
    cancel_flag: Arc<AtomicBool>,
    session_auto_allow: Arc<AtomicBool>,
    pending_approvals: Arc<Mutex<HashMap<String, oneshot::Sender<ApprovalDecision>>>>,
    http: reqwest::Client,
}

impl HarnessState {
    fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(6))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            cancel_flag: Arc::new(AtomicBool::new(false)),
            session_auto_allow: Arc::new(AtomicBool::new(false)),
            pending_approvals: Arc::new(Mutex::new(HashMap::new())),
            http,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct ProviderProfile {
    id: String,
    name: String,
    kind: String, // "openai" | "ollama" | "anthropic"
    base_url: String,
    api_key: String,
    model: String,
    #[serde(default)]
    custom_headers: String,
    #[serde(default)]
    is_builtin: bool,
}

fn builtin_providers() -> Vec<ProviderProfile> {
    vec![
        ProviderProfile {
            id: "ollama".to_string(),
            name: "Ollama (Local)".to_string(),
            kind: "ollama".to_string(),
            base_url: "http://localhost:11434/v1".to_string(),
            api_key: String::new(),
            model: "qwen2.5-coder:7b".to_string(),
            custom_headers: String::new(),
            is_builtin: true,
        },
        ProviderProfile {
            id: "lmstudio".to_string(),
            name: "LM Studio".to_string(),
            kind: "openai".to_string(),
            base_url: "http://localhost:1234/v1".to_string(),
            api_key: String::new(),
            model: "local-model".to_string(),
            custom_headers: String::new(),
            is_builtin: true,
        },
        ProviderProfile {
            id: "openrouter".to_string(),
            name: "OpenRouter".to_string(),
            kind: "openai".to_string(),
            base_url: "https://openrouter.ai/api/v1".to_string(),
            api_key: String::new(),
            model: "deepseek/deepseek-chat".to_string(),
            custom_headers: String::new(),
            is_builtin: true,
        },
        ProviderProfile {
            id: "deepseek".to_string(),
            name: "DeepSeek".to_string(),
            kind: "openai".to_string(),
            base_url: "https://api.deepseek.com/v1".to_string(),
            api_key: String::new(),
            model: "deepseek-chat".to_string(),
            custom_headers: String::new(),
            is_builtin: true,
        },
        ProviderProfile {
            id: "gemini".to_string(),
            name: "Gemini".to_string(),
            kind: "openai".to_string(),
            base_url: "https://generativelanguage.googleapis.com/v1beta/openai".to_string(),
            api_key: String::new(),
            model: "gemini-2.5-flash".to_string(),
            custom_headers: String::new(),
            is_builtin: true,
        },
        ProviderProfile {
            id: "openai".to_string(),
            name: "OpenAI".to_string(),
            kind: "openai".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            api_key: String::new(),
            model: "gpt-4o-mini".to_string(),
            custom_headers: String::new(),
            is_builtin: true,
        },
        ProviderProfile {
            id: "groq".to_string(),
            name: "Groq".to_string(),
            kind: "openai".to_string(),
            base_url: "https://api.groq.com/openai/v1".to_string(),
            api_key: String::new(),
            model: "llama-3.3-70b-versatile".to_string(),
            custom_headers: String::new(),
            is_builtin: true,
        },
        ProviderProfile {
            id: "anthropic".to_string(),
            name: "Anthropic Claude".to_string(),
            kind: "anthropic".to_string(),
            base_url: "https://api.anthropic.com/v1".to_string(),
            api_key: String::new(),
            model: "claude-3-7-sonnet-latest".to_string(),
            custom_headers: String::new(),
            is_builtin: true,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HarnessConfig {
    #[serde(default = "default_provider_id")]
    provider: String,
    #[serde(default)]
    base_url: String,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    model: String,
    #[serde(default = "default_system_prompt")]
    system_prompt: String,
    #[serde(default = "default_max_steps")]
    max_steps: usize,
    #[serde(default = "default_temperature")]
    temperature: f32,
    #[serde(default = "default_workspace")]
    workspace: String,
    #[serde(default = "default_permission_mode")]
    permission_mode: String, // "ask" | "auto" | "readonly"
    #[serde(default)]
    active_provider_id: String,
    #[serde(default)]
    providers: Vec<ProviderProfile>,
}

fn default_provider_id() -> String {
    "ollama".to_string()
}

fn default_permission_mode() -> String {
    "ask".to_string()
}

fn default_max_steps() -> usize {
    8
}

fn default_temperature() -> f32 {
    0.2
}

fn default_system_prompt() -> String {
    "Ты — быстрый и точный локальный ИИ-агент Rust Harness на Windows. Используй доступные инструменты (list_dir, read_file, write_file, edit_file, search_text, run_command, browser_search, browser_fetch, browser_open) для решения задач и отвечай кратко на русском языке.".to_string()
}

fn default_workspace() -> String {
    if Path::new("C:\\rust-harness").is_dir() {
        "C:\\rust-harness".to_string()
    } else {
        std::env::current_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| "C:\\".to_string())
    }
}

impl Default for HarnessConfig {
    fn default() -> Self {
        let mut cfg = Self {
            provider: "ollama".to_string(),
            base_url: "http://localhost:11434/v1".to_string(),
            api_key: String::new(),
            model: "qwen2.5-coder:7b".to_string(),
            system_prompt: default_system_prompt(),
            max_steps: default_max_steps(),
            temperature: default_temperature(),
            workspace: default_workspace(),
            permission_mode: default_permission_mode(),
            active_provider_id: "ollama".to_string(),
            providers: builtin_providers(),
        };
        normalize_config(&mut cfg);
        cfg
    }
}

fn normalize_config(cfg: &mut HarnessConfig) {
    let was_empty = cfg.providers.is_empty();
    if was_empty {
        cfg.providers = builtin_providers();
        let legacy_url = cfg.base_url.trim().trim_end_matches('/').to_string();
        let legacy_model = cfg.model.trim().to_string();
        let legacy_key = cfg.api_key.trim().to_string();
        let legacy_id = cfg.provider.trim().to_string();

        if let Some(p) = cfg
            .providers
            .iter_mut()
            .find(|p| p.id == legacy_id || (!legacy_url.is_empty() && p.base_url.trim_end_matches('/') == legacy_url))
        {
            if !legacy_url.is_empty() {
                p.base_url = legacy_url;
            }
            if !legacy_model.is_empty() {
                p.model = legacy_model;
            }
            if !legacy_key.is_empty() {
                p.api_key = legacy_key;
            }
            cfg.active_provider_id = p.id.clone();
        } else if !legacy_url.is_empty() {
            let custom_id = "custom_migrated".to_string();
            let display_name = if legacy_id.is_empty() {
                "Custom Provider".to_string()
            } else {
                legacy_id
            };
            cfg.providers.push(ProviderProfile {
                id: custom_id.clone(),
                name: display_name,
                kind: "openai".to_string(),
                base_url: legacy_url,
                api_key: legacy_key,
                model: if legacy_model.is_empty() { "default".to_string() } else { legacy_model },
                custom_headers: String::new(),
                is_builtin: false,
            });
            cfg.active_provider_id = custom_id;
        } else {
            cfg.active_provider_id = "ollama".to_string();
        }
    }

    // Ensure every profile has valid defaults and sanitized URL / API key
    for p in cfg.providers.iter_mut() {
        p.id = p.id.trim().to_string();
        p.name = p.name.trim().to_string();
        if p.name.is_empty() {
            p.name = if p.id.is_empty() { "Custom".to_string() } else { p.id.clone() };
        }
        p.kind = match p.kind.trim().to_lowercase().as_str() {
            "ollama" => "ollama".to_string(),
            "anthropic" => "anthropic".to_string(),
            _ => "openai".to_string(),
        };
        p.base_url = sanitize_base_url(&p.base_url);
        p.api_key = sanitize_api_key(&p.api_key);
        p.model = strip_invisible(&p.model).trim().to_string();
    }

    if cfg.active_provider_id.is_empty() || !cfg.providers.iter().any(|p| p.id == cfg.active_provider_id) {
        if let Some(p) = cfg.providers.iter().find(|p| p.id == cfg.provider) {
            cfg.active_provider_id = p.id.clone();
        } else if let Some(first) = cfg.providers.first() {
            cfg.active_provider_id = first.id.clone();
        }
    }

    if let Some(active) = cfg.providers.iter().find(|p| p.id == cfg.active_provider_id) {
        cfg.provider = active.id.clone();
        cfg.base_url = active.base_url.clone();
        cfg.api_key = active.api_key.clone();
        cfg.model = active.model.clone();
    }

    if cfg.max_steps == 0 {
        cfg.max_steps = 8;
    }
    if cfg.workspace.trim().is_empty() {
        cfg.workspace = default_workspace();
    }
    cfg.permission_mode = normalize_permission_mode(&cfg.permission_mode);
}

fn normalize_permission_mode(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "auto" => "auto".to_string(),
        "readonly" | "read_only" | "read" => "readonly".to_string(),
        _ => "ask".to_string(),
    }
}

fn is_mutating_tool(name: &str) -> bool {
    matches!(name, "write_file" | "edit_file" | "run_command")
}

fn format_api_error_body(raw: &str) -> String {
    let low = raw.to_ascii_lowercase();
    let cleaned = if low.contains("<html") || low.contains("<!doctype") {
        tools::html_to_readable_text(raw, 240)
            .replace('\n', " · ")
    } else {
        raw.trim().chars().take(400).collect::<String>()
    };
    if cleaned.trim().is_empty() {
        "(пустой ответ от сервера)".to_string()
    } else {
        cleaned
    }
}

fn cap_tool_output_for_model(output: &str, max_chars: usize) -> String {
    if output.chars().count() <= max_chars {
        return output.to_string();
    }
    let truncated: String = output.chars().take(max_chars).collect();
    format!("{truncated}\n\n... (вывод обрезан для модели до {max_chars} символов; полный результат показан в UI)")
}

fn active_profile(cfg: &HarnessConfig) -> ProviderProfile {
    cfg.providers
        .iter()
        .find(|p| p.id == cfg.active_provider_id)
        .cloned()
        .or_else(|| cfg.providers.first().cloned())
        .unwrap_or_else(|| builtin_providers().remove(0))
}

fn strip_invisible(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\u{feff}' | '\u{200b}' | '\u{200c}' | '\u{200d}' => None,
            '\u{00a0}' => Some(' '),
            _ => Some(c),
        })
        .collect()
}

fn sanitize_api_key(raw: &str) -> String {
    let cleaned = strip_invisible(raw);
    let mut s = cleaned.trim();
    if s.len() >= 7 && s[..7].eq_ignore_ascii_case("bearer ") {
        s = s[7..].trim();
    }
    if s.is_empty() {
        return String::new();
    }
    let is_hdr_ascii = |c: char| ('!'..='~').contains(&c);
    // Prefer the first whitespace-separated token that is pure printable ASCII
    for tok in s.split_whitespace() {
        if !tok.is_empty() && tok.chars().all(is_hdr_ascii) {
            return tok.to_string();
        }
    }
    // Fallback: strip non-ASCII / control characters from the first token
    s.split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|&c| is_hdr_ascii(c))
        .collect()
}

fn sanitize_base_url(raw: &str) -> String {
    let cleaned = strip_invisible(raw);
    let compact: String = cleaned.chars().filter(|c| !c.is_whitespace()).collect();
    compact.trim_end_matches('/').to_string()
}

fn validate_base_url(url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Err("Не указан Base URL.".to_string());
    }
    let parsed = reqwest::Url::parse(url)
        .map_err(|e| format!("Некорректный Base URL «{url}»: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => Ok(()),
        other => Err(format!("Неподдерживаемый протокол URL «{other}://» — нужен http:// или https://.")),
    }
}

fn parse_custom_headers(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in strip_invisible(raw).lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if !key.is_empty() && !val.is_empty() {
                out.push((key.to_string(), val.to_string()));
            }
        }
    }
    out
}

fn apply_validated_headers(mut req: reqwest::RequestBuilder, raw: &str) -> Result<reqwest::RequestBuilder, String> {
    for (k, v) in parse_custom_headers(raw) {
        let name = HeaderName::from_bytes(k.as_bytes())
            .map_err(|_| format!("Недопустимое имя заголовка «{k}». Используйте только латинские буквы, цифры и дефис."))?;
        let val = HeaderValue::from_str(&v)
            .map_err(|_| format!("Недопустимое значение заголовка «{k}»: уберите кириллицу и управляющие символы."))?;
        req = req.header(name, val);
    }
    Ok(req)
}

fn apply_auth_header(
    mut req: reqwest::RequestBuilder,
    is_anthropic: bool,
    api_key: &str,
) -> Result<reqwest::RequestBuilder, String> {
    let key = sanitize_api_key(api_key);
    if key.is_empty() {
        return Ok(req);
    }
    if is_anthropic {
        let hv = HeaderValue::from_str(&key)
            .map_err(|_| "API-ключ содержит недопустимые символы для HTTP-заголовка.".to_string())?;
        req = req.header("x-api-key", hv);
    } else {
        let hv = HeaderValue::from_str(&format!("Bearer {key}"))
            .map_err(|_| "API-ключ содержит недопустимые символы для HTTP-заголовка.".to_string())?;
        req = req.header(AUTHORIZATION, hv);
    }
    Ok(req)
}

fn format_reqwest_error(err: &reqwest::Error) -> String {
    let raw = err.to_string();
    if err.is_builder() {
        format!("Ошибка формирования запроса (проверьте Base URL, API-ключ и заголовки): {raw}")
    } else if err.is_timeout() {
        "Превышено время ожидания ответа от сервера.".to_string()
    } else if err.is_connect() {
        if raw.contains("10061") || raw.contains("connection refused") {
            "Сервер недоступен (соединение отклонено).".to_string()
        } else {
            format!("Не удалось подключиться к серверу: {raw}")
        }
    } else {
        raw
    }
}

fn extract_model_ids(json_val: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(arr) = json_val.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                out.push(id.to_string());
            } else if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                out.push(name.to_string());
            }
        }
    }
    if out.is_empty() {
        if let Some(arr) = json_val.get("models").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                    out.push(name.to_string());
                } else if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                    out.push(id.to_string());
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(arr) = json_val.as_array() {
            for item in arr {
                if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                    out.push(id.to_string());
                } else if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                    out.push(name.to_string());
                } else if let Some(s) = item.as_str() {
                    out.push(s.to_string());
                }
            }
        }
    }
    out
}

fn build_models_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/v1")
        || trimmed.ends_with("/openai")
        || trimmed.ends_with("/v2")
        || trimmed.ends_with("/v3")
        || trimmed.ends_with("/v4")
    {
        format!("{trimmed}/models")
    } else {
        format!("{trimmed}/v1/models")
    }
}

fn build_anthropic_messages_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/messages") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{trimmed}/messages")
    } else {
        format!("{trimmed}/v1/messages")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChatTurnRequest {
    mode: String, // "agent" or "chat"
    workspace: String,
    messages: Vec<Value>,
}

#[derive(Debug, Clone, Serialize)]
struct HealthCheckResult {
    ok: bool,
    latency_ms: u128,
    message: String,
}

#[derive(Debug, Clone, Serialize)]
struct TokenEvent {
    text: String,
}

#[derive(Debug, Clone, Serialize)]
struct ToolStartEvent {
    id: String,
    name: String,
    args: Value,
}

#[derive(Debug, Clone, Serialize)]
struct ToolEndEvent {
    id: String,
    name: String,
    ok: bool,
    output: String,
    elapsed_ms: u128,
}

#[derive(Debug, Clone, Serialize)]
struct StatsEvent {
    tokens: usize,
    tps: f64,
    elapsed_ms: u128,
}

fn suite_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("RustSuite")
}

fn shared_theme_path() -> PathBuf {
    suite_dir().join("theme.json")
}

fn config_path() -> PathBuf {
    suite_dir().join("harness_config.json")
}

fn sessions_path() -> PathBuf {
    suite_dir().join("harness_sessions.json")
}

#[tauri::command]
fn get_shared_theme() -> Option<String> {
    let txt = fs::read_to_string(shared_theme_path()).ok()?;
    let val: Value = serde_json::from_str(txt.trim_start_matches('\u{feff}')).ok()?;
    val.get("theme")?.as_str().map(|s| s.to_string())
}

#[tauri::command]
fn set_shared_theme(theme: String) -> Result<(), String> {
    let p = shared_theme_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    fs::write(p, json!({ "theme": theme.trim() }).to_string()).map_err(|e| format!("{e}"))
}

#[tauri::command]
fn set_window_theme(window: tauri::Window, is_light: bool) -> Result<(), String> {
    let theme = if is_light {
        tauri::Theme::Light
    } else {
        tauri::Theme::Dark
    };
    window.set_theme(Some(theme)).map_err(|e| format!("{e}"))
}

#[tauri::command]
fn get_config() -> HarnessConfig {
    let Ok(txt) = fs::read_to_string(config_path()) else {
        return HarnessConfig::default();
    };
    let mut cfg: HarnessConfig =
        serde_json::from_str(txt.trim_start_matches('\u{feff}')).unwrap_or_default();
    normalize_config(&mut cfg);
    cfg
}

#[tauri::command]
fn save_config(mut cfg: HarnessConfig) -> Result<HarnessConfig, String> {
    normalize_config(&mut cfg);
    let p = config_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    let body = serde_json::to_string_pretty(&cfg).map_err(|e| format!("{e}"))?;
    fs::write(p, body).map_err(|e| format!("{e}"))?;
    Ok(cfg)
}

#[tauri::command]
fn load_sessions() -> Value {
    let Ok(txt) = fs::read_to_string(sessions_path()) else {
        return json!([]);
    };
    serde_json::from_str(txt.trim_start_matches('\u{feff}')).unwrap_or_else(|_| json!([]))
}

#[tauri::command]
fn save_sessions(sessions: Value) -> Result<(), String> {
    let p = sessions_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    let body = serde_json::to_string(&sessions).map_err(|e| format!("{e}"))?;
    fs::write(p, body).map_err(|e| format!("{e}"))
}

#[tauri::command]
fn launch_suite_app(app: String) -> Result<(), String> {
    let exe = match app.as_str() {
        "explorer" => "C:\\rust-explorer\\src-tauri\\target\\release\\rust-explorer.exe",
        "taskmgr" => "C:\\task-manager\\src-tauri\\target\\release\\task-manager.exe",
        "taskbar" => "C:\\rust-taskbar\\src-tauri\\target\\release\\rust-taskbar.exe",
        _ => return Err(format!("Неизвестное приложение: {app}")),
    };
    if !Path::new(exe).exists() {
        return Err(format!("Файл не найден: {exe}"));
    }
    std::process::Command::new(exe)
        .spawn()
        .map_err(|e| format!("Не удалось запустить {exe}: {e}"))?;
    Ok(())
}

#[tauri::command]
fn list_workspace_dir(dir: String) -> Result<Vec<tools::DirNode>, String> {
    tools::list_dir_nodes(&dir)
}

#[tauri::command]
fn read_workspace_file(path: String) -> Result<String, String> {
    let res = tools::tool_read_file("", &path, Some(1), Some(400));
    if res.ok { Ok(res.output) } else { Err(res.output) }
}

#[tauri::command]
async fn run_terminal_command(workspace: String, command: String) -> tools::WorkspaceToolResult {
    tools::tool_run_command(&workspace, &command).await
}

#[tauri::command]
async fn execute_slash(
    state: tauri::State<'_, HarnessState>,
    workspace: String,
    input: String,
) -> Result<(String, tools::WorkspaceToolResult), String> {
    Ok(tools::execute_slash_command(&state.http, &workspace, &input).await)
}

#[tauri::command]
async fn pick_workspace_folder(initial_dir: Option<String>) -> Result<Option<String>, String> {
    let mut dlg = rfd::AsyncFileDialog::new().set_title("Выберите рабочую папку");
    if let Some(ref dir) = initial_dir {
        let p = Path::new(dir.trim());
        if p.is_dir() {
            dlg = dlg.set_directory(p);
        }
    }
    let picked = dlg.pick_folder().await;
    Ok(picked.map(|h| h.path().to_string_lossy().to_string()))
}

#[tauri::command]
async fn respond_tool_approval(
    state: tauri::State<'_, HarnessState>,
    approval_id: String,
    allow: bool,
    allow_session: bool,
) -> Result<(), String> {
    let mut map = state.pending_approvals.lock().await;
    if let Some(tx) = map.remove(&approval_id) {
        let _ = tx.send(ApprovalDecision { allow, allow_session });
    }
    Ok(())
}

#[tauri::command]
fn reset_session_approvals(state: tauri::State<'_, HarnessState>) {
    state.session_auto_allow.store(false, Ordering::SeqCst);
}

#[tauri::command]
async fn browser_fetch_page(
    state: tauri::State<'_, HarnessState>,
    url: String,
) -> Result<tools::BrowserPageSnapshot, String> {
    tools::tool_browser_fetch(&state.http, &url).await
}

#[tauri::command]
async fn browser_search_web(
    state: tauri::State<'_, HarnessState>,
    query: String,
) -> Result<tools::WorkspaceToolResult, String> {
    Ok(tools::tool_browser_search(&state.http, &query).await)
}

#[tauri::command]
async fn open_native_browser_window(app: AppHandle, url: String) -> Result<(), String> {
    let trimmed = url.trim();
    let full = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with("localhost") || trimmed.starts_with("127.0.0.1") {
        format!("http://{trimmed}")
    } else if trimmed.contains('.') && !trimmed.contains(' ') {
        format!("https://{trimmed}")
    } else {
        format!("https://duckduckgo.com/?q={}", tools::url_encode_component(trimmed))
    };
    let parsed = reqwest::Url::parse(&full).map_err(|e| format!("Некорректный URL «{full}»: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Поддерживаются только http:// и https:// ссылки.".to_string());
    }

    if let Some(existing) = app.get_webview_window("harness-browser") {
        let _ = existing.close();
        tokio::time::sleep(Duration::from_millis(120)).await;
    }

    let win = tauri::WebviewWindowBuilder::new(
        &app,
        "harness-browser",
        tauri::WebviewUrl::External(parsed),
    )
    .title("Rust Harness — Браузер")
    .inner_size(1200.0, 800.0)
    .min_inner_size(640.0, 480.0)
    .center()
    .decorations(true)
    .build()
    .map_err(|e| format!("Не удалось открыть окно браузера: {e}"))?;
    let _ = win.set_focus();
    Ok(())
}

#[tauri::command]
async fn detect_ollama_models(
    state: tauri::State<'_, HarnessState>,
    base_url: String,
    api_key: Option<String>,
    kind: Option<String>,
    custom_headers: Option<String>,
) -> Result<Vec<String>, String> {
    let trimmed = sanitize_base_url(&base_url);
    validate_base_url(&trimmed)?;
    let prov_kind = kind.unwrap_or_default().to_lowercase();
    let is_anthropic = prov_kind == "anthropic";
    let key = api_key.unwrap_or_default();
    let hdrs = custom_headers.unwrap_or_default();
    let mut models = Vec::new();
    let mut last_err: Option<String> = None;

    // Try /models (works for OpenAI-compatible, Ollama v1, and Anthropic v1)
    let models_url = build_models_url(&trimmed);
    let mut req = state.http.get(&models_url).timeout(Duration::from_secs(6));
    req = apply_auth_header(req, is_anthropic, &key)?;
    if is_anthropic {
        req = req.header("anthropic-version", "2023-06-01");
    }
    req = apply_validated_headers(req, &hdrs)?;

    match req.send().await {
        Ok(resp) => {
            let status = resp.status();
            if status.is_success() {
                match resp.json::<Value>().await {
                    Ok(json_val) => models.extend(extract_model_ids(&json_val)),
                    Err(e) => last_err = Some(format!("Некорректный JSON от /models: {e}")),
                }
            } else {
                let code = status.as_u16();
                last_err = Some(match code {
                    401 | 403 => format!("HTTP {code} — неверный API-ключ или нет доступа."),
                    404 => "HTTP 404 — эндпоинт /models не поддерживается; введите имя модели вручную.".to_string(),
                    _ => format!("HTTP {code} при запросе {models_url}"),
                });
            }
        }
        Err(e) => {
            last_err = Some(format_reqwest_error(&e));
        }
    }

    // Fallback to native Ollama /api/tags
    if models.is_empty() && !is_anthropic {
        let root = trimmed.strip_suffix("/v1").unwrap_or(&trimmed);
        let tags_url = format!("{root}/api/tags");
        let mut req = state.http.get(&tags_url).timeout(Duration::from_secs(4));
        req = apply_validated_headers(req, &hdrs)?;
        if let Ok(resp) = req.send().await {
            if resp.status().is_success() {
                if let Ok(json_val) = resp.json::<Value>().await {
                    models.extend(extract_model_ids(&json_val));
                }
            }
        }
    }

    if models.is_empty() {
        Err(last_err.unwrap_or_else(|| "Сервер вернул пустой список моделей — введите имя модели вручную.".to_string()))
    } else {
        models.sort();
        models.dedup();
        Ok(models)
    }
}

#[tauri::command]
async fn check_provider_health(
    state: tauri::State<'_, HarnessState>,
    kind: Option<String>,
    base_url: String,
    api_key: Option<String>,
    custom_headers: Option<String>,
) -> Result<HealthCheckResult, String> {
    let trimmed = sanitize_base_url(&base_url);
    if let Err(msg) = validate_base_url(&trimmed) {
        return Ok(HealthCheckResult {
            ok: false,
            latency_ms: 0,
            message: msg,
        });
    }
    let prov_kind = kind.unwrap_or_else(|| "openai".to_string()).to_lowercase();
    let is_anthropic = prov_kind == "anthropic";
    let key = api_key.unwrap_or_default();
    let hdrs = custom_headers.unwrap_or_default();
    let started = Instant::now();

    let models_url = build_models_url(&trimmed);
    let mut req = state.http.get(&models_url).timeout(Duration::from_secs(if is_anthropic { 4 } else { 3 }));
    req = match apply_auth_header(req, is_anthropic, &key) {
        Ok(r) => r,
        Err(msg) => {
            return Ok(HealthCheckResult {
                ok: false,
                latency_ms: started.elapsed().as_millis(),
                message: msg,
            });
        }
    };
    if is_anthropic {
        req = req.header("anthropic-version", "2023-06-01");
    }
    req = match apply_validated_headers(req, &hdrs) {
        Ok(r) => r,
        Err(msg) => {
            return Ok(HealthCheckResult {
                ok: false,
                latency_ms: started.elapsed().as_millis(),
                message: msg,
            });
        }
    };

    let mut first_status: Option<u16> = None;
    let mut first_err: Option<String> = None;
    match req.send().await {
        Ok(resp) => {
            let ms = started.elapsed().as_millis().max(1);
            let code = resp.status().as_u16();
            if resp.status().is_success() {
                return Ok(HealthCheckResult {
                    ok: true,
                    latency_ms: ms,
                    message: format!("Подключено ({code})"),
                });
            }
            if is_anthropic {
                return Ok(HealthCheckResult {
                    ok: false,
                    latency_ms: ms,
                    message: format!("HTTP {code} — проверьте API-ключ / URL"),
                });
            }
            first_status = Some(code);
        }
        Err(e) => {
            if is_anthropic {
                return Ok(HealthCheckResult {
                    ok: false,
                    latency_ms: started.elapsed().as_millis().max(1),
                    message: format_reqwest_error(&e),
                });
            }
            first_err = Some(format_reqwest_error(&e));
        }
    }

    if prov_kind == "ollama" || first_status == Some(404) {
        let root = trimmed.strip_suffix("/v1").unwrap_or(&trimmed);
        let tags_url = format!("{root}/api/tags");
        let mut req = state.http.get(&tags_url).timeout(Duration::from_secs(2));
        if let Ok(r) = apply_validated_headers(req, &hdrs) {
            req = r;
            if let Ok(resp) = req.send().await {
                let ms = started.elapsed().as_millis().max(1);
                let code = resp.status().as_u16();
                if resp.status().is_success() {
                    return Ok(HealthCheckResult {
                        ok: true,
                        latency_ms: ms,
                        message: format!("Ollama OK ({code})"),
                    });
                }
            }
        }
    }

    let ms = started.elapsed().as_millis().max(1);
    let message = if let Some(code) = first_status {
        match code {
            401 | 403 => format!("HTTP {code} — проверьте API-ключ"),
            _ => format!("HTTP {code} — проверьте ключ или Base URL"),
        }
    } else if let Some(e) = first_err {
        e
    } else {
        "Офлайн".to_string()
    };
    Ok(HealthCheckResult {
        ok: false,
        latency_ms: ms,
        message,
    })
}

#[tauri::command]
async fn cancel_agent(state: tauri::State<'_, HarnessState>) -> Result<(), String> {
    state.cancel_flag.store(true, Ordering::SeqCst);
    let mut map = state.pending_approvals.lock().await;
    for (_, tx) in map.drain() {
        let _ = tx.send(ApprovalDecision {
            allow: false,
            allow_session: false,
        });
    }
    Ok(())
}

async fn execute_agent_tool(
    app: &AppHandle,
    state: &HarnessState,
    cfg: &HarnessConfig,
    workspace: &str,
    id: &str,
    name: &str,
    args_val: &Value,
) -> tools::WorkspaceToolResult {
    if is_mutating_tool(name) {
        if cfg.permission_mode == "readonly" {
            let _ = app.emit(
                "harness-tool-start",
                ToolStartEvent {
                    id: id.to_string(),
                    name: name.to_string(),
                    args: args_val.clone(),
                },
            );
            let res = tools::WorkspaceToolResult {
                ok: false,
                output: "Заблокировано режимом «Только чтение». Переключите разрешения на «Спрашивать» или «Авто» в нижней панели.".to_string(),
                elapsed_ms: 0,
            };
            let _ = app.emit(
                "harness-tool-end",
                ToolEndEvent {
                    id: id.to_string(),
                    name: name.to_string(),
                    ok: false,
                    output: res.output.clone(),
                    elapsed_ms: 0,
                },
            );
            return res;
        }

        if cfg.permission_mode == "ask" && !state.session_auto_allow.load(Ordering::SeqCst) {
            let approval_id = format!("apr_{id}_{}", Instant::now().elapsed().as_nanos());
            let (tx, rx) = oneshot::channel::<ApprovalDecision>();
            {
                let mut map = state.pending_approvals.lock().await;
                map.insert(approval_id.clone(), tx);
            }
            let _ = app.emit(
                "harness-approval-request",
                json!({
                    "approval_id": approval_id,
                    "tool_id": id,
                    "name": name,
                    "args": args_val,
                }),
            );

            let decision = match rx.await {
                Ok(d) => d,
                Err(_) => ApprovalDecision {
                    allow: false,
                    allow_session: false,
                },
            };
            if decision.allow_session {
                state.session_auto_allow.store(true, Ordering::SeqCst);
            }
            if !decision.allow {
                let _ = app.emit(
                    "harness-tool-start",
                    ToolStartEvent {
                        id: id.to_string(),
                        name: name.to_string(),
                        args: args_val.clone(),
                    },
                );
                let res = tools::WorkspaceToolResult {
                    ok: false,
                    output: "Отклонено пользователем.".to_string(),
                    elapsed_ms: 0,
                };
                let _ = app.emit(
                    "harness-tool-end",
                    ToolEndEvent {
                        id: id.to_string(),
                        name: name.to_string(),
                        ok: false,
                        output: res.output.clone(),
                        elapsed_ms: 0,
                    },
                );
                return res;
            }
        }
    }

    let _ = app.emit(
        "harness-tool-start",
        ToolStartEvent {
            id: id.to_string(),
            name: name.to_string(),
            args: args_val.clone(),
        },
    );
    let res = tools::dispatch_tool(&state.http, workspace, name, args_val).await;

    if res.ok {
        match name {
            "browser_fetch" | "browser_open" => {
                if let Some(u) = args_val.get("url").and_then(|v| v.as_str()) {
                    let _ = app.emit(
                        "harness-browser-navigate",
                        json!({ "url": u, "output": res.output }),
                    );
                }
            }
            "browser_search" => {
                if let Some(q) = args_val.get("query").and_then(|v| v.as_str()) {
                    let _ = app.emit(
                        "harness-browser-search",
                        json!({ "query": q, "output": res.output }),
                    );
                }
            }
            _ => {}
        }
    }

    let _ = app.emit(
        "harness-tool-end",
        ToolEndEvent {
            id: id.to_string(),
            name: name.to_string(),
            ok: res.ok,
            output: res.output.clone(),
            elapsed_ms: res.elapsed_ms,
        },
    );
    res
}

fn parse_sse_data_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with("data:") {
        return None;
    }
    let payload = trimmed.strip_prefix("data:")?.trim();
    if payload.is_empty() {
        None
    } else {
        Some(payload.to_string())
    }
}

#[derive(Debug, Default, PartialEq)]
struct ParsedSseChunk {
    text: String,
    tool_deltas: Vec<(usize, Option<String>, Option<String>, Option<String>)>,
}

fn parse_openai_sse_payload(payload_str: &str) -> Option<ParsedSseChunk> {
    let val = serde_json::from_str::<Value>(payload_str).ok()?;
    let delta = val.pointer("/choices/0/delta")?;
    let mut out = ParsedSseChunk::default();
    if let Some(txt) = delta.get("content").and_then(|v| v.as_str()) {
        out.text.push_str(txt);
    }
    if let Some(tcs) = delta.get("tool_calls").and_then(|v| v.as_array()) {
        for tc in tcs {
            let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let id = tc.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let name = tc.pointer("/function/name").and_then(|v| v.as_str()).map(|s| s.to_string());
            let args = tc.pointer("/function/arguments").and_then(|v| v.as_str()).map(|s| s.to_string());
            out.tool_deltas.push((idx, id, name, args));
        }
    }
    Some(out)
}

fn parse_anthropic_sse_payload(payload_str: &str) -> Option<ParsedSseChunk> {
    let val = serde_json::from_str::<Value>(payload_str).ok()?;
    let evt_type = val.get("type").and_then(|v| v.as_str())?;
    let mut out = ParsedSseChunk::default();
    match evt_type {
        "content_block_start" => {
            if let Some(cb) = val.get("content_block") {
                if cb.get("type").and_then(|v| v.as_str()) == Some("tool_use") {
                    let idx = val.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let id = cb.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
                    let name = cb.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
                    out.tool_deltas.push((idx, id, name, None));
                }
            }
        }
        "content_block_delta" => {
            if let Some(delta) = val.get("delta") {
                match delta.get("type").and_then(|v| v.as_str()) {
                    Some("text_delta") => {
                        if let Some(txt) = delta.get("text").and_then(|v| v.as_str()) {
                            out.text.push_str(txt);
                        }
                    }
                    Some("input_json_delta") => {
                        let idx = val.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        if let Some(part) = delta.get("partial_json").and_then(|v| v.as_str()) {
                            out.tool_deltas.push((idx, None, None, Some(part.to_string())));
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    Some(out)
}

fn openai_tools_to_anthropic(openai_tools: Value) -> Value {
    let Some(arr) = openai_tools.as_array() else {
        return json!([]);
    };
    let converted: Vec<Value> = arr
        .iter()
        .filter_map(|t| {
            let f = t.get("function")?;
            Some(json!({
                "name": f.get("name")?,
                "description": f.get("description").cloned().unwrap_or(json!("")),
                "input_schema": f.get("parameters").cloned().unwrap_or(json!({"type": "object", "properties": {}})),
            }))
        })
        .collect();
    Value::Array(converted)
}

#[derive(Default)]
struct ToolCallAccum {
    id: String,
    name: String,
    arguments: String,
}

#[tauri::command]
async fn run_agent_turn(
    app: AppHandle,
    state: tauri::State<'_, HarnessState>,
    req: ChatTurnRequest,
) -> Result<(), String> {
    state.cancel_flag.store(false, Ordering::SeqCst);
    let cancel = state.cancel_flag.clone();
    let cfg = get_config();
    let prof = active_profile(&cfg);
    let is_anthropic = prof.kind == "anthropic";

    let url = if is_anthropic {
        build_anthropic_messages_url(&prof.base_url)
    } else {
        let base = prof.base_url.trim().trim_end_matches('/');
        format!("{base}/chat/completions")
    };

    let sys_text = if !cfg.system_prompt.trim().is_empty() {
        format!(
            "{}\nТекущая рабочая папка: {}",
            cfg.system_prompt.trim(),
            req.workspace
        )
    } else {
        String::new()
    };

    let mut conv: Vec<Value> = Vec::with_capacity(req.messages.len() + 4);
    if !is_anthropic && !sys_text.is_empty() {
        conv.push(json!({ "role": "system", "content": sys_text }));
    }
    conv.extend(req.messages.into_iter().filter(|m| {
        if is_anthropic {
            m.get("role").and_then(|v| v.as_str()) != Some("system")
        } else {
            true
        }
    }));

    let max_steps = if req.mode == "agent" { cfg.max_steps.clamp(1, 16) } else { 1 };
    let started = Instant::now();
    let mut total_tokens = 0usize;

    for _step in 0..max_steps {
        if cancel.load(Ordering::SeqCst) {
            let _ = app.emit("harness-done", json!({ "cancelled": true }));
            return Ok(());
        }

        let mut payload = if is_anthropic {
            let mut body = json!({
                "model": prof.model,
                "max_tokens": 4096,
                "messages": conv,
                "stream": true,
                "temperature": cfg.temperature,
            });
            if !sys_text.is_empty() {
                body["system"] = json!(sys_text);
            }
            if req.mode == "agent" {
                body["tools"] = openai_tools_to_anthropic(tools::tool_definitions_json());
            }
            body
        } else {
            let mut body = json!({
                "model": prof.model,
                "messages": conv,
                "stream": true,
                "temperature": cfg.temperature,
            });
            if req.mode == "agent" {
                body["tools"] = tools::tool_definitions_json();
            }
            body
        };

        // Ensure JSON object is valid even if tool list empty
        if req.mode != "agent" {
            if let Some(obj) = payload.as_object_mut() {
                obj.remove("tools");
            }
        }

        let clean_base = sanitize_base_url(&prof.base_url);
        if let Err(msg) = validate_base_url(&clean_base) {
            let _ = app.emit("harness-error", json!({ "message": msg }));
            return Ok(());
        }

        let retry_delays_ms = [900u64, 1800u64];
        let mut resp_opt = None;
        for attempt in 0..=retry_delays_ms.len() {
            if cancel.load(Ordering::SeqCst) {
                let _ = app.emit("harness-done", json!({ "cancelled": true }));
                return Ok(());
            }

            let mut http_req = state.http.post(&url).json(&payload);
            http_req = match apply_auth_header(http_req, is_anthropic, &prof.api_key) {
                Ok(r) => r,
                Err(msg) => {
                    let _ = app.emit("harness-error", json!({ "message": msg }));
                    return Ok(());
                }
            };
            if is_anthropic {
                http_req = http_req.header("anthropic-version", "2023-06-01");
            }
            http_req = match apply_validated_headers(http_req, &prof.custom_headers) {
                Ok(r) => r,
                Err(msg) => {
                    let _ = app.emit("harness-error", json!({ "message": msg }));
                    return Ok(());
                }
            };

            let resp = match http_req.send().await {
                Ok(r) => r,
                Err(e) => {
                    if attempt < retry_delays_ms.len() && (e.is_timeout() || e.is_connect()) {
                        tokio::time::sleep(Duration::from_millis(retry_delays_ms[attempt])).await;
                        continue;
                    }
                    let detail = format_reqwest_error(&e);
                    let msg = format!(
                        "Не удалось подключиться к {url} ({detail}).\nПодсказка: проверьте провайдера «{}» в настройках или используйте локальные команды: /sys, /ls, /tree, /web, /browse, /run.",
                        prof.name
                    );
                    let _ = app.emit("harness-error", json!({ "message": msg }));
                    return Ok(());
                }
            };

            if resp.status().is_success() {
                resp_opt = Some(resp);
                break;
            }

            let status = resp.status();
            let code = status.as_u16();
            let err_txt = resp.text().await.unwrap_or_default();
            let is_transient = matches!(code, 429 | 500 | 502 | 503 | 504);
            if is_transient && attempt < retry_delays_ms.len() {
                tokio::time::sleep(Duration::from_millis(retry_delays_ms[attempt])).await;
                continue;
            }
            let cleaned_err = format_api_error_body(&err_txt);
            let hint = if code == 500 || code == 502 || code == 503 {
                "\nПодсказка: прокси вернул временную ошибку сервера (возможно, контекст стал слишком большим — попробуйте новый чат или повтор запроса)."
            } else {
                ""
            };
            let msg = format!("Ошибка API ({status}): {cleaned_err}{hint}");
            let _ = app.emit("harness-error", json!({ "message": msg }));
            return Ok(());
        }

        let Some(resp) = resp_opt else {
            let _ = app.emit("harness-error", json!({ "message": "Не удалось получить ответ от API после повторных попыток." }));
            return Ok(());
        };

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_lowercase();

        let mut step_text = String::new();
        let mut tc_map: BTreeMap<usize, ToolCallAccum> = BTreeMap::new();

        if content_type.contains("application/json") && !content_type.contains("event-stream") {
            let body: Value = resp.json().await.map_err(|e| format!("{e}"))?;
            if is_anthropic {
                if let Some(arr) = body.get("content").and_then(|v| v.as_array()) {
                    for (idx, block) in arr.iter().enumerate() {
                        match block.get("type").and_then(|v| v.as_str()) {
                            Some("text") => {
                                if let Some(txt) = block.get("text").and_then(|v| v.as_str()) {
                                    step_text.push_str(txt);
                                    total_tokens += txt.split_whitespace().count().max(1);
                                    let _ = app.emit("harness-token", TokenEvent { text: txt.to_string() });
                                }
                            }
                            Some("tool_use") => {
                                tc_map.insert(
                                    idx,
                                    ToolCallAccum {
                                        id: block.get("id").and_then(|v| v.as_str()).unwrap_or("tool_0").to_string(),
                                        name: block.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                        arguments: block.get("input").map(|v| v.to_string()).unwrap_or_else(|| "{}".to_string()),
                                    },
                                );
                            }
                            _ => {}
                        }
                    }
                }
            } else if let Some(msg_obj) = body.pointer("/choices/0/message") {
                if let Some(txt) = msg_obj.get("content").and_then(|v| v.as_str()) {
                    step_text.push_str(txt);
                    total_tokens += txt.split_whitespace().count().max(1);
                    let _ = app.emit("harness-token", TokenEvent { text: txt.to_string() });
                }
                if let Some(tcs) = msg_obj.get("tool_calls").and_then(|v| v.as_array()) {
                    for (idx, tc) in tcs.iter().enumerate() {
                        tc_map.insert(
                            idx,
                            ToolCallAccum {
                                id: tc.get("id").and_then(|v| v.as_str()).unwrap_or("call_0").to_string(),
                                name: tc.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                arguments: tc.pointer("/function/arguments").and_then(|v| v.as_str()).unwrap_or("{}").to_string(),
                            },
                        );
                    }
                }
            }
        } else {
            let mut stream = resp.bytes_stream();
            let mut buf = String::new();
            let mut last_stat = Instant::now();

            while let Some(chunk_res) = stream.next().await {
                if cancel.load(Ordering::SeqCst) {
                    let _ = app.emit("harness-done", json!({ "cancelled": true }));
                    return Ok(());
                }
                let chunk = match chunk_res {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = app.emit("harness-error", json!({ "message": format!("Ошибка потока: {e}") }));
                        return Ok(());
                    }
                };
                buf.push_str(&String::from_utf8_lossy(&chunk));

                while let Some(nl_pos) = buf.find('\n') {
                    let line = buf[..nl_pos].to_string();
                    buf.drain(..=nl_pos);

                    let Some(payload_str) = parse_sse_data_line(&line) else { continue; };
                    if payload_str == "[DONE]" {
                        break;
                    }
                    let parsed = if is_anthropic {
                        parse_anthropic_sse_payload(&payload_str)
                    } else {
                        parse_openai_sse_payload(&payload_str)
                    };
                    if let Some(chunk_data) = parsed {
                        if !chunk_data.text.is_empty() {
                            step_text.push_str(&chunk_data.text);
                            total_tokens += 1;
                            let _ = app.emit("harness-token", TokenEvent { text: chunk_data.text });
                        }
                        for (idx, id, name, args) in chunk_data.tool_deltas {
                            let slot = tc_map.entry(idx).or_default();
                            if let Some(id_val) = id {
                                slot.id = id_val;
                            }
                            if let Some(n_val) = name {
                                slot.name.push_str(&n_val);
                            }
                            if let Some(a_val) = args {
                                slot.arguments.push_str(&a_val);
                            }
                        }
                    }

                    if last_stat.elapsed() >= Duration::from_millis(120) {
                        let elapsed = started.elapsed().as_millis().max(1);
                        let tps = (total_tokens as f64) / (elapsed as f64 / 1000.0);
                        let _ = app.emit("harness-stats", StatsEvent { tokens: total_tokens, tps, elapsed_ms: elapsed });
                        last_stat = Instant::now();
                    }
                }
            }
        }

        let elapsed = started.elapsed().as_millis().max(1);
        let tps = (total_tokens as f64) / (elapsed as f64 / 1000.0);
        let _ = app.emit("harness-stats", StatsEvent { tokens: total_tokens, tps, elapsed_ms: elapsed });

        if tc_map.is_empty() || req.mode != "agent" {
            let _ = app.emit("harness-done", json!({ "cancelled": false }));
            return Ok(());
        }

        if is_anthropic {
            let mut assistant_blocks = Vec::new();
            if !step_text.is_empty() {
                assistant_blocks.push(json!({ "type": "text", "text": step_text }));
            }
            for (idx, tc) in tc_map.iter() {
                let id = if tc.id.is_empty() { format!("toolu_{idx}") } else { tc.id.clone() };
                let input_val: Value = serde_json::from_str(&tc.arguments).unwrap_or_else(|_| json!({}));
                assistant_blocks.push(json!({
                    "type": "tool_use",
                    "id": id,
                    "name": tc.name,
                    "input": input_val,
                }));
            }
            conv.push(json!({ "role": "assistant", "content": assistant_blocks }));

            let mut result_blocks = Vec::new();
            for (idx, tc) in tc_map {
                let id = if tc.id.is_empty() { format!("toolu_{idx}") } else { tc.id };
                let args_val: Value = serde_json::from_str(&tc.arguments).unwrap_or_else(|_| json!({}));
                let res = execute_agent_tool(&app, &state, &cfg, &req.workspace, &id, &tc.name, &args_val).await;
                result_blocks.push(json!({
                    "type": "tool_result",
                    "tool_use_id": id,
                    "content": cap_tool_output_for_model(&res.output, 16_000),
                }));
            }
            conv.push(json!({ "role": "user", "content": result_blocks }));
        } else {
            let mut assistant_calls = Vec::new();
            for (idx, tc) in tc_map.iter() {
                let id = if tc.id.is_empty() { format!("call_{idx}") } else { tc.id.clone() };
                let args_str = if tc.arguments.trim().is_empty() { "{}" } else { tc.arguments.as_str() };
                assistant_calls.push(json!({
                    "id": id,
                    "type": "function",
                    "function": { "name": tc.name, "arguments": args_str }
                }));
            }
            // Send empty string (not JSON null) for better compatibility with OpenAI->Claude proxies
            conv.push(json!({
                "role": "assistant",
                "content": step_text,
                "tool_calls": assistant_calls
            }));

            for (idx, tc) in tc_map {
                let id = if tc.id.is_empty() { format!("call_{idx}") } else { tc.id };
                let args_val: Value = serde_json::from_str(&tc.arguments).unwrap_or_else(|_| json!({}));
                let res = execute_agent_tool(&app, &state, &cfg, &req.workspace, &id, &tc.name, &args_val).await;
                conv.push(json!({
                    "role": "tool",
                    "tool_call_id": id,
                    "content": cap_tool_output_for_model(&res.output, 16_000)
                }));
            }
        }
    }

    let _ = app.emit("harness-done", json!({ "cancelled": false }));
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .manage(HarnessState::new())
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_theme(Some(tauri::Theme::Dark));
                let _ = win.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_shared_theme,
            set_shared_theme,
            set_window_theme,
            get_config,
            save_config,
            load_sessions,
            save_sessions,
            launch_suite_app,
            list_workspace_dir,
            read_workspace_file,
            run_terminal_command,
            execute_slash,
            pick_workspace_folder,
            respond_tool_approval,
            reset_session_approvals,
            browser_fetch_page,
            browser_search_web,
            open_native_browser_window,
            detect_ollama_models,
            check_provider_health,
            cancel_agent,
            run_agent_turn
        ])
        .run(tauri::generate_context!())
        .expect("error while running rust-harness");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_and_sse_parser_work() {
        let tmp = std::env::temp_dir().join("rh_unit_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let ws = tmp.to_string_lossy().to_string();

        let wr = tools::tool_write_file(&ws, "hello.rs", "fn main() {\n    println!(\"hi\");\n}\n");
        assert!(wr.ok);
        let ed = tools::tool_edit_file(&ws, "hello.rs", "hi", "rust harness");
        assert!(ed.ok);
        let rd = tools::tool_read_file(&ws, "hello.rs", Some(1), Some(10));
        assert!(rd.ok && rd.output.contains("rust harness"));
        let ls = tools::tool_list_dir(&ws, ".");
        assert!(ls.ok && ls.output.contains("hello.rs"));
        let gr = tools::tool_search_text(&ws, "harness", ".");
        assert!(gr.ok && gr.output.contains("hello.rs:2:"));
        let http = reqwest::Client::new();
        let (_name, help) = tauri::async_runtime::block_on(tools::execute_slash_command(&http, &ws, "/help"));
        assert!(help.ok && help.output.contains("/ls") && help.output.contains("/web") && help.output.contains("/browse"));

        assert_eq!(parse_sse_data_line("data: {\"x\":1}"), Some("{\"x\":1}".to_string()));
        assert_eq!(parse_sse_data_line(": keepalive"), None);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn custom_provider_persistence_and_migration() {
        // Legacy config without providers field migrates seamlessly
        let legacy_json = r#"{
            "provider": "myproxy",
            "base_url": "https://my-proxy.local/v1/",
            "api_key": "sk-test",
            "model": "custom-coder-32b",
            "system_prompt": "hi",
            "max_steps": 6,
            "temperature": 0.4,
            "workspace": "C:\\rust-harness"
        }"#;
        let mut cfg: HarnessConfig = serde_json::from_str(legacy_json).unwrap();
        normalize_config(&mut cfg);
        assert!(cfg.providers.len() >= 9);
        assert_eq!(cfg.active_provider_id, "custom_migrated");
        assert_eq!(cfg.base_url, "https://my-proxy.local/v1");
        assert_eq!(cfg.model, "custom-coder-32b");
        assert_eq!(active_profile(&cfg).api_key, "sk-test");
        assert!(!active_profile(&cfg).is_builtin);

        // Round-trip serialization preserves custom providers & headers
        cfg.providers.push(ProviderProfile {
            id: "custom_123".to_string(),
            name: "My vLLM".to_string(),
            kind: "openai".to_string(),
            base_url: "http://127.0.0.1:8000/v1".to_string(),
            api_key: "tok".to_string(),
            model: "qwen3-coder".to_string(),
            custom_headers: "X-Team: core\nHTTP-Referer: https://local".to_string(),
            is_builtin: false,
        });
        cfg.active_provider_id = "custom_123".to_string();
        normalize_config(&mut cfg);
        let ser = serde_json::to_string(&cfg).unwrap();
        let mut de: HarnessConfig = serde_json::from_str(&ser).unwrap();
        normalize_config(&mut de);
        assert_eq!(de.provider, "custom_123");
        assert_eq!(active_profile(&de).name, "My vLLM");
        assert!(active_profile(&de).custom_headers.contains("X-Team: core"));
    }

    #[test]
    fn parse_custom_headers_works() {
        let parsed = parse_custom_headers(
            "\n# comment\nX-Custom: value:with:colon\nAuthorization-Extra:  abc123  \nBadLineWithoutColon\n",
        );
        assert_eq!(
            parsed,
            vec![
                ("X-Custom".to_string(), "value:with:colon".to_string()),
                ("Authorization-Extra".to_string(), "abc123".to_string()),
            ]
        );
        assert_eq!(build_models_url("https://api.deepseek.com/v1"), "https://api.deepseek.com/v1/models");
        assert_eq!(build_models_url("https://generativelanguage.googleapis.com/v1beta/openai"), "https://generativelanguage.googleapis.com/v1beta/openai/models");
        assert_eq!(build_models_url("http://localhost:11434"), "http://localhost:11434/v1/models");
        assert_eq!(build_anthropic_messages_url("https://api.anthropic.com"), "https://api.anthropic.com/v1/messages");
    }

    #[test]
    fn anthropic_and_openai_sse_parsing_works() {
        let oa_text = r#"{"choices":[{"delta":{"content":"Привет"}}]}"#;
        assert_eq!(parse_openai_sse_payload(oa_text).unwrap().text, "Привет");

        let oa_tool = r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"list_dir","arguments":"{\"p\":"}}]}}]}"#;
        let parsed_oa_tool = parse_openai_sse_payload(oa_tool).unwrap();
        assert_eq!(parsed_oa_tool.tool_deltas.len(), 1);
        assert_eq!(parsed_oa_tool.tool_deltas[0].2.as_deref(), Some("list_dir"));

        let an_text = r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Мир"}}"#;
        assert_eq!(parse_anthropic_sse_payload(an_text).unwrap().text, "Мир");

        let an_start = r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"read_file","input":{}}}"#;
        let parsed_an_start = parse_anthropic_sse_payload(an_start).unwrap();
        assert_eq!(parsed_an_start.tool_deltas[0].1.as_deref(), Some("toolu_1"));
        assert_eq!(parsed_an_start.tool_deltas[0].2.as_deref(), Some("read_file"));

        let an_args = r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"a.rs\"}"}}"#;
        let parsed_an_args = parse_anthropic_sse_payload(an_args).unwrap();
        assert_eq!(parsed_an_args.tool_deltas[0].3.as_deref(), Some("{\"path\":\"a.rs\"}"));
    }

    #[test]
    fn sanitize_api_key_and_url_work() {
        assert_eq!(
            sanitize_api_key("sk-abc123 Отзыв для продавца Рейтинг продавца"),
            "sk-abc123"
        );
        assert_eq!(sanitize_api_key("Bearer sk-xyz\r\n"), "sk-xyz");
        assert_eq!(sanitize_api_key("\u{feff}\u{200b}  sk-clean\u{00a0}extra"), "sk-clean");
        assert_eq!(sanitize_api_key("   "), "");
        assert_eq!(sanitize_base_url(" https://oceanapi.shop/v1/\r\n "), "https://oceanapi.shop/v1");
        assert!(validate_base_url("https://oceanapi.shop/v1").is_ok());
        assert!(validate_base_url("ftp://example.com").is_err());
        assert!(validate_base_url("not-a-url").is_err());
    }

    #[test]
    fn validated_headers_reject_non_ascii_clearly() {
        let client = reqwest::Client::new();
        let req = client.get("https://example.com");
        let err = apply_validated_headers(req, "X-Test: Привет мир").unwrap_err();
        assert!(err.contains("X-Test"));
        assert!(err.contains("кириллицу"));

        let req2 = client.get("https://example.com");
        let err2 = apply_validated_headers(req2, "Заголовок: ok").unwrap_err();
        assert!(err2.contains("Недопустимое имя заголовка"));

        let req3 = client.get("https://example.com");
        assert!(apply_validated_headers(req3, "X-Team: core\nHTTP-Referer: https://local").is_ok());
    }

    #[test]
    fn html_reader_and_ddg_parser_work() {
        let html = r#"<!doctype html><html><head><title>Rust &amp; Tauri</title><style>body{color:red}</style></head>
            <body><script>alert(1)</script><h1>Привет</h1><p>Это <b>тест</b> страницы.</p>
            <a href="/docs">Документация</a><a href="https://example.org/a">Example</a></body></html>"#;
        assert_eq!(tools::extract_html_title(html), "Rust & Tauri");
        let text = tools::html_to_readable_text(html, 500);
        assert!(text.contains("Привет") && text.contains("тест страницы"));
        assert!(!text.contains("alert(1)") && !text.contains("color:red"));
        let links = tools::extract_html_links(html, "https://tauri.app/start", 10);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].href, "https://tauri.app/docs");
        assert_eq!(links[1].href, "https://example.org/a");

        let ddg = r##"<div class="result"><a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Frust-lang.org%2F&amp;rut=1">Rust Lang</a>
            <a class="result__snippet" href="#">Fast &amp; safe systems language.</a></div>"##;
        let parsed = tools::parse_duckduckgo_results(ddg, 5);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "Rust Lang");
        assert_eq!(parsed[0].1, "https://rust-lang.org/");
        assert!(parsed[0].2.contains("Fast & safe"));

        let err_html = "<html><head><title>500 Internal Server Error</title></head><body><h1>500 Internal Server Error</h1><hr><center>nginx</center></body></html>";
        let formatted = format_api_error_body(err_html);
        assert!(!formatted.contains("<html>") && formatted.contains("500 Internal Server Error"));
    }

    #[test]
    fn permission_mode_normalization_and_mutating_classification() {
        assert_eq!(normalize_permission_mode("AUTO"), "auto");
        assert_eq!(normalize_permission_mode("read_only"), "readonly");
        assert_eq!(normalize_permission_mode("readonly"), "readonly");
        assert_eq!(normalize_permission_mode("something_else"), "ask");
        assert!(is_mutating_tool("write_file"));
        assert!(is_mutating_tool("edit_file"));
        assert!(is_mutating_tool("run_command"));
        assert!(!is_mutating_tool("read_file"));
        assert!(!is_mutating_tool("list_dir"));
        assert!(!is_mutating_tool("browser_search"));
        assert!(!is_mutating_tool("browser_fetch"));
        assert_eq!(cap_tool_output_for_model("abcdef", 4).starts_with("abcd"), true);
    }
}
