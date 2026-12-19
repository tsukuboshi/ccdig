//! The kinds of record and how each is picked out of a line.

use alloc::borrow::Cow;
use core::mem;
use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::mask::Draft;
use super::{Extra, Pick, Select, Spot};
use crate::classify::denial::{Answer, comment_in, denial};
use crate::classify::human::{Reason, classify, is_no_response, is_notification};
use crate::classify::response::{
    ASK, DIALOGS, PLAN, Response, approved_plan, picked, response, without_launch_notes,
    without_repeated_plan,
};
use crate::classify::shell;
use crate::classify::slash::fold;
use crate::record::{
    Asked, Choice, Head, Kind, Outcome, Prompt, Reply, Search, Source, Summary, ToolCall,
    ToolResult, Touch, Turn,
};
use crate::redact::Counts;
use crate::transcript::entry::{Answers, Block, Entry, Role, Usage};
use crate::transcript::reader::Roles;
use crate::when::Stamp;

/// A call that shows the user a dialog.
struct Dialog {
    /// The questions the call asks, with the options offered for each,
    /// none of them picked yet; empty for a call that asks none.
    asked: Vec<Asked>,
    /// The plan the call shows for approval, or empty for a call that
    /// shows none.
    plan: String,
    /// The tool's name.
    tool: String,
}

/// What the user answered through a dialog, beyond the prompt's text.
#[derive(Default)]
struct DialogAnswer {
    /// Whether the user approved the plan.
    approved: bool,
    /// The questions asked, with the options offered for each.
    asked: Vec<Asked>,
    /// Whether the text is a comment of the user's on a call they turned
    /// down.
    commented: bool,
    /// The plan approved or turned down.
    plan: String,
}

/// What a result needs of the call it answers.
struct Call {
    /// The arguments, as the model wrote them.
    input: Value,
    /// The tool's name.
    name: String,
    /// The skill running when the call was made.
    skill: String,
}

/// Picks the records of the kinds in `types`, in the order they were
/// written.
pub struct Records {
    /// When calls are picked to print or count: the time of each result
    /// seen so far in the file, by its call's ID, the first one kept.
    answered: Option<HashMap<String, Stamp>>,
    /// Whether the thinking blocks without text are picked too, for
    /// `stats` to count them.
    empty_thinking: bool,
    /// When the records are numbered with their turn and replies are
    /// picked: the line ID and block of the last reply of each response so
    /// far in the file, by the response.
    last_replies: HashMap<usize, (String, usize)>,
    /// What the response so far answers, `prompt` or `notification`, or
    /// `None` before either.
    opener: Option<&'static str>,
    /// When the calls carry their results: for each call picked and each
    /// result seen so far in the file, by the call's ID, what it came to,
    /// unmasked, once its result is seen, which can be before the call.
    outcomes: Option<HashMap<String, Option<Outcome>>>,
    /// When the calls carry their results: the plans shown for approval so
    /// far in the file, by the call's ID, so a result does not repeat one.
    plans: HashMap<String, String>,
    /// Notes which prompts were sent again.
    prompts: Prompts,
    /// When the records are numbered with their turn and replies are
    /// picked: the turns so far in the file with a reply.
    replied: HashSet<usize>,
    /// The prompts and notifications so far in the file, which tells the
    /// responses apart.
    response: usize,
    /// Pairs the results with their calls.
    results: Results,
    /// When the calls carry their results: the tool of each call so far in
    /// the file, by its ID, so a result shows what it does on its own.
    tools: HashMap<String, String>,
    /// The prompts typed so far in the file, which numbers the records.
    turn: usize,
    /// Whether the records are numbered with their turn, which reads the
    /// user lines whatever the kinds.
    turns: bool,
    /// The kinds to pick.
    types: Types,
}

/// The kinds of record `Records` picks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "--type picks each kind on its own, so each is one switch"
)]
pub struct Types {
    /// Tool calls.
    pub calls: bool,
    /// The prompts a person typed.
    pub prompts: bool,
    /// The assistant's text blocks.
    pub replies: bool,
    /// Tool results.
    pub results: bool,
    /// Compaction summaries.
    pub summaries: bool,
    /// The assistant's thinking blocks.
    pub thinking: bool,
}

/// Picks the prompts a person typed, and what they answered through a
/// dialog.
#[derive(Default)]
pub struct Prompts {
    /// The first line of the last reply seen since the last prompt picked,
    /// unmasked, when `replies` is set: what a prompt follows when the line
    /// it follows is not known.
    after: String,
    /// When `replies` is set, for each line seen so far in the file, by its
    /// ID, the first line of the last reply on its branch, unmasked, or
    /// empty after a prompt: a prompt sent again in place of another
    /// follows the reply the other followed, not the replies after it.
    branch: HashMap<String, String>,
    /// The calls seen so far in the file that show the user a dialog, by
    /// ID.
    dialogs: HashMap<String, Dialog>,
    /// The last typed prompt seen so far in the file that follows each
    /// line, by the line's ID: a prompt sent again in place of another
    /// follows the same line.
    last: HashMap<String, String>,
    /// What the shell commands seen so far in the file wrote, unmasked, by
    /// the ID of the command's line, which the line of the output follows.
    outputs: HashMap<String, String>,
    /// Whether each prompt carries the first line of the reply before it,
    /// which reads every assistant line.
    replies: bool,
}

/// Picks the compaction summaries.
pub struct Summaries;

/// Picks the assistant's text blocks.
pub struct Replies;

/// Picks the assistant's thinking blocks: with `empty`, those without text
/// too.
pub struct Thoughts {
    /// Whether the blocks without text are picked too.
    pub empty: bool,
}

/// Picks tool calls.
pub struct Tools;

/// Picks tool results, pairing each with the call it answers.
#[derive(Default)]
pub struct Results {
    /// The calls seen so far in the file, by ID. Calls come before their
    /// results, so every result can find its call however the lines are
    /// filtered.
    calls: HashMap<String, Call>,
}

