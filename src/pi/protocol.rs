//! Typed Pi RPC records: commands Pier sends, events Pier reads. Events Pier does not use land in `Unknown`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Commands written to Pi's stdin. `Process::send` adds a fresh `id` to those that have none.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Command {
    Prompt {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        streaming_behavior: Option<StreamingBehavior>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        images: Vec<ImageContent>,
    },
    ClearQueue,
    Abort,
    /// Pi goes on from a summary of the conversation, made now. It stops a run first.
    Compact {
        /// What the summary must keep, in the user's words.
        #[serde(skip_serializing_if = "Option::is_none")]
        custom_instructions: Option<String>,
    },
    GetState,
    /// The whole session as its file has it, used to show a resumed session's history: with what a summary replaced
    /// for the model.
    GetEntries,
    GetAvailableModels,
    SetModel {
        provider: String,
        model_id: String,
    },
    /// Levels the current model accepts (`["off"]` without reasoning support).
    GetAvailableThinkingLevels,
    SetThinkingLevel {
        level: String,
    },
    /// Cost and context-window usage of the session.
    GetSessionStats,
    /// Extension commands, prompt templates and skills; one runs by sending `/name` as a prompt.
    GetCommands,
    /// Display name of the session, shown in Pier's sidebar and by Pi's own /resume.
    SetSessionName {
        name: String,
    },
    /// The user messages a fork can start from (on the active branch).
    GetForkMessages,
    /// Switches to a new session holding the conversation up to just before this user message; the original stays.
    Fork {
        entry_id: String,
    },
    /// Reply to a dialog; must echo the request id. Set `confirmed` for a confirm, `value` for a choice or a text,
    /// `cancelled` to refuse any dialog.
    ExtensionUiResponse {
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        confirmed: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cancelled: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
}

impl Command {
    pub fn confirm(id: &str, confirmed: bool) -> Self {
        Command::ExtensionUiResponse { id: id.to_owned(), confirmed: Some(confirmed), cancelled: None, value: None }
    }

    pub fn cancel_dialog(id: &str) -> Self {
        Command::ExtensionUiResponse { id: id.to_owned(), confirmed: None, cancelled: Some(true), value: None }
    }

    pub fn answer_dialog(id: &str, value: String) -> Self {
        Command::ExtensionUiResponse { id: id.to_owned(), confirmed: None, cancelled: None, value: Some(value) }
    }
}

impl Command {
    /// A prompt with text only.
    pub fn prompt(message: impl Into<String>, streaming_behavior: Option<StreamingBehavior>) -> Self {
        Command::Prompt { message: message.into(), streaming_behavior, images: vec![] }
    }
}

/// An image sent with a prompt (Pi's `ImageContent`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageContent {
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// Base64.
    pub data: String,
    pub mime_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamingBehavior {
    /// Delivered after the current turn's tool calls.
    Steer,
    /// Delivered once Pi has nothing else to do (no tool calls, no steer left).
    FollowUp,
}

/// Events read from Pi's stdout.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Event {
    AgentStart,
    /// No more automatic work (retry, steer, follow-up) will follow.
    AgentSettled {
        #[serde(default)]
        aborted: bool,
    },
    MessageStart {
        message: Message,
    },
    MessageUpdate {
        assistant_message_event: StreamEvent,
    },
    MessageEnd {
        message: Message,
    },
    /// A tool's progress while it runs (the agents Pi called report theirs).
    ToolExecutionUpdate {
        #[serde(default)]
        tool_call_id: Option<String>,
        tool_name: String,
        #[serde(default)]
        partial_result: Option<ToolOutcome>,
    },
    ToolExecutionEnd {
        #[serde(default)]
        tool_call_id: Option<String>,
        tool_name: String,
        #[serde(default)]
        is_error: bool,
        #[serde(default)]
        result: Option<ToolOutcome>,
    },
    /// Full current queues, not a delta.
    QueueUpdate {
        #[serde(default)]
        steering: Vec<Queued>,
        #[serde(default)]
        follow_up: Vec<Queued>,
    },
    AutoRetryStart {
        #[serde(default)]
        attempt: u64,
        #[serde(default)]
        max_attempts: u64,
        /// How long Pi waits before it tries again.
        #[serde(default)]
        delay_ms: u64,
        #[serde(default)]
        error_message: String,
    },
    /// An extension failed: Pi goes on without what it was doing.
    #[serde(rename_all = "camelCase")]
    ExtensionError {
        #[serde(default)]
        extension_path: String,
        #[serde(default)]
        error: String,
    },
    /// Pi shortens a long conversation to a summary, which takes a while.
    CompactionStart {
        /// `manual` (asked for), `threshold` or `overflow`.
        #[serde(default)]
        reason: String,
    },
    CompactionEnd {
        #[serde(default)]
        aborted: bool,
        #[serde(default)]
        error_message: Option<String>,
    },
    ThinkingLevelChanged {
        level: String,
    },
    /// The session's display name changed; absent = cleared.
    SessionInfoChanged {
        #[serde(default)]
        name: Option<String>,
    },
    Response {
        /// The command's own id, sent back: Pi may answer two prompts out of order.
        #[serde(default)]
        id: Option<String>,
        command: String,
        success: bool,
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        data: Value,
    },
    ExtensionUiRequest(UiRequest),
    #[serde(other)]
    Unknown,
}

