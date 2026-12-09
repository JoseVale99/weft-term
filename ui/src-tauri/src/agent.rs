//! Streaming assistant for the desktop host.
//!
//! `weft-agent` owns the protocol, the conversation model and the approval
//! gate. This module owns the transport, the turn loop, the events the
//! WebView receives and the usage ledger: every provider request is recorded
//! with its tokens, latency, status and estimated cost, so the usage view
//! can add up exactly what was sent.

use std::collections::HashMap;
use std::io::{self, BufRead, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rustls::RootCertStore;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use serde::{Deserialize, Serialize};
use weft_agent::ProviderKind;
use weft_agent::{
    Conversation, Event, Message, Proposal, Provider, Request, Role, StreamParser, TokenUsage,
    ToolCall, parse, resolve_in,
};
use weft_config::{Agent as AgentSettings, AgentRate, Config};
use weft_store::UsageRecord;

use crate::SettingsPath;
use crate::session::DesktopSessions;

/// Prompt every conversation starts with. It promises read-only tools and
/// makes the approval gate explicit, so the model cannot claim it ran
/// something it only proposed.
const SYSTEM_PROMPT: &str = "You are Weft's assistant, embedded in a terminal. \
     Answer in the user's language and be brief. Use read_file, list_dir, \
     git_status and recent_commands to inspect the project before answering \
     questions about it. Shell commands are proposals that need the user's \
     approval; propose one with propose_command and never claim to have run \
     a command you did not run. Never invent tool output.";

/// Rounds of tool calls before a turn is cut, so a looping model stops.
const MAX_TOOL_ROUNDS: usize = 4;

/// Non-system messages kept in one conversation.
const CONVERSATION_LIMIT: usize = 40;

/// Records read in one call of the usage view.
const USAGE_READ_LIMIT: usize = 5_000;

/// Largest prompt accepted from the interface.
const PROMPT_LIMIT: usize = 32 * 1024;

/// Largest scrollback snapshot accepted as context.
const SCROLLBACK_LIMIT: usize = 64 * 1024;

/// Recent commands accepted as context.
const RECENT_LIMIT: usize = 100;

/// Events the desktop agent reports to the WebView.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    /// A provider request is starting, including retries and tool rounds.
    Started {
        /// Configured provider name.
        provider: String,
        /// Requested model name.
        model: String,
    },
    /// A piece of assistant text.
    Text {
        /// The streamed chunk.
        text: String,
    },
    /// Provider-reported usage for the last request, with its estimate.
    Usage {
        /// Input tokens, when the provider reported them.
        input_tokens: Option<u64>,
        /// Output tokens, when the provider reported them.
        output_tokens: Option<u64>,
        /// Cached input tokens, when the provider reported them.
        cached_tokens: Option<u64>,
        /// Milliseconds from request start to completion.
        latency_ms: u64,
        /// Estimated cost in micro-US dollars, or `None` when unknown.
        cost_micro_usd: Option<u64>,
    },
    /// A read-only tool finished; the name and its output.
    Tool {
        /// Tool name.
        name: String,
        /// What the tool returned.
        output: String,
    },
    /// The model proposes a command and the turn waits for the user.
    Proposal {
        /// Exact command line.
        command: String,
        /// Why the command helps.
        reason: String,
    },
    /// The turn finished.
    Done,
    /// The turn failed; the message is ready to show.
    Failed {
        /// Human-readable reason.
        message: String,
    },
}

/// Where events go. The command layer builds one around the `AppHandle`;
/// tests collect events in a vector instead.
pub type Emitter = Arc<dyn Fn(u64, AgentEvent) + Send + Sync>;

fn emit(emitter: &Emitter, turn: u64, event: AgentEvent) {
    emitter(turn, event);
}

/// One assistant conversation, shared between the interface and the worker.
pub struct Turn {
    /// Stable identifier used by the interface and the usage ledger.
    pub id: u64,
    /// Conversation so far, without the system prompt.
    messages: Mutex<Vec<Message>>,
    /// Set when the user cancels; the transport checks it while reading.
    cancel: AtomicBool,
    /// Whether a worker is currently producing events for this turn.
    active: AtomicBool,
    /// Per-turn context the tools and the approval flow read.
    context: Mutex<TurnContext>,
}

#[derive(Default)]
struct TurnContext {
    project: PathBuf,
    terminal: Option<u64>,
    recent: Vec<String>,
    scrollback: String,
    pending: Option<Proposal>,
}

/// Last user prompt in a conversation, for the retry command.
fn last_user_prompt(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .rev()
        .find(|message| message.role == Role::User)
        .map(|message| message.content.clone())
}

