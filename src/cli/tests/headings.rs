//! Tests for what the heading of each record of Markdown says beyond its
//! type: the session it is of, and how a call ended.

use super::History;
use crate::testing::{TestResult, check_eq};

/// The `###` headings of `out`.
fn headings(out: &str) -> Vec<&str> {
    out.lines()
        .filter(|line| line.starts_with("### "))
        .collect()
}

#[test]
fn each_heading_of_markdown_ends_with_the_start_of_the_session_id() -> TestResult {
    let history = History::new("root")?;
    let md = history.run_week(&["records", "--type", "prompt", "--format", "md"]);
    check_eq(&md.code, &0, &md.err)?;
    let shown = headings(&md.out);
    check_eq(&shown.is_empty(), &false, &md.out)?;
    for heading in &shown {
        check_eq(
            &(heading.ends_with(" - `aaaaaaaa`") || heading.ends_with(" - `bbbbbbbb`")),
            &true,
            heading,
        )?;
    }
    let without = history.run_week(&[
        "records", "--type", "prompt", "--format", "md", "--fields", "!session",
    ]);
    for heading in headings(&without.out) {
        check_eq(&heading.contains('`'), &false, heading)?;
    }
    Ok(())
}
