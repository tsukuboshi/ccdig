//! Tests for the columns of the table of `sessions` in Markdown and HTML:
//! a few by default, and the others when `--fields` names them.

use core::error::Error;

use super::History;
use crate::testing::{TestResult, check_eq, time};

/// A history with session `c0c0c0c0-…` of the project `blog` in the home
/// directory, on branch `topic`.
fn history_with_a_session() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write(
        "-home-tester-blog/c0c0c0c0-0000-4000-8000-000000000000.jsonl",
        time("2026-10-14T00:00:00Z")?,
        &[
            r#"{"type":"user","uuid":"col-1","sessionId":"c0c0c0c0-0000-4000-8000-000000000000","cwd":"/home/tester/blog","gitBranch":"topic","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"tidy the reader"}}"#,
        ],
    )?;
    Ok(history)
}

/// The header row of the table `md` writes.
fn header(md: &str) -> Option<&str> {
    md.lines().find(|line| line.starts_with("| "))
}

/// The row of session `c0c0c0c0` of the table `md` writes.
fn row(md: &str) -> Option<&str> {
    md.lines().find(|line| line.contains("`c0c0c0c0`"))
}

#[test]
fn the_sessions_table_shows_a_few_columns_by_default() -> TestResult {
    let history = history_with_a_session()?;
    let md = history.run(&["sessions", "--tz", "UTC", "--format", "md"]);
    check_eq(&md.code, &0, &md.err)?;
    check_eq(
        &header(&md.out),
        &Some("| Started | Session | Project | Prompts | Title |"),
        &md.out,
    )?;
    check_eq(
        &row(&md.out),
        &Some("| 2026-10-15T00:00:00+00:00 | `c0c0c0c0` | `blog` | 1 | (untitled) |"),
        &md.out,
    )?;
    let searched = history.run(&["sessions", "--format", "md", "--igrep", "reader"]);
    check_eq(
        &header(&searched.out),
        &Some("| Started | Session | Project | Prompts | Matches | First match | Title |"),
        &searched.out,
    )?;
    Ok(())
}

#[test]
fn fields_adds_the_columns_left_out() -> TestResult {
    let history = history_with_a_session()?;
    let picked = history.run(&["sessions", "--format", "md", "--fields", "cwd,branch"]);
    check_eq(&header(&picked.out), &Some("| Cwd | Branch |"), &picked.out)?;
    let all = history.run(&[
        "sessions",
        "--tz",
        "UTC",
        "--format",
        "md",
        "--fields",
        "started_at,ended_at,session,project,cwd,branch,prompt_count,models,first_prompt,session_titles",
    ]);
    check_eq(
        &header(&all.out),
        &Some(
            "| Started | Ended | Session | Project | Cwd | Branch | Prompts | Models | First prompt | Title |",
        ),
        &all.out,
    )?;
    check_eq(
        &row(&all.out),
        &Some(
            "| 2026-10-15T00:00:00+00:00 | 2026-10-15T00:00:00+00:00 | `c0c0c0c0` | `blog` | `/home/tester/blog` | `topic` | 1 |  | tidy the reader | (untitled) |",
        ),
        &all.out,
    )?;
    Ok(())
}

#[test]
fn html_shows_the_same_columns_as_markdown() -> TestResult {
    let history = history_with_a_session()?;
    let html = history.run(&["sessions", "--format", "html"]);
    check_eq(&html.code, &0, &html.err)?;
    check_eq(
        &html.out.contains(
            "<tr><th>Started</th><th>Session</th><th>Project</th><th class=\"number\">Prompts</th><th>Title</th></tr>",
        ),
        &true,
        &html.out,
    )?;
    check_eq(
        &html
            .out
            .contains("<td><code>c0c0c0c0</code></td><td><code>blog</code></td>"),
        &true,
        &html.out,
    )?;
    Ok(())
}

#[test]
fn the_line_above_the_table_names_only_the_columns_shown() -> TestResult {
    let history = history_with_a_session()?;
    let line = |args: &[&str]| {
        let mut full = vec!["sessions", "--format", "md", "--since", "2026-10-13"];
        full.extend_from_slice(args);
        history
            .run(&full)
            .out
            .lines()
            .find(|line| line.contains("are of the prompts") || line.contains("is of the prompts"))
            .map(str::to_owned)
    };
    check_eq(
        &line(&[]).as_deref(),
        &Some("- Started and Prompts are of the prompts --since keeps"),
        "by default",
    )?;
    check_eq(
        &line(&["--fields", "session,cwd,branch"]).as_deref(),
        &Some("- Cwd and Branch are of the prompts --since keeps"),
        "cwd and branch",
    )?;
    check_eq(
        &line(&["--fields", "first_prompt"]).as_deref(),
        &Some("- First prompt is of the prompts --since keeps"),
        "one column",
    )?;
    check_eq(
        &line(&["--fields", "session"]).as_deref(),
        &None,
        "none of them",
    )?;
    Ok(())
}

#[test]
fn the_help_shows_how_to_add_a_column_left_out() -> TestResult {
    let history = history_with_a_session()?;
    let help = history.run(&["sessions", "--help"]).out;
    let example = "ccdig sessions --fields started_at,ended_at,session,project,cwd,branch,prompt_count,session_titles --format md";
    check_eq(&help.contains(example), &true, &help)?;
    let args: Vec<&str> = example.split(' ').skip(1).collect();
    let ran = history.run(&args);
    check_eq(
        &header(&ran.out),
        &Some("| Started | Ended | Session | Project | Cwd | Branch | Prompts | Title |"),
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn project_and_project_name_both_name_the_project_column() -> TestResult {
    let history = history_with_a_session()?;
    for named in ["project", "project_name"] {
        let picked = history.run(&[
            "sessions",
            "--format",
            "md",
            "--fields",
            &format!("session,{named}"),
        ]);
        check_eq(&header(&picked.out), &Some("| Session | Project |"), named)?;
        check_eq(&row(&picked.out), &Some("| `c0c0c0c0` | `blog` |"), named)?;
        let left = history.run(&[
            "sessions",
            "--format",
            "md",
            "--fields",
            &format!("!{named}"),
        ]);
        check_eq(
            &header(&left.out),
            &Some("| Started | Session | Prompts | Title |"),
            named,
        )?;
    }
    Ok(())
}

#[test]
fn a_session_shows_more_of_its_id_when_another_starts_the_same() -> TestResult {
    let history = history_with_a_session()?;
    history.write(
        "-home-tester-blog/c0c0c0c0-1111-4000-8000-000000000000.jsonl",
        time("2026-10-14T00:00:00Z")?,
        &[
            r#"{"type":"user","uuid":"col-2","sessionId":"c0c0c0c0-1111-4000-8000-000000000000","timestamp":"2026-10-15T00:05:00Z","message":{"role":"user","content":"tidy the writer"}}"#,
        ],
    )?;
    let md = history.run(&["sessions", "--format", "md", "--fields", "session"]);
    let cells: Vec<&str> = md
        .out
        .lines()
        .skip_while(|line| !line.starts_with("| ---"))
        .skip(1)
        .collect();
    check_eq(
        &cells,
        &vec![
            "| `c0c0c0c0-1` |",
            "| `c0c0c0c0-0` |",
            "| `bbbbbbbb` |",
            "| `aaaaaaaa` |",
            "| `cccccccc` |",
        ],
        &md.out,
    )?;
    Ok(())
}