impl Types {
    /// Prompts and replies: the conversation, which `records` lists and
    /// `sessions` searches by default.
    pub const CONVERSATION: Self = Self {
        calls: false,
        prompts: true,
        replies: true,
        results: false,
        summaries: false,
        thinking: false,
    };

    /// The names `--type` gives the kinds, in the order the count of
    /// `records` lists them.
    pub fn names(self) -> Vec<&'static str> {
        [
            (self.prompts, "prompt"),
            (self.thinking, "thinking"),
            (self.replies, "reply"),
            (self.calls, "call"),
            (self.results, "result"),
            (self.summaries, "summary"),
        ]
        .into_iter()
        .filter_map(|(picked, name)| picked.then_some(name))
        .collect()
    }

    /// Whether any of the kinds is on an assistant line, or needs one, as
    /// a result needs its call.
    pub const fn reads_assistant(self) -> bool {
        self.replies || self.calls || self.results || self.thinking
    }
}

impl Records {
    /// Picks the kinds in `types` as `new` does, and the thinking blocks
    /// without text too, for `stats` to count them, with when each call got
    /// its result when `timed`, and each record numbered with its turn when
    /// `numbered`, for `--final` and `--turn`.
    pub fn counting_empty_thinking(types: Types, timed: bool, numbered: bool) -> Self {
        Self {
            answered: (types.calls && timed).then(HashMap::new),
            empty_thinking: true,
            turns: numbered,
            ..Self::new(types)
        }
    }

    /// Picks the kinds in `types`, the calls without their results, for
    /// what counts the records and prints none.
    pub fn new(types: Types) -> Self {
        Self {
            answered: None,
            empty_thinking: false,
            last_replies: HashMap::new(),
            opener: None,
            outcomes: None,
            plans: HashMap::new(),
            prompts: Prompts::default(),
            replied: HashSet::new(),
            response: 0,
            results: Results::default(),
            tools: HashMap::new(),
            turn: 0,
            turns: false,
            types,
        }
    }

    /// Notes the tool of each call on `entry`, and the plans those calls
    /// show for approval.
    fn note_calls(&mut self, entry: &Entry) {
        for block in &entry.content.blocks {
            if let Block::ToolUse(ref call) = *block {
                self.tools.insert(call.id.clone(), call.name.clone());
                if call.name == PLAN
                    && let Some(plan) = plan_of(&call.input)
                {
                    self.plans.insert(call.id.clone(), plan.to_owned());
                }
            }
        }
    }

    /// Notes the last block of `entry` that is a reply, if any, as the
    /// last reply of the response so far. A line without a time is never
    /// listed, so it is skipped.
    fn note_last_reply(&mut self, entry: &Entry) {
        if entry.timestamp.is_none() {
            return;
        }
        let last = entry
            .content
            .blocks
            .iter()
            .rposition(|block| is_reply(entry, block));
        if let Some(block) = last {
            self.replied.insert(self.turn);
            self.last_replies
                .insert(self.response, (entry.uuid.clone(), block));
        }
    }

    /// Notes when the results on `entry` were written, and what the calls
    /// whose results they are came to.
    fn note_outcomes(&mut self, entry: &Entry) {
        if let Some(ref mut answered) = self.answered
            && let Some(at) = entry.timestamp
        {
            for block in &entry.content.blocks {
                if let Block::ToolResult(ref result) = *block {
                    answered.entry(result.tool_use_id.clone()).or_insert(at);
                }
            }
        }
        let Some(ref mut outcomes) = self.outcomes else {
            return;
        };
        for block in &entry.content.blocks {
            // Claude Code can write a result on a line before its call, so
            // one is kept whether its call has been seen or not.
            if let Block::ToolResult(ref result) = *block {
                let slot = outcomes.entry(result.tool_use_id.clone()).or_insert(None);
                let plan = self.plans.get(&result.tool_use_id).map(String::as_str);
                let tool = self
                    .tools
                    .get(&result.tool_use_id)
                    .map_or("", String::as_str);
                *slot = Some(Outcome {
                    is_error: result.is_error,
                    // As for the result itself, in `Results::pick`.
                    denial: denial(Answer::of(entry, result)).kind,
                    text: without_repeated_plan(PLAN, plan, &result.text)
                        .or_else(|| without_launch_notes(tool, &result.text))
                        .unwrap_or_else(|| result.text.clone()),
                });
            }
        }
    }

    /// Picks the kinds in `types` as `new` does, each record numbered with
    /// its turn, for the matches `sessions` counts.
    pub fn numbering(types: Types) -> Self {
        Self {
            turns: true,
            ..Self::new(types)
        }
    }

    /// Picks the kinds in `types`, each call with its result and each
    /// record numbered with its turn, for printing them.
    pub fn with_results(types: Types) -> Self {
        Self {
            answered: types.calls.then(HashMap::new),
            outcomes: types.calls.then(HashMap::new),
            turns: true,
            ..Self::new(types)
        }
    }
}

impl Pick for Records {
    type Record = Turn;

    fn answered_at(&self, tool_use_id: &str) -> Option<Stamp> {
        self.answered.as_ref()?.get(tool_use_id).copied()
    }

    fn is_final(&self, record: &Turn, block: usize) -> bool {
        let Turn::Reply(ref reply) = *record else {
            return false;
        };
        self.last_replies
            .get(&reply.response)
            .is_some_and(|&(ref uuid, last)| *uuid == reply.source.uuid && last == block)
    }

    fn outcome(&self, tool_use_id: &str) -> Option<&Outcome> {
        self.outcomes.as_ref()?.get(tool_use_id)?.as_ref()
    }

    fn output(&self, line: &str) -> Option<&str> {
        self.prompts.output(line)
    }