/// Drops usage records older than the configured retention.
///
/// The host calls this on a background thread, so the window does not wait
/// for the ledger before it opens.
pub fn prune_usage(store: &Mutex<weft_store::Store>, config: &Path) {
    let days = Config::load(config)
        .ok()
        .and_then(|config| config.agent.retention_days)
        .map_or(0, |days| days * 86_400);
    if days == 0 {
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    if let Ok(store) = store.lock() {
        let _ = store.prune_usage(now.saturating_sub(days));
    }
}

/// Shared state of the desktop assistant.
type SessionKeys = Arc<Mutex<HashMap<String, String>>>;

pub struct DesktopAgent {
    keys: SessionKeys,
    turns: Mutex<HashMap<u64, Arc<Turn>>>,
    next_id: AtomicU64,
    store: Arc<Mutex<weft_store::Store>>,
    config: Arc<SettingsPath>,
    sessions: Arc<DesktopSessions>,
}

impl DesktopAgent {
    /// Creates the shared state.
    pub fn new(
        store: Arc<Mutex<weft_store::Store>>,
        config: Arc<SettingsPath>,
        sessions: Arc<DesktopSessions>,
    ) -> Self {
        Self {
            keys: SessionKeys::default(),
            turns: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            store,
            config,
            sessions,
        }
    }

    fn load_config(&self) -> Result<Config, String> {
        Config::load(&self.config.0).map_err(|error| error.to_string())
    }

    fn turn(&self, id: u64) -> Result<Arc<Turn>, String> {
        self.turns
            .lock()
            .map_err(|_| "agent state unavailable")?
            .get(&id)
            .map(Arc::clone)
            .ok_or_else(|| "conversación desconocida".to_owned())
    }

    /// Starts or continues a conversation with one user prompt.
    pub fn prompt(
        &self,
        id: Option<u64>,
        prompt: String,
        project: Option<String>,
        terminal: Option<u64>,
        recent: Vec<String>,
        scrollback: String,
    ) -> Result<u64, String> {
        if prompt.len() > PROMPT_LIMIT {
            return Err("El mensaje supera los 32 KiB".into());
        }
        let turn = match id {
            Some(id) => {
                let turn = self.turn(id)?;
                if turn.active.load(Ordering::Acquire) {
                    return Err("Ya hay una respuesta en curso".into());
                }
                turn
            }
            None => {
                let turn = Arc::new(Turn {
                    id: self.next_id.fetch_add(1, Ordering::Relaxed),
                    messages: Mutex::new(Vec::new()),
                    cancel: AtomicBool::new(false),
                    active: AtomicBool::new(false),
                    context: Mutex::new(TurnContext::default()),
                });
                self.turns
                    .lock()
                    .map_err(|_| "agent state unavailable")?
                    .insert(turn.id, Arc::clone(&turn));
                turn
            }
        };
        let mut context = turn.context.lock().map_err(|_| "agent state unavailable")?;
        if let Some(project) = project {
            context.project = PathBuf::from(project);
        }
        if terminal.is_some() {
            context.terminal = terminal;
        }
        context.recent = recent
            .into_iter()
            .take(RECENT_LIMIT)
            .map(|line| line.chars().take(200).collect::<String>())
            .collect();
        context.scrollback = scrollback.chars().take(SCROLLBACK_LIMIT).collect();
        drop(context);
        self.load_config()?;
        turn.messages
            .lock()
            .map_err(|_| "agent state unavailable")?
            .push(Message::new(Role::User, prompt));
        Ok(turn.id)
    }

    /// Runs the pending turn in a blocking worker after `prompt` or `retry`.
    pub fn spawn(&self, emitter: Emitter) -> Result<u64, String> {
        let turn = self
            .turns
            .lock()
            .map_err(|_| "agent state unavailable")?
            .values()
            .max_by_key(|turn| turn.id)
            .map(Arc::clone)
            .ok_or("no hay ninguna conversación")?;
        self.spawn_turn(&turn, emitter)?;
        Ok(turn.id)
    }

    /// Marks the current turn cancelled. The worker notices between reads.
    pub fn cancel(&self, id: u64) -> Result<(), String> {
        let turn = self.turn(id)?;
        turn.cancel.store(true, Ordering::Release);
        Ok(())
    }

    /// Answers the pending proposal of a turn: approved commands are sent to
    /// the active terminal, rejected ones are reported back to the model.
    pub fn decide(&self, emitter: Emitter, id: u64, approve: bool) -> Result<(), String> {
        let turn = self.turn(id)?;
        if turn.active.load(Ordering::Acquire) {
            return Err("Ya hay una respuesta en curso".into());
        }
        let proposal = turn
            .context
            .lock()
            .map_err(|_| "agent state unavailable")?
            .pending
            .take()
            .ok_or("No hay ninguna orden pendiente de aprobación")?;
        let decision = weft_agent::Guard::new(false).evaluate(&proposal, Some(approve));
        let output = match decision {
            weft_agent::Decision::Run => match turn.context.lock().ok().and_then(|c| c.terminal) {
                Some(terminal) => match self
                    .sessions
                    .input(terminal, &format!("{}\r", proposal.command))
                {
                    Ok(()) => {
                        "the user approved the command; it was sent to the terminal".to_owned()
                    }
                    Err(error) => {
                        format!("the user approved the command, but it could not be sent: {error}")
                    }
                },
                None => "the user approved the command, but no terminal is open".to_owned(),
            },
            _ => "the user rejected the command".to_owned(),
        };
        turn.messages
            .lock()
            .map_err(|_| "agent state unavailable")?
            .push(Message::new(
                Role::User,
                format!("Tool output:\n### propose_command\n{output}\n"),
            ));
        self.spawn_turn(&turn, emitter)
    }

    /// Resends the last user prompt without appending a duplicate.
    pub fn retry(&self, emitter: Emitter, id: u64) -> Result<(), String> {
        let turn = self.turn(id)?;
        if turn.active.load(Ordering::Acquire) {
            return Err("Ya hay una respuesta en curso".into());
        }
        {
            let mut messages = turn
                .messages
                .lock()
                .map_err(|_| "agent state unavailable")?;
            if !messages
                .last()
                .is_some_and(|message| message.role == Role::User)
            {
                // A failed turn leaves its prompt last; resending it again
                // would duplicate the message.
                let prompt =
                    last_user_prompt(&messages).ok_or("No hay ningún mensaje que reintentar")?;
                messages.push(Message::new(Role::User, prompt));
            }
        }
        turn.context
            .lock()
            .map_err(|_| "agent state unavailable")?
            .pending = None;
        self.spawn_turn(&turn, emitter)
    }

    /// Runs the turn's worker on the blocking pool with the live emitter.
    fn spawn_turn(&self, turn: &Arc<Turn>, emitter: Emitter) -> Result<(), String> {
        if turn
            .active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("Ya hay una respuesta en curso".into());
        }
        let turn = Arc::clone(turn);
        let config = self.config.0.clone();
        let store = Arc::clone(&self.store);
        let keys = Arc::clone(&self.keys);
        tauri::async_runtime::spawn_blocking(move || {
            let config = match Config::load(&config) {
                Ok(config) => config,
                Err(error) => {
                    turn.active.store(false, Ordering::Release);
                    emit(
                        &emitter,
                        turn.id,
                        AgentEvent::Failed {
                            message: error.to_string(),
                        },
                    );
                    return;
                }
            };
            let provider = match turn_provider(&config.agent) {
                Ok(provider) => provider,
                Err(message) => {
                    turn.active.store(false, Ordering::Release);
                    emit(&emitter, turn.id, AgentEvent::Failed { message });
                    return;
                }
            };
            let key = api_key(&keys, &provider);
            let deps = TurnDeps { store };
            run_turn(
                &deps,
                &turn,
                &config.agent,
                &provider,
                key.as_deref(),
                &emitter,
            );
        });
        Ok(())
    }

    /// Reads the newest usage records for the usage view.
    pub fn usage(&self) -> Result<Vec<UsageRecord>, String> {
        let store = self.store.lock().map_err(|_| "usage store unavailable")?;
        store
            .usage_records(USAGE_READ_LIMIT)
            .map_err(|e| e.to_string())
    }

    /// Deletes every usage record.
    pub fn clear_usage(&self) -> Result<(), String> {
        let store = self.store.lock().map_err(|_| "usage store unavailable")?;
        store.clear_usage().map_err(|e| e.to_string())
    }
}

/// Dependencies a worker needs from the shared state. Kept separate from
/// `DesktopAgent` so tests can drive a turn without the map of turns.
struct TurnDeps {
    store: Arc<Mutex<weft_store::Store>>,
}

/// Builds the provider from the `[agent]` settings, mirroring the CLI.
const OPENCODE_BASE_URL: &str = "https://opencode.ai/inference/openai/v1";

fn turn_provider(agent: &AgentSettings) -> Result<Provider, String> {
    let model = agent
        .model
        .clone()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| "Configura el modelo en Ajustes → Proveedor de IA".to_owned())?;
    let provider = Provider::for_name(
        agent.provider.as_deref().unwrap_or("openai"),
        model,
        agent.base_url.clone().or_else(|| {
            (agent.provider.as_deref() == Some("opencode")).then(|| OPENCODE_BASE_URL.to_owned())
        }),
    );
    if !provider.kind().speaks_openai() {
        return Err(
            "anthropic habla su propio protocolo; apunta `base_url` a una pasarela compatible con OpenAI"
                .to_owned(),
        );
    }
    Ok(provider)
}

fn api_key(keys: &SessionKeys, provider: &Provider) -> Option<String> {
    keys.lock()
        .ok()?
        .get(&provider.base_url)
        .cloned()
        .or_else(|| {
            let variable = match provider.kind() {
                _ if provider.base_url.trim_end_matches('/') == OPENCODE_BASE_URL => {
                    "OPENCODE_API_KEY"
                }
                ProviderKind::OpenAi => "OPENAI_API_KEY",
                ProviderKind::OpenRouter => "OPENROUTER_API_KEY",
                ProviderKind::Groq => "GROQ_API_KEY",
                _ => "WEFT_API_KEY",
            };
            std::env::var(variable)
                .or_else(|_| std::env::var("WEFT_API_KEY"))
                .ok()
                .filter(|key| !key.is_empty())
        })
}

#[derive(Deserialize)]
pub struct AgentConnection {
    provider: String,
    model: String,
    base_url: String,
}

impl AgentConnection {
    fn apply(self, settings: &mut AgentSettings) -> Result<Provider, String> {
        let base_url = self.base_url.trim().trim_end_matches('/');
        if self.provider == "custom" && base_url.is_empty() {
            return Err("Indica la URL del servidor compatible".into());
        }
        settings.provider = Some(self.provider);
        settings.model = Some(self.model.trim().to_owned());
        settings.base_url = (!base_url.is_empty()).then(|| base_url.to_owned());
        let provider = turn_provider(settings)?;
        let endpoint = Endpoint::parse(&provider.base_url).map_err(|error| error.to_string())?;
        if provider.base_url.contains(['@', '?', '#'])
            || provider.base_url.chars().any(char::is_whitespace)
        {
            return Err(
                "La URL debe ser una URL base sin credenciales, parámetros ni espacios".into(),
            );
        }
        if matches!(endpoint.scheme, Scheme::Http)
            && !matches!(endpoint.host.as_str(), "localhost" | "127.0.0.1")
        {
            return Err("Usa HTTPS para servidores remotos".into());
        }
        Ok(provider)
    }
}

