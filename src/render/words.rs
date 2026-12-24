//! The words Markdown, HTML, and the digest write around the records, in each
//! language `--lang` takes. Every `match` names each language, and each
//! kind of thing it words, so a new one does not build until it has its
//! words. The headings of the `stats` columns are looked up by key
//! instead, and a test checks that every key has its Japanese one. The
//! notes of a cut are made before the records are rendered, so `text`
//! words them.

#![expect(
    clippy::non_ascii_literal,
    reason = "the Japanese words are written as they read, so the table can be checked by eye"
)]

use super::view::{Fact, Label};
use crate::record::Kind;
use crate::text::{Lang, escape_inline, one_line};

/// The columns of the `sessions` table, in the order they are shown.
pub const SESSION_COLUMNS: [Column; 15] = [
    Column::text("started_at", "Started", "開始"),
    Column::named("ended_at", "Ended", "終了"),
    Column::text("session", "Session", "セッション"),
    Column::text("project", "Project", "プロジェクト"),
    Column::named("cwd", "Cwd", "作業ディレクトリ"),
    Column::named("branch", "Branch", "ブランチ"),
    Column::named("branches", "Branches", "ブランチ一覧"),
    Column::number("prompt_count", "Prompts", "プロンプト数"),
    Column::number("match_counts", "Matches", "一致数"),
    Column::text("first_match", "First match", "最初の一致"),
    Column::named("read_match_command", "Read match", "続きを読むコマンド"),
    Column::named("models", "Models", "モデル"),
    Column::named("commits", "Commits", "コミット"),
    Column::named("first_prompt", "First prompt", "最初のプロンプト"),
    Column::text("session_titles", "Title", "タイトル"),
];

/// The Japanese headings of the `stats` columns, by key. In English a
/// heading is the key itself, as `Session title` for `session_title`.
const STATS_COLUMNS: [(&str, &str); 36] = [
    ("session", "セッション"),
    ("project", "プロジェクト"),
    ("branch", "ブランチ"),
    ("type", "種別"),
    ("tool", "ツール"),
    ("command", "コマンド"),
    ("skill", "スキル"),
    ("subagent", "サブエージェント"),
    ("subagent_type", "サブエージェントの種類"),
    ("model", "モデル"),
    ("kind", "プロンプトの種類"),
    ("denial", "却下理由"),
    ("status", "状態"),
    ("grep", "パターン"),
    ("day", "日"),
    ("week", "週"),
    ("week_start", "週の初日"),
    ("week_end", "週の最終日"),
    ("month", "月"),
    ("session_title", "セッションのタイトル"),
    ("file", "ファイル"),
    ("count", "件数"),
    ("empty_thinking_count", "空の思考"),
    ("chars", "文字数"),
    ("session_count", "セッション数"),
    ("week_count", "週数"),
    ("first_at", "最初"),
    ("last_at", "最後"),
    ("input", "入力"),
    ("output", "出力"),
    ("cache_read", "キャッシュ読み取り"),
    ("cache_creation", "キャッシュ作成"),
    ("median_ms", "中央値 (ms)"),
    ("p90_ms", "p90 (ms)"),
    ("p95_ms", "p95 (ms)"),
    ("max_ms", "最大 (ms)"),
];

/// A column of a table, with its heading in each language.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Column {
    /// The heading in English.
    pub en: &'static str,
    /// The heading in Japanese.
    pub ja: &'static str,
    /// The key `--fields` names it by.
    pub key: &'static str,
    /// Whether the column is shown only when `--fields` names it.
    pub named: bool,
    /// Whether the column holds a number, aligned right.
    pub number: bool,
}

/// How a tool call ended, as the badge in its fold says it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Badge {
    /// The user, a hook, or a setting turned it down.
    Denied,
    /// The tool reported a failure.
    Error,
    /// Its file has no result for it.
    Missing,
    /// It ran, and the tool reported no failure.
    Ok,
}

/// A list item of a tool call or a tool result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    /// Why the call did not run.
    Denial,
    /// Whether the tool reported a failure.
    Error,
    /// What the call came to.
    Result,
    /// The tool's name.
    Tool,
}