    fn pick(&mut self, spot: &Spot<'_>, entry: &Entry) -> Vec<(usize, Draft<Turn>)> {
        let mut turns: Vec<(usize, Draft<Turn>)> = Vec::new();
        match entry.role {
            Role::User => {
                // With results picked too, `wants` may have accepted the line
                // for its results only. A typed prompt is never on a line
                // with a result, and a rejection's index comes after the
                // line's blocks, so a prompt's index cannot clash with a
                // result's in the check for resumed copies.
                let reason = classify(entry);
                if self.types.prompts
                    && matches!(
                        reason,
                        Reason::Human | Reason::Rejection | Reason::Shell | Reason::ToolResult
                    )
                {
                    let prompts = self.prompts.pick(spot, entry).into_iter();
                    turns.extend(prompts.map(|(index, prompt)| (index, prompt.map(Turn::Prompt))));
                }
                if self.types.summaries && reason == Reason::CompactSummary {
                    let summaries = Summaries.pick(spot, entry).into_iter();
                    turns.extend(
                        summaries.map(|(index, summary)| (index, summary.map(Turn::Summary))),
                    );
                }
                if self.types.results {
                    let results = self.results.pick(spot, entry).into_iter();
                    turns.extend(results.map(|(index, result)| (index, result.map(Turn::Result))));
                }
            }
            Role::Assistant => {
                if self.types.replies {
                    let (response, opener) = (self.response, self.opener);
                    let replies = Replies.pick(spot, entry).into_iter();
                    turns.extend(replies.map(|(index, reply)| {
                        (
                            index,
                            reply.map(|mut found| {
                                found.response = response;
                                found.answers = opener;
                                Turn::Reply(found)
                            }),
                        )
                    }));
                }
                if self.types.thinking {
                    let mut thoughts = Thoughts {
                        empty: self.empty_thinking,
                    };
                    let picked = thoughts.pick(spot, entry).into_iter();
                    turns.extend(
                        picked.map(|(index, thought)| (index, thought.map(Turn::Thinking))),
                    );
                }
                if self.types.calls {
                    let calls = Tools.pick(spot, entry);
                    if let Some(ref mut outcomes) = self.outcomes {
                        for pair in &calls {
                            outcomes
                                .entry(pair.1.record().tool_use_id.clone())
                                .or_insert(None);
                        }
                    }
                    turns.extend(
                        calls
                            .into_iter()
                            .map(|(index, call)| (index, call.map(Turn::Call))),
                    );
                }
            }
            Role::AiTitle | Role::Other => {}
        }
        turns.sort_by_key(|pair| pair.0);
        if self.turns {
            for pair in &mut turns {
                pair.1.set_turn(self.turn);
            }
        }
        turns
    }

    fn roles(&self) -> Roles {
        Roles {
            assistant: self.types.reads_assistant(),
            // A prompt can answer the dialog of a call.
            calls_to: if self.types.prompts { &DIALOGS } else { &[] },
            // A call's result is on a user line, and so is a prompt that
            // starts a turn.
            user: self.turns
                || self.types.prompts
                || self.types.results
                || self.types.summaries
                || self.outcomes.is_some()
                || self.answered.is_some(),
        }
    }

    fn superseded(&self, record: &Turn) -> bool {
        match *record {
            Turn::Prompt(ref prompt) => self.prompts.superseded(prompt),
            Turn::Call(_)
            | Turn::Reply(_)
            | Turn::Result(_)
            | Turn::Summary(_)
            | Turn::Thinking(_) => false,
        }
    }

    fn unanswered(&self, record: &Turn) -> bool {
        matches!(*record, Turn::Prompt(ref prompt)
            if self.turns
                && self.types.replies
                && prompt.kind == Kind::Text
                && !self.replied.contains(&prompt.head.turn))
    }

    fn wants(&mut self, entry: &Entry) -> bool {
        // Always called, so the results see every call before its result,
        // and the prompts every prompt sent again.
        let reason = classify(entry);
        let result = self.types.results && self.results.wants(entry);
        let prompt = self.types.prompts && self.prompts.wants_as(entry, reason);
        match entry.role {
            Role::User => {
                if self.turns && reason.is_typed() {
                    self.turn = self.turn.saturating_add(1);
                    self.response = self.response.saturating_add(1);
                    self.opener = Some("prompt");
                } else if self.turns && is_notification(entry, reason) {
                    self.response = self.response.saturating_add(1);
                    self.opener = Some("notification");
                } else {
                    // Neither starts a response.
                }
                self.note_outcomes(entry);
            }
            Role::Assistant => {
                if self.outcomes.is_some() {
                    self.note_calls(entry);
                }
                if self.turns && self.types.replies {
                    self.note_last_reply(entry);
                }
            }
            Role::AiTitle | Role::Other => {}
        }
        match entry.role {
            Role::User => {
                result || prompt || (self.types.summaries && reason == Reason::CompactSummary)
            }
            Role::Assistant => self.types.replies || self.types.calls || self.types.thinking,
            Role::AiTitle | Role::Other => false,
        }
    }
}

impl Pick for Prompts {
    type Record = Prompt;

    fn output(&self, line: &str) -> Option<&str> {
        self.outputs.get(line).map(String::as_str)
    }

    fn pick(&mut self, spot: &Spot<'_>, entry: &Entry) -> Vec<(usize, Draft<Prompt>)> {
        let reason = classify(entry);
        let mut picked = Vec::new();
        // Only the first prompt on the line follows the reply.
        let mut after = Some(self.take_after(entry));
        if reason != Reason::ToolResult {
            // A rejection is on the line of its tool result: its index
            // comes after the line's blocks.
            let (index, typed, kind, command, said) = if let Some(comment) = comment_in(entry) {
                let (kind, said) = self.commented_on(comment.call);
                (
                    entry.content.blocks.len(),
                    comment.text,
                    kind,
                    String::new(),
                    said,
                )
            } else {
                let (index, typed, kind, command) = typed_prompt(entry);
                (index, typed, kind, command, DialogAnswer::default())
            };
            let reply = after.take().unwrap_or_default();
            picked.push((
                index,
                drafted(spot, entry, &typed, kind, said, command, &reply),
            ));
        }
        // An answer can be on the line of a comment on another call, when
        // the calls were made together.
        if matches!(reason, Reason::ToolResult | Reason::Rejection) {
            picked.extend(
                self.responses(entry)
                    .into_iter()
                    .map(|(index, typed, kind, said)| {
                        let reply = after.take().unwrap_or_default();
                        (
                            index,
                            drafted(spot, entry, &typed, kind, said, String::new(), &reply),
                        )
                    }),
            );
        }
        picked
    }

