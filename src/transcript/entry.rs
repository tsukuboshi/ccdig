//! One line of a session transcript.
//!
//! The decoding is lenient where the prompt classification depends on it:
//! `null` reads as empty, unknown fields are ignored, invalid UTF-8 becomes
//! U+FFFD, and one mistyped block empties the prompt text. Tool blocks are read one by one, so a broken block hides only
//! itself.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use crate::when::Stamp;

/// The tool that shows the user a plan to approve.
pub const PLAN_TOOL: &str = "ExitPlanMode";

/// What the user answered through Claude Code's question dialog, as it
/// records it on the line of the call's result (`toolUseResult`), by
/// question.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Answers {
    /// Each question's answer: the label picked, or the labels picked
    /// joined by `, `, with any words the user typed in their own.
    pub given: HashMap<String, String>,
    /// The notes the user added to an answer.
    pub notes: HashMap<String, String>,
}

/// One element of a message's content.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Block {
    /// Anything else: images, and blocks with missing fields.
    Other,
    /// Text written by the user or the assistant.
    Text(String),
    /// The assistant's thinking, or empty when the line keeps only its
    /// signature, or the block is `redacted_thinking`.
    Thinking(String),
    /// The output of a tool call.
    ToolResult(ToolResult),
    /// A tool call made by the assistant.
    ToolUse(ToolUse),
}

/// A message's content, read two ways.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Content {
    /// Every element of array content, in order, so a block's position is
    /// its index in the line.
    pub blocks: Vec<Block>,
    /// Whether array content holds a tool result, as the prompt check reads
    /// it.
    pub has_tool_result: bool,
    /// The prompt text: string content as is, or the
    /// text blocks joined by newlines, or empty when any block is mistyped.
    pub text: String,
}

/// One line of a transcript, reduced to the fields ccdig uses.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    /// What the user answered through a question dialog, or `None` when
    /// the line does not record it, as a line of another tool's result and
    /// the lines of Claude Code before it recorded answers do not.
    pub answers: Option<Answers>,
    /// The message content.
    pub content: Content,
    /// The working directory the session ran in.
    pub cwd: String,
    /// Why the tool call a user line answers did not run
    /// (`toolDenialKind`), such as `user-rejected`; empty when it ran or
    /// the line does not say.
    pub denial_kind: String,
    /// What the user typed when they turned the call down
    /// (`userFeedback`); empty when the line does not say.
    pub feedback: String,
    /// The markers that say the harness, not a person, wrote the line.
    pub flags: Flags,
    /// The git branch checked out at the time.
    pub git_branch: String,
    /// The ID of the response an assistant line is part of, or empty.
    pub message_id: String,
    /// The model that wrote an assistant line.
    pub model: String,
    /// Who produced a user line, such as `human` or `task-notification`.
    /// `None` for sessions recorded before Claude Code wrote the field.
    pub origin: Option<String>,
    /// The ID of the line this one follows in the conversation, or empty
    /// for the first. Two lines with the same parent are two tries at the
    /// same turn: the user sent a prompt again in place of the first.
    pub parent_uuid: String,
    /// The permission mode a user line was written in, such as `plan` or
    /// `auto`; empty when the line does not say.
    pub permission_mode: String,
    /// What kind of line this is.
    pub role: Role,
    /// The session the line belongs to; a sub-agent's lines carry the
    /// parent session's ID.
    pub session_id: String,
    /// The skill running when the line was written (`attributionSkill`).
    pub skill: String,
    /// When the line was written.
    pub timestamp: Option<Stamp>,
    /// The session title, on `ai-title` lines.
    pub title: String,
    /// The tokens of the response an assistant line is part of, which
    /// every line of the response repeats.
    pub usage: Option<Usage>,
    /// The line's ID, which a resumed session repeats.
    pub uuid: String,
    /// The version of Claude Code that wrote the line (`version`); empty
    /// when the line does not say.
    pub version: String,
}

/// The markers on a line that the harness, not a person, wrote.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Flags {
    /// The summary inserted when the context is compacted.
    pub compact_summary: bool,
    /// Content the harness injected, such as a skill body.
    pub meta: bool,
    /// Sub-agent traffic.
    pub sidechain: bool,
}

/// A field with a type the prompt check does not accept.
#[derive(Clone, Copy, Debug)]
struct Mistyped;

