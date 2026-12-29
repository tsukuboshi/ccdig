//! Tests for reading a zip of the history root, built from the synthetic
//! histories under `testdata`, as `--root` and `CCDIG_ROOT` take it.

#![expect(
    clippy::disallowed_methods,
    reason = "the tests write zip archives to disk"
)]

use core::error::Error;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

use super::{History, Ran, environment, json_lines};
use crate::cli::environment::Environment;
use crate::testing::{TestResult, ZipEntry, check_eq, zip_bytes, zip_tree};

/// The commands whose output reading a zip must not change, with the
/// sample week.
const COMMANDS: [&[&str]; 6] = [
    &["sessions"],
    &["sessions", "--format", "md"],
    &["records"],
    &["records", "--format", "md"],
    &["stats", "--by", "project"],
    &["digest"],
];

/// A line of session `zzzz` on 2026-10-15.
const PROMPT: &str = r#"{"type":"user","uuid":"z-1","sessionId":"zzzz","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"from the zip"}}"#;

/// Writes a zip of the history's root next to it, `<root>.zip`, with the
/// files named after `prefix`, and returns its path.
fn zip_history(history: &History, prefix: &str) -> Result<PathBuf, Box<dyn Error>> {
    let path = history.root.with_extension("zip");
    fs::write(&path, zip_tree(&history.root, prefix)?)?;
    Ok(path)
}

/// Runs ccdig with `args` and `--root` set to `root`.
fn run_on(history: &History, root: &str, args: &[&str]) -> Ran {
    let mut full = args.to_vec();
    full.extend(["--root", root]);
    history.run_bare(&environment(), &full)
}

/// `args` followed by the sample week.
fn in_week<'args>(args: &[&'args str]) -> Vec<&'args str> {
    let mut full = args.to_vec();
    full.extend(super::WEEK);
    full
}

/// What a run on the zip printed, written as a run on the directory
/// writes it: the files under the root, and why a session cannot be
/// resumed as for a directory that is gone.
fn as_from_the_directory(out: &str) -> String {
    out.replace("$ROOT.zip#projects", "$ROOT").replace(
        r#""resume_unavailable":"in-archive""#,
        r#""resume_unavailable":"cwd-missing""#,
    )
}

#[test]
fn a_zip_of_the_root_reads_as_the_directory_does() -> TestResult {
    for fixture in ["root", "subagents/root"] {
        let history = History::new(fixture)?;
        let zip = zip_history(&history, "projects/")?;
        let zip_root = zip.to_string_lossy();
        for command in COMMANDS {
            for subagents in [false, true] {
                let mut args = in_week(command);
                if subagents {
                    args.push("--subagents");
                }
                let dir = history.run(&args);
                let zipped = run_on(&history, &zip_root, &args);
                let what = format!("{fixture}: {}", args.join(" "));
                check_eq(&zipped.code, &dir.code, &format!("{what}: exit"))?;
                check_eq(&zipped.err, &dir.err, &format!("{what}: stderr"))?;
                check_eq(
                    &as_from_the_directory(&zipped.out),
                    &dir.out,
                    &format!("{what}: stdout"),
                )?;
            }
        }
    }
    Ok(())
}

/// The sessions `sessions` lists for the sample week with `--root` set to
/// `root`, or its stderr when it fails.
fn sessions_in(history: &History, root: &str) -> Result<Vec<Value>, Box<dyn Error>> {
    json_lines(run_on(history, root, &in_week(&["sessions"])))
}

/// The value of `key` in each of `sessions`, or `<missing>`.
fn values(sessions: &[Value], key: &str) -> Vec<String> {
    sessions
        .iter()
        .map(|session| {
            session
                .get(key)
                .map_or_else(|| "<missing>".to_owned(), Value::to_string)
        })
        .collect()
}

