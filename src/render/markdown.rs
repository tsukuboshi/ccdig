//! Markdown for reading the records: one section per transcript file, one
//! subsection per record.

use jiff::tz::TimeZone;

use super::Omitted;
use super::json::Fields;
use super::table::{self, Cell, Table};
use super::view::{
    self, Body, CallBody, Change, Count, Ending, Fact, Input, Passage, ResultBody, Run, Tool, View,
};
use super::words::{self, Item};
use crate::failure::Failure;

use crate::record::{Asked, Group, Session, Turn};
use crate::text::{
    Lang, clean_text, code_span, escape_block_start, escape_inline, escape_pipes, fenced,
    holds_emphasis, marked_parts, one_line, one_line_spans,
};

/// The fence that opened a fenced block: its character, how many of it,
/// and how many spaces indent it.
#[derive(Clone, Copy)]
struct Fence {
    /// `` ` `` or `~`.
    character: char,
    /// How many spaces come before it.
    indent: usize,
    /// How many of `character` it has, three at least.
    width: usize,
}

impl Fence {
    /// Whether `line` closes the block this fence opened: as many of its
    /// character at least, and nothing but spaces after them.
    fn closes(self, line: &str) -> bool {
        let trimmed = line.trim_start_matches(' ');
        let width = trimmed
            .chars()
            .take_while(|&ch| ch == self.character)
            .count();
        width >= self.width
            && trimmed
                .get(width..)
                .is_some_and(|rest| rest.trim_end().is_empty())
    }

    /// The fence `line` opens, if any: three or more backticks or tildes,
    /// and for backticks, an info string without one.
    fn opens(line: &str) -> Option<Self> {
        let trimmed = line.trim_start_matches(' ');
        let indent = line.len().saturating_sub(trimmed.len());
        let character = trimmed
            .chars()
            .next()
            .filter(|&ch| ch == '`' || ch == '~')?;
        let width = trimmed.chars().take_while(|&ch| ch == character).count();
        let info = trimmed.get(width..).unwrap_or_default();
        (width >= 3 && !(character == '`' && info.contains('`'))).then_some(Self {
            character,
            indent,
            width,
        })
    }
}

/// Records of any kind, each under a heading that names its kind. A record
/// with `matches` shows those lines in place of its text. A result shows
/// under its call, and not again on its own unless it lists matched lines
/// or a search matched it and not its call; it then shows under its own
/// heading, and the call says only how it ended. Only the parts `fields`
/// keeps are shown; the type in each heading stays, and the session's
/// title, when `fields` keeps it.
/// The words around the records are in `lang`. When `omitted` counts any,
/// a line at the end says how many more did not fit in `--max-chars`, and
/// the `--since` that reads on when it has one.
///
/// # Errors
///
/// When a time cannot be shown in `zone`, or an input cannot be encoded.
pub fn records(
    records: &[Turn],
    zone: &TimeZone,
    fields: &Fields,
    lang: Lang,
    omitted: &Omitted,
) -> Result<String, Failure> {
    let mut out = write_view(&view::records(records, fields)?, zone, lang)?;
    if omitted.count > 0 {
        let line = words::records_omitted(lang, omitted.count, omitted.since.as_deref());
        out.extend(["\n- ", &line, "\n"]);
    }
    Ok(tight(&out))
}

/// `markdown` without the blank lines next to an ATX heading or a fence,
/// which interrupt the block before them, and with no two blank lines in a
/// row. A blank line between paragraphs, before a table, or before a `---`
/// stays, as those would run into the line before; the lines of a fenced
/// block stay as they are. An indented fence keeps the blank lines around
/// it, as without them it could join the list item before it, or say
/// otherwise how a list reads; the input is taken to have its fences
/// written by `fenced`, which writes none whose info string holds its
/// fence character.
pub fn tight(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut open: Option<Fence> = None;
    // Whether each line is in a fenced block, and whether it interrupts the
    // block before it: an ATX heading, or a fence that starts the line.
    let mut kept: Vec<(&str, bool, bool)> = Vec::with_capacity(lines.len());
    for line in lines {
        let (inside, breaks) = match open {
            Some(start) if start.closes(line) => {
                open = None;
                (false, start.indent == 0)
            }
            Some(_) => (true, false),
            None => Fence::opens(line).map_or_else(
                || (false, is_atx_heading(line)),
                |start| {
                    open = Some(start);
                    (false, start.indent == 0)
                },
            ),
        };
        kept.push((line, inside, breaks));
    }
    let mut out: Vec<&str> = Vec::with_capacity(kept.len());
    for (at, &(line, inside, _)) in kept.iter().enumerate() {
        if line.is_empty() && !inside {
            let after = kept
                .get(at.saturating_add(1))
                .is_some_and(|&(next, _, breaks)| breaks || next.is_empty());
            let before = at
                .checked_sub(1)
                .and_then(|index| kept.get(index))
                .is_some_and(|&(_, _, breaks)| breaks);
            let last = at.saturating_add(1) == kept.len();
            if (after || before) && !last {
                continue;
            }
        }
        out.push(line);
    }
    out.join("\n")
}