/// The JSON of a line, with every field optional so `null` reads as empty.
#[derive(Deserialize)]
struct RawEntry<'line> {
    /// `aiTitle`.
    #[serde(rename = "aiTitle")]
    ai_title: Option<String>,
    /// `attributionSkill`.
    #[serde(rename = "attributionSkill")]
    attribution_skill: Option<String>,
    /// `cwd`.
    cwd: Option<String>,
    /// `gitBranch`.
    #[serde(rename = "gitBranch")]
    git_branch: Option<String>,
    /// `isCompactSummary`.
    #[serde(rename = "isCompactSummary")]
    is_compact_summary: Option<bool>,
    /// `isMeta`.
    #[serde(rename = "isMeta")]
    is_meta: Option<bool>,
    /// `isSidechain`.
    #[serde(rename = "isSidechain")]
    is_sidechain: Option<bool>,
    /// `type`.
    #[serde(rename = "type")]
    kind: Option<String>,
    /// `message`.
    #[serde(borrow)]
    message: Option<RawMessage<'line>>,
    /// `origin`.
    origin: Option<RawOrigin>,
    /// `parentUuid`.
    #[serde(rename = "parentUuid")]
    parent_uuid: Option<String>,
    /// `permissionMode`, on the user lines of recent Claude Code.
    #[serde(rename = "permissionMode")]
    permission_mode: Option<String>,
    /// `sessionId`.
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    /// `timestamp`, parsed separately so a bad value rejects the line.
    timestamp: Option<String>,
    /// `toolDenialKind`, on the result of a call that did not run.
    #[serde(rename = "toolDenialKind")]
    tool_denial_kind: Option<String>,
    /// `toolUseResult`: what a tool returned, decoded only for the answers
    /// to a question dialog, so that a value of another shape cannot
    /// reject the line.
    #[serde(borrow, rename = "toolUseResult")]
    tool_use_result: Option<&'line RawValue>,
    /// `userFeedback`, on the result of a call the user turned down with a
    /// comment.
    #[serde(rename = "userFeedback")]
    user_feedback: Option<String>,
    /// `uuid`.
    uuid: Option<String>,
    /// `version`, the Claude Code that wrote the line.
    version: Option<String>,
    /// `wireToolInputs`: the untruncated input of each tool call, by the
    /// call's ID, decoded only for a line with tool calls so that a value of
    /// another shape cannot reject the line.
    #[serde(borrow, rename = "wireToolInputs")]
    wire_tool_inputs: Option<&'line RawValue>,
}

/// The JSON of `message`.
#[derive(Deserialize)]
struct RawMessage<'line> {
    /// A string or an array of blocks, decoded after the line.
    #[serde(borrow)]
    content: Option<&'line RawValue>,
    /// The response's ID, which every line of the response repeats.
    id: Option<String>,
    /// The model that wrote an assistant message.
    model: Option<String>,
    /// The tokens the response used, decoded after the line so that a
    /// value of another shape cannot reject it.
    #[serde(borrow)]
    usage: Option<&'line RawValue>,
}

/// The JSON of `toolUseResult`, for the answers to a question dialog.
#[derive(Deserialize)]
struct RawToolUseResult {
    /// `annotations`: by question, an object with the `notes` on the
    /// answer, among others.
    annotations: Option<HashMap<String, Value>>,
    /// `answers`: by question, the answer.
    answers: Option<HashMap<String, Value>>,
}

/// The JSON of `message.usage`.
#[derive(Deserialize)]
struct RawUsage {
    /// `cache_creation_input_tokens`.
    #[serde(rename = "cache_creation_input_tokens")]
    cache_creation: Option<u64>,
    /// `cache_read_input_tokens`.
    #[serde(rename = "cache_read_input_tokens")]
    cache_read: Option<u64>,
    /// `input_tokens`.
    #[serde(rename = "input_tokens")]
    input: Option<u64>,
    /// `output_tokens`.
    #[serde(rename = "output_tokens")]
    output: Option<u64>,
}

/// The tokens a response used, as Claude Code recorded them.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Usage {
    /// Input tokens not read from or written to the cache.
    pub input: u64,
    /// Output tokens.
    pub output: u64,
    /// Input tokens read from the cache.
    pub cache_read: u64,
    /// Input tokens written to the cache.
    pub cache_creation: u64,
}

/// The JSON of `origin`.
#[derive(Deserialize)]
struct RawOrigin {
    /// `human`, `task-notification`, `peer`, and so on.
    kind: Option<String>,
}

/// What kind of line an entry is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    /// A line carrying the session title.
    AiTitle,
    /// The assistant's message.
    Assistant,
    /// Anything else, such as `permission-mode` or `summary`.
    Other,
    /// A user message, typed or injected.
    User,
}

/// The output of a tool call.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolResult {
    /// Whether the tool reported a failure.
    pub is_error: bool,
    /// The output text; array output has its text parts joined by newlines.
    pub text: String,
    /// The call this answers.
    pub tool_use_id: String,
}

/// A tool call made by the assistant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolUse {
    /// The call's ID, which its result refers to.
    pub id: String,
    /// The arguments, as the model wrote them.
    pub input: Value,
    /// The tool's name, such as `Bash`.
    pub name: String,
    /// For `ExitPlanMode`: whether the plan in the input was taken from a
    /// plan file written before the call, as Claude Code wrote the input
    /// without it.
    pub plan_from_file: bool,
    /// For `ExitPlanMode`: whether Claude Code wrote the input without the
    /// plan and no plan file written before it in the transcript holds it.
    pub plan_missing: bool,
}

