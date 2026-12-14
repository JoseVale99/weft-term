use crate::{Message, workspace};
use iced::{
    Task,
    futures::{SinkExt, channel::mpsc},
};
use std::{
    io::{BufRead, BufReader, Read},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use weft_agent::{Conversation, Event, Provider, Request, Role, StreamParser, TokenUsage};
#[derive(Default)]
pub struct Chat {
    pub input: String,
    pub turns: Vec<(String, String)>,
    pub cancel: Option<Arc<AtomicBool>>,
    pub error: Option<String>,
    pub requests: usize,
    pub tokens: u64,
    pub measured: usize,
}
impl Chat {
    pub fn provider() -> Result<Provider, String> {
        let cfg = weft_config::Config::load(workspace::config())
            .map_err(|e| e.to_string())?
            .agent;
        let name = cfg.provider.as_deref().unwrap_or("openai");
        let model = cfg
            .model
            .filter(|v| !v.is_empty())
            .ok_or("Configura agent.model en config.toml")?;
        if !weft_agent::ProviderKind::from_name(name).speaks_openai() {
            return Err("Se necesita un proveedor compatible con OpenAI".into());
        }
        Ok(Provider::for_name(name, model, cfg.base_url))
    }
    pub fn send(&mut self) -> Task<Message> {
        if self.input.trim().is_empty() || self.cancel.is_some() {
            return Task::none();
        }
        let provider = match Self::provider() {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                return Task::none();
            }
        };
        if self.input.len() > 32768 {
            self.error = Some("El mensaje supera los 32 KiB".into());
            return Task::none();
        }
        let mut history = Conversation::new(
            "You are Weft's terminal assistant. Provide explanations only. You cannot run commands.",
            25,
        );
        for (question, reply) in self.turns.iter().filter(|(_, r)| !r.is_empty()) {
            history.push(Role::User, question);
            history.push(Role::Assistant, reply);
        }
        history.push(Role::User, &self.input);
        let req = match Request::new(provider, history) {
            Ok(req) => req,
            Err(e) => {
                self.error = Some(e.to_string());
                return Task::none();
            }
        };
        let (mut sender, rx) = mpsc::channel(32);
        let stop = Arc::new(AtomicBool::new(false));
        self.cancel = Some(stop.clone());
        self.error = None;
        self.turns
            .push((std::mem::take(&mut self.input), String::new()));
        self.requests += 1;
        std::thread::spawn(move || {
            let result = stream(req, &stop, |s| {
                pollster::block_on(sender.send(Message::Delta(s))).is_ok()
            });
            let _ = pollster::block_on(sender.send(Message::Reply(result)));
        });
        Task::stream(rx)
    }
}
fn stream(
    request: Request,
    stop: &AtomicBool,
    send: impl FnMut(String) -> bool,
) -> Result<Option<TokenUsage>, String> {
    let url = request.endpoint();
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(90)))
            .max_redirects(0)
            .build(),
    );
    let mut http = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    let key = std::env::var("WEFT_API_KEY").ok().or_else(|| {
        url.starts_with("https://api.openai.com/")
            .then(|| std::env::var("OPENAI_API_KEY").ok())
            .flatten()
    });
    if let Some(key) = key.filter(|v| !v.is_empty()) {
        if !url.starts_with("https://") {
            return Err("Se requiere HTTPS para enviar una clave".into());
        }
        http = http.header("Authorization", format!("Bearer {key}"));
    }
    let mut body: serde_json::Value =
        serde_json::from_str(&request.body_with_usage()).map_err(|e| e.to_string())?;
    if let Some(object) = body.as_object_mut() {
        object.remove("tools");
    }
    let mut response = http.send(body.to_string()).map_err(|e| e.to_string())?;
    parse(response.body_mut().as_reader(), stop, send)
}
fn parse(
    reader: impl Read,
    stop: &AtomicBool,
    mut send: impl FnMut(String) -> bool,
) -> Result<Option<TokenUsage>, String> {
    let mut parser = StreamParser::new();
    let mut data = BufReader::new(reader.take(4 * 1024 * 1024));
    let mut line = String::new();
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("Respuesta cancelada".into());
        }
        line.clear();
        if data.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err("El proveedor cerró la respuesta antes de terminar".into());
        }
        for event in parser.push(&line).map_err(|e| e.to_string())? {
            match event {
                Event::Text(s) => {
                    if !send(s) {
                        return Err("Sesión cerrada".into());
                    }
                }
                Event::Done => return Ok(parser.usage()),
                Event::ToolCall(_) => {
                    return Err("Las herramientas están desactivadas en el chat nativo".into());
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stream_tracks_text_usage_and_cancellation() {
        let input=b"data: {\"choices\":[{\"delta\":{\"content\":\"hola\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"total_tokens\":7}}\n\ndata: [DONE]\n\n";
        let mut reply = String::new();
        let usage = parse(&input[..], &AtomicBool::new(false), |s| {
            reply.push_str(&s);
            true
        })
        .unwrap()
        .unwrap();
        assert_eq!(reply, "hola");
        assert_eq!(usage.total_tokens, Some(7));
        assert!(parse(&input[..], &AtomicBool::new(true), |_| true).is_err());
    }
}