#[test]
fn the_root_in_a_zip_is_projects_alone_at_its_top_or_the_directory_named_after_a_hash() -> TestResult
{
    let history = History::new("root")?;
    let path = |name: &str| history.root.with_file_name(name);
    fs::write(path("nested.zip"), zip_tree(&history.root, "projects/")?)?;
    fs::write(path("flat.zip"), zip_tree(&history.root, "")?)?;
    // A file next to `projects/` keeps the root at the top.
    let beside = [
        ZipEntry::new("README", b"backup\n"),
        ZipEntry::new("projects/-x/y.jsonl", b""),
    ];
    fs::write(path("beside.zip"), zip_bytes(&beside, false)?)?;
    let dir = history
        .root
        .parent()
        .ok_or("a parent")?
        .to_string_lossy()
        .into_owned();
    // (the root, how many sessions it lists)
    for (root, count) in [
        (format!("{dir}/nested.zip"), 2_usize),
        (format!("{dir}/nested.zip#projects"), 2),
        (format!("{dir}/nested.zip#projects/"), 2),
        (format!("{dir}/nested.zip#"), 0),
        (format!("{dir}/flat.zip"), 2),
        (format!("{dir}/flat.zip#"), 2),
        (format!("{dir}/beside.zip"), 0),
    ] {
        check_eq(&sessions_in(&history, &root)?.len(), &count, &root)?;
    }
    Ok(())
}

