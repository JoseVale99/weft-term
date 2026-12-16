//! OpenAI-compatible chat protocol.
//!
//! The module builds the JSON request and reads server-sent events. It performs
//! no I/O: the caller owns the HTTP client, which keeps the protocol testable
//! and lets the binary choose its transport without polluting the core.

use std::fmt;

use crate::json::{self, JsonError, Value};
use crate::message::Conversation;
use crate::tools::{self, ToolCall};

/// Where to send the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    /// Base URL, for example `https://api.openai.com/v1`.
    pub base_url: String,
    /// Model name sent in the request body.
    pub model: String,
}

/// Chat providers Weft knows how to reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProviderKind {
    /// `OpenAI`'s hosted API.
    #[default]
    OpenAi,
    /// Anthropic's API, which speaks a different protocol.
    Anthropic,
    /// A local Ollama daemon.
    Ollama,
    /// `OpenRouter`'s OpenAI-compatible gateway.
    OpenRouter,
    /// Groq's OpenAI-compatible API.
    Groq,
    /// Any other OpenAI-compatible endpoint.
    Custom,
}

impl ProviderKind {
    /// Maps a `[agent] provider` name to a kind.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "anthropic" | "claude" => Self::Anthropic,
            "ollama" | "local" => Self::Ollama,
            "openrouter" => Self::OpenRouter,
            "groq" => Self::Groq,
            "custom" | "compatible" => Self::Custom,
            _ => Self::OpenAi,
        }
    }

    /// Default base URL for the provider, when it publishes one.
    #[must_use]
    pub fn default_base_url(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("https://api.openai.com/v1"),
            Self::Anthropic => Some("https://api.anthropic.com"),
            Self::Ollama => Some("http://localhost:11434/v1"),
            Self::OpenRouter => Some("https://openrouter.ai/api/v1"),
            Self::Groq => Some("https://api.groq.com/openai/v1"),
            Self::Custom => None,
        }
    }

    /// Whether the provider accepts the `OpenAI` chat-completions protocol.
    #[must_use]
    pub fn speaks_openai(self) -> bool {
        self != Self::Anthropic
    }
}

impl Provider {
    /// Builds a provider from a configuration name and optional overrides.
    ///
    /// An explicit `base_url` always wins, so a self-hosted gateway can serve
    /// any provider name.
    #[must_use]
    pub fn for_name(name: &str, model: impl Into<String>, base_url: Option<String>) -> Self {
        let kind = ProviderKind::from_name(name);
        let base_url = base_url
            .filter(|url| !url.trim().is_empty())
            .or_else(|| kind.default_base_url().map(str::to_owned))
            .unwrap_or_else(|| "https://api.openai.com/v1".to_owned());
        Self {
            base_url,
            model: model.into(),
        }
    }

    /// Kind inferred from the configured base URL.
    #[must_use]
    pub fn kind(&self) -> ProviderKind {
        let host = self
            .base_url
            .split_once("://")
            .map_or(self.base_url.as_str(), |(_, rest)| rest)
            .split(['/', ':'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match host.as_str() {
            "api.anthropic.com" => ProviderKind::Anthropic,
            "localhost" | "127.0.0.1" | "::1" => ProviderKind::Ollama,
            "openrouter.ai" => ProviderKind::OpenRouter,
            "api.groq.com" => ProviderKind::Groq,
            "api.openai.com" => ProviderKind::OpenAi,
            _ => ProviderKind::Custom,
        }
    }

    /// Endpoint for chat completions.
    pub fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base_url.trim_end_matches('/'))
    }
}

/// Why a request could not be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestError {
    /// The model name is empty.
    EmptyModel,
    /// The base URL is not HTTP or HTTPS.
    InvalidBaseUrl,
    /// There is nothing to send besides the system prompt.
    EmptyConversation,
}

impl fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::EmptyModel => "the agent model is empty",
            Self::InvalidBaseUrl => "the agent base URL must start with http:// or https://",
            Self::EmptyConversation => "the conversation has no user or assistant messages",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for RequestError {}

/// A chat completion request.
#[derive(Debug, Clone)]
pub struct Request {
    provider: Provider,
    conversation: Conversation,
    offer_tools: bool,
}

