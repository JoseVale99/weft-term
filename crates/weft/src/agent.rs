//! Agent command: configuration check and one-shot chat.
//!
//! The transport is HTTP over `std::net`; HTTPS goes through rustls with the
//! built-in webpki roots, or the PEM file named by `[agent] ca_file` for
//! self-hosted servers with private roots.

use std::env;
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;

use rustls::RootCertStore;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};

use weft_agent::{
    Conversation, Event, Guard, Proposal, Provider, Request, Role, StreamParser, TokenUsage,
    ToolCall, parse,
};
use weft_config::{Agent, Config};

/// Runs `weft agent ...`.
pub fn run(args: &[String]) -> io::Result<()> {
    let config = Config::load(crate::config_path()).map_err(io::Error::other)?;
    match args.first().map(String::as_str) {
        None | Some("check") => check(&config.agent),
        Some("chat") => {
            let prompt = args[1..].join(" ");
            chat(&config.agent, &prompt, config.agent.ca_file.as_deref())
        }
        Some(other) => {
            eprintln!("weft: unknown agent action `{other}` (check, chat)");
            Ok(())
        }
    }
}

fn provider(agent: &Agent) -> Result<Provider, String> {
    let model = agent
        .model
        .clone()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| "set `model` in the [agent] section".to_owned())?;
    let provider = Provider::for_name(
        agent.provider.as_deref().unwrap_or("openai"),
        model,
        agent.base_url.clone(),
    );
    if !provider.kind().speaks_openai() {
        return Err(
            "anthropic speaks its own protocol; point `base_url` at an OpenAI-compatible gateway"
                .to_owned(),
        );
    }
    Ok(provider)
}

fn check(agent: &Agent) -> io::Result<()> {
    let provider = match provider(agent) {
        Ok(provider) => provider,
        Err(message) => {
            eprintln!("weft: agent is not configured: {message}");
            return Ok(());
        }
    };
    let mut conversation = Conversation::new("check", 1);
    conversation.push(Role::User, "ping");
    let request = Request::new(provider, conversation).map_err(io::Error::other)?;
    println!("endpoint      {}", request.endpoint());
    println!("auto_approve  {}", agent.auto_approve);
    println!(
        "api key       {}",
        if api_key().is_some() {
            "present"
        } else {
            "missing (OPENAI_API_KEY or WEFT_API_KEY)"
        }
    );
    println!("streaming     server-sent events");
    Ok(())
}

fn chat(agent: &Agent, prompt: &str, ca_file: Option<&str>) -> io::Result<()> {
    if prompt.trim().is_empty() {
        eprintln!("usage: weft agent chat <prompt>");
        return Ok(());
    }
    let provider = provider(agent).map_err(io::Error::other)?;
    let mut conversation = Conversation::new(
        "You are Weft's assistant. Answer in the user's language and be brief. \
         Use read_file and list_dir to inspect the working directory before \
         answering questions about the project. Shell commands are proposals \
         that require the user's approval. Never invent tool output and never \
         claim to have run a command you did not run.",
        40,
    );
    conversation.push(Role::User, prompt);

    // A bounded tool loop: request, run calls, return their output, request
    // again. Without a bound a model that keeps proposing the same call could
    // spin forever.
    for _ in 0..4 {
        let request =
            Request::new(provider.clone(), conversation.clone()).map_err(io::Error::other)?;
        let completion = send(&request, api_key().as_deref(), ca_file)?;
        let mut text = String::new();
        let mut calls = Vec::new();
        for event in completion.events {
            match event {
                Event::Text(chunk) => {
                    print!("{chunk}");
                    io::stdout().flush()?;
                    text.push_str(&chunk);
                }
                Event::ToolCall(call) => calls.push(call),
                Event::Done => break,
            }
        }
        println!();

        if !text.is_empty() {
            conversation.push(Role::Assistant, text);
        }
        if calls.is_empty() {
            break;
        }

        let mut results = String::new();
        for call in &calls {
            let output = handle_call(agent, call)?;
            println!("{output}");
            results.push_str(&format!("### {}\n{output}\n", call.name));
        }
        conversation.push(
            Role::User,
            format!(
                "Tool output:\n{results}\nContinue with the task. Do not repeat a \
                 command that already ran."
            ),
        );
    }
    Ok(())
}