    fn roles(&self) -> Roles {
        // The calls that show a dialog are on assistant lines, and so are
        // the replies.
        Roles {
            assistant: self.replies,
            calls_to: &DIALOGS,
            ..Roles::USER
        }
    }

    fn superseded(&self, record: &Prompt) -> bool {
        !record.parent_uuid.is_empty()
            && self
                .last
                .get(&record.parent_uuid)
                .is_some_and(|last| *last != record.source.uuid)
    }

    fn wants(&mut self, entry: &Entry) -> bool {
        self.wants_as(entry, classify(entry))
    }
}

impl Prompts {
    /// Whether `entry`, a line of tool results, holds an answer of the
    /// user's to a dialog, without making the prompts `responses` makes.
    fn answers_on(&self, entry: &Entry) -> bool {
        entry.content.blocks.iter().any(|block| match *block {
            Block::ToolResult(ref result) => self
                .dialogs
                .get(&result.tool_use_id)
                .is_some_and(|dialog| response(&dialog.tool, Answer::of(entry, result)).is_some()),
            Block::Other | Block::Text(_) | Block::Thinking(_) | Block::ToolUse(_) => false,
        })
    }

    /// What a comment of the user's on the call `call`, which they turned
    /// down, says: a plan turned down when the call showed one, an answer
    /// to the questions, none picked, when it asked some, and otherwise a
    /// rejection.
    fn commented_on(&self, call: &str) -> (Kind, DialogAnswer) {
        match self.dialogs.get(call) {
            Some(dialog) if dialog.tool == ASK => (
                Kind::Answer,
                DialogAnswer {
                    commented: true,
                    asked: dialog.asked.clone(),
                    ..DialogAnswer::default()
                },
            ),
            Some(dialog) if dialog.tool == PLAN => (
                Kind::Plan,
                DialogAnswer {
                    commented: true,
                    plan: dialog.plan.clone(),
                    ..DialogAnswer::default()
                },
            ),
            Some(_) | None => (
                Kind::Rejection,
                DialogAnswer {
                    commented: true,
                    ..DialogAnswer::default()
                },
            ),
        }
    }

    /// Notes the first line of the last reply on `entry`, an assistant
    /// line of the session's own, leaving out what the harness wrote in
    /// place of a reply; a line without one carries on the reply of the
    /// line it follows.
    fn note_reply(&mut self, entry: &Entry) {
        if entry.flags.sidechain {
            return;
        }
        let own = entry
            .content
            .blocks
            .iter()
            .rev()
            .find_map(|block| match *block {
                Block::Text(ref written) if !is_no_response(&entry.model, written) => {
                    written.lines().map(str::trim).find(|line| !line.is_empty())
                }
                Block::Other
                | Block::Text(_)
                | Block::Thinking(_)
                | Block::ToolResult(_)
                | Block::ToolUse(_) => None,
            });
        let reply = match own {
            Some(line) => {
                line.clone_into(&mut self.after);
                line.to_owned()
            }
            None => self
                .branch
                .get(&entry.parent_uuid)
                .cloned()
                .unwrap_or_default(),
        };
        self.branch.insert(entry.uuid.clone(), reply);
    }

    /// What the user answered through a dialog on `entry`, a line of tool
    /// results: each answer's index, after the line's blocks and its
    /// rejection's so that none clashes with a result's in the check for
    /// resumed copies, its text, and its kind.
    fn responses(&self, entry: &Entry) -> Vec<(usize, String, Kind, DialogAnswer)> {
        let after = entry.content.blocks.len().saturating_add(1);
        entry
            .content
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(index, block)| {
                let Block::ToolResult(ref result) = *block else {
                    return None;
                };
                let dialog = self.dialogs.get(&result.tool_use_id)?;
                let asked = &dialog.asked;
                let found = response(&dialog.tool, Answer::of(entry, result))?;
                let listed = || {
                    entry
                        .answers
                        .as_ref()
                        .map_or_else(Vec::new, |recorded| with_picks(asked, recorded))
                };
                let answered = || DialogAnswer {
                    asked: listed(),
                    ..DialogAnswer::default()
                };
                let (text, kind, said) = match found {
                    Response::Answer(text) => (text, Kind::Answer, answered()),
                    Response::Plan { approved, text } => (
                        text,
                        Kind::Plan,
                        DialogAnswer {
                            approved,
                            plan: if approved {
                                approved_plan(&result.text).unwrap_or(&dialog.plan)
                            } else {
                                &dialog.plan
                            }
                            .to_owned(),
                            ..DialogAnswer::default()
                        },
                    ),
                };
                Some((after.saturating_add(index), text, kind, said))
            })
            .collect()
    }

    /// The first line of the reply the prompt on `entry` follows, on its
    /// branch, or the last one seen when its branch is not known; the
    /// lines after it follow no reply until another comes.
    fn take_after(&mut self, entry: &Entry) -> String {
        let seen = mem::take(&mut self.after);
        if !self.replies {
            return String::new();
        }
        let after = self.branch.get(&entry.parent_uuid).cloned().unwrap_or(seen);
        self.branch.insert(entry.uuid.clone(), String::new());
        after
    }

    /// What `Pick::wants` says of `entry`, which `classify` says `reason`
    /// of, for a picker that has classified it already.
    fn wants_as(&mut self, entry: &Entry, reason: Reason) -> bool {
        if entry.role == Role::Assistant {
            for block in &entry.content.blocks {
                if let Block::ToolUse(ref call) = *block
                    && matches!(call.name.as_str(), ASK | PLAN)
                {
                    self.dialogs.insert(
                        call.id.clone(),
                        Dialog {
                            asked: asked_in(&call.input),
                            plan: plan_of(&call.input)
                                .unwrap_or_default()
                                .trim_end()
                                .to_owned(),
                            tool: call.name.clone(),
                        },
                    );
                }
            }
            if self.replies {
                self.note_reply(entry);
            }
            return false;
        }
        if self.replies {
            let reply = if reason.is_typed() {
                String::new()
            } else {
                self.branch
                    .get(&entry.parent_uuid)
                    .cloned()
                    .unwrap_or_default()
            };
            self.branch.insert(entry.uuid.clone(), reply);
        }
        match reason {
            Reason::Human | Reason::Shell => {
                if !entry.parent_uuid.is_empty() {
                    self.last
                        .insert(entry.parent_uuid.clone(), entry.uuid.clone());
                }
                true
            }
            Reason::Rejection => true,
            Reason::ToolResult => self.answers_on(entry),
            Reason::HarnessTag => {
                if let Some(written) = shell::output(&entry.content.text) {
                    self.outputs.insert(entry.parent_uuid.clone(), written);
                }
                false
            }
            Reason::CompactSummary
            | Reason::Empty
            | Reason::Interrupted
            | Reason::Meta
            | Reason::NonHumanOrigin
            | Reason::NotUser
            | Reason::Sidechain => false,
        }
    }

    /// Picks the prompts, each with the first line of the reply before it,
    /// for the digest.
    pub fn with_replies() -> Self {
        Self {
            replies: true,
            ..Self::default()
        }
    }
}