#[tauri::command]
pub async fn agent_connection_save(
    agent: tauri::State<'_, DesktopAgent>,
    connection: AgentConnection,
    key: Option<String>,
    remove_key: bool,
) -> Result<(), String> {
    let path = agent.config.0.clone();
    let keys = Arc::clone(&agent.keys);
    crate::background(move || {
        let key = key.as_deref().map(str::trim).filter(|key| !key.is_empty());
        if key.is_some_and(|value| !value.bytes().all(|byte| byte.is_ascii_graphic())) {
            return Err("La clave contiene caracteres no válidos".into());
        }
        let _write = crate::settings::config_write_lock()?;
        let mut config = Config::load(&path).map_err(|error| error.to_string())?;
        let provider = connection.apply(&mut config.agent)?;
        let mut keys = keys
            .lock()
            .map_err(|_| "No se pudo acceder a las claves de sesión")?;
        config.save(&path).map_err(|error| error.to_string())?;
        if let Some(key) = key {
            keys.insert(provider.base_url, key.to_owned());
        } else if remove_key {
            keys.remove(&provider.base_url);
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn agent_connection_test(
    agent: tauri::State<'_, DesktopAgent>,
) -> Result<String, String> {
    let path = agent.config.0.clone();
    let keys = Arc::clone(&agent.keys);
    crate::background(move || {
        let config = Config::load(&path).map_err(|_| "No se pudo leer la configuración de IA")?;
        let provider = turn_provider(&config.agent)?;
        let key = api_key(&keys, &provider);
        probe_models(&provider, key.as_deref(), config.agent.ca_file.as_deref())
    })
    .await
}

fn probe_models(
    provider: &Provider,
    key: Option<&str>,
    ca_file: Option<&str>,
) -> Result<String, String> {
    let base = provider.base_url.trim_end_matches('/');
    let endpoint = Endpoint::parse(&format!("{base}/models"))
        .map_err(|_| "Servidor: revisa la URL del proveedor")?;
    if base.contains(['@', '?', '#'])
        || base.chars().any(char::is_whitespace)
        || (endpoint.scheme == Scheme::Http
            && !matches!(endpoint.host.as_str(), "localhost" | "127.0.0.1"))
    {
        return Err("Servidor: usa una URL base válida y HTTPS para conexiones remotas".into());
    }
    if key.is_some_and(|value| !value.bytes().all(|byte| byte.is_ascii_graphic())) {
        return Err("Credencial: la clave contiene caracteres no válidos".into());
    }
    let network = |_| "Servidor: no se pudo conectar o la respuesta quedó incompleta";
    let cancel = AtomicBool::new(false);
    let mut stream = connect_provider(&endpoint, ca_file, &cancel).map_err(network)?;
    let mut head = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nAccept: application/json\r\nConnection: close\r\n",
        endpoint.path, endpoint.host
    );
    if let Some(key) = key {
        head.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).map_err(network)?;
    stream.flush().map_err(network)?;
    let mut reader = io::BufReader::new(CancellableReader {
        stream,
        cancel: &cancel,
        last_read: Instant::now(),
    });
    let head = read_response_headers(&mut reader).map_err(network)?;
    let status = response_status(&head);
    match status {
        401 | 403 => {
            return Err(format!(
                "Credencial: el servidor rechazó el acceso (HTTP {status})"
            ));
        }
        200 => {}
        _ => {
            return Err(format!(
                "Servidor: la consulta de modelos devolvió HTTP {status}"
            ));
        }
    }
    let body = HttpBody::new(reader, &head).map_err(network)?;
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut bytes = Vec::new();
    body.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(network)?;
    if bytes.len() as u64 > LIMIT {
        return Err("Servidor: la lista de modelos supera el tamaño admitido".into());
    }
    let document: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Servidor: la lista de modelos no es JSON válido")?;
    let models = document["data"]
        .as_array()
        .ok_or("Servidor: la respuesta no contiene una lista de modelos compatible")?;
    if models
        .iter()
        .any(|item| item["id"].as_str() == Some(provider.model.as_str()))
    {
        Ok("Conexión correcta. El servidor lista el modelo configurado.".into())
    } else {
        Err("Modelo: el servidor respondió, pero no lista el modelo configurado".into())
    }
}

/// Runs one turn: request, stream, tools, repeat. Ends on `Done`, on a
/// proposal waiting for approval, on cancellation or on error.
fn run_turn(
    deps: &TurnDeps,
    turn: &Arc<Turn>,
    settings: &AgentSettings,
    provider: &Provider,
    key: Option<&str>,
    emitter: &Emitter,
) {
    let identity = RequestIdentity {
        provider_name: settings.provider.as_deref().unwrap_or("openai"),
        provider,
    };
    for _ in 0..MAX_TOOL_ROUNDS {
        if turn.cancel.load(Ordering::Acquire) {
            finish_turn(
                turn,
                emitter,
                AgentEvent::Failed {
                    message: "cancelada".to_owned(),
                },
            );
            record(deps, settings, &identity, turn, "cancelled", None, 0);
            return;
        }
        let conversation = conversation_for(turn);
        if conversation.is_empty() {
            finish_turn(
                turn,
                emitter,
                AgentEvent::Failed {
                    message: "la conversación está vacía".to_owned(),
                },
            );
            return;
        }
        let request = match Request::new(provider.clone(), conversation) {
            Ok(request) => request,
            Err(error) => {
                finish_turn(
                    turn,
                    emitter,
                    AgentEvent::Failed {
                        message: error.to_string(),
                    },
                );
                record(deps, settings, &identity, turn, "error", None, 0);
                return;
            }
        };
        emit(
            emitter,
            turn.id,
            AgentEvent::Started {
                provider: identity.provider_name.to_owned(),
                model: provider.model.clone(),
            },
        );
        let started = Instant::now();
        let mut text = String::new();
        let mut calls = Vec::new();
        let result = send_stream(
            &request,
            key,
            settings.ca_file.as_deref(),
            &turn.cancel,
            &mut |event| match event {
                Event::Text(chunk) => {
                    text.push_str(&chunk);
                    emit(emitter, turn.id, AgentEvent::Text { text: chunk });
                }
                Event::ToolCall(call) => calls.push(call),
                Event::Done => {}
            },
        );
        let latency = started.elapsed().as_millis() as u64;
        match result {
            Ok(Some(usage)) => {
                let cost = estimate_cost(
                    &settings.rates,
                    &today_date(),
                    identity.provider.model.as_str(),
                    &usage,
                );
                emit(
                    emitter,
                    turn.id,
                    AgentEvent::Usage {
                        input_tokens: usage.input_tokens,
                        output_tokens: usage.output_tokens,
                        cached_tokens: usage.cached_input_tokens,
                        latency_ms: latency,
                        cost_micro_usd: cost,
                    },
                );
                record(deps, settings, &identity, turn, "ok", Some(usage), latency);
            }
            Ok(None) => {
                record(deps, settings, &identity, turn, "ok", None, latency);
            }
            Err(error) => {
                let message = error.to_string();
                if message.contains("cancelled") {
                    record(deps, settings, &identity, turn, "cancelled", None, latency);
                    finish_turn(
                        turn,
                        emitter,
                        AgentEvent::Failed {
                            message: "cancelada".to_owned(),
                        },
                    );
                    return;
                }
                record(deps, settings, &identity, turn, "error", None, latency);
                finish_turn(turn, emitter, AgentEvent::Failed { message });
                return;
            }
        }
        if !text.is_empty()
            && let Ok(mut messages) = turn.messages.lock()
        {
            messages.push(Message::new(Role::Assistant, text));
        }
        if calls.is_empty() {
            finish_turn(turn, emitter, AgentEvent::Done);
            return;
        }
        let mut results = String::new();
        for call in &calls {
            if turn.cancel.load(Ordering::Acquire) {
                finish_turn(
                    turn,
                    emitter,
                    AgentEvent::Failed {
                        message: "cancelada".to_owned(),
                    },
                );
                return;
            }
            let output = match panel_call(turn, call, emitter) {
                Ok(Some(output)) => output,
                // A proposal ends the turn: running it needs the user.
                Ok(None) => return,
                Err(error) => format!("error: {error}"),
            };
            emit(
                emitter,
                turn.id,
                AgentEvent::Tool {
                    name: call.name.clone(),
                    output: output.clone(),
                },
            );
            results.push_str(&format!("### {}\n{output}\n", call.name));
        }
        if let Ok(mut messages) = turn.messages.lock() {
            messages.push(Message::new(
                Role::User,
                format!(
                    "Tool output:\n{results}\nContinue with the task. Do not repeat a \
                     command that already ran."
                ),
            ));
        }
    }
    finish_turn(turn, emitter, AgentEvent::Done);
}

fn finish_turn(turn: &Arc<Turn>, emitter: &Emitter, event: AgentEvent) {
    turn.active.store(false, Ordering::Release);
    emit(emitter, turn.id, event);
}

fn conversation_for(turn: &Arc<Turn>) -> Conversation {
    let messages = turn.messages.lock().ok();
    let mut conversation = Conversation::new(SYSTEM_PROMPT, CONVERSATION_LIMIT);
    for message in messages.iter().flat_map(|messages| messages.iter()) {
        conversation.push(message.role, message.content.clone());
    }
    conversation
}

/// Runs one panel-safe tool against the turn's project directory.
fn panel_call(turn: &Arc<Turn>, call: &ToolCall, emitter: &Emitter) -> io::Result<Option<String>> {
    let arguments = match parse(&call.arguments) {
        Ok(arguments) => arguments,
        Err(error) => return Ok(Some(format!("error: invalid tool arguments: {error}"))),
    };
    let (project, recent, scrollback) = match turn.context.lock() {
        Ok(context) => (
            context.project.clone(),
            context.recent.clone(),
            context.scrollback.clone(),
        ),
        Err(_) => return Err(io::Error::other("agent state unavailable")),
    };
    let output = match call.name.as_str() {
        "read_file" => read_file(&project, &arguments),
        "list_dir" => list_dir(&project, &arguments),
        "git_status" => git_status(&project),
        "recent_commands" => {
            let mut text = String::new();
            for line in recent.iter().rev() {
                text.push_str(line);
                text.push('\n');
            }
            Ok(text)
        }
        "scrollback" => Ok(truncate(&scrollback, 32 * 1024)),
        "propose_command" => {
            let command = argument(&arguments, "command")?;
            let reason = argument(&arguments, "reason").unwrap_or_default();
            if let Ok(mut context) = turn.context.lock() {
                context.pending = Some(Proposal::new(command.clone(), reason.clone()));
            }
            turn.active.store(false, Ordering::Release);
            emit(emitter, turn.id, AgentEvent::Proposal { command, reason });
            return Ok(None);
        }
        other => Ok(format!("error: unknown tool `{other}`")),
    };
    Ok(Some(match output {
        Ok(text) => text,
        Err(error) => format!("error: {error}"),
    }))
}

fn read_file(project: &Path, arguments: &weft_agent::Value) -> io::Result<String> {
    let path = argument(arguments, "path")?;
    let path = resolve_in(project, &path)?;
    let text = std::fs::read_to_string(&path)?;
    Ok(truncate(&text, 32 * 1024))
}

fn list_dir(project: &Path, arguments: &weft_agent::Value) -> io::Result<String> {
    let path = argument(arguments, "path")?;
    let path = resolve_in(project, &path)?;
    let mut entries: Vec<String> = std::fs::read_dir(&path)?
        .flatten()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                format!("{name}/")
            } else {
                name
            }
        })
        .collect();
    entries.sort_unstable();
    let mut out = String::new();
    for entry in entries.iter().take(200) {
        out.push_str(entry);
        out.push('\n');
    }
    if entries.len() > 200 {
        out.push_str(&format!("... {} more entries\n", entries.len() - 200));
    }
    Ok(out)
}