/// One step of a streamed agent turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatEvent {
    /// A completion request is starting, including retries and tool rounds.
    RequestStarted {
        /// Configured provider name.
        provider: String,
        /// Requested model name.
        model: String,
    },
    /// Provider-reported usage snapshot for the last started request.
    Usage(TokenUsage),
    /// A piece of assistant text.
    Text(String),
    /// A read-only tool finished; the name and its output.
    Tool(String, String),
    /// The agent wants to run a command and waits for approval.
    Proposal {
        /// Exact command line.
        command: String,
        /// Why the command helps.
        reason: String,
    },
    /// The turn finished.
    Done,
    /// The turn failed; the message is ready to show.
    Failed(String),
}

/// Runs one agent turn and reports every step through `sink`.
///
/// `recent` and `scrollback` are the snapshots the read tools may return; the
/// caller owns the terminal state, so the worker never touches it. The turn
/// stops after `MAX_TOOL_ROUNDS` rounds, when the model proposes a command
/// (approval is the caller's job) or when `cancel` becomes true.
pub fn chat_stream(
    agent: &Agent,
    prompt: &str,
    ca_file: Option<&str>,
    recent: &[String],
    scrollback: &str,
    cancel: &std::sync::atomic::AtomicBool,
    sink: &mut dyn FnMut(ChatEvent),
) -> io::Result<()> {
    use std::sync::atomic::Ordering;

    let provider = match provider(agent) {
        Ok(provider) => provider,
        Err(message) => {
            sink(ChatEvent::Failed(message));
            return Ok(());
        }
    };
    let Some(key) = api_key() else {
        sink(ChatEvent::Failed(
            "missing OPENAI_API_KEY or WEFT_API_KEY".to_owned(),
        ));
        return Ok(());
    };
    let mut conversation = Conversation::new(SYSTEM_PROMPT, 40);
    conversation.push(Role::User, prompt);

    for _ in 0..MAX_TOOL_ROUNDS {
        if cancel.load(Ordering::Relaxed) {
            sink(ChatEvent::Failed("cancelled".to_owned()));
            return Ok(());
        }
        let request = match Request::new(provider.clone(), conversation.clone()) {
            Ok(request) => request,
            Err(error) => {
                sink(ChatEvent::Failed(error.to_string()));
                return Ok(());
            }
        };
        sink(ChatEvent::RequestStarted {
            provider: agent
                .provider
                .clone()
                .unwrap_or_else(|| "openai".to_owned()),
            model: provider.model.clone(),
        });
        let mut text = String::new();
        let mut calls = Vec::new();
        let result = send_stream(
            &request,
            Some(&key),
            ca_file,
            cancel,
            &mut |event| match event {
                Event::Text(chunk) => {
                    text.push_str(&chunk);
                    sink(ChatEvent::Text(chunk));
                }
                Event::ToolCall(call) => calls.push(call),
                Event::Done => {}
            },
        );
        match result {
            Ok(Some(usage)) => sink(ChatEvent::Usage(usage)),
            Ok(None) => {}
            Err(error) => {
                sink(ChatEvent::Failed(error.to_string()));
                return Ok(());
            }
        }
        if !text.is_empty() {
            conversation.push(Role::Assistant, text);
        }
        if calls.is_empty() {
            sink(ChatEvent::Done);
            return Ok(());
        }
        let mut results = String::new();
        for call in &calls {
            if cancel.load(Ordering::Relaxed) {
                sink(ChatEvent::Failed("cancelled".to_owned()));
                return Ok(());
            }
            let output = match panel_call(call, recent, scrollback, sink) {
                Ok(Some(output)) => output,
                // A proposal ends the turn: running it needs the user.
                Ok(None) => return Ok(()),
                Err(error) => format!("error: {error}"),
            };
            sink(ChatEvent::Tool(call.name.clone(), output.clone()));
            results.push_str(&format!("### {}\n{output}\n", call.name));
        }
        conversation.push(
            Role::User,
            format!(
                "Tool output:\n{results}\nContinue with the task. Do not repeat a \
                 command that already ran."
            ),
        );
    }
    sink(ChatEvent::Done);
    Ok(())
}