impl Pick for Summaries {
    type Record = Summary;

    fn pick(&mut self, spot: &Spot<'_>, entry: &Entry) -> Vec<(usize, Draft<Summary>)> {
        let mut masked = Counts::default();
        let (text, redacted) = spot.mask.text(entry.content.text.trim(), &mut masked);
        let source = source(spot, entry, &mut masked);
        vec![(
            0,
            Draft::new(Summary {
                head: spot.head(entry),
                text,
                redacted,
                source,
                search: Search::default(),
                masked,
            }),
        )]
    }

    fn roles(&self) -> Roles {
        Roles::USER
    }

    fn wants(&mut self, entry: &Entry) -> bool {
        classify(entry) == Reason::CompactSummary
    }
}

impl Pick for Replies {
    type Record = Reply;

    fn pick(&mut self, spot: &Spot<'_>, entry: &Entry) -> Vec<(usize, Draft<Reply>)> {
        blocks(entry, |block| match *block {
            Block::Text(ref written) if is_reply(entry, block) => {
                Some(assistant_block(spot, entry, written))
            }
            Block::Text(_)
            | Block::Other
            | Block::Thinking(_)
            | Block::ToolResult(_)
            | Block::ToolUse(_) => None,
        })
    }

    fn roles(&self) -> Roles {
        Roles::ASSISTANT
    }

    fn wants(&mut self, entry: &Entry) -> bool {
        entry.role == Role::Assistant
    }
}

impl Pick for Thoughts {
    type Record = Reply;

    fn pick(&mut self, spot: &Spot<'_>, entry: &Entry) -> Vec<(usize, Draft<Reply>)> {
        let empty = self.empty;
        blocks(entry, |block| match *block {
            Block::Thinking(ref written) if empty || !written.trim().is_empty() => Some(Reply {
                is_final: None,
                ..assistant_block(spot, entry, written)
            }),
            Block::Other
            | Block::Text(_)
            | Block::Thinking(_)
            | Block::ToolResult(_)
            | Block::ToolUse(_) => None,
        })
    }

    fn roles(&self) -> Roles {
        Roles::ASSISTANT
    }

    fn wants(&mut self, entry: &Entry) -> bool {
        entry.role == Role::Assistant
    }
}

impl Pick for Results {
    type Record = ToolResult;

    fn pick(&mut self, spot: &Spot<'_>, entry: &Entry) -> Vec<(usize, Draft<ToolResult>)> {
        blocks(entry, |block| match *block {
            Block::ToolResult(ref result) => {
                let call = self.calls.get(&result.tool_use_id);
                let mut masked = Counts::default();
                let mut input = call.map_or(Value::Null, |found| found.input.clone());
                let input_redacted = spot.mask.json(&mut input, &mut masked);
                let shown = call.and_then(|found| {
                    without_repeated_plan(&found.name, plan_of(&found.input), &result.text)
                        .or_else(|| without_launch_notes(&found.name, &result.text))
                });
                let (text, text_redacted) = spot
                    .mask
                    .text(shown.as_deref().unwrap_or(&result.text), &mut masked);
                let source = source(spot, entry, &mut masked);
                Some(ToolResult {
                    head: spot.head(entry),
                    tool: call.map_or_else(String::new, |found| found.name.clone()),
                    input,
                    tool_use_id: result.tool_use_id.clone(),
                    is_error: result.is_error,
                    // The line's keys speak for its one result; see
                    // `comment_in`.
                    denial: denial(Answer::of(entry, result)).kind,
                    text,
                    subagent: spot.subagent(),
                    spawned: spot.spawned(&mut masked),
                    redacted: input_redacted || text_redacted || spot.started.redacted,
                    source,
                    search: Search::default(),
                    skill: call.map_or_else(String::new, |found| found.skill.clone()),
                    touched: call
                        .map_or_else(Touch::default, |found| touch(&found.name, &found.input)),
                    masked,
                })
            }
            Block::Other | Block::Text(_) | Block::Thinking(_) | Block::ToolUse(_) => None,
        })
    }

    fn roles(&self) -> Roles {
        Roles::BOTH
    }

    fn wants(&mut self, entry: &Entry) -> bool {
        match entry.role {
            Role::Assistant => {
                for block in &entry.content.blocks {
                    if let Block::ToolUse(ref call) = *block {
                        self.calls.insert(
                            call.id.clone(),
                            Call {
                                input: call.input.clone(),
                                name: call.name.clone(),
                                skill: entry.skill.clone(),
                            },
                        );
                    }
                }
                false
            }
            // Block by block: unlike the prompt check, a mistyped sibling
            // block must not hide the results.
            Role::User => entry
                .content
                .blocks
                .iter()
                .any(|block| matches!(*block, Block::ToolResult(_))),
            Role::AiTitle | Role::Other => false,
        }
    }
}

