use crate::{Message as Ui, terminal::Screen, workspace};
use iced::{Task, futures::channel::mpsc};
fn spawn_worker(work: impl FnOnce() + Send + 'static) {
    std::thread::spawn(work);
}
include!("../../shared/agent.rs");

#[derive(Default)]
pub struct Chat {
    pub input: iced::widget::text_editor::Content,
    pub model: Option<String>,
    pub key_present: bool,
    pub connection: [String; 4],
    pub turns: Vec<(String, String)>,
    pub error: Option<String>,
    pub busy: bool,
    pub confirm_clear: bool,
    pub tools: bool,
    pub pending: Option<(String, String)>,
    pub records: Vec<UsageRecord>,
    pub usage: crate::usage::Usage,
    agent: Option<DesktopAgent>,
    id: Option<u64>,
}
impl Chat {
    pub fn provider() -> Result<Provider, String> {
        turn_provider(
            &Config::load(workspace::config())
                .map_err(|e| e.to_string())?
                .agent,
        )
    }
    fn init(&mut self) -> Result<&DesktopAgent, String> {
        if self.agent.is_none() {
            let store = Arc::new(Mutex::new(
                weft_store::Store::open(workspace::profile()).map_err(|e| e.to_string())?,
            ));
            prune_usage(&store, &workspace::config());
            self.agent = Some(DesktopAgent::new(
                store,
                Arc::new(SettingsPath(workspace::config())),
                Arc::default(),
            ));
        }
        self.agent.as_ref().ok_or("Agente no disponible".into())
    }
    pub fn refresh(&mut self) {
        self.confirm_clear = false;
        match self.init().and_then(DesktopAgent::usage) {
            Ok(rows) => {
                let month = month_start(&today_date()).unwrap_or_default();
                let budget = Config::load(workspace::config())
                    .ok()
                    .and_then(|cfg| cfg.agent.monthly_budget);
                self.usage.load(&rows, month, budget);
                self.records = rows;
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn clear_usage(&mut self) {
        if !self.confirm_clear {
            self.confirm_clear = true;
            return;
        }
        self.confirm_clear = false;
        if let Err(e) = self.init().and_then(DesktopAgent::clear_usage) {
            self.error = Some(e)
        }
        self.refresh()
    }
    pub fn reset(&mut self, tools: bool) {
        self.tools = tools;
        self.turns.clear();
        self.pending = None;
        self.id = None;
        self.error = None;
        if let Some(a) = &self.agent
            && let Ok(mut turns) = a.turns.lock()
        {
            turns.clear()
        }
    }
    fn start(&mut self, op: impl FnOnce(&DesktopAgent, Emitter) -> Result<(), String>) -> Task<Ui> {
        if self.busy {
            return Task::none();
        }
        let (tx, rx) = mpsc::channel(32);
        let emitter: Emitter = Arc::new(move |_, e| {
            use iced::futures::SinkExt;
            let _ = pollster::block_on(tx.clone().send(Ui::Agent(e)));
        });
        match self.init().and_then(|a| op(a, emitter)) {
            Err(e) => {
                self.error = Some(e);
                Task::none()
            }
            Ok(()) => {
                self.busy = true;
                self.error = None;
                self.pending = None;
                Task::stream(rx)
            }
        }
    }
    pub fn send(&mut self, screen: &Screen) -> Task<Ui> {
        if self.busy || self.pending.is_some() || self.input.text().trim().is_empty() {
            return Task::none();
        }
        let prompt = self.input.text();
        let tools = self.tools;
        let id = self.id;
        let result = self.init().and_then(|a| {
            let project = tools.then(|| screen.directory.clone());
            let recent = if tools {
                screen
                    .term
                    .blocks
                    .iter()
                    .rev()
                    .take(100)
                    .map(|b| b.command.clone())
                    .collect()
            } else {
                vec![]
            };
            let view = if tools {
                screen.copy_text()
            } else {
                String::new()
            };
            let id = a.prompt(id, prompt.clone(), project, Some(1), recent, view)?;
            a.turn(id)?
                .context
                .lock()
                .map_err(|_| "Contexto no disponible")?
                .tools_disabled = !tools;
            *a.sessions.0.lock().map_err(|_| "Terminal no disponible")? =
                screen.input.as_ref().map(Arc::downgrade);
            Ok(id)
        });
        match result {
            Err(e) => {
                self.error = Some(e);
                Task::none()
            }
            Ok(id) => {
                self.id = Some(id);
                self.input = Default::default();
                self.turns.push((prompt, String::new()));
                self.start(|a, e| a.spawn(e).map(|_| ()))
            }
        }
    }
    pub fn decide(&mut self, ok: bool) -> Task<Ui> {
        let Some(id) = self.id else {
            return Task::none();
        };
        let Some((command, _)) = &self.pending else {
            return Task::none();
        };
        if ok && (!self.tools || command.chars().any(char::is_control)) {
            self.error = Some("Orden con caracteres de control o herramientas desactivadas".into());
            return Task::none();
        }
        self.start(move |a, e| a.decide(e, id, ok))
    }
    pub fn retry(&mut self) -> Task<Ui> {
        if let Some(id) = self.id
            && self.pending.is_none()
        {
            self.start(move |a, e| a.retry(e, id))
        } else {
            Task::none()
        }
    }
    pub fn stop(&mut self) {
        if let (Some(a), Some(id)) = (&self.agent, self.id) {
            let _ = a.cancel(id);
        }
    }
    pub fn event(&mut self, event: AgentEvent) {
        match event {
            AgentEvent::Text { text } => {
                if let Some((_, r)) = self.turns.last_mut() {
                    r.push_str(&text)
                }
            }
            AgentEvent::Tool { name, output } => {
                if let Some((_, r)) = self.turns.last_mut() {
                    r.push_str(&format!("\n{name}\n{output}\n"))
                }
            }
            AgentEvent::Proposal { command, reason } => {
                self.busy = false;
                self.pending = Some((command, reason))
            }
            AgentEvent::Failed { message } => {
                self.busy = false;
                self.error = Some(message)
            }
            AgentEvent::Done => self.busy = false,
            _ => {}
        }
    }
}
impl Chat {
    pub fn load_connection(&mut self) {
        self.connection = Default::default();
        self.key_present = false;
        if let Ok(cfg) = Config::load(workspace::config()) {
            self.key_present = turn_provider(&cfg.agent).ok().is_some_and(|server| {
                self.agent.as_ref().is_some_and(|agent| {
                    agent
                        .keys
                        .lock()
                        .is_ok_and(|keys| keys.contains_key(&server.base_url))
                })
            });
            self.connection = [
                cfg.agent.provider.unwrap_or_else(|| "openai".into()),
                cfg.agent.model.unwrap_or_default(),
                cfg.agent.base_url.unwrap_or_default(),
                String::new(),
            ];
        }
    }
    pub fn edit_connection(&mut self, index: usize, value: String) {
        if self.connection[index] == value {
            return;
        }
        if index == 0 {
            self.connection[1].clear();
            self.connection[2].clear();
        }
        if matches!(index, 0 | 2) {
            self.connection[3].clear();
            self.key_present = false;
        }
        self.connection[index] = value;
    }
    pub fn save_connection(&mut self, remove: bool) -> Result<(), String> {
        if self.busy || self.pending.is_some() {
            return Err("Termina el turno antes de cambiar de proveedor".into());
        }
        let [provider, model, base_url, key] = self.connection.clone();
        if !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("Clave no válida".into());
        }
        let agent = self.init()?;
        let path = &agent.config.0;
        let mut cfg = agent.load_config()?;
        let server = AgentConnection {
            provider,
            model,
            base_url,
        }
        .apply(&mut cfg.agent)?;
        self.key_present = {
            let mut keys = agent.keys.lock().map_err(|_| "Claves no disponibles")?;
            cfg.save(path).map_err(|e| e.to_string())?;
            if remove {
                keys.remove(&server.base_url);
            } else if !key.is_empty() {
                keys.insert(server.base_url.clone(), key);
            }
            keys.contains_key(&server.base_url)
        };
        self.connection[3].clear();
        self.reset(false);
        Ok(())
    }
    pub fn probe(&mut self) -> Task<Ui> {
        let result = self.init().and_then(|agent| {
            let config = agent.load_config()?;
            let provider = turn_provider(&config.agent)?;
            let key = api_key(&agent.keys, &provider);
            Ok((provider, key, config.agent.ca_file))
        });
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(
                result
                    .and_then(|(p, k, ca)| probe_models(&p, k.as_deref(), ca.as_deref()))
                    .unwrap_or_else(|e| e),
            );
        });
        Task::perform(
            async move { rx.await.unwrap_or_else(|_| "Prueba interrumpida".into()) },
            Ui::ProbeResult,
        )
    }
}
pub fn stamp(at: u64) -> String {
    let (year, month, day) = civil_from_days((at / 86400) as i64);
    format!(
        "{year}-{month:02}-{day:02} {:02}:{:02} UTC",
        at / 3600 % 24,
        at / 60 % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_key_survives_model_changes_until_explicit_removal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let store = weft_store::Store::open(dir.path()).unwrap();
        let agent = DesktopAgent::new(
            Arc::new(Mutex::new(store)),
            Arc::new(SettingsPath(path.clone())),
            Arc::default(),
        );
        let keys = agent.keys.clone();
        let mut chat = Chat {
            agent: Some(agent),
            connection: [
                "custom".into(),
                "one".into(),
                "http://localhost:1234/v1".into(),
                "test-session-key".into(),
            ],
            ..Default::default()
        };
        chat.save_connection(false).unwrap();
        assert!(chat.connection[3].is_empty());
        assert!(
            !std::fs::read_to_string(path)
                .unwrap()
                .contains("test-session-key")
        );
        chat.edit_connection(1, "two".into());
        chat.save_connection(false).unwrap();
        assert_eq!(
            keys.lock().unwrap()["http://localhost:1234/v1"],
            "test-session-key"
        );
        chat.edit_connection(3, "never-forward".into());
        chat.edit_connection(2, "http://localhost:4567/v1".into());
        assert!(chat.connection[3].is_empty());
        chat.save_connection(false).unwrap();
        assert!(!chat.key_present);
        chat.edit_connection(2, "http://localhost:1234/v1".into());
        chat.save_connection(false).unwrap();
        assert!(chat.key_present);
        chat.save_connection(true).unwrap();
        assert!(keys.lock().unwrap().is_empty());
    }
    #[test]
    fn chat_only_cannot_read_or_propose() {
        let turn = Arc::new(Turn {
            id: 1,
            messages: Mutex::default(),
            cancel: false.into(),
            active: true.into(),
            context: Mutex::new(TurnContext {
                tools_disabled: true,
                scrollback: "private".into(),
                ..Default::default()
            }),
        });
        let emit: Emitter = Arc::new(|_, _| panic!("unexpected event"));
        for name in ["scrollback", "propose_command", "read_file"] {
            let call = ToolCall {
                id: "1".into(),
                name: name.into(),
                arguments: "{}".into(),
            };
            assert_eq!(
                panel_call(&turn, &call, &emit).unwrap().as_deref(),
                Some("Tools disabled")
            );
        }
    }
    #[test]
    fn proposals_stop_before_execution_and_closed_panes_are_not_retained() {
        let mut chat = Chat {
            busy: true,
            tools: true,
            ..Default::default()
        };
        chat.event(AgentEvent::Proposal {
            command: "pwd".into(),
            reason: "location".into(),
        });
        assert!(chat.pending.is_some() && !chat.busy);
        let sessions = DesktopSessions::default();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let owner = Arc::new(tx);
        *sessions.0.lock().unwrap() = Some(Arc::downgrade(&owner));
        assert!(rx.try_recv().is_err());
        sessions.input(1, "pwd\r").unwrap();
        assert_eq!(rx.recv().unwrap(), b"pwd\r");
        drop(owner);
        assert!(sessions.input(1, "pwd\r").is_err());
    }
}