impl Usage {
    /// Adds the tokens in `other`.
    pub const fn add(&mut self, other: Self) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        self.cache_creation = self.cache_creation.saturating_add(other.cache_creation);
    }
}

/// Decodes one JSONL line, or `None` when it is not a transcript entry.
pub fn decode_line(line: &[u8]) -> Option<Entry> {
    let text = String::from_utf8_lossy(line);
    // serde reads a JSON array into a struct field by field; Go did not.
    if !text.trim_start().starts_with('{') {
        return None;
    }
    let raw: RawEntry<'_> = serde_json::from_str(&text).ok()?;
    let timestamp = match raw.timestamp {
        Some(ref value) => Some(Stamp::parse_rfc3339(value)?),
        None => None,
    };
    let (mut content, model, message_id, usage) = raw.message.map_or_else(
        || (Content::default(), String::new(), String::new(), None),
        |message| {
            (
                decode_content(message.content),
                message.model.unwrap_or_default(),
                message.id.unwrap_or_default(),
                message.usage.and_then(decode_usage),
            )
        },
    );
    if let Some(wire) = raw.wire_tool_inputs {
        use_wire_inputs(&mut content.blocks, wire);
    }
    Some(Entry {
        answers: raw.tool_use_result.and_then(decode_answers),
        content,
        cwd: raw.cwd.unwrap_or_default(),
        denial_kind: raw.tool_denial_kind.unwrap_or_default(),
        feedback: raw.user_feedback.unwrap_or_default(),
        flags: Flags {
            compact_summary: raw.is_compact_summary.unwrap_or_default(),
            meta: raw.is_meta.unwrap_or_default(),
            sidechain: raw.is_sidechain.unwrap_or_default(),
        },
        git_branch: raw.git_branch.unwrap_or_default(),
        message_id,
        model,
        origin: raw.origin.map(|origin| origin.kind.unwrap_or_default()),
        parent_uuid: raw.parent_uuid.unwrap_or_default(),
        permission_mode: raw.permission_mode.unwrap_or_default(),
        role: match raw.kind.as_deref() {
            Some("ai-title") => Role::AiTitle,
            Some("assistant") => Role::Assistant,
            Some("user") => Role::User,
            Some(_) | None => Role::Other,
        },
        session_id: raw.session_id.unwrap_or_default(),
        skill: raw.attribution_skill.unwrap_or_default(),
        timestamp,
        title: raw.ai_title.unwrap_or_default(),
        usage,
        uuid: raw.uuid.unwrap_or_default(),
        version: raw.version.unwrap_or_default(),
    })
}

/// Reads the answers in `toolUseResult`, or `None` when it holds none, as
/// the result of another tool does. An answer or a note that is not a
/// string is left out.
fn decode_answers(raw: &RawValue) -> Option<Answers> {
    let result: RawToolUseResult = serde_json::from_str(raw.get()).ok()?;
    let strings = |values: HashMap<String, Value>| -> HashMap<String, String> {
        values
            .into_iter()
            .filter_map(|(key, value)| match value {
                Value::String(text) => Some((key, text)),
                Value::Array(_)
                | Value::Bool(_)
                | Value::Null
                | Value::Number(_)
                | Value::Object(_) => None,
            })
            .collect()
    };
    let answers = strings(result.answers?);
    let annotations = result.annotations.unwrap_or_default();
    let notes = annotations
        .iter()
        .filter_map(|(question, notes)| {
            Some((question.clone(), notes.get("notes")?.as_str()?.to_owned()))
        })
        .collect();
    Some(Answers {
        given: answers,
        notes,
    })
}

/// Reads `message.usage`, or `None` when it is not an object.
fn decode_usage(raw: &RawValue) -> Option<Usage> {
    let usage: RawUsage = serde_json::from_str(raw.get()).ok()?;
    Some(Usage {
        input: usage.input.unwrap_or_default(),
        output: usage.output.unwrap_or_default(),
        cache_read: usage.cache_read.unwrap_or_default(),
        cache_creation: usage.cache_creation.unwrap_or_default(),
    })
}

/// Reads one element of array content.
fn block(item: &Value) -> Block {
    let Value::Object(ref fields) = *item else {
        return Block::Other;
    };
    match fields.get("type").and_then(Value::as_str) {
        Some("text") => fields
            .get("text")
            .and_then(Value::as_str)
            .map_or(Block::Other, |text| Block::Text(text.to_owned())),
        Some("thinking") => Block::Thinking(
            fields
                .get("thinking")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        ),
        Some("redacted_thinking") => Block::Thinking(String::new()),
        Some("tool_result") => tool_result(fields),
        Some("tool_use") => tool_use(fields),
        Some(_) | None => Block::Other,
    }
}