fn git_status(project: &Path) -> io::Result<String> {
    let output = std::process::Command::new("git")
        .args(["status", "--short", "--branch"])
        .current_dir(project)
        .output()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        text.push_str(&String::from_utf8_lossy(&output.stderr));
    }
    Ok(truncate(text.trim_end(), 16 * 1024))
}

fn argument(arguments: &weft_agent::Value, name: &str) -> io::Result<String> {
    arguments
        .get(name)
        .and_then(weft_agent::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| io::Error::other(format!("tool call is missing `{name}`")))
}

fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n... {} bytes omitted", &text[..end], text.len() - end)
}

/// Estimated cost of one response in micro-US dollars.
///
/// Rates match by exact model name or `*` for any model; the latest `since`
/// wins. Without tokens or without a rate the cost is unknown, which the
/// ledger and the interface show as an explicit state.
fn estimate_cost(rates: &[AgentRate], today: &str, model: &str, usage: &TokenUsage) -> Option<u64> {
    let (Some(input), Some(output)) = (usage.input_tokens, usage.output_tokens) else {
        return None;
    };
    let rate = rates
        .iter()
        .filter(|rate| (rate.model == "*" || rate.model == model) && rate.active_on(today))
        .max_by(|a, b| a.since.cmp(&b.since))?;
    let micro = u128::from(input) * u128::from(rate.input_per_1k)
        + u128::from(output) * u128::from(rate.output_per_1k);
    u64::try_from(micro / 1000).ok()
}

/// Today's UTC date, `YYYY-MM-DD`, without a clock dependency.
fn today_date() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Proleptic Gregorian date from days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = (if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    }) as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// First unix second of the month `date` (`YYYY-MM-DD`) belongs to.
fn month_start(date: &str) -> Option<u64> {
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let days = days_from_civil(year, month, 1);
    u64::try_from(days.saturating_mul(86_400)).ok()
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month = i64::from(month);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Identity of the provider a request was sent to.
struct RequestIdentity<'a> {
    provider_name: &'a str,
    provider: &'a Provider,
}

/// Records one request in the usage ledger.
fn record(
    deps: &TurnDeps,
    settings: &AgentSettings,
    identity: &RequestIdentity<'_>,
    turn: &Arc<Turn>,
    status: &str,
    usage: Option<TokenUsage>,
    latency_ms: u64,
) {
    let project = turn
        .context
        .lock()
        .map(|context| context.project.display().to_string())
        .unwrap_or_default();
    let entry = UsageRecord {
        at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs()),
        provider: identity.provider_name.to_owned(),
        model: identity.provider.model.clone(),
        conversation: turn.id.to_string(),
        project,
        status: status.to_owned(),
        input_tokens: usage.and_then(|usage| usage.input_tokens),
        output_tokens: usage.and_then(|usage| usage.output_tokens),
        cached_tokens: usage.and_then(|usage| usage.cached_input_tokens),
        latency_ms,
        cost_micro_usd: usage.and_then(|usage| {
            estimate_cost(
                &settings.rates,
                &today_date(),
                identity.provider.model.as_str(),
                &usage,
            )
        }),
    };
    if let Ok(store) = deps.store.lock() {
        let _ = store.append_usage(&entry);
    }
}

// ---------------------------------------------------------------------------
// Transport: HTTP/1.1 over plain TCP or rustls, with cancellation while the
// connection is idle. Mirrors the CLI transport; the desktop host is a
// separate Cargo workspace and cannot depend on the `weft` binary crate.

trait ReadWrite: Read + Write {}

impl ReadWrite for TcpStream {}
impl ReadWrite for rustls::StreamOwned<rustls::ClientConnection, TcpStream> {}

fn connect_provider(
    endpoint: &Endpoint,
    ca_file: Option<&str>,
    cancel: &AtomicBool,
) -> io::Result<Box<dyn ReadWrite>> {
    match endpoint.scheme {
        Scheme::Https => Ok(Box::new(connect_tls(endpoint, ca_file, cancel)?)),
        Scheme::Http => Ok(Box::new(connect_tcp(endpoint)?)),
    }
}

fn response_status(head: &str) -> u16 {
    head.lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0)
}

