//! Masking, in the two steps the filters sit between. A picker masks the
//! text, which `--grep` searches; the record then waits as a `Draft` while
//! the filters see its real metadata, which `--project` matches; and only
//! `Mask::seal` gives it out, with the metadata masked too.

use serde_json::Value;

use super::Select;
use crate::failure::Failure;
use crate::record::{MatchLine, Outcome, Turn};
use crate::redact::{Counts, ExtraMasks, Redactor};
use crate::transcript::entry::Usage;
use crate::when::Stamp;

/// A record whose text is masked and whose metadata is not yet. The record
/// cannot be taken out but through `Mask::seal`.
pub struct Draft<T>(T);

/// The masking applied to what is printed: the built-in rules and the masks
/// `--mask` and `--mask-values` ask for, or none under `--no-mask`; and the
/// home directory as Claude Code names a project after it, which `seal`
/// takes off the start of a project's name for `project_name`.
pub struct Mask {
    /// The home directory as a project's name starts with it, or empty.
    home: String,
    /// The rules, or `None` under `--no-mask`.
    rules: Option<Redactor>,
}

/// The masked title of a record's transcript, and what masking it counted.
pub struct Title<'title> {
    /// What masking the title counted, or `None` for a sub-agent's
    /// transcript, whose title may give way to its session's, so
    /// `inherit_title` counts it.
    pub masked: Option<&'title Counts>,
    /// The masked title, or empty.
    pub text: &'title str,
}

impl<T> Draft<T>
where
    T: Select,
{
    /// Gives a call what `find` says it came to, with the text masked, as a
    /// result's is, and what that counted added to the record's.
    pub fn answer<'found, F>(&mut self, mask: &Mask, find: F)
    where
        F: FnOnce(&str) -> Option<&'found Outcome>,
    {
        let Some((id, slot, redacted)) = self.0.outcome_mut() else {
            return;
        };
        let Some(found) = find(id) else {
            return;
        };
        let (text, counts) = masked(mask, &found.text, redacted);
        *slot = Some(Outcome {
            is_error: found.is_error,
            denial: found.denial.clone(),
            text,
        });
        self.0.masked_mut().merge(&counts);
    }

    /// Whether the record can be the last reply of its turn: a reply.
    pub fn finalizable(&mut self) -> bool {
        self.0.final_mut().is_some()
    }

    /// Where the record notes which including patterns matched it.
    pub fn hits_mut(&mut self) -> &mut Vec<usize> {
        &mut self.0.search_mut().hits
    }

    /// The draft of what `wrap` makes of the record, as when a picker puts
    /// a kind's record in a `Turn`. `wrap` only wraps it; it must not keep
    /// the record.
    pub fn map<U, F>(self, wrap: F) -> Draft<U>
    where
        U: Select,
        F: FnOnce(T) -> U,
    {
        Draft(wrap(self.0))
    }

    /// Marks the record as one `--around-records` or `--around-turns` keeps
    /// as context.
    pub fn mark_context(&mut self) {
        self.0.search_mut().matched = false;
    }

    /// Marks the record as the last reply of its turn.
    pub fn mark_final(&mut self) {
        if let Some(is_final) = self.0.final_mut() {
            *is_final = true;
        }
    }

    /// Marks the record as one the user sent another prompt in place of.
    pub fn mark_superseded(&mut self) {
        if let Some(superseded) = self.0.superseded_mut() {
            *superseded = true;
        }
    }

    /// Marks the record as plain text with no reply in its turn.
    pub fn mark_unanswered(&mut self) {
        if let Some(unanswered) = self.0.unanswered_mut() {
            *unanswered = true;
        }
    }

    /// Where the record lists the lines `--grep` matched. They come from
    /// the text, which is already masked.
    pub fn matches_mut(&mut self) -> &mut Vec<MatchLine> {
        &mut self.0.search_mut().matches
    }

    /// `record`, whose text a picker masked.
    pub const fn new(record: T) -> Self {
        Self(record)
    }

    /// The record as the filters see it.
    pub const fn record(&self) -> &T {
        &self.0
    }

    /// Numbers the record with the turn it is in; see `Head::turn`.
    pub fn set_turn(&mut self, turn: usize) {
        self.0.head_mut().turn = turn;
    }

    /// Whether the record can be superseded: a prompt.
    pub fn supersedable(&mut self) -> bool {
        self.0.superseded_mut().is_some()
    }

    /// Gives a call when `find` says its result was written, and how long
    /// after the call that was.
    pub fn time_answer<F>(&mut self, find: F)
    where
        F: FnOnce(&str) -> Option<Stamp>,
    {
        let Some((id, called, at, took)) = self.0.answered_mut() else {
            return;
        };
        let Some(answered) = find(id) else {
            return;
        };
        *at = Some(answered);
        // A result written with a time before its call's tells no time.
        *took = answered.millis_after(&called);
    }

    /// Where the record carries the tokens of its response, `None` for a
    /// kind that does not.
    pub fn usage_mut(&mut self) -> Option<&mut Option<Usage>> {
        self.0.usage_mut()
    }

    /// Gives a shell command what `find` says it wrote, masked as text is,
    /// and what that counted added to the record's.
    pub fn write_output<'found, F>(&mut self, mask: &Mask, find: F)
    where
        F: FnOnce(&str) -> Option<&'found str>,
    {
        let Some((line, slot, redacted)) = self.0.output_mut() else {
            return;
        };
        let Some(found) = find(line) else {
            return;
        };
        let (text, counts) = masked(mask, found, redacted);
        *slot = text;
        self.0.masked_mut().merge(&counts);
    }
}