impl Request {
    /// Validates the provider and the conversation.
    pub fn new(provider: Provider, conversation: Conversation) -> Result<Self, RequestError> {
        if provider.model.trim().is_empty() {
            return Err(RequestError::EmptyModel);
        }
        if !(provider.base_url.starts_with("http://") || provider.base_url.starts_with("https://"))
        {
            return Err(RequestError::InvalidBaseUrl);
        }
        if conversation.is_empty() {
            return Err(RequestError::EmptyConversation);
        }
        Ok(Self {
            provider,
            conversation,
            offer_tools: true,
        })
    }

    /// Omit tool definitions for chat-only conversations.
    #[must_use]
    pub fn without_tools(mut self) -> Self {
        self.offer_tools = false;
        self
    }

    /// Endpoint the request must be sent to.
    pub fn endpoint(&self) -> String {
        self.provider.endpoint()
    }

    /// Compact JSON body, with streaming enabled.
    pub fn body(&self) -> String {
        self.body_with_options(false)
    }

    /// Streaming body requesting the provider's final usage snapshot.
    ///
    /// Enable this for endpoints supporting `stream_options.include_usage`.
    /// [`Self::body`] keeps compatibility with endpoints without that option.
    pub fn body_with_usage(&self) -> String {
        self.body_with_options(true)
    }

    fn body_with_options(&self, include_usage: bool) -> String {
        let messages = self
            .conversation
            .messages()
            .iter()
            .map(|message| {
                Value::Object(vec![
                    (
                        "role".to_owned(),
                        Value::String(message.role.as_str().to_owned()),
                    ),
                    ("content".to_owned(), Value::String(message.content.clone())),
                ])
            })
            .collect();
        let mut body = vec![
            (
                "model".to_owned(),
                Value::String(self.provider.model.clone()),
            ),
            ("messages".to_owned(), Value::Array(messages)),
            ("stream".to_owned(), Value::Bool(true)),
        ];
        if self.offer_tools {
            body.push(("tools".to_owned(), tools_value()));
        }
        if include_usage {
            body.push((
                "stream_options".to_owned(),
                Value::Object(vec![("include_usage".to_owned(), Value::Bool(true))]),
            ));
        }
        Value::Object(body).to_json()
    }
}

/// Provider-reported token counts for one completion request.
///
/// Missing fields remain unknown. Cached input is a subset of input tokens.
/// Snapshots replace known counts instead of adding them across stream chunks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenUsage {
    /// Input tokens, including cached input when the provider includes it.
    pub input_tokens: Option<u64>,
    /// Generated output tokens.
    pub output_tokens: Option<u64>,
    /// Input tokens served from the provider's cache.
    pub cached_input_tokens: Option<u64>,
    /// Total tokens reported by the provider, without local estimation.
    pub total_tokens: Option<u64>,
}

impl TokenUsage {
    fn from_value(value: &Value) -> Option<Self> {
        let usage = Self {
            input_tokens: token_count(value.get("prompt_tokens")),
            output_tokens: token_count(value.get("completion_tokens")),
            cached_input_tokens: token_count(
                value
                    .get("prompt_tokens_details")
                    .and_then(|details| details.get("cached_tokens")),
            ),
            total_tokens: token_count(value.get("total_tokens")),
        };
        (usage != Self::default()).then_some(usage)
    }

    fn update(&mut self, snapshot: Self) {
        self.input_tokens = snapshot.input_tokens.or(self.input_tokens);
        self.output_tokens = snapshot.output_tokens.or(self.output_tokens);
        self.cached_input_tokens = snapshot.cached_input_tokens.or(self.cached_input_tokens);
        self.total_tokens = snapshot.total_tokens.or(self.total_tokens);
    }
}

fn token_count(value: Option<&Value>) -> Option<u64> {
    let count = value?.as_f64()?;
    // The JSON reader stores numbers as f64, so only exact non-negative integers
    // up to its consecutive-integer limit can be preserved as token counts.
    if count.is_finite() && (0.0..2f64.powi(53)).contains(&count) && count.fract() == 0.0 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Some(count as u64)
    } else {
        None
    }
}

/// One decoded streaming event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A piece of assistant text.
    Text(String),
    /// A fully assembled tool call.
    ToolCall(ToolCall),
    /// The provider finished the response.
    Done,
}

