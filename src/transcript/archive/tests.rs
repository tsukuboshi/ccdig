//! Tests for reading zip archives built in memory.

mod properties;

use core::error::Error;
use std::io::{Cursor, Read as _};
use std::time::SystemTime;

use jiff::tz::TimeZone;

use super::{Entry, entries, open};
use crate::testing::{TestResult, ZipEntry, check_eq, time, zip_bytes, zone};

/// An archive in memory, and what it lists.
type Listed = (Cursor<Vec<u8>>, Vec<Entry>);

/// The archive `zip_bytes` makes of `files`, and what it lists, read in
/// UTC.
fn listed(files: &[ZipEntry], zip64: bool) -> Result<Listed, Box<dyn Error>> {
    let mut archive = Cursor::new(zip_bytes(files, zip64)?);
    let found = entries(&mut archive, &TimeZone::UTC)?;
    Ok((archive, found))
}

/// What `entry` of `archive` holds.
fn contents(archive: &mut Cursor<Vec<u8>>, entry: &Entry) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut bytes = Vec::new();
    open(archive, entry)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The names of the entries of `found` that may be read.
fn names(found: &[Entry]) -> Vec<&str> {
    found
        .iter()
        .filter(|entry| entry.problem().is_none())
        .map(Entry::name)
        .collect()
}

#[test]
fn stored_and_deflated_entries_are_listed_and_read() -> TestResult {
    let text = b"{\"type\":\"user\"}\n".repeat(50);
    let (mut archive, found) = listed(
        &[
            ZipEntry::new("p/", b""),
            ZipEntry::new("p/a.jsonl", b"stored\n"),
            ZipEntry {
                deflate: true,
                ..ZipEntry::new("p/b.jsonl", &text)
            },
        ],
        false,
    )?;
    check_eq(
        &names(&found),
        &vec!["p/", "p/a.jsonl", "p/b.jsonl"],
        "names",
    )?;
    let [_, ref stored, ref deflated] = found[..] else {
        return Err("three entries".into());
    };
    check_eq(
        &contents(&mut archive, stored)?,
        &b"stored\n".to_vec(),
        "stored",
    )?;
    check_eq(&contents(&mut archive, deflated)?, &text, "deflated")?;
    check_eq(&deflated.size(), &u64::try_from(text.len())?, "size")?;
    Ok(())
}

#[test]
fn an_extended_timestamp_gives_the_time_and_else_the_dos_time_in_the_zone() -> TestResult {
    // 2026-10-14 10:30:20, as DOS writes it: the year after 1980, the
    // month, and the day; the hour, the minute, and the second halved.
    let dos = (0x5D4E, 0x53CA);
    let bytes = zip_bytes(
        &[
            ZipEntry {
                dos,
                ut: Some(1_700_000_000_i32),
                ..ZipEntry::new("ut.jsonl", b"")
            },
            ZipEntry {
                dos,
                ..ZipEntry::new("dos.jsonl", b"")
            },
        ],
        false,
    )?;
    let found = entries(&mut Cursor::new(bytes), &zone("Asia/Tokyo")?)?;
    let times: Vec<SystemTime> = found.iter().map(Entry::modified).collect();
    check_eq(
        &times,
        &vec![time("2023-11-14T22:13:20Z")?, time("2026-10-14T01:30:20Z")?],
        "times",
    )?;
    Ok(())
}

#[test]
fn a_name_is_read_as_utf8_and_else_as_cp437() -> TestResult {
    let (_, found) = listed(
        &[
            // UTF-8 without the flag that says so, as Info-ZIP writes it.
            ZipEntry::new("p/caf\u{e9}.jsonl", b""),
            ZipEntry {
                flags: 0x0800,
                ..ZipEntry::new("p/\u{65e5}.jsonl", b"")
            },
            ZipEntry {
                name: b"p/caf\x82 \xe1\xb0.jsonl".to_vec(),
                ..ZipEntry::new("", b"")
            },
        ],
        false,
    )?;
    check_eq(
        &names(&found),
        &vec![
            "p/caf\u{e9}.jsonl",
            "p/\u{65e5}.jsonl",
            "p/caf\u{e9} \u{df}\u{2591}.jsonl",
        ],
        "names",
    )?;
    Ok(())
}