/// A streamed token's line (`message_update`): it also carries the whole partial message, which is never worth reading.
pub fn is_update(line: &[u8]) -> bool {
    const UPDATE: &[u8] = br#""type":"message_update""#;
    line.windows(UPDATE.len()).any(|w| w == UPDATE)
}

/// One line from Pi. A `message_update` line also carries the whole partial message: only its delta is read, so
/// streaming an answer does not cost a copy of the answer so far for every token.
pub fn read_event(line: &[u8]) -> serde_json::Result<Event> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Update {
        assistant_message_event: StreamEvent,
    }
    if is_update(line)
        && let Ok(u) = serde_json::from_slice::<Update>(line)
    {
        return Ok(Event::MessageUpdate { assistant_message_event: u.assistant_message_event });
    }
    serde_json::from_slice(line)
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub role: Role,
    #[serde(default)]
    pub content: Content,
    /// An extension's own message is meant for the user, not for Pi alone.
    #[serde(default)]
    pub display: bool,
    #[serde(default)]
    pub stop_reason: Option<String>,
    #[serde(default)]
    pub error_message: Option<String>,
    /// The model that wrote an answer: under a model that routes (Pier's Auto), the one it picked.
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    /// In milliseconds, kept with the message in the session file.
    #[serde(default)]
    pub timestamp: Option<u64>,
}

impl Message {
    /// `provider/id` of the model that wrote it.
    pub fn written_by(&self) -> Option<String> {
        Some(format!("{}/{}", self.provider.as_deref()?, self.model.as_deref()?))
    }

    pub fn is_error(&self) -> bool {
        self.role == Role::Assistant && self.stop_reason.as_deref() == Some("error")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    User,
    Assistant,
    /// An extension's own message.
    Custom,
    #[serde(other)]
    Other,
}

/// Message content: a plain string or a list of typed parts (only text parts are read).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Content {
    Text(String),
    Parts(Vec<Part>),
}

impl Default for Content {
    fn default() -> Self {
        Content::Text(String::new())
    }
}

impl Content {
    pub fn text(&self) -> String {
        match self {
            Content::Text(s) => s.clone(),
            Content::Parts(parts) => parts.iter().filter_map(|p| p.text.as_deref()).collect(),
        }
    }

    /// The images that came with it, base64.
    pub fn images(&self) -> Vec<std::sync::Arc<str>> {
        match self {
            Content::Text(_) => vec![],
            Content::Parts(parts) => parts.iter().filter(|p| p.kind == "image").filter_map(|p| p.data.as_deref().map(Into::into)).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Part {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
    /// For an image part: its bytes, base64.
    #[serde(default)]
    pub data: Option<String>,
}

/// A queued steer or follow-up: Pi sends either the text or a message object.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Queued {
    Text(String),
    Message { content: Content },
}

impl Queued {
    pub fn text(&self) -> String {
        match self {
            Queued::Text(s) => s.clone(),
            Queued::Message { content } => content.text(),
        }
    }
}

/// `data` of a successful `clear_queue` response: what was taken back.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearedQueue {
    #[serde(default)]
    pub steering: Vec<Queued>,
    #[serde(default)]
    pub follow_up: Vec<Queued>,
}

/// `result` of `tool_execution_end` (only what Pier uses).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct ToolOutcome {
    #[serde(default)]
    pub details: Value,
    /// What the model got back: text, and pictures (a browser's screenshots).
    #[serde(default)]
    pub content: Content,
}

/// The unified patch Pi's `edit` tool reports in its result details (`details.patch`).
pub fn patch_of(details: &Value) -> Option<String> {
    details.get("patch").and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_owned)
}

/// `data` of a `get_state` response (only what Pier uses).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateData {
    #[serde(default)]
    pub session_file: Option<String>,
    #[serde(default)]
    pub model: Option<ModelInfo>,
    #[serde(default)]
    pub thinking_level: Option<String>,
    #[serde(default)]
    pub session_name: Option<String>,
}

/// One entry of `get_commands`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PiCommand {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// `extension`, `prompt` (template) or `skill`.
    #[serde(default)]
    pub source: String,
}