impl Column {
    /// The heading of the column in `lang`.
    pub const fn heading(self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => self.en,
            Lang::Ja => self.ja,
        }
    }

    /// A column of text shown only when `--fields` names it.
    const fn named(key: &'static str, en: &'static str, ja: &'static str) -> Self {
        Self {
            named: true,
            ..Self::text(key, en, ja)
        }
    }

    /// A column of numbers.
    const fn number(key: &'static str, en: &'static str, ja: &'static str) -> Self {
        Self {
            en,
            ja,
            key,
            named: false,
            number: true,
        }
    }

    /// A column of text.
    const fn text(key: &'static str, en: &'static str, ja: &'static str) -> Self {
        Self {
            en,
            ja,
            key,
            named: false,
            number: false,
        }
    }
}

/// `title` made safe for a heading, a table cell, or the digest heading:
/// one line, with inline Markdown and HTML escaped; or the words for a
/// session without one, so it is never empty.
pub fn title(lang: Lang, title: &str) -> String {
    escape_inline(&plain_title(lang, title))
}

/// `titles` made safe for a table cell, as `title` makes one.
pub fn titles(lang: Lang, titles: &[String]) -> String {
    escape_inline(&plain_titles(lang, titles))
}

/// `titles` as the Title column of `sessions` shows them, each as
/// `plain_title` writes it: the first and the last, the one when they are
/// the same, joined by an arrow. Every title is in `session_titles` of
/// JSON and JSON Lines.
pub fn plain_titles(lang: Lang, titles: &[String]) -> String {
    let shown: Vec<&String> = match (titles.first(), titles.last()) {
        (Some(first), Some(last)) if first != last => vec![first, last],
        (Some(first), _) => vec![first],
        (None, _) => Vec::new(),
    };
    if shown.is_empty() {
        return plain_title(lang, "");
    }
    shown
        .iter()
        .map(|title| plain_title(lang, title))
        .collect::<Vec<_>>()
        .join(" \u{2192} ")
}

/// `title` on one line, or the words for a session without one, so it is
/// never empty; for a format that escapes it its own way.
pub fn plain_title(lang: Lang, title: &str) -> String {
    let line = one_line(title);
    if !line.is_empty() {
        return line;
    }
    match lang {
        Lang::En => "(untitled)",
        Lang::Ja => "(無題)",
    }
    .to_owned()
}

/// The title of the Markdown and the page of `sessions`.
pub const fn sessions_title(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Sessions",
        Lang::Ja => "セッション",
    }
}

/// The line under the title of `sessions` that counts them.
pub fn session_count(lang: Lang, sessions: usize) -> String {
    format!("- {}\n", sessions_counted(lang, sessions))
}

/// How many sessions there are, as the top of `sessions` says it.
pub fn sessions_counted(lang: Lang, sessions: usize) -> String {
    match lang {
        Lang::En => format!("Sessions: {sessions}"),
        Lang::Ja => format!("セッション: {sessions}"),
    }
}

/// The line above the table of `sessions` that says the columns of the
/// prompts selected, by their `headings`, are of the prompts `flags`,
/// which narrowed them, keep.
pub fn narrowed(lang: Lang, headings: &[&str], flags: &[&str]) -> String {
    let keep = if flags.len() == 1 { "keeps" } else { "keep" };
    match lang {
        Lang::En => {
            let are = if headings.len() == 1 { "is" } else { "are" };
            format!(
                "- {} {are} of the prompts {} {keep}\n",
                listed(headings),
                listed(flags)
            )
        }
        Lang::Ja => format!(
            "- {}は {} で残した依頼文のものです\n",
            headings.join("・"),
            flags.join("・")
        ),
    }
}

/// `names` as a list: `a and b`, or `a, b, and c`.
fn listed(names: &[&str]) -> String {
    match names.split_last() {
        Some((last, rest)) if rest.len() == 1 => format!("{} and {last}", rest.join(", ")),
        Some((last, rest)) if !rest.is_empty() => format!("{}, and {last}", rest.join(", ")),
        Some((last, _)) => (*last).to_owned(),
        None => String::new(),
    }
}