#[test]
fn links_and_names_that_leave_the_archive_are_not_listed() -> TestResult {
    let (_, found) = listed(
        &[
            ZipEntry::new("p/kept.jsonl", b""),
            ZipEntry {
                unix_mode: Some(0o100_644),
                ..ZipEntry::new("p/regular.jsonl", b"")
            },
            ZipEntry {
                unix_mode: Some(0o120_777),
                ..ZipEntry::new("p/link.jsonl", b"/etc/passwd")
            },
            ZipEntry {
                host: Some(19),
                unix_mode: Some(0o120_755),
                ..ZipEntry::new("p/mac-link.jsonl", b"/etc/passwd")
            },
            ZipEntry::new("../up.jsonl", b""),
            ZipEntry::new("p/../../up.jsonl", b""),
            ZipEntry::new("p\\..\\up.jsonl", b""),
            ZipEntry::new("/absolute.jsonl", b""),
            ZipEntry::new("\\absolute.jsonl", b""),
            ZipEntry::new("C:/drive.jsonl", b""),
            ZipEntry::new("p/..dots.jsonl", b""),
        ],
        false,
    )?;
    check_eq(
        &names(&found),
        &vec!["p/kept.jsonl", "p/regular.jsonl", "p/..dots.jsonl"],
        "names",
    )?;
    Ok(())
}

#[test]
fn zip64_sizes_offsets_and_counts_are_read() -> TestResult {
    let text = b"{\"type\":\"user\"}\n".repeat(20);
    let (mut archive, found) = listed(
        &[
            ZipEntry {
                zip64: true,
                ..ZipEntry::new("p/a.jsonl", b"first\n")
            },
            ZipEntry {
                deflate: true,
                zip64: true,
                ..ZipEntry::new("p/b.jsonl", &text)
            },
        ],
        true,
    )?;
    check_eq(&names(&found), &vec!["p/a.jsonl", "p/b.jsonl"], "names")?;
    let [ref first, ref second] = found[..] else {
        return Err("two entries".into());
    };
    check_eq(
        &contents(&mut archive, first)?,
        &b"first\n".to_vec(),
        "first",
    )?;
    check_eq(&contents(&mut archive, second)?, &text, "second")?;
    Ok(())
}

#[test]
fn a_zip64_end_record_is_read_with_plain_entries() -> TestResult {
    let (mut archive, found) = listed(&[ZipEntry::new("p/a.jsonl", b"plain\n")], true)?;
    let [ref only] = found[..] else {
        return Err("one entry".into());
    };
    check_eq(
        &contents(&mut archive, only)?,
        &b"plain\n".to_vec(),
        "plain",
    )?;
    Ok(())
}

/// The error `entries` gives for `bytes`, or `None` when it lists them.
fn listing_error(bytes: Vec<u8>) -> Option<String> {
    entries(&mut Cursor::new(bytes), &TimeZone::UTC)
        .err()
        .map(|error| error.to_string())
}

/// `bytes` with the end of central directory record's field at `offset`
/// from its start set to `value`, two bytes, little-endian.
fn with_end_field(mut bytes: Vec<u8>, offset: usize, value: [u8; 2]) -> Result<Vec<u8>, String> {
    let at = bytes
        .len()
        .checked_sub(22_usize.checked_sub(offset).ok_or("a field")?)
        .ok_or("an end record")?;
    let field = bytes.get_mut(at..at.saturating_add(2)).ok_or("the field")?;
    field.copy_from_slice(&value);
    Ok(bytes)
}

