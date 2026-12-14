//! Streaming assistant for the desktop host.
//!
//! `weft-agent` owns the protocol, the conversation model and the approval
//! gate. This module owns the transport, the turn loop, the events the
//! WebView receives and the usage ledger: every provider request is recorded
//! with its tokens, latency, status and estimated cost, so the usage view
//! can add up exactly what was sent.

fn spawn_worker(work: impl FnOnce() + Send + 'static) {
    tauri::async_runtime::spawn_blocking(work);
}

include!("../../shared/agent.rs");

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