fn send_stream(
    request: &Request,
    key: Option<&str>,
    ca_file: Option<&str>,
    cancel: &AtomicBool,
    sink: &mut dyn FnMut(Event),
) -> io::Result<Option<TokenUsage>> {
    check_cancel(cancel)?;
    let endpoint = Endpoint::parse(&request.endpoint())?;
    let mut stream = connect_provider(&endpoint, ca_file, cancel)?;
    let body = request_body(request);
    let mut head = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nAccept: text/event-stream\r\n",
        endpoint.path,
        endpoint.host,
        body.len()
    );
    if let Some(key) = key {
        head.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()?;
    let guarded = CancellableReader {
        stream,
        cancel,
        last_read: Instant::now(),
    };
    let mut reader = io::BufReader::new(guarded);
    let head = read_response_headers(&mut reader)?;
    let status = response_status(&head);
    let mut body = HttpBody::new(reader, &head)?;
    if status != 200 {
        let mut message = Vec::new();
        body.by_ref().take(8192).read_to_end(&mut message)?;
        return Err(io::Error::other(format!(
            "provider returned HTTP {status}: {}",
            String::from_utf8_lossy(&message).trim()
        )));
    }
    let mut parser = StreamParser::new();
    let mut line = Vec::new();
    let mut bytes = [0; 8192];
    loop {
        check_cancel(cancel)?;
        let count = body.read(&mut bytes)?;
        if count == 0 {
            break;
        }
        for byte in &bytes[..count] {
            line.push(*byte);
            if line.len() > 8 * 1024 * 1024 {
                return Err(io::Error::other("provider SSE line exceeds 8 MiB"));
            }
            if *byte == b'\n' {
                let text = std::str::from_utf8(&line).map_err(io::Error::other)?;
                for event in parser.push(text).map_err(io::Error::other)? {
                    let done = matches!(event, Event::Done);
                    sink(event);
                    if done {
                        return Ok(parser.usage());
                    }
                }
                line.clear();
            }
        }
    }
    if !line.is_empty() {
        let text = std::str::from_utf8(&line).map_err(io::Error::other)?;
        for event in parser.push(text).map_err(io::Error::other)? {
            sink(event);
        }
    }
    for event in parser.finish().map_err(io::Error::other)? {
        sink(event);
    }
    Ok(parser.usage())
}

fn check_cancel(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::Error::other("cancelled"))
    } else {
        Ok(())
    }
}

struct CancellableReader<'a> {
    stream: Box<dyn ReadWrite>,
    cancel: &'a AtomicBool,
    last_read: Instant,
}

impl Read for CancellableReader<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        loop {
            check_cancel(self.cancel)?;
            match self.stream.read(bytes) {
                Ok(count) => {
                    self.last_read = Instant::now();
                    return Ok(count);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    if self.last_read.elapsed() >= std::time::Duration::from_secs(30) {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "provider inactive for 30 seconds",
                        ));
                    }
                }
                Err(error) => return Err(error),
            }
        }
    }
}

fn connect_tcp(endpoint: &Endpoint) -> io::Result<TcpStream> {
    use std::net::ToSocketAddrs;
    let mut failure = io::Error::other("provider address did not resolve");
    for address in (endpoint.host.as_str(), endpoint.port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, std::time::Duration::from_secs(10)) {
            Ok(tcp) => {
                tcp.set_read_timeout(Some(std::time::Duration::from_millis(250)))?;
                tcp.set_write_timeout(Some(std::time::Duration::from_secs(10)))?;
                return Ok(tcp);
            }
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

fn read_response_headers(reader: &mut impl io::BufRead) -> io::Result<String> {
    let mut raw = Vec::new();
    while !raw.ends_with(b"\r\n\r\n") {
        if raw.len() >= 64 * 1024 {
            return Err(io::Error::other("HTTP headers exceed 64 KiB"));
        }
        let remaining = (64 * 1024 - raw.len()) as u64;
        if reader
            .by_ref()
            .take(remaining)
            .read_until(b'\n', &mut raw)?
            == 0
        {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated HTTP headers",
            ));
        }
    }
    Ok(split_headers(&raw)?.0.to_owned())
}

enum BodyFraming {
    Eof,
    Length(u64),
    Chunked { remaining: u64, ended: bool },
}

struct HttpBody<R> {
    reader: R,
    framing: BodyFraming,
}

impl<R: io::BufRead> HttpBody<R> {
    fn new(reader: R, head: &str) -> io::Result<Self> {
        let mut length = None;
        let mut chunked = false;
        for line in head.lines().skip(1) {
            if let Some((name, value)) = line.split_once(':') {
                if name.eq_ignore_ascii_case("content-length") {
                    let parsed = value.trim().parse::<u64>().map_err(io::Error::other)?;
                    if length.is_some_and(|prior| prior != parsed) {
                        return Err(io::Error::other("conflicting content lengths"));
                    }
                    length = Some(parsed);
                }
                if name.eq_ignore_ascii_case("transfer-encoding") {
                    if !value.trim().eq_ignore_ascii_case("chunked") {
                        return Err(io::Error::other("unsupported transfer encoding"));
                    }
                    chunked = true;
                }
            }
        }
        let framing = if chunked {
            BodyFraming::Chunked {
                remaining: 0,
                ended: false,
            }
        } else {
            length.map_or(BodyFraming::Eof, BodyFraming::Length)
        };
        Ok(Self { reader, framing })
    }
}

impl<R: io::BufRead> Read for HttpBody<R> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        let remaining = match &mut self.framing {
            BodyFraming::Eof => return self.reader.read(bytes),
            BodyFraming::Length(remaining) => remaining,
            BodyFraming::Chunked { remaining, ended } => {
                if *ended {
                    return Ok(0);
                }
                if *remaining == 0 {
                    let mut line = Vec::new();
                    self.reader
                        .by_ref()
                        .take(8192)
                        .read_until(b'\n', &mut line)?;
                    if !line.ends_with(b"\r\n") {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "truncated chunk size",
                        ));
                    }
                    let text = std::str::from_utf8(&line).map_err(io::Error::other)?;
                    *remaining =
                        u64::from_str_radix(text.trim().split(';').next().unwrap_or_default(), 16)
                            .map_err(io::Error::other)?;
                    if *remaining == 0 {
                        // Consume bounded optional trailers through their empty final line.
                        let mut total = 0;
                        loop {
                            line.clear();
                            self.reader
                                .by_ref()
                                .take(8192)
                                .read_until(b'\n', &mut line)?;
                            total += line.len();
                            if !line.ends_with(b"\r\n") || total > 64 * 1024 {
                                return Err(io::Error::other("malformed chunk trailers"));
                            }
                            if line == b"\r\n" {
                                break;
                            }
                        }
                        *ended = true;
                        return Ok(0);
                    }
                }
                remaining
            }
        };
        if *remaining == 0 {
            return Ok(0);
        }
        let limit = usize::try_from(*remaining)
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        let count = self.reader.read(&mut bytes[..limit])?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated HTTP body",
            ));
        }
        *remaining -= count as u64;
        if matches!(self.framing, BodyFraming::Chunked { remaining: 0, .. }) {
            let mut end = [0; 2];
            self.reader.read_exact(&mut end)?;
            if end != *b"\r\n" {
                return Err(io::Error::other("malformed chunk terminator"));
            }
        }
        Ok(count)
    }
}