/// The line of `sessions` that counts the matches, `total`, with `by_type`
/// after the number.
pub fn match_count(lang: Lang, total: usize, by_type: &str) -> String {
    format!("- {}\n", matches_counted(lang, total, by_type))
}

/// How many matches there are, `total`, with `by_type` after the number,
/// as the top of `sessions` says it.
pub fn matches_counted(lang: Lang, total: usize, by_type: &str) -> String {
    match lang {
        Lang::En => format!("Matches: {total}{by_type}"),
        Lang::Ja => format!("一致: {total}{by_type}"),
    }
}

/// The title of the Markdown of `stats` and how many groups there are.
pub fn stats_head(lang: Lang, groups: usize, chars: bool) -> String {
    let mut head = format!(
        "# {}\n\n- {}\n",
        stats_title(lang),
        groups_counted(lang, groups)
    );
    if chars {
        head.extend(["- ", chars_counted(lang), "\n"]);
    }
    head
}

/// What the `Chars` column of `stats` counts.
pub const fn chars_counted(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Chars: the characters of the text, and of a call's input as compact JSON, after masking"
        }
        Lang::Ja => {
            "文字数: 本文の文字数。呼び出しは入力をコンパクトな JSON にした文字数で、どちらもマスク後に数える"
        }
    }
}

/// The title of the Markdown and the page of `stats`.
pub const fn stats_title(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Stats",
        Lang::Ja => "集計",
    }
}

/// How many groups there are, as the top of `stats` says it.
pub fn groups_counted(lang: Lang, groups: usize) -> String {
    match lang {
        Lang::En => format!("Groups: {groups}"),
        Lang::Ja => format!("グループ: {groups}"),
    }
}

/// The heading of the `stats` column of `key`: in English the key itself,
/// as `Session title` for `session_title`.
pub fn stats_column(lang: Lang, key: &str) -> String {
    match lang {
        Lang::En => column_label(key),
        Lang::Ja => stats_column_ja(key).map_or_else(|| column_label(key), str::to_owned),
    }
}

/// The Japanese heading of the `stats` column of `key`, when it has one.
pub fn stats_column_ja(key: &str) -> Option<&'static str> {
    STATS_COLUMNS
        .iter()
        .find(|&&(name, _)| name == key)
        .map(|&(_, heading)| heading)
}

/// `key` as a heading: `session_title` as `Session title`.
fn column_label(key: &str) -> String {
    let words = key.replace('_', " ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The title of the Markdown and the page of `records`.
pub const fn records_title(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Records",
        Lang::Ja => "記録",
    }
}

/// The count of `records`: how many records a search matched, with how
/// many are each of `types` after the number, how many `--around-records`
/// or `--around-turns` added as context, and how many calls show their
/// results.
pub fn record_count(
    lang: Lang,
    matched: usize,
    types: &[(&str, usize)],
    context: usize,
    with_results: usize,
) -> String {
    let by_type = by_type(types);
    let mut out = match lang {
        Lang::En => format!("Records: {matched}{by_type}"),
        Lang::Ja => format!("記録: {matched}{by_type}"),
    };
    if context > 0 {
        let count = context.to_string();
        out.extend(match lang {
            Lang::En => [" + ", &count, " context"],
            Lang::Ja => [" + 前後の記録 ", &count, ""],
        });
    }
    if with_results > 0 {
        let count = with_results.to_string();
        out.extend(match (lang, with_results) {
            (Lang::En, 1) => [", ", &count, " call with its result"],
            (Lang::En, _) => [", ", &count, " calls with their results"],
            (Lang::Ja, _) => ["、結果付きの call ", &count, ""],
        });
    }
    out
}

/// `types` and how many of each there are, as ` (prompt 2, call 1)`;
/// empty when there are none. The type names stay as `--type` takes them.
pub fn by_type(types: &[(&str, usize)]) -> String {
    if types.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = types
        .iter()
        .map(|&(name, count)| format!("{name} {count}"))
        .collect();
    format!(" ({})", parts.join(", "))
}

/// What masking did, as the top of the page says it: how many times each
/// of `counts` masked something, most first, or that nothing was masked.
pub fn masked(lang: Lang, counts: &[(String, usize)]) -> String {
    if counts.is_empty() {
        return match lang {
            Lang::En => "Masked nothing",
            Lang::Ja => "マスクしたものはありません",
        }
        .to_owned();
    }
    let parts: Vec<String> = counts
        .iter()
        .map(|&(ref rule, count)| match lang {
            Lang::En => format!("{count} by {rule}"),
            Lang::Ja => format!("{rule} {count} 件"),
        })
        .collect();
    match lang {
        Lang::En => format!("Masked {}", parts.join(", ")),
        Lang::Ja => format!("マスク: {}", parts.join("、")),
    }
}

/// What the top of the page says when `--no-mask` turned masking off.
pub const fn not_masked(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Not masked (--no-mask)",
        Lang::Ja => "マスクしていません (--no-mask)",
    }
}