/// Incremental server-sent-events reader.
#[derive(Debug, Default)]
pub struct StreamParser {
    buffer: String,
    calls: Vec<ToolCall>,
    usage: Option<TokenUsage>,
}

/// Clamps a JSON tool-call index to a usable slot, or zero.
///
/// The comparison keeps precision worries away: any JSON index a real provider
/// emits is far below the f64 mantissa limit.
fn clamp_index(index: f64) -> usize {
    if index.is_finite() && index >= 0.0 && index < 2f64.powi(52) {
        // The bounds guarantee a finite, non-negative integral value, so the
        // cast is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            index as usize
        }
    } else {
        0
    }
}

impl StreamParser {
    /// Creates an empty parser.
    pub fn new() -> Self {
        Self::default()
    }

    /// Latest provider-reported token counts for this response.
    ///
    /// Callers retain this snapshot per request, including tool-loop requests.
    /// `None` means the provider has supplied no usable token counts.
    pub fn usage(&self) -> Option<TokenUsage> {
        self.usage
    }

    /// Feeds a chunk and returns every event completed by it.
    ///
    /// A line may be split across chunks; the parser keeps the tail and retries
    /// on the next call.
    pub fn push(&mut self, chunk: &str) -> Result<Vec<Event>, JsonError> {
        self.buffer.push_str(chunk);
        let mut events = Vec::new();
        while let Some(index) = self.buffer.find('\n') {
            let line: String = self.buffer.drain(..=index).collect();
            self.line(line.trim_end_matches(['\r', '\n']), &mut events)?;
        }
        Ok(events)
    }

    /// Processes a trailing line that arrived without a newline.
    pub fn finish(&mut self) -> Result<Vec<Event>, JsonError> {
        let line = std::mem::take(&mut self.buffer);
        let mut events = Vec::new();
        if !line.is_empty() {
            self.line(line.trim_end(), &mut events)?;
        }
        self.take_calls(&mut events);
        Ok(events)
    }

    fn line(&mut self, line: &str, events: &mut Vec<Event>) -> Result<(), JsonError> {
        let Some(data) = line.strip_prefix("data:") else {
            // Comments, ids and event names carry nothing we need.
            return Ok(());
        };
        let data = data.trim();
        if data.is_empty() {
            return Ok(());
        }
        if data == "[DONE]" {
            self.take_calls(events);
            events.push(Event::Done);
            return Ok(());
        }
        let value = json::parse(data)?;
        if let Some(snapshot) = value.get("usage").and_then(TokenUsage::from_value) {
            self.usage
                .get_or_insert_with(TokenUsage::default)
                .update(snapshot);
        }
        let Some(delta) = value
            .get("choices")
            .and_then(|choices| choices.index(0))
            .and_then(|choice| choice.get("delta"))
        else {
            return Ok(());
        };
        if let Some(text) = delta.get("content").and_then(Value::as_str)
            && !text.is_empty()
        {
            events.push(Event::Text(text.to_owned()));
        }
        self.merge_tool_calls(delta);
        Ok(())
    }

    fn merge_tool_calls(&mut self, delta: &Value) {
        let Some(Value::Array(calls)) = delta.get("tool_calls") else {
            return;
        };
        for item in calls {
            let index = item
                .get("index")
                .and_then(Value::as_f64)
                // The index is a f64 from JSON; negative or fractional
                // values cannot name a slot, so fall back to zero.
                .map_or(0, clamp_index);
            while self.calls.len() <= index {
                self.calls.push(ToolCall::default());
            }
            let call = &mut self.calls[index];
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                id.clone_into(&mut call.id);
            }
            if let Some(function) = item.get("function") {
                if let Some(name) = function.get("name").and_then(Value::as_str) {
                    name.clone_into(&mut call.name);
                }
                if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                    call.arguments.push_str(arguments);
                }
            }
        }
    }

    fn take_calls(&mut self, events: &mut Vec<Event>) {
        for call in self.calls.drain(..) {
            if !call.name.is_empty() {
                events.push(Event::ToolCall(call));
            }
        }
    }
}

