//! What a run does, resolved from the command line and the environment:
//! plain data that holds neither clap's types nor anything read later.

use std::path::PathBuf;

use jiff::tz::TimeZone;
use regex::Regex;

use crate::collect::Reading;
use crate::collect::kinds::Types;
use crate::collect::mask::Mask;
use crate::filter::Query;
use crate::record::Cuts;
use crate::render::digest::Limits;
use crate::render::json::{Fields, Run};
use crate::stats::Grouping;
use crate::text::Lang;
use crate::when::TimeFormat;

/// A subcommand with everything it needs.
pub enum Config {
    /// `digest`.
    Digest {
        /// The size limits.
        limits: Limits,
        /// What to read and how to report it.
        shared: Box<Shared>,
    },
    /// `records`.
    Records {
        /// With `--format lines`, the keys to write before each line.
        columns: Vec<&'static str>,
        /// How many characters to keep of each text.
        cuts: Cuts,
        /// The keys to write.
        fields: Fields,
        /// The output format.
        format: Format,
        /// The kinds of record to pick.
        kinds: Types,
        /// With `--max-chars`, how many characters of text the records
        /// listed may have between them.
        max_chars: Option<usize>,
        /// What to read and how to report it.
        shared: Box<Shared>,
    },
    /// `sessions`.
    Sessions {
        /// The keys to write.
        fields: Fields,
        /// The output format.
        format: Format,
        /// What to read and how to report it.
        shared: Box<Shared>,
        /// The order of the sessions.
        sort: SessionSort,
    },
    /// `stats`.
    Stats {
        /// The keys to write.
        fields: Fields,
        /// The output format.
        format: Format,
        /// How to group the records, and which groups to keep, with
        /// `--limit`, which counts groups here.
        grouping: Grouping,
        /// The kinds of record to pick.
        kinds: Types,
        /// What to read and how to report it, without `--limit`.
        shared: Box<Shared>,
    },
    /// `version`.
    Version {
        /// The output format.
        format: VersionFormat,
    },
}

/// The output formats of `records`, `sessions`, and `stats`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    /// One page to read and to pass on.
    Html,
    /// One indented JSON document.
    Json,
    /// One JSON object per line.
    Jsonl,
    /// For `records`, one line per line a search matched.
    Lines,
    /// Markdown for reading.
    Markdown,
}

impl Format {
    /// Whether a person reads the format, as Markdown and HTML, rather than
    /// a program: it then takes `--lang`, and in `records` lists matched
    /// lines only when asked and indents the JSON a tool wrote.
    pub const fn is_read(self) -> bool {
        matches!(self, Self::Html | Self::Markdown)
    }
}

/// The order `sessions --sort` asks for.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SessionSort {
    /// Most prompts matched first, then most matches, then newest first.
    PromptMatches,
    /// Most replies matched first, then most matches, then newest first.
    ReplyMatches,
    /// Newest first, by the time of the first prompt.
    #[default]
    Time,
    /// Most matches of every type first, then newest first.
    TotalMatches,
}

impl SessionSort {
    /// For a sort by the matches, `--sort` as typed and the type whose
    /// matches come first, `None` for every type; `None` for time.
    pub const fn by_matches(self) -> Option<(&'static str, Option<&'static str>)> {
        match self {
            Self::PromptMatches => Some(("--sort prompt-matches", Some("prompt"))),
            Self::ReplyMatches => Some(("--sort reply-matches", Some("reply"))),
            Self::Time => None,
            Self::TotalMatches => Some(("--sort total-matches", None)),
        }
    }
}

/// How `--mask-report` writes the counts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaskReport {
    /// `{"masked":{"rule":count,...}}` on one line.
    Json,
    /// `ccdig: masked N by rule, ...`.
    Text,
}

/// What to do when a file or line cannot be read.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OnSkip {
    /// Warn, write the output, and end with status 1.
    Fail,
    /// Warn and go on.
    #[default]
    Warn,
}

/// What the subcommands that read transcripts share: where to read, what
/// to keep, how to mask it, and how to report the run.
pub struct Shared {
    /// The ID of the session Claude Code runs ccdig in, for the note that a
    /// search found it; `None` outside Claude Code and when `--session`
    /// names `current`, which says what to do with it.
    pub current: Option<String>,
    /// The patterns of `--forbid`, each with the text it was given as:
    /// when the output matches one, the run writes nothing and fails.
    pub forbid: Vec<(String, Regex)>,
    /// The language of the words around the records, in Markdown, HTML,
    /// and the digest.
    pub lang: Lang,
    /// How many records to print at most, or `None` for all of them.
    pub limit: Option<usize>,
    /// The masking to apply.
    pub mask: Mask,
    /// How to report what masking counted, or `None` not to.
    pub mask_report: Option<MaskReport>,
    /// What to do when input is skipped.
    pub on_skip: OnSkip,
    /// The filters.
    pub query: Query,
    /// How to read the transcripts.
    pub reading: Reading,
    /// Whether the report also says each value masked, which shows the
    /// secrets themselves.
    pub reveal_masked: bool,
    /// The transcript root.
    pub root: PathBuf,
    /// The flags that decide what the records hold, for the JSON envelope.
    pub run: Run,
    /// How JSON and JSON Lines write the times.
    pub time_format: TimeFormat,
    /// The zone for days and the times of Markdown and HTML.
    pub zone: TimeZone,
}

/// The output formats of `version`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VersionFormat {
    /// The version, the schema version, and the filter as one JSON object.
    Json,
    /// `ccdig v` and the version.
    Text,
}
