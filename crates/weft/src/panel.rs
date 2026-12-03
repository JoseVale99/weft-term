//! Side panel for the assistant, shared by both front-ends.
//!
//! The panel owns a worker thread that streams one turn. The UI thread only
//! drains events, so a slow provider never blocks drawing or input. Proposals
//! are never executed by the worker: the panel asks and the user answers.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use crate::agent::ChatEvent;

/// One panel entry.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    You(String),
    Agent(String),
    Tool(String, String),
    Proposal {
        command: String,
        reason: String,
        answer: Option<bool>,
    },
    Error(String),
}

/// The open assistant panel.
#[derive(Debug)]
pub struct Panel {
    entries: Vec<Entry>,
    input: String,
    busy: bool,
    notice: String,
    receiver: Option<Receiver<ChatEvent>>,
    cancel: Arc<AtomicBool>,
    last_prompt: Option<String>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            input: String::new(),
            busy: false,
            notice: String::new(),
            receiver: None,
            cancel: Arc::new(AtomicBool::new(false)),
            last_prompt: None,
        }
    }
}

impl Panel {
    /// Starts an empty panel.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a turn is still streaming.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Appends one printable character.
    pub fn push(&mut self, text: &str) {
        self.input.push_str(text);
    }

    /// Removes the last character.
    pub fn backspace(&mut self) {
        self.input.pop();
    }

    /// Command waiting for an answer, if any.
    #[must_use]
    pub fn proposal(&self) -> Option<&str> {
        self.entries.iter().rev().find_map(|entry| match entry {
            Entry::Proposal {
                command,
                answer: None,
                ..
            } => Some(command.as_str()),
            _ => None,
        })
    }

    /// Sends the typed prompt through a worker thread.
    pub fn submit(&mut self, recent: Vec<String>, scrollback: String) -> io::Result<()> {
        if self.busy {
            self.notice = "espera la respuesta o cancelala con Esc".to_owned();
            return Ok(());
        }
        let prompt = self.input.trim().to_owned();
        if prompt.is_empty() {
            return Ok(());
        }
        let agent = match crate::load_agent() {
            Ok(agent) => agent,
            Err(error) => {
                self.notice = format!("configura el agente: {error}");
                return Ok(());
            }
        };
        self.start(agent, prompt, recent, scrollback);
        Ok(())
    }

    fn start(
        &mut self,
        agent: weft_config::Agent,
        prompt: String,
        recent: Vec<String>,
        scrollback: String,
    ) {
        self.input.clear();
        self.notice.clear();
        self.entries.push(Entry::You(prompt.clone()));
        self.last_prompt = Some(prompt.clone());
        self.busy = true;
        self.cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        let cancel = Arc::clone(&self.cancel);
        let ca_file = agent.ca_file.clone();
        thread::spawn(move || {
            let mut sink = |event: ChatEvent| {
                let _ = sender.send(event);
            };
            let result = crate::agent::chat_stream(
                &agent,
                &prompt,
                ca_file.as_deref(),
                &recent,
                &scrollback,
                &cancel,
                &mut sink,
            );
            if let Err(error) = result {
                sink(ChatEvent::Failed(error.to_string()));
            }
        });
    }