/// Reads a message's content into blocks and the prompt text.
fn decode_content(raw: Option<&RawValue>) -> Content {
    let value = raw
        .and_then(|content| serde_json::from_str(content.get()).ok())
        .unwrap_or(Value::Null);
    match value {
        Value::String(text) => Content {
            blocks: Vec::new(),
            has_tool_result: false,
            text,
        },
        Value::Array(items) => {
            let (text, has_tool_result) = prompt_text(&items).unwrap_or_default();
            Content {
                blocks: items.iter().map(block).collect(),
                has_tool_result,
                text,
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::Object(_) => Content::default(),
    }
}

/// The string at `key`, or `None` when it is absent or `null`. Another type
/// is `Mistyped`, which made Go reject the whole array.
fn optional_str<'value>(
    fields: &'value Map<String, Value>,
    key: &str,
) -> Result<Option<&'value str>, Mistyped> {
    let Some(value) = fields.get(key) else {
        return Ok(None);
    };
    match *value {
        Value::Null => Ok(None),
        Value::String(ref text) => Ok(Some(text)),
        Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_) => Err(Mistyped),
    }
}

/// The prompt text and tool-result check for array content: the text
/// blocks joined by newlines, or `None` when any element is not an object
/// whose `type` and `text` are strings or absent.
fn prompt_text(items: &[Value]) -> Option<(String, bool)> {
    let mut texts = Vec::new();
    let mut has_tool_result = false;
    for item in items {
        let (kind, text) = match *item {
            Value::Null => (None, None),
            Value::Object(ref fields) => (
                optional_str(fields, "type").ok()?,
                optional_str(fields, "text").ok()?,
            ),
            Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => return None,
        };
        match kind {
            Some("text") => texts.push(text.unwrap_or_default()),
            Some("tool_result") => has_tool_result = true,
            Some(_) | None => {}
        }
    }
    Some((texts.join("\n"), has_tool_result))
}

/// Reads a `tool_result` block; one without the call ID is `Other`.
fn tool_result(fields: &Map<String, Value>) -> Block {
    let Some(tool_use_id) = fields.get("tool_use_id").and_then(Value::as_str) else {
        return Block::Other;
    };
    let text = fields
        .get("content")
        .map_or_else(String::new, |content| match *content {
            Value::String(ref text) => text.clone(),
            Value::Array(ref parts) => parts
                .iter()
                .filter_map(|part| match block(part) {
                    Block::Text(text) => Some(text),
                    Block::Other
                    | Block::Thinking(_)
                    | Block::ToolResult(_)
                    | Block::ToolUse(_) => None,
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::Object(_) => String::new(),
        });
    Block::ToolResult(ToolResult {
        is_error: fields
            .get("is_error")
            .and_then(Value::as_bool)
            .unwrap_or_default(),
        text,
        tool_use_id: tool_use_id.to_owned(),
    })
}

/// Reads a `tool_use` block; one without an ID or a name is `Other`.
fn tool_use(fields: &Map<String, Value>) -> Block {
    let (Some(id), Some(name)) = (
        fields.get("id").and_then(Value::as_str),
        fields.get("name").and_then(Value::as_str),
    ) else {
        return Block::Other;
    };
    Block::ToolUse(ToolUse {
        id: id.to_owned(),
        input: fields.get("input").cloned().unwrap_or(Value::Null),
        name: name.to_owned(),
        plan_missing: false,
        plan_from_file: false,
    })
}

/// Lays the untruncated input in `wire` over each tool call's input, when
/// `wire` is an object holding an object for the call's ID. The `tool_use`
/// block keeps a shortened copy of long inputs, and also keys the model did
/// not send, such as the plan of `ExitPlanMode`, so a key of `wire` replaces
/// the block's value and the block's other keys stay. A block input that is
/// not an object is replaced. Any other shape of `wire` leaves the inputs as
/// they are.
fn use_wire_inputs(blocks: &mut [Block], wire: &RawValue) {
    if !blocks
        .iter()
        .any(|block| matches!(*block, Block::ToolUse(_)))
    {
        return;
    }
    let Ok(mut inputs) = serde_json::from_str::<Map<String, Value>>(wire.get()) else {
        return;
    };
    for block in blocks {
        if let Block::ToolUse(ref mut call) = *block
            && let Some(Value::Object(full)) = inputs.remove(&call.id)
        {
            match call.input {
                Value::Object(ref mut recorded) => recorded.extend(full),
                Value::Null
                | Value::Bool(_)
                | Value::Number(_)
                | Value::String(_)
                | Value::Array(_) => call.input = Value::Object(full),
            }
        }
    }
}

#[cfg(test)]
mod tests;