fn tools_value() -> Value {
    Value::Array(
        tools::specs()
            .into_iter()
            .map(|spec| {
                Value::Object(vec![
                    ("type".to_owned(), Value::String("function".to_owned())),
                    (
                        "function".to_owned(),
                        Value::Object(vec![
                            ("name".to_owned(), Value::String(spec.name.to_owned())),
                            (
                                "description".to_owned(),
                                Value::String(spec.description.to_owned()),
                            ),
                            ("parameters".to_owned(), spec.parameters),
                        ]),
                    ),
                ])
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Role;

    fn request() -> Request {
        let mut conversation = Conversation::new("be brief", 10);
        conversation.push(Role::User, "list files");
        Request::new(
            Provider {
                base_url: "https://example.test/v1/".to_owned(),
                model: "test-model".to_owned(),
            },
            conversation,
        )
        .unwrap()
    }

    #[test]
    fn provider_names_pick_compatible_endpoints() {
        let ollama = Provider::for_name("ollama", "m", None);
        assert_eq!(ollama.base_url, "http://localhost:11434/v1");
        assert_eq!(ollama.kind(), ProviderKind::Ollama);
        assert_eq!(
            ollama.endpoint(),
            "http://localhost:11434/v1/chat/completions"
        );

        let groq = Provider::for_name("groq", "m", None);
        assert_eq!(groq.kind(), ProviderKind::Groq);
        assert!(groq.kind().speaks_openai());

        let anthropic = Provider::for_name("anthropic", "m", None);
        assert_eq!(anthropic.kind(), ProviderKind::Anthropic);
        assert!(!anthropic.kind().speaks_openai());

        let custom =
            Provider::for_name("openrouter", "m", Some("http://gateway.test/v1".to_owned()));
        assert_eq!(custom.base_url, "http://gateway.test/v1");
        assert_eq!(custom.kind(), ProviderKind::Custom);
    }

    #[test]
    fn the_endpoint_has_one_slash() {
        assert_eq!(
            request().endpoint(),
            "https://example.test/v1/chat/completions"
        );
    }

    #[test]
    fn the_body_streams_and_carries_every_message() {
        let body = request().body();
        assert!(body.contains(r#""model":"test-model""#));
        assert!(body.contains(r#""stream":true"#));
        assert!(body.contains(r#""role":"system""#));
        assert!(body.contains(r#""content":"list files""#));
    }

    #[test]
    fn usage_streaming_is_an_opt_in_for_compatible_endpoints() {
        assert!(
            json::parse(&request().body())
                .unwrap()
                .get("stream_options")
                .is_none()
        );
        let body = json::parse(&request().body_with_usage()).unwrap();
        assert_eq!(
            body.get("stream_options")
                .unwrap()
                .get("include_usage")
                .and_then(Value::as_bool),
            Some(true)
        );
    }

    #[test]
    fn usage_only_chunks_keep_counts_without_adding_repeated_snapshots() {
        let mut parser = StreamParser::new();
        let snapshot = "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":20,\"total_tokens\":120,\"prompt_tokens_details\":{\"cached_tokens\":75}}}\n";
        for _ in 0..2 {
            assert_eq!(parser.push(snapshot).unwrap(), []);
        }
        assert_eq!(parser.push("data: [DONE]\n").unwrap(), [Event::Done]);
        assert_eq!(
            parser.usage(),
            Some(TokenUsage {
                input_tokens: Some(100),
                output_tokens: Some(20),
                cached_input_tokens: Some(75),
                total_tokens: Some(120),
            })
        );
    }

    #[test]
    fn absent_or_null_usage_remains_unknown() {
        let mut parser = StreamParser::new();
        assert_eq!(
            parser
                .push("data: {\"choices\":[],\"usage\":null}\n")
                .unwrap(),
            []
        );
        assert_eq!(parser.usage(), None);
        assert_eq!(
            parser
                .push("data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n")
                .unwrap(),
            [Event::Text("hello".to_owned())]
        );
        assert_eq!(parser.usage(), None);
    }

    #[test]
    fn usage_keeps_unknown_fields_and_rejects_invalid_counts() {
        let mut parser = StreamParser::new();
        parser.push("data: {\"usage\":{\"prompt_tokens\":-1,\"completion_tokens\":2.5,\"total_tokens\":9007199254740992}}\n").unwrap();
        assert_eq!(parser.usage(), None);
        parser
            .push("data: {\"usage\":{\"completion_tokens\":0}}\n")
            .unwrap();
        assert_eq!(
            parser.usage(),
            Some(TokenUsage {
                output_tokens: Some(0),
                ..TokenUsage::default()
            })
        );
        parser.push("data: {\"usage\":null}\n").unwrap();
        assert_eq!(parser.usage().unwrap().output_tokens, Some(0));
        parser
            .push("data: {\"usage\":{\"prompt_tokens\":9}}\n")
            .unwrap();
        assert_eq!(parser.usage().unwrap().input_tokens, Some(9));
        assert_eq!(parser.usage().unwrap().output_tokens, Some(0));
    }

    #[test]
    fn usage_split_across_reads_and_finished_without_newline_is_captured() {
        let mut parser = StreamParser::new();
        parser
            .push("data: {\"choices\":[],\"usage\":{\"prompt_")
            .unwrap();
        parser.push("tokens\":42}}").unwrap();
        assert_eq!(parser.usage(), None);
        assert_eq!(parser.finish().unwrap(), []);
        assert_eq!(parser.usage().unwrap().input_tokens, Some(42));
    }

    #[test]
    fn invalid_providers_are_rejected() {
        let conversation = Conversation::new("system", 10);
        let provider = Provider {
            base_url: "ftp://example.test".to_owned(),
            model: "m".to_owned(),
        };
        assert_eq!(
            Request::new(provider, conversation.clone()).unwrap_err(),
            RequestError::InvalidBaseUrl
        );

        let provider = Provider {
            base_url: "https://example.test".to_owned(),
            model: "  ".to_owned(),
        };
        assert_eq!(
            Request::new(provider, conversation.clone()).unwrap_err(),
            RequestError::EmptyModel
        );
        assert_eq!(
            Request::new(
                Provider {
                    base_url: "https://example.test".to_owned(),
                    model: "m".to_owned(),
                },
                conversation
            )
            .unwrap_err(),
            RequestError::EmptyConversation
        );
    }

    #[test]
    fn events_split_across_chunks_are_reassembled() {
        let mut parser = StreamParser::new();
        assert_eq!(
            parser
                .push("data: {\"choices\":[{\"delta\":{\"cont")
                .unwrap(),
            []
        );
        let events = parser
            .push("ent\":\"hel\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n")
            .unwrap();
        let events = events
            .into_iter()
            .chain(parser.finish().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            events,
            [Event::Text("hel".to_owned()), Event::Text("lo".to_owned())]
        );
    }

    #[test]
    fn done_and_ignored_lines_are_handled() {
        let mut parser = StreamParser::new();
        let events = parser
            .push(": comment\nevent: message\ndata: [DONE]\n")
            .unwrap();
        assert_eq!(events, [Event::Done]);
    }

    #[test]
    fn chat_only_omits_tools_with_and_without_usage_reporting() {
        let request = request().without_tools();
        for body in [request.body(), request.body_with_usage()] {
            assert!(!body.contains(r#""tools":"#));
            assert!(body.contains(r#""stream":true"#));
        }
    }

    #[test]
    fn the_body_offers_the_tools() {
        let body = request().body();
        assert!(body.contains(r#""tools""#));
        assert!(body.contains("read_file"));
        assert!(body.contains("list_dir"));
        assert!(body.contains("propose_command"));
    }

    #[test]
    fn tool_calls_are_assembled_from_fragments() {
        let mut parser = StreamParser::new();
        let first = r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"read_file","arguments":"{\"pa"}}]}}]}"#;
        let second = r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"th\":\"Cargo.toml\"}"}}]}}]}"#;
        assert_eq!(parser.push(&format!("{first}\n")).unwrap().len(), 0);
        assert_eq!(parser.push(&format!("{second}\n")).unwrap().len(), 0);

        let events = parser.push("data: [DONE]\n").unwrap();
        assert_eq!(
            events,
            [
                Event::ToolCall(ToolCall {
                    id: "call_1".to_owned(),
                    name: "read_file".to_owned(),
                    arguments: r#"{"path":"Cargo.toml"}"#.to_owned(),
                }),
                Event::Done,
            ]
        );
    }

    #[test]
    fn malformed_data_is_an_error() {
        let mut parser = StreamParser::new();
        assert!(parser.push("data: {oops}\n").is_err());
    }
}