#[test]
fn a_session_in_a_zip_names_its_entry_and_cannot_be_resumed() -> TestResult {
    let history = History::new("root")?;
    let zip = zip_history(&history, "projects/")?;
    let sessions = sessions_in(&history, &zip.to_string_lossy())?;
    check_eq(
        &values(&sessions, "file"),
        &vec![
            r#""$ROOT.zip#projects/-Users-alice-work-notes/bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb.jsonl""#.to_owned(),
            r#""$ROOT.zip#projects/-Users-alice-blog/aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.jsonl""#.to_owned(),
        ],
        "file",
    )?;
    check_eq(
        &values(&sessions, "resume_command"),
        &vec!["null".to_owned(); 2],
        "resume_command",
    )?;
    check_eq(
        &values(&sessions, "resume_unavailable"),
        &vec![r#""in-archive""#.to_owned(); 2],
        "resume_unavailable",
    )?;
    Ok(())
}

#[test]
fn ccdig_root_takes_a_zip_too() -> TestResult {
    let history = History::new("root")?;
    let zip = zip_history(&history, "projects/")?;
    let ran = history.run_bare(
        &Environment {
            root: Some(zip.into_os_string()),
            ..environment()
        },
        &in_week(&["sessions"]),
    );
    check_eq(&json_lines(ran)?.len(), &2, "sessions")?;
    Ok(())
}

/// A zip with session `zzzz` in project `-p`, and `broken`, an entry
/// whose CRC-32 is wrong, last written at the Unix time `broken_time`.
fn zip_with_broken_entry(broken_time: i32) -> Result<Vec<u8>, Box<dyn Error>> {
    // Another session, whose one line reads whole before the CRC-32 is
    // found wrong at the end of the entry.
    let broken = PROMPT
        .replace("from the zip", "from the broken entry")
        .replace("zzzz", "bbbb")
        .replace("z-1", "b-1");
    zip_bytes(
        &[
            ZipEntry {
                deflate: true,
                ut: Some(1_792_000_000_i32),
                ..ZipEntry::new("projects/-p/zzzz.jsonl", format!("{PROMPT}\n").as_bytes())
            },
            ZipEntry {
                crc: Some(7),
                ut: Some(broken_time),
                ..ZipEntry::new("projects/-p/broken.jsonl", format!("{broken}\n").as_bytes())
            },
        ],
        false,
    )
}

#[test]
fn a_broken_entry_is_skipped_with_a_warning_unless_since_leaves_it_unread() -> TestResult {
    let history = History::new("root")?;
    let zip = history.root.with_extension("zip");
    let root = zip.to_string_lossy().into_owned();
    // 2026-10-14T01:00:00Z, in the week, and 2020-01-01, before it.
    for (broken_time, warned) in [(1_792_000_000_i32, true), (1_577_836_800_i32, false)] {
        fs::write(&zip, zip_with_broken_entry(broken_time)?)?;
        let ran = run_on(&history, &root, &in_week(&["records"]));
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(&ran.out.contains("from the zip"), &true, "the other entry")?;
        check_eq(
            &ran.out.contains("from the broken entry"),
            &false,
            "a record read before the CRC-32 is found wrong",
        )?;
        let warning = "ccdig: warning: skipping $ROOT.zip#projects/-p/broken.jsonl: read transcript: the entry's CRC-32 does not match";
        check_eq(&ran.err.contains(warning), &warned, &ran.err)?;
        let failed = run_on(&history, &root, &in_week(&["records", "--on-skip", "fail"]));
        check_eq(&failed.code, &(if warned { 4 } else { 0 }), &failed.err)?;
    }
    Ok(())
}

#[test]
fn a_file_that_is_not_a_zip_or_a_zip_cut_short_ends_the_run() -> TestResult {
    let history = History::new("root")?;
    let zip = history.root.with_extension("zip");
    let root = zip.to_string_lossy().into_owned();
    let whole = zip_tree(&history.root, "projects/")?;
    let cut = whole
        .get(..whole.len().saturating_sub(40))
        .unwrap_or_default()
        .to_vec();
    for (bytes, reason) in [
        (
            b"{}\n".to_vec(),
            "not a zip archive: no end of central directory record",
        ),
        (cut, "not a zip archive: no end of central directory record"),
    ] {
        fs::write(&zip, bytes)?;
        let ran = run_on(&history, &root, &["sessions"]);
        check_eq(&ran.code, &1, "exit")?;
        check_eq(
            &ran.err,
            &format!("ccdig: read archive $ROOT.zip: {reason}\n"),
            "stderr",
        )?;
        check_eq(&ran.out, &String::new(), "stdout")?;
    }
    Ok(())
}

#[test]
fn a_directory_named_like_a_zip_or_with_a_hash_is_read_as_a_directory() -> TestResult {
    let history = History::new("root")?;
    let mut current = history.root.clone();
    for name in ["projects.zip", "backup.zip#projects"] {
        let named = history.root.with_file_name(name);
        fs::rename(&current, &named)?;
        check_eq(
            &sessions_in(&history, &named.to_string_lossy())?.len(),
            &2,
            name,
        )?;
        current = named;
    }
    Ok(())
}

#[test]
fn a_sub_agent_meta_file_over_the_limit_in_a_zip_is_a_warning() -> TestResult {
    let history = History::new("subagents/root")?;
    let zip = history.root.with_extension("zip");
    let mut entries = Vec::new();
    for agent in ["agent-a1", "agent-a2"] {
        let transcript = history
            .root
            .join("-Users-alice-shop/eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee/subagents")
            .join(format!("{agent}.jsonl"));
        entries.push(ZipEntry::new(
            &format!("projects/-Users-alice-shop/eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee/subagents/{agent}.jsonl"),
            &fs::read(transcript)?,
        ));
    }
    let big = format!("{{\"agentType\":\"{}\"}}", "x".repeat(0x0010_0000));
    entries.push(ZipEntry {
        deflate: true,
        ..ZipEntry::new(
            "projects/-Users-alice-shop/eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee/subagents/agent-a1.meta.json",
            big.as_bytes(),
        )
    });
    entries.push(ZipEntry::new(
        "projects/-Users-alice-shop/eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee.jsonl",
        &fs::read(
            history
                .root
                .join("-Users-alice-shop/eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee.jsonl"),
        )?,
    ));
    for entry in &mut entries {
        entry.ut = Some(1_792_000_000_i32);
    }
    fs::write(&zip, zip_bytes(&entries, false)?)?;
    let ran = run_on(
        &history,
        &zip.to_string_lossy(),
        &in_week(&["records", "--subagents", "--type", "reply"]),
    );
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        &ran.err.contains("ccdig: warning: skipping $ROOT.zip#projects/-Users-alice-shop/eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee/subagents/agent-a1.meta.json: larger than 1024 KiB"),
        &true,
        &ran.err,
    )?;
    check_eq(
        &ran.out.contains(r#""subagent":"agent-a1""#),
        &true,
        "agent-a1 still read",
    )?;
    Ok(())
}

#[test]
fn an_entry_with_only_a_dos_time_is_read_whatever_since_says() -> TestResult {
    let history = History::new("root")?;
    let zip = history.root.with_extension("zip");
    // No extended timestamp, and the DOS time some writers pin to
    // 1980-01-01 00:00, long before the week.
    fs::write(
        &zip,
        zip_bytes(
            &[ZipEntry::new(
                "projects/-p/zzzz.jsonl",
                format!("{PROMPT}\n").as_bytes(),
            )],
            false,
        )?,
    )?;
    let sessions = sessions_in(&history, &zip.to_string_lossy())?;
    check_eq(
        &values(&sessions, "modified_at"),
        &vec![r#""1980-01-01T00:00:00+09:00""#.to_owned()],
        "modified_at, the DOS time in the run's zone",
    )?;
    Ok(())
}

/// The `file` of each session in a zip of `entries`, at `<root>.zip`,
/// with `--root` set to it followed by `inside`.
fn files_in(
    history: &History,
    entries: &[ZipEntry],
    inside: &str,
) -> Result<Vec<String>, Box<dyn Error>> {
    let zip = history.root.with_extension("zip");
    fs::write(&zip, zip_bytes(entries, false)?)?;
    let sessions = sessions_in(history, &format!("{}{inside}", zip.to_string_lossy()))?;
    Ok(values(&sessions, "file"))
}

#[test]
fn macos_resource_forks_a_leading_dot_slash_and_backslashes_do_not_hide_sessions() -> TestResult {
    let history = History::new("root")?;
    let line = format!("{PROMPT}\n");
    let session = |name: &str| ZipEntry::new(name, line.as_bytes());
    let fork = |name: &str| ZipEntry::new(name, b"\x00\x05\x16\x07");
    let want = vec![r#""$ROOT.zip#projects/-p/zzzz.jsonl""#.to_owned()];
    // (what the zip holds, as the tool that wrote it names the files)
    for (writer, entries) in [
        (
            "Finder",
            vec![
                session("projects/-p/zzzz.jsonl"),
                fork("__MACOSX/projects/-p/._zzzz.jsonl"),
            ],
        ),
        ("bsdtar", vec![session("./projects/-p/zzzz.jsonl")]),
        (
            "Compress-Archive",
            vec![session("projects\\-p\\zzzz.jsonl")],
        ),
    ] {
        check_eq(&files_in(&history, &entries, "")?, &want, writer)?;
    }
    let top = [session("-p/zzzz.jsonl"), fork("__MACOSX/-p/._zzzz.jsonl")];
    check_eq(
        &files_in(&history, &top, "")?,
        &vec![r#""$ROOT.zip#-p/zzzz.jsonl""#.to_owned()],
        "Finder, the root at the top",
    )?;
    Ok(())
}

#[test]
fn a_directory_named_after_a_hash_that_the_zip_does_not_have_ends_the_run() -> TestResult {
    let history = History::new("root")?;
    let zip = zip_history(&history, "projects/")?;
    for inside in ["#projectz", "#projects/-Users-nobody", "#-Users-alice-blog"] {
        let root = format!("{}{inside}", zip.to_string_lossy());
        let ran = run_on(&history, &root, &["sessions"]);
        check_eq(&ran.code, &1, inside)?;
        let named = inside.trim_start_matches('#');
        check_eq(
            &ran.err,
            &format!("ccdig: read archive $ROOT.zip: no directory {named}/ in it\n"),
            inside,
        )?;
    }
    Ok(())
}

#[test]
fn a_name_the_zip_holds_twice_is_read_once_from_its_last_entry() -> TestResult {
    let history = History::new("root")?;
    let copy = |words: &str| {
        let line = PROMPT.replace("from the zip", words);
        ZipEntry::new("projects/-p/zzzz.jsonl", format!("{line}\n").as_bytes())
    };
    // As an update that appends a newer copy leaves the older one in.
    let entries = [copy("older copy"), copy("newer copy")];
    check_eq(
        &files_in(&history, &entries, "")?,
        &vec![r#""$ROOT.zip#projects/-p/zzzz.jsonl""#.to_owned()],
        "sessions",
    )?;
    let ran = run_on(
        &history,
        &history.root.with_extension("zip").to_string_lossy(),
        &in_week(&["records"]),
    );
    check_eq(
        &(
            ran.out.contains("newer copy"),
            ran.out.contains("older copy"),
        ),
        &(true, false),
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn an_entry_under_the_root_that_is_not_read_is_a_warning() -> TestResult {
    let history = History::new("root")?;
    let zip = history.root.with_extension("zip");
    let entries = [
        ZipEntry::new("projects/-p/zzzz.jsonl", format!("{PROMPT}\n").as_bytes()),
        ZipEntry {
            unix_mode: Some(0o120_777),
            ..ZipEntry::new("projects/-p/link.jsonl", b"/etc/passwd")
        },
        ZipEntry::new("projects/-p/../../up.jsonl", b""),
        // Outside the root: not a warning.
        ZipEntry {
            unix_mode: Some(0o120_777),
            ..ZipEntry::new("debug/latest", b"/tmp/x")
        },
    ];
    fs::write(&zip, zip_bytes(&entries, false)?)?;
    let root = format!("{}#projects", zip.to_string_lossy());
    let ran = run_on(&history, &root, &in_week(&["sessions"]));
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        &ran.err,
        &[
            "ccdig: warning: skipping $ROOT.zip#projects/-p/../../up.jsonl: its name leads out of the zip\n",
            "ccdig: warning: skipping $ROOT.zip#projects/-p/link.jsonl: it is a symlink\n",
        ]
        .concat(),
        "stderr",
    )?;
    check_eq(&ran.out.contains("zzzz"), &true, "the session")?;
    let failed = run_on(
        &history,
        &root,
        &in_week(&["sessions", "--on-skip", "fail"]),
    );
    check_eq(&failed.code, &4, &failed.err)?;
    Ok(())
}

#[test]
fn entries_whose_data_overlaps_are_warnings_and_not_read() -> TestResult {
    let history = History::new("root")?;
    let zip = history.root.with_extension("zip");
    let line = format!("{PROMPT}\n");
    let entries = [
        ZipEntry::new("projects/-p/zzzz.jsonl", line.as_bytes()),
        // An overlapping zip bomb: another central record that points at
        // the same local header, to have it inflated once more.
        ZipEntry {
            at: Some(0),
            ..ZipEntry::new("projects/-p/yyyy.jsonl", line.as_bytes())
        },
        ZipEntry::new("projects/-q/xxxx.jsonl", line.as_bytes()),
    ];
    fs::write(&zip, zip_bytes(&entries, false)?)?;
    let ran = run_on(&history, &zip.to_string_lossy(), &in_week(&["sessions"]));
    check_eq(
        &ran.err,
        &[
            "ccdig: warning: skipping $ROOT.zip#projects/-p/yyyy.jsonl: its data overlaps another entry's\n",
            "ccdig: warning: skipping $ROOT.zip#projects/-p/zzzz.jsonl: its data overlaps another entry's\n",
        ]
        .concat(),
        "stderr",
    )?;
    check_eq(
        &values(&sessions_in(&history, &zip.to_string_lossy())?, "file"),
        &vec![r#""$ROOT.zip#projects/-q/xxxx.jsonl""#.to_owned()],
        "the session read",
    )?;
    Ok(())
}