/// Whether `line` is an ATX heading that starts the line: one to six `#`,
/// then a space, a tab, or the end of the line.
fn is_atx_heading(line: &str) -> bool {
    let marks = line.chars().take_while(|&ch| ch == '#').count();
    (1..=6).contains(&marks)
        && line
            .get(marks..)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

/// `view` under one heading per transcript file, after the count line,
/// with times shown in `zone`. Two files that share a session ID, such as
/// a resumed copy, get two headings. Without the headings, a rule parts
/// each file from the one before it.
fn write_view(view: &View<'_>, zone: &TimeZone, lang: Lang) -> Result<String, Failure> {
    let mut out = format!(
        "# {}\n\n{}",
        words::records_title(lang),
        record_count(&view.count, lang)
    );
    for (at, section) in view.sections.iter().enumerate() {
        match section.title {
            Some(title) => out.extend(["\n## ", &words::title(lang, title), "\n"]),
            None if at > 0 => out.push_str("\n---\n"),
            None => {}
        }
        if !section.facts.is_empty() {
            out.push('\n');
            out.extend(section.facts.iter().map(|fact| fact_line(fact, lang)));
        }
        for item in &section.items {
            out.push_str(&item_heading(item, zone, lang)?);
            let written = body(&item.body, lang);
            let listed = options(&view::questions(item, lang), lang);
            let plan = beside(words::plan(lang), item.plan);
            let output = beside(words::output(lang), item.output);
            let text = [
                written.trim_start_matches('\n'),
                listed.as_str(),
                plan.as_str(),
                output.as_str(),
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
            if text.is_empty() {
                out.push('\n');
            } else {
                out.extend(["\n\n", &text]);
            }
        }
    }
    Ok(out)
}

/// The line that counts the records: those a search matched, by type, and
/// apart from them, those `--around-records` or `--around-turns` added as
/// context.
fn record_count(count: &Count, lang: Lang) -> String {
    format!(
        "- {}\n",
        words::record_count(
            lang,
            count.matched,
            &count.types,
            count.context,
            count.with_results,
        )
    )
}

/// Each of `values` as inline code, separated by commas.
fn code_list<T>(values: &[T]) -> String
where
    T: AsRef<str>,
{
    values
        .iter()
        .map(|value| code_span(value.as_ref()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The list item that says `fact` under a section's heading.
fn fact_line(fact: &Fact<'_>, lang: Lang) -> String {
    let value = match *fact {
        Fact::Project(text)
        | Fact::Session(text)
        | Fact::Subagent(text)
        | Fact::SubagentType(text) => code_span(text),
        Fact::Description(description) => escape_inline(&one_line(description)),
        Fact::AgentVersions(ref values)
        | Fact::Models(ref values)
        | Fact::PermissionModes(ref values) => code_list(values),
    };
    format!("- {}: {value}\n", words::fact(lang, fact))
}

/// The heading of `item`, with its time in `zone`, its turn, and its label,
/// marked when it is context, and followed by its sub-agent and the start
/// of its session ID, as a reader searching the records may see this
/// heading alone.
fn item_heading(item: &view::Item<'_>, zone: &TimeZone, lang: Lang) -> Result<String, Failure> {
    let mut parts = Vec::new();
    if let Some(stamp) = item.stamp {
        parts.push(stamp.rfc3339_in(zone)?);
    }
    if let Some(turn) = item.turn {
        parts.push(words::turn(lang, turn));
    }
    parts.push(words::label(lang, item.label).to_owned());
    let mut out = format!("\n### {}", parts.join(" - "));
    if item.is_final {
        out.extend([" ", words::final_reply(lang, item.to_notification)]);
    }
    if !item.matched {
        out.extend([" ", words::context(lang)]);
    }
    if let Some((tool, failed)) = item.heading_tool {
        let ended = failed.map(|found| format!("({})", words::ending(lang, Some(found))));
        let named: Vec<String> = tool.map(code_span).into_iter().chain(ended).collect();
        if !named.is_empty() {
            out.extend([" - ", &named.join(" ")]);
        }
    }
    if let Some(name) = item.subagent {
        out.extend([" - ", &code_span(name)]);
    }
    if let Some(id) = item.session {
        out.extend([" - ", &code_span(id)]);
    }
    Ok(out)
}

/// What follows an item's heading.
fn body(body: &Body<'_>, lang: Lang) -> String {
    match *body {
        Body::Call(ref call) => tool_call(call, lang),
        Body::Result(ref result) => tool_result(result, lang),
        Body::Text(ref passage) => passage_text(passage, lang),
    }
}

/// Each question in `asked` as a list item, with the options offered for
/// it as a task list under it, the ones the user picked checked, each
/// description in a paragraph of its own under its label, and its preview
/// in a text block under that. What the user typed is one more option,
/// checked, in a text block when it runs over lines, and their notes
/// follow the options.
fn options(asked: &[Asked], lang: Lang) -> String {
    let mut out = String::new();
    for one in asked {
        out.extend(["- ", &paragraph(&one.question), "\n"]);
        for choice in &one.choices {
            let mark = if choice.picked { "[x]" } else { "[ ]" };
            out.extend([
                "  - ",
                mark,
                " ",
                &escape_inline(&one_line(&choice.label)),
                "\n",
            ]);
            if !choice.description.is_empty() {
                out.extend(["\n    ", &paragraph(&choice.description), "\n"]);
            }
            if !choice.preview.is_empty() {
                out.extend([
                    "\n",
                    &indented(&fenced("text", &clean_text(&choice.preview)), "    "),
                ]);
            }
        }
        if !one.typed.is_empty() {
            out.extend(["  - [x] ", words::typed(lang), ":"]);
            // Words typed over several lines keep them, in a text block.
            if one.typed.contains(['\n', '\r']) {
                out.extend([
                    "\n\n",
                    &indented(&fenced("text", &clean_text(&one.typed)), "    "),
                ]);
            } else {
                out.extend([" ", &escape_inline(&one_line(&one.typed)), "\n"]);
            }
        }
        if !one.notes.is_empty() {
            out.extend([
                "\n  ",
                words::notes(lang),
                ": ",
                &escape_inline(&one_line(&one.notes)),
                "\n",
            ]);
        }
    }
    out
}

/// `text`, which a prompt carries beside its own, such as the plan it
/// approved or what its shell command wrote, in a text block under a line
/// that names it as `name`, or nothing when it is empty.
fn beside(name: &str, text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    format!("- {name}\n\n{}", fenced("text", &clean_text(text)))
}

/// `text` on one line, escaped so that it starts a paragraph and nothing
/// else.
fn paragraph(text: &str) -> String {
    escape_block_start(&escape_inline(&one_line(text)))
}

/// `block` with each line that holds anything indented by `by`, so that it
/// stays in the list item `by` is the indent of.
fn indented(block: &str, by: &str) -> String {
    block
        .lines()
        .map(|line| {
            if line.is_empty() {
                "\n".to_owned()
            } else {
                format!("{by}{line}\n")
            }
        })
        .collect()
}

/// `passage`: its runs of lines, or its text in a text block.
fn passage_text(passage: &Passage<'_>, lang: Lang) -> String {
    match *passage {
        Passage::Hidden => String::new(),
        Passage::Lines(ref runs) => lines(runs, lang),
        Passage::Text(text) => fenced("text", &clean_text(text)),
    }
}

/// Sessions as a table, with how many prompts and replies a search
/// matched in each, and the first of them, when `matches` is set, in the
/// columns whose keys `fields` keeps, after a line that names the flags of
/// `narrowed`, which narrowed the prompts the columns are of, when there are
/// any.
///
/// # Errors
///
/// When a time cannot be shown in `zone`.
pub fn sessions(
    records: &[Session],
    zone: &TimeZone,
    (matches, narrowed): (bool, &[&str]),
    fields: &Fields,
    lang: Lang,
) -> Result<String, Failure> {
    let shown = table::sessions(records, matches, fields, lang);
    let mut out = format!(
        "# {}\n\n{}",
        words::sessions_title(lang),
        words::session_count(lang, shown.count)
    );
    if let Some((total, ref types)) = shown.matches {
        out.push_str(&words::match_count(lang, total, &words::by_type(types)));
    }
    if !narrowed.is_empty() && !shown.narrowed.is_empty() {
        out.push_str(&words::narrowed(lang, &shown.narrowed, narrowed));
    }
    write_table(&mut out, &shown.table, zone, lang)?;
    Ok(tight(&out))
}

/// The lines of `ccdig stats` as a table: a column for each of `columns`,
/// the keys before `count`, then the counts, the times in `zone`, and the
/// tokens, each when `fields` keeps its key, `usage` for the tokens. A key
/// without a value, and tokens that are `null`, leave the cell empty.
///
/// # Errors
///
/// When a time cannot be shown in `zone`.
pub fn stats(
    groups: &[Group],
    columns: &[&str],
    zone: &TimeZone,
    fields: &Fields,
    lang: Lang,
) -> Result<String, Failure> {
    let shown = table::stats(groups, columns, fields, lang);
    let mut out = words::stats_head(lang, shown.groups, shown.chars);
    write_table(&mut out, &shown.table, zone, lang)?;
    Ok(tight(&out))
}

/// `table` after a blank line, with numbers aligned right and times in
/// `zone`; nothing when it has no columns.
fn write_table(
    out: &mut String,
    table: &Table<'_>,
    zone: &TimeZone,
    lang: Lang,
) -> Result<(), Failure> {
    if table.columns.is_empty() {
        return Ok(());
    }
    let names: Vec<&str> = table
        .columns
        .iter()
        .map(|column| column.text.as_str())
        .collect();
    let aligns: Vec<&str> = table
        .columns
        .iter()
        .map(|column| if column.number { "---:" } else { "---" })
        .collect();
    out.extend([
        "\n| ",
        &names.join(" | "),
        " |\n| ",
        &aligns.join(" | "),
        " |\n",
    ]);
    for row in &table.rows {
        let cells = row
            .iter()
            .map(|&value| cell(value, zone, lang))
            .collect::<Result<Vec<_>, _>>()?;
        out.extend(["| ", &cells.join(" | "), " |\n"]);
    }
    Ok(())
}

/// `value` as a table cell, with a time in `zone`.
fn cell(value: Cell<'_>, zone: &TimeZone, lang: Lang) -> Result<String, Failure> {
    Ok(match value {
        Cell::Code("") | Cell::Empty => String::new(),
        Cell::Code(text) => escape_pipes(&code_span(text)),
        Cell::Codes(names) => escape_pipes(&code_list(names)),
        Cell::Commits(commits) => commits
            .iter()
            .map(|made| {
                format!(
                    "{} {}",
                    code_span(&made.hash),
                    escape_inline(&one_line(&made.subject))
                )
            })
            .collect::<Vec<_>>()
            .join(", "),
        Cell::Count(count) => count.to_string(),
        Cell::Matches(counts) => {
            format!("{}{}", counts.total(), words::by_type(&counts.breakdown()))
        }
        // The first match is on one line already, but a record is text
        // from outside, so a line break in it must not end the row.
        Cell::Marked(turn, text, spans) => {
            let (line, moved) = one_line_spans(text, spans);
            let shown = marked(&line, &moved);
            if turn > 0 {
                format!("{}: {shown}", words::turn(lang, turn))
            } else {
                shown
            }
        }
        Cell::Text(text) => escape_inline(&one_line(text)),
        Cell::Time(stamp) => stamp.rfc3339_in(zone)?,
        Cell::Title(title) => words::title(lang, title),
        Cell::Titles(titles) => words::titles(lang, titles),
        Cell::Tokens(count) => count.to_string(),
    })
}

/// `text`, a line, as a table cell with the parts `spans` holds, `[start,
/// end]` code points with the end left out, in bold, or in a code span
/// where the characters around a part would keep `**` from reading as
/// bold. `one_line_spans` leaves the spaces at a span's ends out of it.
fn marked(text: &str, spans: &[[usize; 2]]) -> String {
    let parts = marked_parts(text, spans);
    let mut out = String::new();
    for (at, &(part, matched)) in parts.iter().enumerate() {
        if !matched {
            out.push_str(&escape_inline(part));
            continue;
        }
        let before = at
            .checked_sub(1)
            .and_then(|previous| parts.get(previous))
            .and_then(|&(previous, _)| previous.chars().next_back());
        let after = parts
            .get(at.saturating_add(1))
            .and_then(|&(next, _)| next.chars().next());
        if holds_emphasis(before, part, after) {
            out.extend(["**", &escape_inline(part), "**"]);
        } else {
            out.push_str(&escape_pipes(&code_span(part)));
        }
    }
    out
}

/// A tool result's body: the calling tool's name, whether it failed, why
/// the call did not run when it did not, and the output in a text block, or
/// its matched lines, each when the view keeps it.
fn tool_result(result: &ResultBody<'_>, lang: Lang) -> String {
    let mut head = String::new();
    if let Some(tool) = result.tool {
        head.push_str(&list_item(lang, Item::Tool, &tool_name(tool, lang)));
    }
    if let Some(failed) = result.failed {
        head.push_str(&list_item(lang, Item::Error, words::failed(lang, failed)));
    }
    if let Some(denial) = result.denial {
        head.push_str(&list_item(lang, Item::Denial, &code_span(denial)));
    }
    match result.passage {
        Passage::Hidden => head,
        Passage::Lines(ref runs) => format!("{head}{}", lines(runs, lang)),
        Passage::Text(text) => format!("{head}\n{}", fenced("text", &clean_text(text))),
    }
}

/// `runs`, each a list item that says which lines it holds, and which of
/// them matched when it holds others too, followed by the lines in a text
/// block. The line numbers stay out of the block, so they do not mix with
/// numbers in the text.
fn lines(runs: &[Run<'_>], lang: Lang) -> String {
    let mut out = Vec::new();
    for run in runs {
        let field = run.field.map(code_span);
        let (strings, more) = run.matched();
        let mut matched: Vec<String> = strings.iter().map(|part| code_span(part)).collect();
        if more {
            matched.push("\u{2026}".to_owned());
        }
        let item = format!(
            "- {}",
            words::lines(
                lang,
                field.as_deref(),
                run.first,
                run.last,
                &run.hits(),
                &matched
            )
        );
        let text: Vec<&str> = run.lines.iter().map(|line| line.text.as_str()).collect();
        out.push(format!(
            "{item}\n\n{}",
            fenced("text", &clean_text(&text.join("\n")))
        ));
    }
    out.join("\n")
}

/// A tool call's body: the tool's name, its input, or its matched lines,
/// and what it came to, each when the view keeps it.
fn tool_call(call: &CallBody<'_>, lang: Lang) -> String {
    let mut out = String::new();
    if let Some(tool) = call.tool {
        out.push_str(&list_item(lang, Item::Tool, &tool_name(tool, lang)));
    }
    let input = match call.input {
        Input::Hidden => String::new(),
        Input::Lines(ref runs) => lines(runs, lang),
        Input::Shown {
            change,
            ref json,
            ref texts,
        } => tool_input(json.as_deref(), texts, change),
    };
    if !input.is_empty() {
        out.extend([input.as_str(), "\n"]);
    }
    if let Some(ending) = call.ending {
        out.push_str(&outcome(ending, lang));
    }
    out
}

/// A call's input: `json` in a block when there is any, then each of
/// `texts` in a text block named for its key, so that it reads as written,
/// then what an `Edit` changed in a diff block.
fn tool_input(json: Option<&str>, texts: &[(&str, &str)], change: Option<Change<'_>>) -> String {
    let mut parts = Vec::new();
    if let Some(indented) = json {
        parts.push(fenced("json", &clean_text(indented)));
    }
    for &(key, text) in texts {
        parts.push(format!(
            "- {}\n\n{}",
            code_span(&format!("input.{key}")),
            fenced("text", &clean_text(text))
        ));
    }
    if let Some(edit) = change {
        let lines: Vec<String> = edit
            .lines()
            .map(|(sign, line)| format!("{sign}{line}"))
            .collect();
        parts.push(format!(
            "- {} \u{2192} {}\n\n{}",
            code_span("input.old_string"),
            code_span("input.new_string"),
            fenced("diff", &clean_text(&lines.join("\n")))
        ));
    }
    let body = parts.join("\n");
    if json.is_some() {
        format!("\n{body}")
    } else {
        body
    }
}

/// What a call came to: whether it failed, why it did not run when it did
/// not, and the output in a text block when it carries it; or `(none)` when
/// its file has no result for it.
fn outcome(ending: Ending<'_>, lang: Lang) -> String {
    let Ending::Ran {
        denial,
        failed,
        output,
    } = ending
    else {
        return list_item(lang, Item::Result, words::ending(lang, None));
    };
    let mut out = list_item(lang, Item::Result, words::ending(lang, Some(failed)));
    if let Some(reason) = denial {
        out.push_str(&list_item(lang, Item::Denial, &code_span(reason)));
    }
    if let Some(text) = output {
        out.extend(["\n", &fenced("text", &clean_text(text))]);
    }
    out
}

/// The tool's name as a code span, or `(unknown)` when the call was not
/// found.
fn tool_name(tool: Tool<'_>, lang: Lang) -> String {
    match tool {
        Tool::Named(name) => code_span(name),
        Tool::Unknown => words::unknown_tool(lang).to_owned(),
    }
}

/// The list item `item` of a call or a result, saying `value`.
fn list_item(lang: Lang, item: Item, value: &str) -> String {
    format!("- {}: {value}\n", words::item(lang, item))
}