/// Runs a panel-safe tool. A proposal is reported and returns `None`.
fn panel_call(
    call: &ToolCall,
    recent: &[String],
    scrollback: &str,
    sink: &mut dyn FnMut(ChatEvent),
) -> io::Result<Option<String>> {
    let arguments = match parse(&call.arguments) {
        Ok(arguments) => arguments,
        Err(error) => return Ok(Some(format!("error: invalid tool arguments: {error}"))),
    };
    let output = match call.name.as_str() {
        "read_file" => read_file(&arguments),
        "list_dir" => list_dir(&arguments),
        "git_status" => git_status(),
        "recent_commands" => {
            let mut text = String::new();
            for line in recent.iter().rev() {
                text.push_str(line);
                text.push('\n');
            }
            Ok(text)
        }
        "scrollback" => Ok(truncate(scrollback, 32 * 1024)),
        "propose_command" => {
            let command = argument(&arguments, "command")?;
            let reason = argument(&arguments, "reason").unwrap_or_default();
            sink(ChatEvent::Proposal { command, reason });
            return Ok(None);
        }
        other => Ok(format!("error: unknown tool `{other}`")),
    };
    Ok(Some(match output {
        Ok(text) => text,
        Err(error) => format!("error: {error}"),
    }))
}

/// Prompt the panel conversation starts with.
pub const SYSTEM_PROMPT: &str = "You are Weft's assistant, embedded in a terminal. \
     Answer in the user's language and be brief. Use read_file, list_dir, \
     git_status, recent_commands and scrollback to inspect the project before \
     answering questions about it. Shell commands are proposals that need the \
     user's approval; propose one with propose_command and never claim to have \
     run a command you did not run. Never invent tool output.";

/// Rounds of tool calls before a turn is cut, so a looping model stops.
const MAX_TOOL_ROUNDS: usize = 4;

fn handle_call(agent: &Agent, call: &ToolCall) -> io::Result<String> {
    let arguments = match parse(&call.arguments) {
        Ok(arguments) => arguments,
        Err(error) => return Ok(format!("error: invalid tool arguments: {error}")),
    };
    let output = match call.name.as_str() {
        "read_file" => match read_file(&arguments) {
            Ok(text) => text,
            Err(error) => format!("error: {error}"),
        },
        "list_dir" => match list_dir(&arguments) {
            Ok(text) => text,
            Err(error) => format!("error: {error}"),
        },
        "git_status" => match git_status() {
            Ok(text) => text,
            Err(error) => format!("error: {error}"),
        },
        "propose_command" => {
            let command = match argument(&arguments, "command") {
                Ok(command) => command,
                Err(error) => return Ok(format!("error: {error}")),
            };
            let reason = argument(&arguments, "reason").unwrap_or_default();
            propose(agent, &command, &reason)?
        }
        other => format!("error: unknown tool `{other}`"),
    };
    Ok(output)
}

fn read_file(arguments: &weft_agent::Value) -> io::Result<String> {
    let path = argument(arguments, "path")?;
    let path = weft_agent::resolve(&path)?;
    let text = fs::read_to_string(&path)?;
    Ok(truncate(&text, 32 * 1024))
}

