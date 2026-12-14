use crate::Message;
use iced::{
    Task,
    futures::{SinkExt, channel::mpsc},
    keyboard::{Key, Modifiers, key::Named},
    widget::{canvas, pane_grid::Pane},
};
use pollster::block_on;
use std::{
    io::{self, Read, Write},
    sync::mpsc::{SyncSender, sync_channel},
    thread,
};
use weft_term::{Session, Terminal};

pub struct Screen {
    pub term: Terminal,
    session: Option<Session>,
    input: Option<SyncSender<Vec<u8>>>,
    pub directory: String,
    pub offset: usize,
    pub cache: canvas::Cache,
    pub error: Option<String>,
}

impl Screen {
    pub fn new() -> Self {
        Self {
            term: Terminal::new(80, 24),
            session: None,
            input: None,
            directory: String::new(),
            offset: 0,
            cache: canvas::Cache::default(),
            error: None,
        }
    }
    pub fn start(&mut self, id: Pane) -> Task<Message> {
        match self.spawn(id) {
            Ok(task) => task,
            Err(e) => {
                self.error = Some(e.to_string());
                Task::none()
            }
        }
    }
    fn spawn(&mut self, id: Pane) -> io::Result<Task<Message>> {
        let shell = std::env::var("SHELL")
            .unwrap_or_else(|_| if cfg!(windows) { "cmd.exe" } else { "/bin/sh" }.into());
        let session = Session::spawn_stamped(
            &shell,
            &[],
            80,
            24,
            &[
                ("TERM", "xterm-256color".into()),
                ("COLORTERM", "truecolor".into()),
            ],
        )?;
        let mut reader = session.try_clone_master()?;
        let mut writer = session.try_clone_writer()?;
        let (input, rx) = sync_channel::<Vec<u8>>(128);
        let (mut tx, output) = mpsc::channel(8);
        let mut errors = tx.clone();
        thread::Builder::new()
            .name("iced-input".into())
            .spawn(move || {
                for bytes in rx {
                    if let Err(e) = writer.write_all(&bytes) {
                        let _ = block_on(errors.send(Message::Ended(id, e.to_string())));
                        break;
                    }
                }
            })?;
        thread::Builder::new()
            .name("iced-output".into())
            .spawn(move || {
                let mut buf = [0; 16384];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if block_on(tx.send(Message::Output(id, buf[..n].to_vec()))).is_err() {
                                return;
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                let _ = block_on(tx.send(Message::Ended(id, "Sesión terminada".into())));
            })?;
        self.input = Some(input);
        self.session = Some(session);
        Ok(Task::stream(output))
    }
    pub fn end(&mut self, reason: String) {
        self.input = None;
        self.session = None;
        self.error = Some(reason);
        self.cache.clear();
    }
    pub fn write(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if let Some(tx) = &self.input
            && let Err(err) = tx.try_send(bytes)
        {
            self.error = Some(err.to_string());
        }
    }
    pub fn feed(&mut self, data: &[u8]) {
        let reply = self.term.feed(data);
        for event in self.term.take_events() {
            if let weft_term::Event::Cwd(uri) = event {
                self.directory = weft_term::osc::cwd_from_uri(&uri);
            }
        }
        self.write(reply);
        self.offset = self.offset.min(self.term.grid.history_len());
        self.cache.clear();
    }
    pub fn resize(&mut self, cols: usize, rows: usize) {
        if (cols, rows) == (self.term.grid.cols(), self.term.grid.rows()) {
            return;
        }
        if let Some(s) = &self.session
            && let Err(e) = s.resize(cols, rows)
        {
            self.error = Some(e.to_string());
            return;
        }
        self.term.resize(cols, rows);
        self.offset = self.offset.min(self.term.grid.history_len());
        self.cache.clear();
    }
    pub fn scroll(&mut self, n: isize) {
        self.offset = self
            .offset
            .saturating_add_signed(n)
            .min(self.term.grid.history_len());
        self.cache.clear();
    }
}

pub fn encode(key: Key<&str>, mods: Modifiers, text: Option<&str>) -> Vec<u8> {
    let value = match key {
        Key::Named(n) => match n {
            Named::Enter => "\r",
            Named::Backspace => "\x7f",
            Named::Escape => "\x1b",
            Named::Tab if mods.shift() => "\x1b[Z",
            Named::Tab => "\t",
            Named::ArrowLeft => "\x1b[D",
            Named::ArrowRight => "\x1b[C",
            Named::ArrowUp => "\x1b[A",
            Named::ArrowDown => "\x1b[B",
            Named::Home => "\x1b[H",
            Named::End => "\x1b[F",
            Named::Delete => "\x1b[3~",
            Named::Insert => "\x1b[2~",
            Named::PageUp => "\x1b[5~",
            Named::PageDown => "\x1b[6~",
            Named::Space if mods.control() => return vec![0],
            _ => text.unwrap_or_default(),
        },
        Key::Character(c) if mods.control() && c.len() == 1 => {
            let ch = c.as_bytes()[0].to_ascii_uppercase();
            if (64..=95).contains(&ch) {
                return vec![ch & 31];
            } else {
                return vec![];
            }
        }
        _ => text.unwrap_or_default(),
    };
    if mods.alt() && !value.is_empty() {
        format!("\x1b{value}").into_bytes()
    } else {
        value.as_bytes().to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_vt_history_and_resize() {
        let mut s = Screen::new();
        s.resize(10, 2);
        s.feed(b"one\r\ntwo\r\nthree");
        s.scroll(100);
        assert_eq!(s.term.grid.view_line(0, s.offset), "one");
        s.scroll(-100);
        assert_eq!(s.term.grid.view_line(1, s.offset), "three");
    }
    #[test]
    fn session_metadata_is_isolated() {
        let mut left = Screen::new();
        let right = Screen::new();
        left.feed(b"\x1b]7;file://localhost/tmp/test%20folder\x07");
        assert_eq!(left.directory, "/tmp/test folder");
        assert!(right.directory.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn keyboard_round_trip_through_a_pty() {
        let mut session = Session::spawn(
            "/bin/sh",
            &["-c", "read word; printf 'received:%s' \"$word\""],
            80,
            24,
        )
        .expect("PTY");
        let mut reader = session.try_clone_master().expect("reader");
        let (tx, rx) = sync_channel(1);
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = reader.read_to_end(&mut bytes);
            let _ = tx.send(bytes);
        });
        let mut data = encode(Key::Character("a"), Modifiers::empty(), Some("a"));
        data.extend(encode(Key::Named(Named::Enter), Modifiers::empty(), None));
        session.write(&data).expect("write");
        let bytes = rx
            .recv_timeout(std::time::Duration::from_secs(4))
            .expect("shell output");
        let mut screen = Screen::new();
        screen.feed(&bytes);
        assert!((0..24).any(|y| screen.term.grid.view_line(y, 0).contains("received:a")));
    }

    #[test]
    fn input() {
        assert_eq!(encode(Key::Character("c"), Modifiers::CTRL, None), [3]);
        assert_eq!(
            encode(Key::Named(Named::ArrowLeft), Modifiers::empty(), None),
            b"\x1b[D"
        );
        assert_eq!(
            encode(Key::Character("ñ"), Modifiers::empty(), Some("ñ")),
            "ñ".as_bytes()
        );
    }
}