impl Mask {
    /// Rewrites the tool's output `turn` carries as indented JSON when it
    /// is a JSON object or array, so that its strings read decoded, for
    /// Markdown. The output was masked as the tool wrote it, where an
    /// escape such as `\u0041` can hide a secret from the rules, so the
    /// decoded strings and keys are masked again, and what that counts is
    /// added to the record's. Any other output, and JSON whose numbers
    /// would be written otherwise, stays as it is.
    pub fn indent_json(&self, turn: &mut Turn) {
        let mut counts = Counts::default();
        let Some(text) = turn.tool_output_mut() else {
            return;
        };
        if !text.trim_start().starts_with(['{', '[']) {
            return;
        }
        let Ok(mut value) = serde_json::from_str::<Value>(text) else {
            return;
        };
        // A number too large for 64 bits, or written as `1e2`, would read
        // otherwise once written again.
        if numbers(text) != numbers(&value.to_string()) {
            return;
        }
        self.json(&mut value, &mut counts);
        let Ok(indented) = serde_json::to_string_pretty(&value) else {
            return;
        };
        *text = indented;
        turn.masked_mut().merge(&counts);
    }

    /// Masks every string in `value`, reporting whether anything changed
    /// and counting what it masked in `counts`.
    pub fn json(&self, value: &mut Value, counts: &mut Counts) -> bool {
        self.rules
            .as_ref()
            .is_some_and(|rules| rules.redact_json_counted(value, counts))
    }

    /// Applies the masks `--mask` and `--mask-values` ask for to `field`, a
    /// path, a branch, a tool's name, or another field that is not text,
    /// counting what it masked in `counts`.
    pub fn meta(&self, field: &str, counts: &mut Counts) -> String {
        self.rules.as_ref().map_or_else(
            || field.to_owned(),
            |rules| rules.meta_counted(field, counts),
        )
    }

    /// The built-in rules and the masks in `extra`, or none when `off`.
    ///
    /// # Errors
    ///
    /// When the rules do not compile, which is a bug.
    pub fn new(off: bool, extra: ExtraMasks) -> Result<Self, Failure> {
        if off {
            return Ok(Self {
                home: String::new(),
                rules: None,
            });
        }
        Redactor::with(extra)
            .map(|rules| Self {
                home: String::new(),
                rules: Some(rules),
            })
            .map_err(Failure::Rules)
    }

    /// The name of the project directory `project` without the home
    /// directory at its start: `~` for the home directory itself, and
    /// `project` whole when it does not start with it.
    fn project_name(&self, project: &str) -> String {
        if self.home.is_empty() {
            return project.to_owned();
        }
        match project.strip_prefix(self.home.as_str()) {
            Some("") => "~".to_owned(),
            Some(rest) => rest
                .strip_prefix('-')
                .filter(|name| !name.is_empty())
                .map_or_else(|| project.to_owned(), str::to_owned),
            None => project.to_owned(),
        }
    }

    /// The record in `draft`, with `title` as its session title and its
    /// metadata masked. This runs after the filters, so `--project` still
    /// matches the real paths.
    pub fn seal<T>(&self, draft: Draft<T>, title: &Title<'_>) -> T
    where
        T: Select,
    {
        let mut record = draft.0;
        let head = record.head_mut();
        title.text.clone_into(&mut head.session_title);
        if let Some(counts) = title.masked {
            head.masked.merge(counts);
        }
        let mut meta = Counts::default();
        head.cwd = self.meta(&head.cwd, &mut meta);
        head.git_branch = self.meta(&head.git_branch, &mut meta);
        // `project_name` repeats what `project` holds, so its masks count once.
        head.project_name = self.meta(&self.project_name(&head.project), &mut Counts::default());
        head.project = self.meta(&head.project, &mut meta);
        head.masked.merge(&meta);
        head.meta_masked = meta;
        let mut labels = Counts::default();
        for label in record.labels_mut() {
            *label = self.meta(label, &mut labels);
        }
        record.masked_mut().merge(&labels);
        record
    }

    /// Masks `text`, reporting whether anything changed and counting what
    /// it masked in `counts`.
    pub fn text(&self, text: &str, counts: &mut Counts) -> (String, bool) {
        self.rules.as_ref().map_or_else(
            || (text.to_owned(), false),
            |rules| rules.redact_counted(text, counts),
        )
    }

    /// This masking, with `home` as the home directory a project's name
    /// starts with, as Claude Code names a project after a path.
    pub fn with_home(self, home: String) -> Self {
        Self { home, ..self }
    }
}

/// The numbers in `json`, as written, in order: each run outside its
/// strings that starts with a digit or `-` and holds only what a number
/// can.
fn numbers(json: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut start: Option<usize> = None;
    for (at, character) in json.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            } else {
                // Inside a string.
            }
            continue;
        }
        let continues =
            character.is_ascii_digit() || matches!(character, '-' | '+' | '.' | 'e' | 'E');
        match start {
            Some(from) if !continues => {
                found.extend(json.get(from..at));
                start = None;
            }
            None if character.is_ascii_digit() || character == '-' => start = Some(at),
            Some(_) | None => {}
        }
        in_string = character == '"';
    }
    if let Some(from) = start {
        found.extend(json.get(from..));
    }
    found
}

/// `text` masked by `mask`, with what masking counted, marking `redacted`
/// when masking changed it.
fn masked(mask: &Mask, text: &str, redacted: &mut bool) -> (String, Counts) {
    let mut counts = Counts::default();
    let (masked, changed) = mask.text(text, &mut counts);
    *redacted |= changed;
    (masked, counts)
}