fn list_dir(arguments: &weft_agent::Value) -> io::Result<String> {
    let path = argument(arguments, "path")?;
    let path = weft_agent::resolve(&path)?;
    let mut entries: Vec<String> = fs::read_dir(&path)?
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

/// Short status of the repository in the working directory.
fn git_status() -> io::Result<String> {
    let output = std::process::Command::new("git")
        .args(["status", "--short", "--branch"])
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

fn propose(agent: &Agent, command: &str, reason: &str) -> io::Result<String> {
    if !reason.is_empty() {
        println!("weft: {reason}");
    }
    println!("weft: proposed command:\n  {command}");
    let answer = if agent.auto_approve {
        Some(true)
    } else {
        print!("run it? [y/N] ");
        io::stdout().flush()?;
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        Some(matches!(
            line.trim().to_ascii_lowercase().as_str(),
            "y" | "yes"
        ))
    };
    let proposal = Proposal::new(command, reason);
    let guard = Guard::new(agent.auto_approve);
    Ok(match guard.evaluate(&proposal, answer) {
        weft_agent::Decision::Run => {
            let block = crate::repl::execute(command)?;
            format!(
                "command ran with exit code {} in {} ms",
                block.code, block.elapsed_ms
            )
        }
        weft_agent::Decision::Rejected => "the user rejected the command".to_owned(),
        weft_agent::Decision::NeedsApproval => "the command is waiting for approval".to_owned(),
    })
}

fn api_key() -> Option<String> {
    env::var("OPENAI_API_KEY")
        .or_else(|_| env::var("WEFT_API_KEY"))
        .ok()
        .filter(|key| !key.is_empty())
}

/// A byte stream that is either plain TCP or TLS over TCP.
trait ReadWrite: Read + Write {}

impl ReadWrite for TcpStream {}
impl ReadWrite for rustls::StreamOwned<rustls::ClientConnection, TcpStream> {}

struct Completion {
    events: Vec<Event>,
}

fn send(request: &Request, key: Option<&str>, ca_file: Option<&str>) -> io::Result<Completion> {
    let mut events = Vec::new();
    send_stream(
        request,
        key,
        ca_file,
        &std::sync::atomic::AtomicBool::new(false),
        &mut |event| events.push(event),
    )?;
    Ok(Completion { events })
}

fn send_stream(
    request: &Request,
    key: Option<&str>,
    ca_file: Option<&str>,
    cancel: &std::sync::atomic::AtomicBool,
    sink: &mut dyn FnMut(Event),
) -> io::Result<Option<TokenUsage>> {
    check_cancel(cancel)?;
    let endpoint = Endpoint::parse(&request.endpoint())?;
    let mut stream: Box<dyn ReadWrite> = match endpoint.scheme {
        Scheme::Https => Box::new(connect_tls(&endpoint, ca_file, cancel)?),
        Scheme::Http => Box::new(connect_tcp(&endpoint)?),
    };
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
        last_read: std::time::Instant::now(),
    };
    let mut reader = io::BufReader::new(guarded);
    let head = read_response_headers(&mut reader)?;
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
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

fn check_cancel(cancel: &std::sync::atomic::AtomicBool) -> io::Result<()> {
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        Err(io::Error::other("cancelled"))
    } else {
        Ok(())
    }
}

struct CancellableReader<'a> {
    stream: Box<dyn ReadWrite>,
    cancel: &'a std::sync::atomic::AtomicBool,
    last_read: std::time::Instant,
}

