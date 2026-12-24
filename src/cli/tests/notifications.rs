//! Tests for the replies to a task notification: each ends a response of
//! its own, whose last reply is final, and says what it replied to.

use core::error::Error;

use serde_json::{Value, json};

use super::{History, fixture_time, json_lines};
use crate::testing::{TestResult, check_eq};

/// A history with session `nnnn`: a prompt answered by two replies, a task
/// notification by origin answered by one, a task notification by its tag
/// answered by two, and a prompt with no reply.
fn history_with_notifications() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let user = |uuid: &str, at: &str, content: &str, origin: Option<&str>| {
        let mut entry = json!({"type": "user", "uuid": uuid, "sessionId": "nnnn", "timestamp": at, "message": {"role": "user", "content": content}});
        if let (Some(kind), Some(object)) = (origin, entry.as_object_mut()) {
            object.insert("origin".to_owned(), json!({"kind": kind}));
        }
        entry.to_string()
    };
    let reply = |uuid: &str, at: &str, text: &str| {
        json!({"type": "assistant", "uuid": uuid, "sessionId": "nnnn", "timestamp": at, "message": {"content": [{"type": "text", "text": text}]}}).to_string()
    };
    let lines = [
        user("n-1", "2026-10-15T00:00:00Z", "start the build", None),
        reply("n-2", "2026-10-15T00:00:01Z", "starting it"),
        reply("n-3", "2026-10-15T00:00:02Z", "started in the background"),
        user(
            "n-4",
            "2026-10-15T00:01:00Z",
            "build finished",
            Some("task-notification"),
        ),
        reply("n-5", "2026-10-15T00:01:01Z", "the build passed"),
        user(
            "n-6",
            "2026-10-15T00:02:00Z",
            "<task-notification><task-id>2</task-id></task-notification>",
            None,
        ),
        reply("n-7", "2026-10-15T00:02:01Z", "the tests ran"),
        reply("n-8", "2026-10-15T00:02:02Z", "all of them passed"),
        user("n-9", "2026-10-15T00:03:00Z", "thanks", None),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/nnnn.jsonl", fixture_time()?, &refs)?;
    Ok(history)
}

/// The text, `final`, and `reply_to` of each reply `args` lists.
fn replies(history: &History, args: &[&str]) -> Result<Vec<Value>, Box<dyn Error>> {
    let mut full = vec!["records", "--session", "nnnn", "--type", "reply"];
    full.extend_from_slice(args);
    full.extend(["--fields", "text,final,reply_to"]);
    json_lines(history.run_week(&full))
}

#[test]
fn a_task_notification_ends_a_response_whose_last_reply_is_final() -> TestResult {
    let history = history_with_notifications()?;
    check_eq(
        &replies(&history, &[])?,
        &vec![
            json!({"text": "starting it", "final": false, "reply_to": "prompt"}),
            json!({"text": "started in the background", "final": true, "reply_to": "prompt"}),
            json!({"text": "the build passed", "final": true, "reply_to": "notification"}),
            json!({"text": "the tests ran", "final": false, "reply_to": "notification"}),
            json!({"text": "all of them passed", "final": true, "reply_to": "notification"}),
        ],
        "every reply",
    )?;
    check_eq(
        &replies(&history, &["--final", "true"])?
            .iter()
            .map(|reply| reply.get("text").cloned().unwrap_or_default())
            .collect::<Vec<_>>(),
        &vec![
            json!("started in the background"),
            json!("the build passed"),
            json!("all of them passed"),
        ],
        "the last replies",
    )?;
    Ok(())
}

#[test]
fn final_true_says_how_many_turns_listed_have_no_reply() -> TestResult {
    let history = history_with_notifications()?;
    let ran = history.run_week(&[
        "records",
        "--session",
        "nnnn",
        "--type",
        "prompt,reply",
        "--final",
        "true",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        ran.err.as_str(),
        "ccdig: 1 turn listed has no reply, as when it was interrupted or is still running\n",
        "the note",
    )?;
    let replies_only = history.run_week(&[
        "records",
        "--session",
        "nnnn",
        "--type",
        "reply",
        "--final",
        "true",
    ]);
    check_eq(replies_only.err.as_str(), "", "no prompts listed")?;
    Ok(())
}

#[test]
fn final_true_counts_only_the_typed_turns_that_have_no_reply_in_the_file() -> TestResult {
    let history = History::new("root")?;
    let user = |uuid: &str, at: &str, content: &str| {
        json!({"type": "user", "uuid": uuid, "sessionId": "bbbb0000", "timestamp": at, "message": {"role": "user", "content": content}}).to_string()
    };
    let lines = [
        user("b-1", "2026-10-15T00:00:00Z", "<bash-input>ls</bash-input>"),
        user("b-2", "2026-10-15T00:00:01Z", "<command-message>clear</command-message>\n<command-name>/clear</command-name>"),
        user("b-3", "2026-10-15T00:01:00Z", "deploy it"),
        json!({"type": "assistant", "uuid": "b-4", "sessionId": "bbbb0000", "timestamp": "2026-10-15T00:01:10Z", "message": {"content": [{"type": "text", "text": "it is out"}]}}).to_string(),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/bbbb0000.jsonl", fixture_time()?, &refs)?;
    for flags in [
        &[][..],
        // The reply is left out by the search, not missing from the file.
        &["--igrep", "deploy"][..],
        &["--until", "2026-10-15T09:01:05", "--tz", "Asia/Tokyo"][..],
    ] {
        let mut args = vec![
            "records",
            "--session",
            "bbbb0000",
            "--type",
            "prompt,reply",
            "--final",
            "true",
            "--since",
            "2026-10-13",
        ];
        args.extend_from_slice(flags);
        let ran = history.run(&args);
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(ran.err.as_str(), "", &args.join(" "))?;
    }
    let searched = history_with_notifications()?.run_week(&[
        "records",
        "--session",
        "nnnn",
        "--type",
        "prompt,reply",
        "--final",
        "true",
        "--igrep",
        "thanks",
    ]);
    check_eq(
        searched.err.as_str(),
        "ccdig: 1 turn listed has no reply, as when it was interrupted or is still running\n",
        "a prompt with no reply in the file",
    )?;
    Ok(())
}

#[test]
#[expect(
    clippy::non_ascii_literal,
    reason = "the Japanese headings are what --lang ja writes"
)]
fn md_and_html_headings_tell_a_final_reply_to_a_notification_apart() -> TestResult {
    let history = history_with_notifications()?;
    for (format, lang, to_prompt, to_notification) in [
        (
            "md",
            "en",
            "Reply (final) - `nnnn`",
            "Reply (final, to notification) - `nnnn`",
        ),
        (
            "md",
            "ja",
            "返答 (最終) - `nnnn`",
            "返答 (最終、通知への回答) - `nnnn`",
        ),
        (
            "html",
            "en",
            "Reply <span class=\"note\">(final)</span>",
            "Reply <span class=\"note\">(final, to notification)</span>",
        ),
    ] {
        let ran = history.run_week(&[
            "records",
            "--session",
            "nnnn",
            "--type",
            "reply",
            "--final",
            "true",
            "--format",
            format,
            "--lang",
            lang,
        ]);
        check_eq(&ran.code, &0, &ran.err)?;
        let name = format!("{format} {lang}");
        check_eq(&ran.out.matches(to_prompt).count(), &1, &name)?;
        check_eq(&ran.out.matches(to_notification).count(), &2, &ran.out)?;
    }
    Ok(())
}