/// One entry of `get_fork_messages`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkMessage {
    pub entry_id: String,
    #[serde(default)]
    pub text: String,
}

/// `data` of a `get_session_stats` response (only what Pier shows).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStats {
    /// US dollars for the whole session.
    #[serde(default)]
    pub cost: f64,
    /// Absent when no model or context window is known.
    #[serde(default)]
    pub context_usage: Option<ContextUsage>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextUsage {
    /// `None` right after a compaction, until the next answer gives real numbers.
    #[serde(default)]
    pub tokens: Option<u64>,
    #[serde(default)]
    pub context_window: u64,
    #[serde(default)]
    pub percent: Option<f64>,
}

/// The parts of Pi's Model object that Pier shows or sends back.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub provider: String,
    #[serde(default)]
    pub name: Option<String>,
    /// Supports thinking levels beyond `off`.
    #[serde(default)]
    pub reasoning: bool,
    /// What the model reads: `text`, `image`.
    #[serde(default)]
    pub input: Vec<String>,
}

impl ModelInfo {
    /// Unknown (no `input` list) counts as yes: Pi or the provider will say if not.
    pub fn takes_images(&self) -> bool {
        self.input.is_empty() || self.input.iter().any(|i| i == "image")
    }

    /// `provider/id`, the form `--model` takes.
    pub fn key(&self) -> String {
        format!("{}/{}", self.provider, self.id)
    }
}

/// One message of `get_entries`, i.e. a resumed session's history.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "role", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HistoryMessage {
    User {
        #[serde(default)]
        content: Content,
    },
    Assistant {
        #[serde(default)]
        content: Vec<AssistantPart>,
        #[serde(default)]
        stop_reason: Option<String>,
        #[serde(default)]
        error_message: Option<String>,
    },
    ToolResult {
        #[serde(default)]
        tool_call_id: Option<String>,
        tool_name: String,
        #[serde(default)]
        is_error: bool,
        #[serde(default)]
        details: Value,
        #[serde(default)]
        content: Content,
    },
    /// system, bashExecution, summaries: not shown.
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AssistantPart {
    Text {
        text: String,
    },
    Thinking {
        thinking: String,
    },
    ToolCall {
        #[serde(default)]
        id: Option<String>,
        name: String,
        #[serde(default)]
        arguments: Value,
    },
    #[serde(other)]
    Other,
}