/// The name of the list item that says `fact` under a section's heading.
pub const fn fact(lang: Lang, fact: &Fact<'_>) -> &'static str {
    match (lang, fact) {
        (Lang::En, &Fact::Project(_)) => "Project",
        (Lang::En, &Fact::Session(_)) => "Session",
        (Lang::En, &Fact::Models(_)) => "Model",
        (Lang::En, &Fact::PermissionModes(_)) => "Permission mode",
        (Lang::En | Lang::Ja, &Fact::AgentVersions(_)) => "Claude Code",
        (Lang::En, &Fact::Subagent(_)) => "Subagent",
        (Lang::En, &Fact::SubagentType(_)) => "Subagent type",
        (Lang::En, &Fact::Description(_)) => "Description",
        (Lang::Ja, &Fact::Project(_)) => "プロジェクト",
        (Lang::Ja, &Fact::Session(_)) => "セッション",
        (Lang::Ja, &Fact::Models(_)) => "モデル",
        (Lang::Ja, &Fact::PermissionModes(_)) => "権限モード",
        (Lang::Ja, &Fact::Subagent(_)) => "サブエージェント",
        (Lang::Ja, &Fact::SubagentType(_)) => "サブエージェントの種類",
        (Lang::Ja, &Fact::Description(_)) => "説明",
    }
}

/// The name of the fact under a section's heading that says the git
/// branch.
pub const fn branch(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Branch",
        Lang::Ja => "ブランチ",
    }
}

/// The name of the fact under a section's heading that says when the
/// earliest and the latest record shown were written, which the filters
/// may make later and earlier than the session's start and end.
pub const fn span(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Records shown",
        Lang::Ja => "表示している記録の期間",
    }
}

/// The turn `turn` in a record's heading.
pub fn turn(lang: Lang, turn: usize) -> String {
    match lang {
        Lang::En => format!("turn {turn}"),
        Lang::Ja => format!("ターン {turn}"),
    }
}

/// The words a heading names `label` with.
pub const fn label(lang: Lang, label: Label) -> &'static str {
    match (lang, label) {
        (Lang::En, Label::Answer) => "Answer",
        (Lang::En, Label::Plan) => "Plan",
        (Lang::En, Label::Call) => "Tool call",
        (Lang::En, Label::Prompt) => "Prompt",
        (Lang::En, Label::Reply) => "Reply",
        (Lang::En, Label::Result) => "Tool result",
        (Lang::En, Label::Summary) => "Summary",
        (Lang::En, Label::Thinking) => "Thinking",
        (Lang::Ja, Label::Answer) => "回答",
        (Lang::Ja, Label::Plan) => "プラン",
        (Lang::Ja, Label::Call) => "ツール呼び出し",
        (Lang::Ja, Label::Prompt) => "プロンプト",
        (Lang::Ja, Label::Reply) => "返答",
        (Lang::Ja, Label::Result) => "ツール結果",
        (Lang::Ja, Label::Summary) => "要約",
        (Lang::Ja, Label::Thinking) => "思考",
    }
}