impl Read for CancellableReader<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        loop {
            check_cancel(self.cancel)?;
            match self.stream.read(bytes) {
                Ok(count) => {
                    self.last_read = std::time::Instant::now();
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
    cancel: &std::sync::atomic::AtomicBool,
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
    cancel: &std::sync::atomic::AtomicBool,
) -> io::Result<()> {
    let started = std::time::Instant::now();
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

#[cfg(test)]
fn dechunk(body: &[u8]) -> io::Result<Vec<u8>> {
    let mut decoded = HttpBody::new(
        io::Cursor::new(body),
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked",
    )?;
    let mut bytes = Vec::new();
    decoded.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(all(test, unix))]
mod tls_tests {
    use super::*;

    use std::net::TcpListener;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    fn free_port() -> u16 {
        TcpListener::bind(("127.0.0.1", 0))
            .expect("bind probe")
            .local_addr()
            .expect("local addr")
            .port()
    }

    fn wait_for_listener(port: u16) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }

    /// A real TLS exchange against `openssl s_server` with a self-signed
    /// certificate trusted through `ca_file`. This is what proves the
    /// transport, not just the types.
    #[test]
    fn tls_connects_and_exchanges_bytes_with_a_private_root() {
        let cert = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/certs/server-cert.pem");
        let key = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/certs/server-key.pem");
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/certs/ca.pem");
        let port = free_port();
        let mut server: Child = Command::new("openssl")
            .args([
                "s_server",
                "-accept",
                &port.to_string(),
                "-cert",
                cert,
                "-key",
                key,
                "-www",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("openssl s_server must be available");
        let started = wait_for_listener(port);

        let mut last_error = None;
        for _ in 0..3 {
            let result = (|| {
                if !started {
                    return Err(io::Error::other("s_server did not listen"));
                }
                let endpoint = Endpoint {
                    scheme: Scheme::Https,
                    host: "localhost".to_owned(),
                    port,
                    path: "/".to_owned(),
                };
                let mut stream = connect_tls(
                    &endpoint,
                    Some(root),
                    &std::sync::atomic::AtomicBool::new(false),
                )?;
                stream.write_all(b"GET / HTTP/1.0\r\n\r\n")?;
                stream.flush()?;
                let mut response = Vec::new();
                stream.read_to_end(&mut response)?;
                let text = String::from_utf8_lossy(&response).into_owned();
                if text.contains("HTTP") {
                    Ok(())
                } else {
                    Err(io::Error::other(format!("unexpected response: {text}")))
                }
            })();
            match result {
                Ok(()) => {
                    last_error = None;
                    break;
                }
                Err(error) => {
                    // CI runners occasionally refuse the first connection
                    // while s_server is still setting up the socket.
                    last_error = Some(error);
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        }
        let _ = server.kill();
        let _ = server.wait();
        if let Some(error) = last_error {
            panic!("tls exchange must succeed: {error}");
        }
    }

    #[test]
    fn a_bad_root_is_rejected() {
        let dir = std::env::temp_dir().join(format!("weft-ca-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("not-a-cert.pem");
        fs::write(&path, "definitely not a certificate\n").expect("write ca");
        let endpoint = Endpoint {
            scheme: Scheme::Https,
            host: "localhost".to_owned(),
            port: 443,
            path: "/".to_owned(),
        };
        let error = connect_tls(
            &endpoint,
            Some(path.to_str().expect("path")),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .expect_err("must fail");
        let _ = fs::remove_dir_all(dir);
        assert!(error.to_string().contains("no usable certificates"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn done_finishes_without_waiting_for_the_server_to_close() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (finished, observed) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_test_request(&mut stream);
            stream.write_all(b"HTTP/1.1 200 OK\r\n\r\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":7}}\ndata: [DONE]\n").unwrap();
            stream.flush().unwrap();
            observed
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("DONE closes the request before EOF");
        });
        let mut conversation = Conversation::new("system", 4);
        conversation.push(Role::User, "hello");
        let request = Request::new(
            Provider {
                base_url: format!("http://{address}/v1"),
                model: "model".to_owned(),
            },
            conversation,
        )
        .unwrap();
        let mut events = Vec::new();
        let usage = send_stream(
            &request,
            None,
            None,
            &std::sync::atomic::AtomicBool::new(false),
            &mut |event| events.push(event),
        )
        .unwrap();
        assert_eq!(events, [Event::Done]);
        assert_eq!(usage.unwrap().input_tokens, Some(7));
        finished.send(()).unwrap();
        server.join().unwrap();
    }

    #[test]
    fn tls_handshake_retries_short_timeouts_and_checks_cancellation() {
        struct PausedServer<'a> {
            reads: usize,
            cancel: Option<&'a std::sync::atomic::AtomicBool>,
        }
        impl Read for PausedServer<'_> {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                self.reads += 1;
                if let Some(cancel) = self.cancel {
                    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                if self.reads <= 2 {
                    Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "short read timeout",
                    ))
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::ConnectionAborted,
                        "third read reached",
                    ))
                }
            }
        }
        impl Write for PausedServer<'_> {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let config = Arc::new(
            rustls::ClientConfig::builder()
                .with_root_certificates(RootCertStore::empty())
                .with_no_client_auth(),
        );
        let name = ServerName::try_from("localhost").unwrap();
        let mut connection =
            rustls::ClientConnection::new(Arc::clone(&config), name.clone()).unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let mut server = PausedServer {
            reads: 0,
            cancel: None,
        };
        let error = complete_tls_handshake(&mut connection, &mut server, &cancel).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::ConnectionAborted);
        assert_eq!(server.reads, 3);
        let mut connection = rustls::ClientConnection::new(config, name).unwrap();
        server.reads = 0;
        server.cancel = Some(&cancel);
        let error = complete_tls_handshake(&mut connection, &mut server, &cancel).unwrap_err();
        assert_eq!(error.to_string(), "cancelled");
        assert_eq!(server.reads, 1);
    }