impl Pick for Tools {
    type Record = ToolCall;

    fn pick(&mut self, spot: &Spot<'_>, entry: &Entry) -> Vec<(usize, Draft<ToolCall>)> {
        blocks(entry, |block| match *block {
            Block::ToolUse(ref call) => {
                let mut masked = Counts::default();
                let mut input = call.input.clone();
                let redacted = spot.mask.json(&mut input, &mut masked);
                let source = source(spot, entry, &mut masked);
                Some(ToolCall {
                    head: spot.head(entry),
                    tool: call.name.clone(),
                    input,
                    plan_missing: (call.name == PLAN).then_some(call.plan_missing),
                    plan_source: (call.name == PLAN && !call.plan_missing)
                        .then_some(if call.plan_from_file { "file" } else { "input" }),
                    tool_use_id: call.id.clone(),
                    result: None,
                    result_timestamp: None,
                    duration_ms: None,
                    skill: entry.skill.clone(),
                    subagent: spot.subagent(),
                    spawned: spot.spawned(&mut masked),
                    usage: None,
                    redacted: redacted || spot.started.redacted,
                    source,
                    search: Search::default(),
                    model: entry.model.clone(),
                    touched: touch(&call.name, &call.input),
                    masked,
                })
            }
            Block::Other | Block::Text(_) | Block::Thinking(_) | Block::ToolResult(_) => None,
        })
    }

    fn roles(&self) -> Roles {
        Roles::ASSISTANT
    }

    fn wants(&mut self, entry: &Entry) -> bool {
        entry.role == Role::Assistant
    }
}

impl Select for Prompt {
    fn extra(&self) -> Extra<'_> {
        Extra {
            kind: Some(self.kind.name()),
            ..Extra::default()
        }
    }

    fn grep_text(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.text)
    }

    fn head_mut(&mut self) -> &mut Head {
        &mut self.head
    }

    fn kind(&self) -> &'static str {
        "prompt"
    }

    fn labels_mut(&mut self) -> Vec<&mut String> {
        vec![&mut self.command]
    }

    fn masked_mut(&mut self) -> &mut Counts {
        &mut self.masked
    }

    fn output_mut(&mut self) -> Option<(&str, &mut String, &mut bool)> {
        (self.kind == Kind::Bash).then_some((
            self.source.uuid.as_str(),
            &mut self.output,
            &mut self.redacted,
        ))
    }

    fn search_mut(&mut self) -> &mut Search {
        &mut self.search
    }

    fn source_mut(&mut self) -> &mut Source {
        &mut self.source
    }

    fn superseded_mut(&mut self) -> Option<&mut bool> {
        Some(&mut self.superseded)
    }

    fn unanswered_mut(&mut self) -> Option<&mut bool> {
        Some(&mut self.unanswered)
    }
}

impl Select for Reply {
    fn extra(&self) -> Extra<'_> {
        Extra {
            skill: Some(&self.skill),
            ..Extra::default()
        }
    }

    fn grep_text(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.text)
    }

    fn head_mut(&mut self) -> &mut Head {
        &mut self.head
    }

    fn kind(&self) -> &'static str {
        "reply"
    }

    fn labels_mut(&mut self) -> Vec<&mut String> {
        vec![
            &mut self.model,
            &mut self.skill,
            &mut self.subagent,
            &mut self.spawned.subagent_type,
        ]
    }

    fn masked_mut(&mut self) -> &mut Counts {
        &mut self.masked
    }

    fn search_mut(&mut self) -> &mut Search {
        &mut self.search
    }

    fn source_mut(&mut self) -> &mut Source {
        &mut self.source
    }

    fn usage_mut(&mut self) -> Option<&mut Option<Usage>> {
        Some(&mut self.usage)
    }
}

impl Select for Summary {
    fn extra(&self) -> Extra<'_> {
        Extra::default()
    }

    fn grep_text(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.text)
    }

    fn head_mut(&mut self) -> &mut Head {
        &mut self.head
    }

    fn kind(&self) -> &'static str {
        "summary"
    }

    fn labels_mut(&mut self) -> Vec<&mut String> {
        Vec::new()
    }

    fn masked_mut(&mut self) -> &mut Counts {
        &mut self.masked
    }

    fn search_mut(&mut self) -> &mut Search {
        &mut self.search
    }

    fn source_mut(&mut self) -> &mut Source {
        &mut self.source
    }
}

impl Select for ToolCall {
    fn answered_mut(&mut self) -> Option<(&str, Stamp, &mut Option<Stamp>, &mut Option<u64>)> {
        Some((
            &self.tool_use_id,
            self.head.timestamp,
            &mut self.result_timestamp,
            &mut self.duration_ms,
        ))
    }

    fn extra(&self) -> Extra<'_> {
        Extra {
            skill: Some(&self.skill),
            tool: Some(&self.tool),
            touched: Some(&self.touched),
            ..Extra::default()
        }
    }

    /// Each string in the input, named for where it is, as in
    /// `input.edits[0].new_string`.
    fn grep_fields(&self) -> Vec<(String, Cow<'_, str>)> {
        let mut fields = Vec::new();
        strings_in(&self.input, "input".to_owned(), &mut fields);
        fields
    }

    /// The input as compact JSON.
    fn grep_text(&self) -> Cow<'_, str> {
        Cow::Owned(self.input.to_string())
    }

    fn head_mut(&mut self) -> &mut Head {
        &mut self.head
    }

    fn kind(&self) -> &'static str {
        "call"
    }

    fn labels_mut(&mut self) -> Vec<&mut String> {
        let mut labels = vec![
            &mut self.tool,
            &mut self.model,
            &mut self.skill,
            &mut self.subagent,
            &mut self.spawned.subagent_type,
        ];
        labels.extend(self.result.as_mut().map(|result| &mut result.denial));
        labels
    }

    fn masked_mut(&mut self) -> &mut Counts {
        &mut self.masked
    }

    fn outcome_mut(&mut self) -> Option<(&str, &mut Option<Outcome>, &mut bool)> {
        Some((&self.tool_use_id, &mut self.result, &mut self.redacted))
    }

    fn search_mut(&mut self) -> &mut Search {
        &mut self.search
    }

    fn source_mut(&mut self) -> &mut Source {
        &mut self.source
    }

    fn usage_mut(&mut self) -> Option<&mut Option<Usage>> {
        Some(&mut self.usage)
    }
}