/// What follows the heading of a summary, which Claude Code wrote when it
/// compacted the context.
pub const fn compacted(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "The context was compacted here",
        Lang::Ja => "ここで文脈を圧縮しました",
    }
}

/// What comes before the notes the user added to an answer.
pub const fn notes(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Notes",
        Lang::Ja => "メモ",
    }
}

/// The question ccdig asks for a plan Claude Code showed, as it does not
/// record the words it showed.
pub const fn plan_question(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Proceed with this plan?",
        Lang::Ja => "このプランで進めますか？",
    }
}

/// The option of going on with a plan.
pub const fn approve(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Approve",
        Lang::Ja => "承認",
    }
}

/// The option of turning a plan down.
pub const fn reject(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Reject",
        Lang::Ja => "差し戻し",
    }
}

/// What a shell command the user typed wrote is called.
pub const fn output(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Output",
        Lang::Ja => "出力",
    }
}

/// What the plan a prompt approved or turned down is called.
pub const fn plan(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Plan",
        Lang::Ja => "プラン",
    }
}

/// What a folded preview of an option is called.
pub const fn preview(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Preview",
        Lang::Ja => "プレビュー",
    }
}

/// What comes before the words the user typed in place of an option.
pub const fn typed(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Typed",
        Lang::Ja => "自分で打った回答",
    }
}

/// What marks the option the user picked for a question.
pub const fn picked(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "picked",
        Lang::Ja => "選択",
    }
}

/// What follows the heading of a record `--around-records` or
/// `--around-turns` added as context.
pub const fn context(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "(context)",
        Lang::Ja => "(前後の記録)",
    }
}

/// What follows the label of a reply that is the last of its turn, or
/// with `to_notification`, of the response to a notification.
pub const fn final_reply(lang: Lang, to_notification: bool) -> &'static str {
    match (lang, to_notification) {
        (Lang::En, false) => "(final)",
        (Lang::En, true) => "(final, to notification)",
        (Lang::Ja, false) => "(最終)",
        (Lang::Ja, true) => "(最終、通知への回答)",
    }
}

/// The name of the list item `item`.
pub const fn item(lang: Lang, item: Item) -> &'static str {
    match (lang, item) {
        (Lang::En, Item::Denial) => "Denial",
        (Lang::En, Item::Error) => "Error",
        (Lang::En, Item::Result) => "Result",
        (Lang::En, Item::Tool) => "Tool",
        (Lang::Ja, Item::Denial) => "却下理由",
        (Lang::Ja, Item::Error) => "エラー",
        (Lang::Ja, Item::Result) => "結果",
        (Lang::Ja, Item::Tool) => "ツール",
    }
}

/// Whether the tool reported a failure, as the `Error` item says it.
pub const fn failed(lang: Lang, failed: bool) -> &'static str {
    match (lang, failed) {
        (Lang::En, true) => "yes",
        (Lang::En, false) => "no",
        (Lang::Ja, true) => "あり",
        (Lang::Ja, false) => "なし",
    }
}

/// What a call came to, as the `Result` item says it: whether the tool
/// reported a failure, or `None` when the file has no result for it.
pub const fn ending(lang: Lang, failed: Option<bool>) -> &'static str {
    match (lang, failed) {
        (Lang::En, Some(false)) => "ok",
        (Lang::En, Some(true)) => "error",
        (Lang::En, None) => "(none)",
        (Lang::Ja, Some(false)) => "成功",
        (Lang::Ja, Some(true)) => "エラー",
        (Lang::Ja, None) => "(なし)",
    }
}

/// The words of `badge`.
pub const fn badge(lang: Lang, badge: Badge) -> &'static str {
    match (lang, badge) {
        (Lang::En, Badge::Denied) => "denied",
        (Lang::En, Badge::Error) => "error",
        (Lang::En, Badge::Missing) => "no result",
        (Lang::En, Badge::Ok) => "ok",
        (Lang::Ja, Badge::Denied) => "却下",
        (Lang::Ja, Badge::Error) => "エラー",
        (Lang::Ja, Badge::Missing) => "結果なし",
        (Lang::Ja, Badge::Ok) => "成功",
    }
}