    fn read_test_request(stream: &mut TcpStream) {
        let mut reader = io::BufReader::new(stream);
        let head = read_response_headers(&mut reader).unwrap();
        HttpBody::new(reader, &head)
            .unwrap()
            .read_to_end(&mut Vec::new())
            .unwrap();
    }

    #[test]
    fn first_text_is_delivered_before_the_server_sends_the_rest() {
        for framing in ["length", "chunked", "eof"] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let (acknowledge, received) = std::sync::mpsc::channel();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                    .unwrap();
                read_test_request(&mut stream);
                let first = "data: {\"choices\":[{\"delta\":{\"content\":\"first\"}}]}\n\n";
                let rest = "data: {\"choices\":[{\"delta\":{\"content\":\"🙂\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":2}}\n\ndata: [DONE]\n\n";
                let header = match framing {
                    "length" => format!("Content-Length: {}\r\n", first.len() + rest.len()),
                    "chunked" => "Transfer-Encoding: chunked\r\n".to_owned(),
                    _ => String::new(),
                };
                write!(stream, "HTTP/1.1 200 OK\r\n{header}\r\n").unwrap();
                if framing == "chunked" {
                    write!(stream, "{:x}\r\n", first.len()).unwrap();
                }
                stream.write_all(first.as_bytes()).unwrap();
                if framing == "chunked" {
                    stream.write_all(b"\r\n").unwrap();
                }
                stream.flush().unwrap();
                received
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .expect("consumer receives first text before rest");
                let rest = if framing == "chunked" {
                    format!("{:x}\r\n{rest}\r\n0\r\nX-Trailer: ok\r\n\r\n", rest.len())
                } else {
                    rest.to_owned()
                };
                stream.write_all(rest.as_bytes()).unwrap();
            });
            let mut conversation = Conversation::new("system", 4);
            conversation.push(Role::User, "hello");
            let request = Request::new(
                Provider {
                    base_url: format!("http://{address}/v1"),
                    model: "model".to_owned(),
                },
                conversation,
            )
            .unwrap();
            let mut events = Vec::new();
            let usage = send_stream(
                &request,
                None,
                None,
                &std::sync::atomic::AtomicBool::new(false),
                &mut |event| {
                    if event == Event::Text("first".to_owned()) {
                        acknowledge.send(()).unwrap();
                    }
                    events.push(event);
                },
            )
            .expect("stream");
            server.join().unwrap();
            assert_eq!(
                events,
                [
                    Event::Text("first".to_owned()),
                    Event::Text("🙂".to_owned()),
                    Event::Done
                ]
            );
            assert_eq!(usage.unwrap().input_tokens, Some(12));
        }
    }

    #[test]
    fn incremental_http_body_rejects_truncation_and_bad_chunk_terminators() {
        for (head, bytes) in [
            ("HTTP/1.1 200 OK\r\nContent-Length: 5", &b"abc"[..]),
            (
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked",
                &b"5\r\nabc"[..],
            ),
            (
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked",
                &b"3\r\nabcXX0\r\n\r\n"[..],
            ),
            (
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked",
                &b"0\r\n"[..],
            ),
        ] {
            let mut body = HttpBody::new(io::Cursor::new(bytes), head).unwrap();
            assert!(body.read_to_end(&mut Vec::new()).is_err());
        }
    }

    #[test]
    fn cancellation_interrupts_an_idle_provider_after_partial_text() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_test_request(&mut stream);
            stream.write_all(b"HTTP/1.1 200 OK\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n").unwrap();
            stream.flush().unwrap();
            stopped
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("client cancels while connection stays open");
        });
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let (seen, observed) = std::sync::mpsc::channel();
        let canceller = std::thread::spawn(move || {
            observed
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        let mut conversation = Conversation::new("system", 4);
        conversation.push(Role::User, "hello");
        let request = Request::new(
            Provider {
                base_url: format!("http://{address}/v1"),
                model: "model".to_owned(),
            },
            conversation,
        )
        .unwrap();
        let error = send_stream(&request, None, None, &cancel, &mut |event| {
            if let Event::Text(_) = event {
                seen.send(()).unwrap();
            }
        })
        .expect_err("cancelled");
        assert_eq!(error.to_string(), "cancelled");
        stop.send(()).unwrap();
        canceller.join().unwrap();
        server.join().unwrap();
    }

    #[test]
    fn usage_is_requested_only_from_the_known_openai_endpoint() {
        let mut conversation = Conversation::new("system", 4);
        conversation.push(Role::User, "hello");
        for (base_url, expected) in [
            ("https://api.openai.com/v1", true),
            ("https://gateway.test/v1", false),
            ("http://localhost:11434/v1", false),
        ] {
            let request = Request::new(
                Provider {
                    base_url: base_url.to_owned(),
                    model: "model".to_owned(),
                },
                conversation.clone(),
            )
            .unwrap();
            let body = parse(&request_body(&request)).unwrap();
            assert_eq!(body.get("stream_options").is_some(), expected, "{base_url}");
        }
    }

    #[test]
    fn plain_endpoints_keep_host_port_and_path() {
        let endpoint = Endpoint::parse("http://localhost:11434/v1/chat/completions").unwrap();
        assert_eq!(endpoint.host, "localhost");
        assert_eq!(endpoint.port, 11434);
        assert_eq!(endpoint.path, "/v1/chat/completions");

        let endpoint = Endpoint::parse("http://example.test/v1").unwrap();
        assert_eq!(endpoint.port, 80);
    }

    #[test]
    fn endpoints_keep_host_port_and_path() {
        let endpoint = Endpoint::parse("https://api.openai.com:8443/v1/chat").unwrap();
        assert_eq!(endpoint.scheme, Scheme::Https);
        assert_eq!(
            (endpoint.host.as_str(), endpoint.port),
            ("api.openai.com", 8443)
        );
        assert_eq!(endpoint.path, "/v1/chat");

        let endpoint = Endpoint::parse("https://api.openai.com/v1").unwrap();
        assert_eq!(endpoint.port, 443);

        let endpoint = Endpoint::parse("http://localhost:11434").unwrap();
        assert_eq!(endpoint.scheme, Scheme::Http);
        assert_eq!(endpoint.port, 11434);
        assert_eq!(endpoint.path, "/");
    }

    #[test]
    fn other_schemes_are_rejected() {
        assert!(Endpoint::parse("ftp://api.openai.com/v1").is_err());
    }

    #[test]
    fn chunked_bodies_are_reassembled() {
        let body = b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n";
        assert_eq!(dechunk(body).unwrap(), b"Wikipedia");
    }

    #[test]
    fn a_truncated_chunk_is_an_error() {
        assert!(dechunk(b"5\r\nabc").is_err());
    }

    #[test]
    fn headers_are_split_from_the_body() {
        let raw = b"HTTP/1.1 200 OK\r\nX: y\r\n\r\nhello";
        let (head, body) = split_headers(raw).unwrap();
        assert!(head.contains("200 OK"));
        assert_eq!(body, b"hello");
    }
}