fn request_body(request: &Request) -> String {
    if Endpoint::parse(&request.endpoint())
        .is_ok_and(|endpoint| endpoint.scheme == Scheme::Https && endpoint.host == "api.openai.com")
    {
        request.body_with_usage()
    } else {
        request.body()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scheme {
    Http,
    Https,
}

struct Endpoint {
    scheme: Scheme,
    host: String,
    port: u16,
    path: String,
}

impl Endpoint {
    fn parse(url: &str) -> io::Result<Self> {
        let (scheme, rest) = if let Some(rest) = url.strip_prefix("https://") {
            (Scheme::Https, rest)
        } else if let Some(rest) = url.strip_prefix("http://") {
            (Scheme::Http, rest)
        } else {
            return Err(io::Error::other(
                "endpoint must start with http:// or https://",
            ));
        };
        let (authority, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
        let default_port = match scheme {
            Scheme::Http => 80,
            Scheme::Https => 443,
        };
        let (host, port) = authority
            .rsplit_once(':')
            .map_or((authority, default_port), |(host, port)| {
                (host, port.parse::<u16>().unwrap_or(default_port))
            });
        if host.is_empty() {
            return Err(io::Error::other("endpoint has no host"));
        }
        Ok(Self {
            scheme,
            host: host.to_owned(),
            port,
            path: format!("/{path}"),
        })
    }
}

/// Opens a TLS stream to the endpoint, trusting webpki roots or `ca_file`.
fn connect_tls(
    endpoint: &Endpoint,
    ca_file: Option<&str>,
    cancel: &AtomicBool,
) -> io::Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>> {
    let mut roots = RootCertStore::empty();
    match ca_file {
        Some(path) => {
            let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(path)
                .map_err(|error| io::Error::other(format!("cannot read ca file {path}: {error}")))?
                .collect::<Result<_, _>>()
                .map_err(|error| {
                    io::Error::other(format!("cannot parse ca file {path}: {error}"))
                })?;
            let (added, _) = roots.add_parsable_certificates(certs);
            if added == 0 {
                return Err(io::Error::other(format!(
                    "ca file {path} contains no usable certificates"
                )));
            }
        }
        None => {
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        }
    }
    let config = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = ServerName::try_from(endpoint.host.clone())
        .map_err(|error| io::Error::other(format!("invalid server name: {error}")))?;
    let mut connection = rustls::ClientConnection::new(Arc::new(config), name)
        .map_err(|error| io::Error::other(format!("cannot start TLS: {error}")))?;
    let mut tcp = connect_tcp(endpoint)?;
    complete_tls_handshake(&mut connection, &mut tcp, cancel)?;
    Ok(rustls::StreamOwned::new(connection, tcp))
}

fn complete_tls_handshake(
    connection: &mut rustls::ClientConnection,
    stream: &mut (impl Read + Write),
    cancel: &AtomicBool,
) -> io::Result<()> {
    let started = Instant::now();
    while connection.is_handshaking() {
        check_cancel(cancel)?;
        if started.elapsed() >= std::time::Duration::from_secs(30) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "TLS handshake exceeded 30 seconds",
            ));
        }
        match connection.complete_io(stream) {
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn split_headers(raw: &[u8]) -> io::Result<(&str, &[u8])> {
    let marker = b"\r\n\r\n";
    let Some(index) = raw
        .windows(marker.len())
        .position(|window| window == marker)
    else {
        return Err(io::Error::other("malformed HTTP response: no header end"));
    };
    let head = std::str::from_utf8(&raw[..index])
        .map_err(|_| io::Error::other("response headers are not UTF-8"))?;
    Ok((head, &raw[index + marker.len()..]))
}

// ---------------------------------------------------------------------------
// Tauri commands

/// What the assistant view shows before the first message.
#[derive(Serialize)]
pub struct AgentInfo {
    /// Configured provider name.
    pub provider: Option<String>,
    /// Configured model name.
    pub model: Option<String>,
    /// Effective base URL, when the configuration sets one.
    pub base_url: Option<String>,
    /// Whether a model and a provider are configured.
    pub configured: bool,
    /// Whether an API key is present in the environment.
    pub key_present: bool,
    /// Whether proposed commands run without asking.
    pub auto_approve: bool,
    /// Monthly budget in micro-US dollars, when configured.
    pub monthly_budget: Option<u64>,
    /// Spending recorded in the current month, in micro-US dollars.
    pub month_spent: u64,
    /// Configured rates, for the usage view.
    pub rates: Vec<RateInfo>,
}

/// One configured rate.
#[derive(Serialize)]
pub struct RateInfo {
    /// Model the rate applies to, or `*`.
    pub model: String,
    /// Micro-US dollars per 1,000 input tokens.
    pub input_per_1k: u64,
    /// Micro-US dollars per 1,000 output tokens.
    pub output_per_1k: u64,
    /// Effective date of the rate, possibly empty.
    pub since: String,
}

/// Interface mirror of a usage record.
#[derive(Serialize)]
pub struct UsageDto {
    pub at: u64,
    pub provider: String,
    pub model: String,
    pub conversation: String,
    pub project: String,
    pub status: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cached_tokens: Option<u64>,
    pub latency_ms: u64,
    pub cost_micro_usd: Option<u64>,
}

impl From<UsageRecord> for UsageDto {
    fn from(record: UsageRecord) -> Self {
        Self {
            at: record.at,
            provider: record.provider,
            model: record.model,
            conversation: record.conversation,
            project: record.project,
            status: record.status,
            input_tokens: record.input_tokens,
            output_tokens: record.output_tokens,
            cached_tokens: record.cached_tokens,
            latency_ms: record.latency_ms,
            cost_micro_usd: record.cost_micro_usd,
        }
    }
}

/// Reads the assistant configuration and the month-to-date spending.
#[tauri::command]
pub fn agent_info(agent: tauri::State<'_, DesktopAgent>) -> Result<AgentInfo, String> {
    let config = Config::load(&agent.config.0).map_err(|error| error.to_string())?;
    let month_start = month_start(&today_date()).unwrap_or(0);
    let month_spent = agent
        .usage()?
        .iter()
        .filter(|record| record.at >= month_start && record.status == "ok")
        .filter_map(|record| record.cost_micro_usd)
        .sum();
    Ok(AgentInfo {
        provider: config.agent.provider.clone(),
        model: config.agent.model.clone(),
        base_url: config.agent.base_url.clone(),
        configured: config
            .agent
            .model
            .as_deref()
            .is_some_and(|model| !model.trim().is_empty()),
        key_present: turn_provider(&config.agent)
            .is_ok_and(|provider| api_key(&agent.keys, &provider).is_some()),
        auto_approve: config.agent.auto_approve,
        monthly_budget: config.agent.monthly_budget,
        month_spent,
        rates: config
            .agent
            .rates
            .iter()
            .map(|rate| RateInfo {
                model: rate.model.clone(),
                input_per_1k: rate.input_per_1k,
                output_per_1k: rate.output_per_1k,
                since: rate.since.clone(),
            })
            .collect(),
    })
}

/// Holds the emitter built around the main window's `AppHandle`.
pub struct EmitterState(pub Emitter);

impl EmitterState {
    pub fn for_app(app: tauri::AppHandle) -> Self {
        use tauri::Emitter as _;

        #[derive(Clone, Serialize)]
        struct Envelope {
            turn: u64,
            #[serde(flatten)]
            event: AgentEvent,
        }

        Self(Arc::new(move |turn, event| {
            let _ = app.emit_to("main", "agent", Envelope { turn, event });
        }))
    }
}

/// Starts or continues a conversation with one user prompt and returns the
/// turn identifier the events will carry.
// The IPC signature stays flat so the WebView sends plain JSON fields.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn agent_prompt(
    agent: tauri::State<'_, DesktopAgent>,
    emitter: tauri::State<'_, EmitterState>,
    id: Option<u64>,
    prompt: String,
    project: Option<String>,
    terminal: Option<u64>,
    recent: Option<Vec<String>>,
    scrollback: Option<String>,
) -> Result<u64, String> {
    let turn = agent.prompt(
        id,
        prompt,
        project,
        terminal,
        recent.unwrap_or_default(),
        scrollback.unwrap_or_default(),
    )?;
    agent.spawn(Arc::clone(&emitter.0))?;
    Ok(turn)
}

/// Marks the turn cancelled.
#[tauri::command]
pub fn agent_cancel(agent: tauri::State<'_, DesktopAgent>, id: u64) -> Result<(), String> {
    agent.cancel(id)
}

/// Answers the pending proposal of a turn.
#[tauri::command]
pub async fn agent_decision(
    agent: tauri::State<'_, DesktopAgent>,
    emitter: tauri::State<'_, EmitterState>,
    id: u64,
    approve: bool,
) -> Result<(), String> {
    agent.decide(Arc::clone(&emitter.0), id, approve)
}

/// Resends the last user prompt of a conversation.
#[tauri::command]
pub async fn agent_retry(
    agent: tauri::State<'_, DesktopAgent>,
    emitter: tauri::State<'_, EmitterState>,
    id: u64,
) -> Result<(), String> {
    agent.retry(Arc::clone(&emitter.0), id)
}

/// Reads the newest usage records.
#[tauri::command]
pub fn agent_usage(agent: tauri::State<'_, DesktopAgent>) -> Result<Vec<UsageDto>, String> {
    Ok(agent.usage()?.into_iter().map(UsageDto::from).collect())
}

/// Deletes every usage record.
#[tauri::command]
pub fn agent_usage_clear(agent: tauri::State<'_, DesktopAgent>) -> Result<(), String> {
    agent.clear_usage()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::Duration;

    #[test]
    fn desktop_connection_preserves_policy_and_scopes_session_keys_to_the_endpoint() {
        let mut settings = AgentSettings {
            monthly_budget: Some(250),
            retention_days: Some(30),
            ..AgentSettings::default()
        };
        let connection = |url: &str| AgentConnection {
            provider: "custom".into(),
            model: " local-model ".into(),
            base_url: url.into(),
        };
        let provider = connection("https://gateway.example/v1/")
            .apply(&mut settings)
            .unwrap();
        assert_eq!(provider.base_url, "https://gateway.example/v1");
        assert_eq!(provider.model, "local-model");
        assert_eq!(settings.monthly_budget, Some(250));
        assert_eq!(settings.retention_days, Some(30));
        let keys = SessionKeys::default();
        keys.lock()
            .unwrap()
            .insert(provider.base_url.clone(), "session-token".into());
        assert_eq!(api_key(&keys, &provider).as_deref(), Some("session-token"));
        let other = connection("https://other.example/v1")
            .apply(&mut settings)
            .unwrap();
        assert_ne!(api_key(&keys, &other).as_deref(), Some("session-token"));
        assert!(
            connection("http://gateway.example/v1")
                .apply(&mut settings)
                .is_err()
        );
        assert!(
            connection("http://127.0.0.1:11434/v1")
                .apply(&mut settings)
                .is_ok()
        );
        assert!(connection("").apply(&mut settings).is_err());
    }

    type Events = Vec<(u64, AgentEvent)>;

    fn collector() -> (Emitter, Arc<Mutex<Events>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        (
            Arc::new(move |turn, event| sink.lock().unwrap().push((turn, event))),
            events,
        )
    }

    fn conversation(prompt: &str) -> Conversation {
        let mut conversation = Conversation::new(SYSTEM_PROMPT, 4);
        conversation.push(Role::User, prompt);
        conversation
    }

    fn request(address: &str) -> Request {
        Request::new(
            Provider {
                base_url: format!("http://{address}/v1"),
                model: "test-model".to_owned(),
            },
            conversation("hello"),
        )
        .unwrap()
    }

    #[test]
    fn connection_probe_classifies_responses_without_echoing_credentials() {
        for (status, body, category) in [
            (200, r#"{"data":[{"id":"test-model"}]}"#, "ok"),
            (200, r#"{"data":[{"id":"different-model"}]}"#, "Modelo:"),
            (401, "secret-for-this-test", "Credencial:"),
            (503, "secret-for-this-test", "Servidor:"),
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let provider = Provider {
                base_url: format!("http://{}/v1", listener.local_addr().unwrap()),
                model: "test-model".into(),
            };
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let request = read_response_headers(&mut io::BufReader::new(&mut stream)).unwrap();
                assert!(request.starts_with("GET /v1/models HTTP/1.1"));
                assert!(request.contains("Authorization: Bearer secret-for-this-test"));
                write!(
                    stream,
                    "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            });
            let result = probe_models(&provider, Some("secret-for-this-test"), None);
            server.join().unwrap();
            if category == "ok" {
                assert!(result.is_ok());
            } else {
                let error = result.unwrap_err();
                assert!(error.starts_with(category));
                assert!(!error.contains("secret-for-this-test"));
            }
        }
    }

    #[test]
    fn done_finishes_without_waiting_for_the_server_to_close() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (finished, observed) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_test_request(&mut stream);
            stream.write_all(b"HTTP/1.1 200 OK\r\n\r\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":7}}\ndata: [DONE]\n").unwrap();
            stream.flush().unwrap();
            observed
                .recv_timeout(Duration::from_secs(5))
                .expect("DONE closes the request before EOF");
        });
        let mut events = Vec::new();
        let usage = send_stream(
            &request(&address.to_string()),
            None,
            None,
            &AtomicBool::new(false),
            &mut |event| events.push(event),
        )
        .unwrap();
        assert_eq!(events, [Event::Done]);
        assert_eq!(usage.unwrap().input_tokens, Some(7));
        finished.send(()).unwrap();
        server.join().unwrap();
    }

    #[test]
    fn an_error_status_reports_the_provider_message() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_test_request(&mut stream);
            stream
                .write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 6\r\n\r\nwrong!")
                .unwrap();
        });
        let error = send_stream(
            &request(&address.to_string()),
            None,
            None,
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .expect_err("must fail");
        server.join().unwrap();
        assert!(error.to_string().contains("HTTP 401"), "{error}");
    }

    fn turn(prompt: &str, project: &Path) -> Arc<Turn> {
        Arc::new(Turn {
            id: 7,
            messages: Mutex::new(vec![Message::new(Role::User, prompt)]),
            cancel: AtomicBool::new(false),
            active: AtomicBool::new(true),
            context: Mutex::new(TurnContext {
                project: project.to_owned(),
                ..TurnContext::default()
            }),
        })
    }

    fn settings(base_url: &str) -> AgentSettings {
        AgentSettings {
            provider: Some("openai".to_owned()),
            model: Some("test-model".to_owned()),
            base_url: Some(base_url.to_owned()),
            ..AgentSettings::default()
        }
    }

    fn deps() -> (TurnDeps, PathBuf) {
        static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("weft-agent-{}-{sequence}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = weft_store::Store::open(&root).expect("store");
        (
            TurnDeps {
                store: Arc::new(Mutex::new(store)),
            },
            root,
        )
    }

    fn listen() -> (TcpListener, String) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock");
        let address = listener.local_addr().expect("local addr").to_string();
        (listener, address)
    }

    fn serve(listener: TcpListener, body: &'static str) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            read_test_request(&mut stream);
            stream.write_all(body.as_bytes()).unwrap();
            stream.flush().unwrap();
        })
    }

    #[test]
    fn a_streaming_turn_records_usage_cost_and_completion() {
        let (deps, root) = deps();
        let project = root.clone();
        let (emitter, events) = collector();
        let turn = turn("hola", &project);
        let (listener, address) = listen();
        let server = serve(
            listener,
            "HTTP/1.1 200 OK\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"hola\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":20,\"prompt_tokens_details\":{\"cached_tokens\":75}}}\n\ndata: [DONE]\n\n",
        );
        let settings = settings(&format!("http://{address}/v1"));
        let provider = turn_provider(&settings).unwrap();
        run_turn(&deps, &turn, &settings, &provider, None, &emitter);
        server.join().unwrap();

        let events = events.lock().unwrap();
        assert!(matches!(events[0], (7, AgentEvent::Started { .. })));
        assert_eq!(
            events[1],
            (
                7,
                AgentEvent::Text {
                    text: "hola".to_owned()
                }
            )
        );
        assert!(matches!(
            events[2],
            (7, AgentEvent::Usage { latency_ms, .. }) if latency_ms <= 5_000
        ));
        assert_eq!(events.last().unwrap(), &(7, AgentEvent::Done));
        assert!(!turn.active.load(Ordering::Acquire));
        let records = deps.store.lock().unwrap().usage_records(10).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].status, "ok");
        assert_eq!(records[0].input_tokens, Some(100));
        assert_eq!(records[0].output_tokens, Some(20));
        assert_eq!(records[0].cached_tokens, Some(75));
        // No rate is configured, so the cost is an explicit unknown.
        assert_eq!(records[0].cost_micro_usd, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_failed_request_is_recorded_and_reported() {
        let (deps, root) = deps();
        let (emitter, events) = collector();
        let turn = turn("hola", &root);
        let (listener, address) = listen();
        let server = serve(
            listener,
            "HTTP/1.1 500 Server Error\r\nContent-Length: 5\r\n\r\noops!",
        );
        let settings = settings(&format!("http://{address}/v1"));
        let provider = turn_provider(&settings).unwrap();
        run_turn(&deps, &turn, &settings, &provider, None, &emitter);
        server.join().unwrap();
        let events = events.lock().unwrap();
        assert!(matches!(
            events.last().unwrap(),
            (7, AgentEvent::Failed { .. })
        ));
        let records = deps.store.lock().unwrap().usage_records(10).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].status, "error");
        assert_eq!(records[0].input_tokens, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancellation_during_a_turn_is_recorded_as_cancelled() {
        let (deps, root) = deps();
        let (emitter, events) = collector();
        let turn = turn("hola", &root);
        let (listener, address) = listen();
        // The server keeps the connection open, so the client can only leave
        // through cancellation, not through EOF.
        let (released, wait) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            read_test_request(&mut stream);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n")
                .unwrap();
            stream.flush().unwrap();
            wait.recv_timeout(Duration::from_secs(5))
                .expect("client leaves through cancellation");
        });
        let settings = settings(&format!("http://{address}/v1"));
        let provider = turn_provider(&settings).unwrap();
        let canceller = {
            let turn = Arc::clone(&turn);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                turn.cancel.store(true, Ordering::Release);
            })
        };
        run_turn(&deps, &turn, &settings, &provider, None, &emitter);
        canceller.join().unwrap();
        released.send(()).unwrap();
        server.join().unwrap();
        let events = events.lock().unwrap();
        assert!(
            matches!(events.last().unwrap(), (7, AgentEvent::Failed { message } ) if message == "cancelada")
        );
        let records = deps.store.lock().unwrap().usage_records(10).unwrap();
        assert!(records.iter().all(|record| record.status == "cancelled"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tools_read_only_inside_the_project_and_proposals_end_the_turn() {
        let (_deps, root) = deps();
        std::fs::create_dir_all(root.join("project/src")).unwrap();
        std::fs::write(root.join("project/src/main.rs"), "fn main() {}").unwrap();
        let project = root.join("project");
        let (emitter, events) = collector();
        let turn = turn("lista", &project);
        let call = ToolCall {
            id: "call_1".to_owned(),
            name: "read_file".to_owned(),
            arguments: r#"{"path":"src/main.rs"}"#.to_owned(),
        };
        let output = panel_call(&turn, &call, &emitter).unwrap().unwrap();
        assert_eq!(output, "fn main() {}");
        let outside = ToolCall {
            id: "call_2".to_owned(),
            name: "read_file".to_owned(),
            arguments: r#"{"path":"../informe.txt"}"#.to_owned(),
        };
        let output = panel_call(&turn, &outside, &emitter).unwrap().unwrap();
        assert!(output.contains("error:"), "{output}");
        let proposal = ToolCall {
            id: "call_3".to_owned(),
            name: "propose_command".to_owned(),
            arguments: r#"{"command":"cargo test","reason":"verificar"}"#.to_owned(),
        };
        assert!(panel_call(&turn, &proposal, &emitter).unwrap().is_none());
        assert!(!turn.active.load(Ordering::Acquire));
        let events = events.lock().unwrap();
        assert!(matches!(
            events.last().unwrap(),
            (7, AgentEvent::Proposal { command, .. }) if command == "cargo test"
        ));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_full_turn_with_tools_runs_read_only_calls_and_finishes() {
        let (deps, root) = deps();
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = 'demo'\n").unwrap();
        let (emitter, events) = collector();
        let turn = Arc::new(Turn {
            id: 9,
            messages: Mutex::new(vec![Message::new(Role::User, "resume el proyecto")]),
            cancel: AtomicBool::new(false),
            active: AtomicBool::new(true),
            context: Mutex::new(TurnContext {
                project: root.clone(),
                recent: vec!["cargo build".to_owned()],
                ..TurnContext::default()
            }),
        });
        // Round 1 returns a tool call; round 2 answers and finishes. The mock
        // serves two sequential requests on two connections.
        let body = "HTTP/1.1 200 OK\r\n\r\ndata: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"list_dir\",\"arguments\":\"{\\\"path\\\":\\\".\\\"}\"}}]}}]}\n\ndata: [DONE]\n\n";
        let (listener, address) = listen();
        let server = std::thread::spawn(move || {
            for body in [
                body,
                "HTTP/1.1 200 OK\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"listo\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":30,\"completion_tokens\":5}}\n\ndata: [DONE]\n\n",
            ] {
                let (mut stream, _) = listener.accept().expect("accept");
                read_test_request(&mut stream);
                stream.write_all(body.as_bytes()).unwrap();
                stream.flush().unwrap();
            }
        });
        let settings = settings(&format!("http://{address}/v1"));
        let provider = turn_provider(&settings).unwrap();
        run_turn(&deps, &turn, &settings, &provider, None, &emitter);
        server.join().unwrap();
        let events = events.lock().unwrap();
        assert!(events.iter().any(
            |(_, event)| matches!(event, AgentEvent::Tool { name, .. } if name == "list_dir")
        ));
        assert!(
            events
                .iter()
                .any(|(_, event)| matches!(event, AgentEvent::Text { text } if text == "listo"))
        );
        assert_eq!(events.last().unwrap(), &(9, AgentEvent::Done));
        let records = deps.store.lock().unwrap().usage_records(10).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].conversation, "9");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn retry_resends_the_last_user_prompt_without_duplicating_it() {
        let (deps, root) = deps();
        let (emitter, events) = collector();
        let turn = turn("hola", &root);
        let (listener, address) = listen();
        let server = serve(
            listener,
            "HTTP/1.1 200 OK\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n",
        );
        let first = settings(&format!("http://{address}/v1"));
        let provider = turn_provider(&first).unwrap();
        run_turn(&deps, &turn, &first, &provider, None, &emitter);
        server.join().unwrap();
        // The last message is the assistant's answer, so a retry appends the
        // prompt again and the conversation keeps both.
        {
            let mut messages = turn.messages.lock().unwrap();
            if !messages.last().is_some_and(|m| m.role == Role::User) {
                let prompt = last_user_prompt(&messages).unwrap();
                messages.push(Message::new(Role::User, prompt));
            }
        }
        let (listener, address) = listen();
        let server = serve(
            listener,
            "HTTP/1.1 200 OK\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"otra\"}}]}\n\ndata: [DONE]\n\n",
        );
        let second = settings(&format!("http://{address}/v1"));
        let provider = turn_provider(&second).unwrap();
        run_turn(&deps, &turn, &second, &provider, None, &emitter);
        server.join().unwrap();
        let messages = turn.messages.lock().unwrap();
        let user_prompts = messages.iter().filter(|m| m.role == Role::User).count();
        assert_eq!(user_prompts, 2);
        assert!(messages.iter().any(|m| m.content == "otra"));
        let events = events.lock().unwrap();
        assert_eq!(events.last().unwrap(), &(7, AgentEvent::Done));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cost_estimates_use_the_latest_rate_and_explicit_unknown_states() {
        let today = "2026-06-15";
        let rates = vec![
            AgentRate {
                model: "m".to_owned(),
                input_per_1k: 1_000,
                output_per_1k: 2_000,
                since: "2026-01-01".to_owned(),
            },
            AgentRate {
                model: "m".to_owned(),
                input_per_1k: 1_500,
                output_per_1k: 6_000,
                since: "2026-06-01".to_owned(),
            },
            AgentRate {
                model: "*".to_owned(),
                input_per_1k: 10,
                output_per_1k: 10,
                since: String::new(),
            },
        ];
        let usage = TokenUsage {
            input_tokens: Some(2_000),
            output_tokens: Some(1_000),
            ..TokenUsage::default()
        };
        // 2000 * 1500/1000 + 1000 * 6000/1000 = 3000 + 6000 micro-USD.
        assert_eq!(estimate_cost(&rates, today, "m", &usage), Some(9_000));
        assert_eq!(
            estimate_cost(&rates, "2026-05-01", "m", &usage),
            Some(4_000)
        );
        assert_eq!(estimate_cost(&rates, today, "otro", &usage), Some(30));
        assert_eq!(
            estimate_cost(&rates, today, "m", &TokenUsage::default()),
            None,
            "sin tokens el coste es desconocido, no cero"
        );
        assert_eq!(estimate_cost(&[], today, "m", &usage), None);
    }

    #[test]
    fn dates_round_trip_between_days_and_civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(month_start("2026-06-15"), Some(1_780_272_000));
        assert_eq!(month_start("1970-01-01"), Some(0));
        assert_eq!(month_start("malo"), None);
    }

    fn read_test_request(stream: &mut TcpStream) {
        let mut reader = io::BufReader::new(&mut *stream);
        let head = read_response_headers(&mut reader).unwrap();
        HttpBody::new(reader, &head)
            .unwrap()
            .read_to_end(&mut Vec::new())
            .unwrap();
    }
}