impl Select for Turn {
    fn answered_mut(&mut self) -> Option<(&str, Stamp, &mut Option<Stamp>, &mut Option<u64>)> {
        selected_mut(self).answered_mut()
    }

    fn extra(&self) -> Extra<'_> {
        selected(self).extra()
    }

    fn final_mut(&mut self) -> Option<&mut bool> {
        // A thinking block is a `Reply` too, but never a turn's last reply.
        match *self {
            Self::Reply(ref mut reply) => reply.is_final.as_mut(),
            Self::Call(_)
            | Self::Prompt(_)
            | Self::Result(_)
            | Self::Summary(_)
            | Self::Thinking(_) => None,
        }
    }

    fn grep_fields(&self) -> Vec<(String, Cow<'_, str>)> {
        selected(self).grep_fields()
    }

    fn grep_text(&self) -> Cow<'_, str> {
        selected(self).grep_text()
    }

    fn head_mut(&mut self) -> &mut Head {
        selected_mut(self).head_mut()
    }

    fn kind(&self) -> &'static str {
        // A thinking block is a `Reply`, whose own kind is `reply`.
        self.type_name()
    }

    fn labels_mut(&mut self) -> Vec<&mut String> {
        selected_mut(self).labels_mut()
    }

    fn masked_mut(&mut self) -> &mut Counts {
        selected_mut(self).masked_mut()
    }

    fn outcome_mut(&mut self) -> Option<(&str, &mut Option<Outcome>, &mut bool)> {
        selected_mut(self).outcome_mut()
    }

    fn output_mut(&mut self) -> Option<(&str, &mut String, &mut bool)> {
        selected_mut(self).output_mut()
    }

    fn search_mut(&mut self) -> &mut Search {
        selected_mut(self).search_mut()
    }

    fn source_mut(&mut self) -> &mut Source {
        selected_mut(self).source_mut()
    }

    fn superseded_mut(&mut self) -> Option<&mut bool> {
        selected_mut(self).superseded_mut()
    }

    fn unanswered_mut(&mut self) -> Option<&mut bool> {
        selected_mut(self).unanswered_mut()
    }

    fn usage_mut(&mut self) -> Option<&mut Option<Usage>> {
        selected_mut(self).usage_mut()
    }
}

impl Select for ToolResult {
    fn extra(&self) -> Extra<'_> {
        Extra {
            denial: Some(&self.denial),
            is_error: Some(self.is_error),
            skill: Some(&self.skill),
            tool: Some(&self.tool),
            touched: Some(&self.touched),
            ..Extra::default()
        }
    }

    fn grep_text(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.text)
    }

    fn head_mut(&mut self) -> &mut Head {
        &mut self.head
    }

    fn kind(&self) -> &'static str {
        "result"
    }

    fn labels_mut(&mut self) -> Vec<&mut String> {
        vec![
            &mut self.tool,
            &mut self.denial,
            &mut self.skill,
            &mut self.subagent,
            &mut self.spawned.subagent_type,
        ]
    }

    fn masked_mut(&mut self) -> &mut Counts {
        &mut self.masked
    }

    fn search_mut(&mut self) -> &mut Search {
        &mut self.search
    }

    fn source_mut(&mut self) -> &mut Source {
        &mut self.source
    }
}

/// The prompt `typed` on `entry`, of `kind` with what it `said`, after the
/// reply whose first line is `after`, all masked. Only a typed prompt can
/// be sent again in place of another, so only it keeps the line it
/// follows.
fn drafted(
    spot: &Spot<'_>,
    entry: &Entry,
    typed: &str,
    kind: Kind,
    said: DialogAnswer,
    command: String,
    after: &str,
) -> Draft<Prompt> {
    let commented = said.commented;
    let mut masked = Counts::default();
    let (text, mut redacted) = spot.mask.text(typed.trim(), &mut masked);
    let mut mask = |value: &str| {
        let (found, changed) = spot.mask.text(value, &mut masked);
        redacted |= changed;
        found
    };
    let options = said
        .asked
        .into_iter()
        .map(|one| Asked {
            question: mask(&one.question),
            choices: one
                .choices
                .into_iter()
                .map(|choice| Choice {
                    label: mask(&choice.label),
                    description: mask(&choice.description),
                    preview: mask(&choice.preview),
                    picked: choice.picked,
                })
                .collect(),
            typed: mask(&one.typed),
            notes: mask(&one.notes),
            several: one.several,
        })
        .collect();
    let plan = mask(&said.plan);
    let (reply, _) = spot.mask.text(after, &mut masked);
    let source = source(spot, entry, &mut masked);
    Draft::new(Prompt {
        head: spot.head(entry),
        text,
        kind,
        command,
        options,
        plan,
        approved: (kind == Kind::Plan).then_some(said.approved),
        output: String::new(),
        permission_mode: entry.permission_mode.clone(),
        superseded: false,
        redacted,
        source,
        search: Search::default(),
        masked,
        parent_uuid: if matches!(kind, Kind::Bash | Kind::Slash | Kind::Text) {
            entry.parent_uuid.clone()
        } else {
            String::new()
        },
        after: reply,
        commented,
        unanswered: false,
    })
}

/// The record of `written`, a text or thinking block of the assistant line
/// `entry`, trimmed and masked.
fn assistant_block(spot: &Spot<'_>, entry: &Entry, written: &str) -> Reply {
    let mut masked = Counts::default();
    let (text, redacted) = spot.mask.text(written.trim(), &mut masked);
    let source = source(spot, entry, &mut masked);
    Reply {
        head: spot.head(entry),
        text,
        is_final: Some(false),
        answers: None,
        model: entry.model.clone(),
        skill: entry.skill.clone(),
        subagent: spot.subagent(),
        spawned: spot.spawned(&mut masked),
        usage: None,
        redacted: redacted || spot.started.redacted,
        source,
        search: Search::default(),
        masked,
        response: 0,
    }
}