/// One content-block delta of the assistant message being streamed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum StreamEvent {
    TextStart {
        #[serde(default)]
        content_index: u64,
    },
    ThinkingStart {
        #[serde(default)]
        content_index: u64,
    },
    ToolcallStart {
        #[serde(default)]
        content_index: u64,
        /// Tool call id, matching `toolCallId` of its execution events.
        #[serde(default)]
        id: Option<String>,
        #[serde(default)]
        tool_name: Option<String>,
    },
    TextDelta {
        #[serde(default)]
        content_index: u64,
        delta: String,
    },
    ThinkingDelta {
        #[serde(default)]
        content_index: u64,
        delta: String,
    },
    ToolcallDelta {
        #[serde(default)]
        content_index: u64,
        delta: String,
    },
    /// `content` is authoritative and replaces the streamed deltas.
    TextEnd {
        #[serde(default)]
        content_index: u64,
        content: Option<String>,
    },
    ThinkingEnd {
        #[serde(default)]
        content_index: u64,
        content: Option<String>,
    },
    ToolcallEnd {
        #[serde(default)]
        content_index: u64,
        tool_call: ToolCall,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ToolCall {
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

/// `extension_ui_request`. Dialogs block Pi until Pier answers with the same id.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "method", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UiRequest {
    Select {
        id: String,
        title: String,
        #[serde(default)]
        options: Vec<String>,
        #[serde(default)]
        timeout: Option<u64>,
    },
    Confirm {
        id: String,
        title: String,
        #[serde(default)]
        message: String,
        /// Milliseconds before Pi resolves the dialog to "not confirmed" on its own.
        #[serde(default)]
        timeout: Option<u64>,
    },
    Input {
        id: String,
        title: String,
        #[serde(default)]
        placeholder: Option<String>,
        #[serde(default)]
        timeout: Option<u64>,
    },
    Editor {
        id: String,
        title: String,
        #[serde(default)]
        prefill: Option<String>,
    },
    /// `status_text` absent = clear this key.
    SetStatus {
        status_key: String,
        status_text: Option<String>,
    },
    Notify {
        message: String,
    },
    /// setWidget, setTitle, set_editor_text: not shown yet.
    #[serde(other)]
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(s: &str) -> Event {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn a_streamed_update_reads_like_the_generic_parse() {
        let line = br#"{"type":"message_update","message":{"role":"assistant","content":[{"type":"text","text":"a long answer so far"}]},"assistantMessageEvent":{"type":"text_delta","contentIndex":0,"delta":"far"}}"#;
        assert_eq!(read_event(line).unwrap(), serde_json::from_slice::<Event>(line).unwrap());
        let other = br#"{"type":"agent_settled","aborted":true}"#;
        assert_eq!(read_event(other).unwrap(), Event::AgentSettled { aborted: true });
    }

    #[test]
    fn model_commands_serialize_to_pi_shapes() {
        let set = Command::SetModel { provider: "openrouter".into(), model_id: "deepseek/x".into() };
        assert_eq!(serde_json::to_value(set).unwrap(), json!({"type": "set_model", "provider": "openrouter", "modelId": "deepseek/x"}));
        let level = Command::SetThinkingLevel { level: "high".into() };
        assert_eq!(serde_json::to_value(level).unwrap(), json!({"type": "set_thinking_level", "level": "high"}));
        assert_eq!(serde_json::to_value(Command::GetAvailableModels).unwrap(), json!({"type": "get_available_models"}));
    }

    #[test]
    fn commands_serialize_to_pi_shapes() {
        let summary = Command::Compact { custom_instructions: Some("the API".into()) };
        assert_eq!(serde_json::to_value(summary).unwrap(), json!({"type": "compact", "customInstructions": "the API"}));
        let steer = Command::prompt("go", Some(StreamingBehavior::Steer));
        assert_eq!(serde_json::to_value(steer).unwrap(), json!({"type": "prompt", "message": "go", "streamingBehavior": "steer"}));
        let after = Command::prompt("go", Some(StreamingBehavior::FollowUp));
        assert_eq!(serde_json::to_value(after).unwrap(), json!({"type": "prompt", "message": "go", "streamingBehavior": "followUp"}));
        let plain = Command::prompt("go", None);
        assert_eq!(serde_json::to_value(plain).unwrap(), json!({"type": "prompt", "message": "go"}));
        let image = ImageContent { kind: "image", data: "AAA=".into(), mime_type: "image/png".into() };
        let with_image = Command::Prompt { message: "look".into(), streaming_behavior: None, images: vec![image] };
        assert_eq!(
            serde_json::to_value(with_image).unwrap(),
            json!({"type": "prompt", "message": "look", "images": [{"type": "image", "data": "AAA=", "mimeType": "image/png"}]})
        );
        assert_eq!(serde_json::to_value(Command::ClearQueue).unwrap(), json!({"type": "clear_queue"}));
        let fork = Command::Fork { entry_id: "abc".into() };
        assert_eq!(serde_json::to_value(fork).unwrap(), json!({"type": "fork", "entryId": "abc"}));
        assert_eq!(serde_json::to_value(Command::GetForkMessages).unwrap(), json!({"type": "get_fork_messages"}));
        let refuse = Command::cancel_dialog("u1");
        assert_eq!(serde_json::to_value(refuse).unwrap(), json!({"type": "extension_ui_response", "id": "u1", "cancelled": true}));
        let allow = Command::confirm("u2", true);
        assert_eq!(serde_json::to_value(allow).unwrap(), json!({"type": "extension_ui_response", "id": "u2", "confirmed": true}));
    }

    #[test]
    fn events_parse_and_unknown_ones_do_not_fail() {
        assert_eq!(ev(r#"{"type":"turn_start","whatever":1}"#), Event::Unknown);
        assert_eq!(ev(r#"{"type":"agent_settled"}"#), Event::AgentSettled { aborted: false });
        assert_eq!(
            ev(r#"{"type":"extension_ui_request","id":"u1","method":"confirm","title":"Allow?","timeout":5000}"#),
            Event::ExtensionUiRequest(UiRequest::Confirm {
                id: "u1".into(),
                title: "Allow?".into(),
                message: String::new(),
                timeout: Some(5000)
            })
        );
        assert_eq!(ev(r#"{"type":"extension_ui_request","id":"u3","method":"setWidget"}"#), Event::ExtensionUiRequest(UiRequest::Other));
        let Event::MessageStart { message } = ev(
            r#"{"type":"message_start","message":{"role":"user","content":[{"type":"text","text":"a"},{"type":"image","data":"AAA=","mimeType":"image/png"},{"type":"text","text":"b"}]}}"#,
        ) else {
            panic!()
        };
        assert_eq!(message.content.text(), "ab");
        assert_eq!(message.content.images().len(), 1);
        assert_eq!(
            ev(r#"{"type":"message_update","assistantMessageEvent":{"type":"start"}}"#),
            Event::MessageUpdate { assistant_message_event: StreamEvent::Other }
        );
    }
}