    /// Drains worker events into the transcript.
    pub fn poll(&mut self) {
        let Some(receiver) = self.receiver.as_ref() else {
            return;
        };
        let mut received = Vec::new();
        let mut finished = false;
        loop {
            match receiver.try_recv() {
                Ok(event) => received.push(event),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }
        for event in received {
            self.apply(event);
        }
        if finished && self.busy {
            self.busy = false;
            self.entries.push(Entry::Error(
                "the assistant worker stopped unexpectedly".to_owned(),
            ));
        }
        if finished {
            self.receiver = None;
        }
    }

    fn apply(&mut self, event: ChatEvent) {
        match event {
            ChatEvent::Text(chunk) => {
                if let Some(Entry::Agent(text)) = self.entries.last_mut() {
                    text.push_str(&chunk);
                } else {
                    self.entries.push(Entry::Agent(chunk));
                }
            }
            ChatEvent::Tool(name, output) => {
                self.entries.push(Entry::Tool(name, output));
            }
            ChatEvent::Proposal { command, reason } => {
                self.busy = false;
                self.receiver = None;
                self.entries.push(Entry::Proposal {
                    command,
                    reason,
                    answer: None,
                });
            }
            ChatEvent::Done => {
                self.busy = false;
                self.receiver = None;
            }
            ChatEvent::Failed(message) => {
                self.busy = false;
                self.receiver = None;
                if message == "cancelled" {
                    self.notice = "cancelado".to_owned();
                } else {
                    self.entries.push(Entry::Error(message));
                }
            }
        }
    }

    /// Cancels the turn in flight.
    pub fn cancel(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if self.busy {
            self.busy = false;
            self.receiver = None;
            self.notice = "cancelado".to_owned();
        }
    }

    /// Repeats the last prompt with a fresh snapshot.
    pub fn retry(&mut self, recent: Vec<String>, scrollback: String) -> io::Result<()> {
        if self.busy {
            self.notice = "wait for the answer before retrying".to_owned();
            return Ok(());
        }
        let Some(prompt) = self.last_prompt.clone() else {
            self.notice = "there is nothing to retry".to_owned();
            return Ok(());
        };
        let agent = match crate::load_agent() {
            Ok(agent) => agent,
            Err(error) => {
                self.notice = format!("configura el agente: {error}");
                return Ok(());
            }
        };
        self.start(agent, prompt, recent, scrollback);
        Ok(())
    }

    /// Answers the pending proposal, running it only when approved.
    pub fn approve(&mut self, run: bool) {
        let mut command = None;
        for entry in self.entries.iter_mut().rev() {
            if let Entry::Proposal {
                command: proposed,
                answer,
                ..
            } = entry
                && answer.is_none()
            {
                *answer = Some(run);
                command = Some(proposed.clone());
                break;
            }
        }
        let Some(command) = command else {
            return;
        };
        if !run {
            self.notice = "comando rechazado".to_owned();
            return;
        }
        match crate::repl::execute(&command) {
            Ok(block) => {
                self.notice = format!("exit {} en {} ms", block.code, block.elapsed_ms);
                self.entries
                    .push(Entry::Tool("proposal".to_owned(), self.notice.clone()));
            }
            Err(error) => {
                self.entries.push(Entry::Error(error.to_string()));
            }
        }
    }

    /// Lines the front-end paints, oldest first.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for entry in &self.entries {
            match entry {
                Entry::You(text) => lines.push(format!("> {text}")),
                Entry::Agent(text) => {
                    for line in text.lines() {
                        lines.push(format!("  {line}"));
                    }
                }
                Entry::Tool(name, output) => {
                    let first = output.lines().next().unwrap_or_default();
                    lines.push(format!("· {name}: {first}"));
                }
                Entry::Proposal {
                    command,
                    reason,
                    answer,
                } => {
                    if !reason.is_empty() {
                        lines.push(format!("  {reason}"));
                    }
                    match answer {
                        None => {
                            lines.push(format!("propose: {command}"));
                            lines.push("run it? [y/N]".to_owned());
                        }
                        Some(true) => lines.push(format!("ran: {command}")),
                        Some(false) => lines.push(format!("rejected: {command}")),
                    }
                }
                Entry::Error(message) => lines.push(format!("error: {message}")),
            }
        }
        if self.busy {
            lines.push("· pensando...".to_owned());
        }
        if !self.notice.is_empty() {
            lines.push(format!("weft: {}", self.notice));
        }
        let hint = if self.proposal().is_some() {
            "[y] run [n] reject"
        } else {
            "Enter send | Esc cancel/close | Ctrl-R retry"
        };
        lines.push(format!("weft> {}{hint}", self.input));
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proposal() -> Entry {
        Entry::Proposal {
            command: "echo hello".to_owned(),
            reason: "say hello".to_owned(),
            answer: None,
        }
    }

    #[test]
    fn a_proposal_waits_for_an_answer() {
        let mut panel = Panel::new();
        panel.entries.push(proposal());
        assert_eq!(panel.proposal(), Some("echo hello"));
        assert!(panel.lines().iter().any(|line| line == "run it? [y/N]"));

        panel.approve(false);
        assert_eq!(panel.proposal(), None);
        assert!(panel.lines().iter().any(|line| line.contains("rejected")));
    }

    #[test]
    fn a_retry_without_a_prompt_is_harmless() {
        let mut panel = Panel::new();
        panel.retry(Vec::new(), String::new()).unwrap();
        assert!(panel.notice.contains("nothing to retry"));
        assert!(!panel.is_busy());
    }

    #[test]
    fn lines_always_end_with_the_prompt() {
        let mut panel = Panel::new();
        panel.push("hola");
        let lines = panel.lines();
        assert!(
            lines
                .last()
                .is_some_and(|line| line.starts_with("weft> hola"))
        );
    }
}