/// What stands for the name of a tool whose call was not found.
pub const fn unknown_tool(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "(unknown)",
        Lang::Ja => "(不明)",
    }
}

/// What names lines `first` to `last` of `field`, written as the format
/// writes a key, or of the record's text when `None`; when `hits` is not
/// empty, the lines among them a search matched; and when `matched` is not
/// empty, what it matched, written as the format writes it, in
/// parentheses.
pub fn lines(
    lang: Lang,
    field: Option<&str>,
    first: usize,
    last: usize,
    hits: &[String],
    matched: &[String],
) -> String {
    let span = if first == last {
        first.to_string()
    } else {
        format!("{first}-{last}")
    };
    let mut out = match (lang, field) {
        (Lang::En, None) if first == last => format!("Line {span}"),
        (Lang::En, None) => format!("Lines {span}"),
        (Lang::En, Some(name)) if first == last => format!("{name} line {span}"),
        (Lang::En, Some(name)) => format!("{name} lines {span}"),
        (Lang::Ja, None) => format!("{span} 行目"),
        (Lang::Ja, Some(name)) => format!("{name} {span} 行目"),
    };
    if !hits.is_empty() {
        out.push_str(match lang {
            Lang::En => ", matched ",
            Lang::Ja => "、一致 ",
        });
        out.push_str(&hits.join(match lang {
            Lang::En => ", ",
            Lang::Ja => "、",
        }));
    }
    if !matched.is_empty() {
        let (open, between, close) = match lang {
            Lang::En => (" (", ", ", ")"),
            Lang::Ja => ("（", "、", "）"),
        };
        out.extend([open, &matched.join(between), close]);
    }
    out
}

/// What the digest writes before a prompt of `kind`, with a space after
/// it, or nothing for a prompt typed as plain text, a slash command, or a
/// shell command, whose `/` or `!` tells it.
pub const fn prompt_mark(lang: Lang, kind: Kind) -> &'static str {
    match (lang, kind) {
        (_, Kind::Bash | Kind::Slash | Kind::Text) => "",
        (Lang::En, Kind::Answer) => "(answer) ",
        (Lang::En, Kind::Plan) => "(plan) ",
        (Lang::En, Kind::Rejection) => "(rejection) ",
        (Lang::Ja, Kind::Answer) => "(回答) ",
        (Lang::Ja, Kind::Plan) => "(プラン) ",
        (Lang::Ja, Kind::Rejection) => "(却下) ",
    }
}

/// What the digest writes before the first line of the reply a prompt
/// came after: the reply before the prompt, not the one to it, so the
/// words say so.
pub const fn after(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "  - previous reply: ",
        Lang::Ja => "  - 直前の返答: ",
    }
}

/// The line that ends a document of records for the `count` records that
/// did not fit in `--max-chars`, with the `--since` that reads on from the
/// first of them when there is one.
pub fn records_omitted(lang: Lang, count: usize, since: Option<&str>) -> String {
    let what = match lang {
        Lang::En if count == 1 => "1 more record omitted".to_owned(),
        Lang::En => format!("{count} more records omitted"),
        Lang::Ja => format!("ほか {count} 件のレコードを省略"),
    };
    match (lang, since) {
        (Lang::En, Some(at)) => {
            format!("({what}; read on with --since {at}, or raise --max-chars)")
        }
        (Lang::En, None) => format!("({what}; raise --max-chars)"),
        (Lang::Ja, Some(at)) => {
            format!("({what}。--since {at} で続きを読むか、--max-chars を上げると表示されます)")
        }
        (Lang::Ja, None) => format!("({what}。--max-chars を上げると表示されます)"),
    }
}

/// The digest's line for the `count` prompts of a session that did not
/// fit, with the flags that would show them.
pub fn omitted(lang: Lang, count: usize) -> String {
    match lang {
        Lang::En => format!(
            "- ({count} more prompts omitted; raise --max-session-chars or narrow with --kind)\n"
        ),
        Lang::Ja => format!(
            "- (ほか {count} 件のプロンプトを省略。--max-session-chars を上げるか、--kind で絞ると表示されます)\n"
        ),
    }
}