/// Whether `block` of the assistant line `entry` is a reply: text that is
/// not blank and not the "No response requested." Claude Code writes.
fn is_reply(entry: &Entry, block: &Block) -> bool {
    matches!(*block, Block::Text(ref written)
        if !written.trim().is_empty() && !is_no_response(&entry.model, written))
}

/// The records `make` builds from the blocks of `entry`, each with its
/// block's index.
fn blocks<T>(entry: &Entry, make: impl Fn(&Block) -> Option<T>) -> Vec<(usize, Draft<T>)>
where
    T: Select,
{
    entry
        .content
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(index, block)| make(block).map(|record| (index, Draft::new(record))))
        .collect()
}

/// A typed prompt's block index, text, kind, and command: a shell command
/// typed with `!`, a slash command folded back into what was typed, or the
/// text as is.
fn typed_prompt(entry: &Entry) -> (usize, String, Kind, String) {
    if let Some(command) = shell::command(&entry.content.text) {
        return (0, command, Kind::Bash, String::new());
    }
    fold(&entry.content.text).map_or_else(
        || (0, entry.content.text.clone(), Kind::Text, String::new()),
        |folded| (0, folded.text, Kind::Slash, folded.command),
    )
}

/// The record inside `turn`.
fn selected(turn: &Turn) -> &dyn Select {
    match *turn {
        Turn::Prompt(ref prompt) => prompt,
        Turn::Reply(ref reply) | Turn::Thinking(ref reply) => reply,
        Turn::Call(ref call) => call,
        Turn::Result(ref result) => result,
        Turn::Summary(ref summary) => summary,
    }
}

/// Adds each string in `value`, at `path`, to `fields` with its path, in
/// the order the input has them: `.key` for a key of an object, `["key"]`
/// for one that could read as more of a path, and `[n]` for an item of an
/// array.
fn strings_in<'value>(
    value: &'value Value,
    path: String,
    fields: &mut Vec<(String, Cow<'value, str>)>,
) {
    match *value {
        Value::String(ref text) => fields.push((path, Cow::Borrowed(text))),
        Value::Array(ref items) => {
            for (index, item) in items.iter().enumerate() {
                strings_in(item, format!("{path}[{index}]"), fields);
            }
        }
        Value::Object(ref keys) => {
            for (key, item) in keys {
                let plain = !key.is_empty()
                    && key
                        .chars()
                        .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-');
                let step = if plain {
                    format!("{path}.{key}")
                } else {
                    format!("{path}[{}]", Value::String(key.clone()))
                };
                strings_in(item, step, fields);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// The record inside `turn`, to change.
fn selected_mut(turn: &mut Turn) -> &mut dyn Select {
    match *turn {
        Turn::Prompt(ref mut prompt) => prompt,
        Turn::Reply(ref mut reply) | Turn::Thinking(ref mut reply) => reply,
        Turn::Call(ref mut call) => call,
        Turn::Result(ref mut result) => result,
        Turn::Summary(ref mut summary) => summary,
    }
}

/// Where `entry` is, counting what masking the path counted in `masked`.
fn source(spot: &Spot<'_>, entry: &Entry, masked: &mut Counts) -> Source {
    Source {
        block: 0,
        file: spot.mask.meta(&spot.file.path.to_string_lossy(), masked),
        line: spot.line,
        uuid: entry.uuid.clone(),
    }
}

/// What a call of `tool` with `input`, before masking, changed: the file
/// an edit or a write went to, or a shell command, whose words may name it.
pub fn touch(tool: &str, input: &Value) -> Touch {
    let text = |key: &str| {
        input
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    match tool {
        "Edit" | "MultiEdit" | "Write" => Touch::Path(text("file_path")),
        "NotebookEdit" => Touch::Path(text("notebook_path")),
        "Bash" => Touch::Command(text("command")),
        _ => Touch::Nothing,
    }
}

/// The questions in the input of a call that asks the user some, with the
/// options offered for each, none of them picked; a question or an option
/// without the text it needs is left out.
fn asked_in(input: &Value) -> Vec<Asked> {
    input
        .get("questions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|asked| {
            let question = asked.get("question")?.as_str()?;
            let choices = asked
                .get("options")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|option| {
                    Some(Choice {
                        label: option.get("label")?.as_str()?.to_owned(),
                        description: text_of(option, "description"),
                        preview: text_of(option, "preview"),
                        picked: false,
                    })
                })
                .collect();
            Some(Asked {
                question: question.to_owned(),
                choices,
                typed: String::new(),
                notes: String::new(),
                several: asked
                    .get("multiSelect")
                    .and_then(Value::as_bool)
                    .unwrap_or_default(),
            })
        })
        .collect()
}

/// `asked` with what `recorded` says the user answered to each question:
/// the options picked, the words they typed, and their notes.
fn with_picks(asked: &[Asked], recorded: &Answers) -> Vec<Asked> {
    asked
        .iter()
        .map(|one| {
            let answer = recorded.given.get(&one.question).map_or("", String::as_str);
            let labels: Vec<&str> = one
                .choices
                .iter()
                .map(|choice| choice.label.as_str())
                .collect();
            let (flags, typed) = picked(answer, &labels, one.several);
            Asked {
                question: one.question.clone(),
                choices: one
                    .choices
                    .iter()
                    .zip(flags)
                    .map(|(choice, flag)| Choice {
                        picked: flag,
                        ..choice.clone()
                    })
                    .collect(),
                typed,
                notes: recorded
                    .notes
                    .get(&one.question)
                    .cloned()
                    .unwrap_or_default(),
                several: one.several,
            }
        })
        .collect()
}

/// The string at `key` of `object`, or empty when it is not one.
fn text_of(object: &Value, key: &str) -> String {
    object
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The plan in the input of a call that shows one for approval.
fn plan_of(input: &Value) -> Option<&str> {
    input.get("plan").and_then(Value::as_str)
}