#[test]
fn an_archive_that_cannot_be_listed_is_an_error() -> TestResult {
    let two = zip_bytes(
        &[
            ZipEntry::new("a.jsonl", b"a"),
            ZipEntry::new("b.jsonl", b"b"),
        ],
        false,
    )?;
    let cut = two.get(..two.len().saturating_sub(30)).unwrap_or_default();
    let cases = [
        (
            "not a zip",
            b"{\"type\":\"user\"}\n".to_vec(),
            "not a zip archive: no end of central directory record",
        ),
        (
            "empty",
            Vec::new(),
            "not a zip archive: no end of central directory record",
        ),
        (
            "the end record cut off",
            cut.to_vec(),
            "not a zip archive: no end of central directory record",
        ),
        (
            "more entries than the directory holds",
            with_end_field(two.clone(), 10, [3, 0])?,
            "the central directory is cut short",
        ),
        (
            "a directory past the end",
            with_end_field(two.clone(), 14, [0, 1])?,
            "the central directory is cut short",
        ),
        (
            "split over disks",
            with_end_field(two, 4, [1, 0])?,
            "a zip archive split over several disks is not supported",
        ),
    ];
    for (name, bytes, want) in cases {
        check_eq(&listing_error(bytes), &Some(want.to_owned()), name)?;
    }
    Ok(())
}

#[test]
fn an_entry_that_does_not_match_what_is_declared_fails_to_read() -> TestResult {
    let text = b"line\n".repeat(40);
    let cases = [
        (
            "wrong CRC-32",
            ZipEntry {
                crc: Some(1),
                ..ZipEntry::new("e.jsonl", b"data\n")
            },
            "the entry's CRC-32 does not match",
        ),
        (
            "stored, longer than declared",
            ZipEntry {
                size: Some(3),
                ..ZipEntry::new("e.jsonl", b"data\n")
            },
            "the entry holds more than its declared size",
        ),
        (
            "deflated, longer than declared",
            ZipEntry {
                deflate: true,
                size: Some(10),
                ..ZipEntry::new("e.jsonl", &text)
            },
            "the entry holds more than its declared size",
        ),
        (
            "deflated, shorter than declared",
            ZipEntry {
                deflate: true,
                size: Some(1000),
                ..ZipEntry::new("e.jsonl", &text)
            },
            "the entry holds less than its declared size",
        ),
        (
            "encrypted",
            ZipEntry {
                flags: 1,
                ..ZipEntry::new("e.jsonl", b"data\n")
            },
            "the entry is encrypted",
        ),
        (
            "bzip2",
            ZipEntry {
                method: Some(12),
                ..ZipEntry::new("e.jsonl", b"data\n")
            },
            "compression method 12 is not supported",
        ),
    ];
    for (name, entry, want) in cases {
        let (mut archive, found) = listed(&[entry], false)?;
        let [ref only] = found[..] else {
            return Err(format!("{name}: one entry").into());
        };
        let got = contents(&mut archive, only).map_err(|error| error.to_string());
        check_eq(&got, &Err(want.to_owned()), name)?;
    }
    Ok(())
}

#[test]
fn an_entry_whose_data_runs_into_another_header_is_not_read() -> TestResult {
    // The second central record points into the first entry's data, so
    // the first entry's data runs past where the second's header is.
    let (mut archive, found) = listed(
        &[
            ZipEntry::new("p/a.jsonl", &b"x".repeat(100)),
            ZipEntry {
                at: Some(40),
                ..ZipEntry::new("p/b.jsonl", b"y")
            },
        ],
        false,
    )?;
    let [ref first, ref second] = found[..] else {
        return Err("two entries".into());
    };
    check_eq(
        &first.problem(),
        &Some("its data overlaps another entry's"),
        "the first",
    )?;
    let refused = contents(&mut archive, first)
        .err()
        .map(|error| error.to_string());
    check_eq(
        &refused,
        &Some("its data overlaps another entry's".to_owned()),
        "opening the first",
    )?;
    check_eq(
        &contents(&mut archive, second)
            .err()
            .map(|error| error.to_string()),
        &Some("no local file header where the central directory says".to_owned()),
        "the second",
    )?;
    Ok(())
}
