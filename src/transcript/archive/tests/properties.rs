//! Properties of reading a zip archive that hold for any bytes.

use std::io::{Cursor, Read as _};

use jiff::tz::TimeZone;
use proptest::arbitrary::any;
use proptest::collection::vec;
use proptest::option;
use proptest::strategy::Strategy;

use crate::testing::{TestResult, ZipEntry, check_eq, for_all, zip_bytes};
use crate::transcript::archive::{entries, open};

/// One entry of a test archive: what it holds, whether it is deflated,
/// and the size and CRC-32 it declares when they are not the right ones.
fn entry() -> impl Strategy<Value = ZipEntry> {
    (
        vec(any::<u8>(), 0..200),
        any::<bool>(),
        option::of(0_u64..400),
        option::of(any::<u32>()),
        any::<bool>(),
    )
        .prop_map(|(data, deflate, size, crc, zip64)| ZipEntry {
            crc,
            deflate,
            size,
            zip64,
            ..ZipEntry::new("p/s.jsonl", &data)
        })
}

/// A test archive, with some of its bytes changed and maybe cut short.
fn damaged() -> impl Strategy<Value = Vec<u8>> {
    (
        vec(entry(), 0..4),
        any::<bool>(),
        vec((any::<usize>(), any::<u8>()), 0..6),
        option::of(any::<usize>()),
    )
        .prop_filter_map("an archive", |(files, zip64, changes, cut)| {
            let mut bytes = zip_bytes(&files, zip64).ok()?;
            let length = bytes.len().max(1);
            for (at, value) in changes {
                if let Some(byte) = bytes.get_mut(at.checked_rem(length)?) {
                    *byte = value;
                }
            }
            if let Some(end) = cut {
                bytes.truncate(end.checked_rem(length)?);
            }
            Some(bytes)
        })
}

/// Lists `bytes` as an archive and reads each entry, checking that no
/// more than its declared size is read, and all of it when the read ends
/// without an error.
fn read_within_sizes(archive_bytes: Vec<u8>) -> TestResult {
    let mut archive = Cursor::new(archive_bytes);
    let Ok(found) = entries(&mut archive, &TimeZone::UTC) else {
        return Ok(());
    };
    for listed in &found {
        let mut bytes = Vec::new();
        let ended = open(&mut archive, listed)
            .and_then(|mut contents| contents.read_to_end(&mut bytes))
            .is_ok();
        let read = u64::try_from(bytes.len())?;
        check_eq(&(read <= listed.size()), &true, "within the declared size")?;
        if ended {
            check_eq(&read, &listed.size(), "all of the declared size")?;
        }
    }
    Ok(())
}

#[test]
fn any_bytes_read_without_panic_and_never_past_the_declared_size() -> TestResult {
    for_all(
        &(damaged(), vec(any::<u8>(), 0..64)),
        |(archive_bytes, noise)| {
            read_within_sizes(archive_bytes)?;
            read_within_sizes(noise)
        },
    )
}

#[test]
fn an_intact_entry_reads_back_what_was_written() -> TestResult {
    for_all(&vec(entry(), 1..4), |files| {
        let intact: Vec<ZipEntry> = files
            .into_iter()
            .map(|file| ZipEntry {
                crc: None,
                size: None,
                ..file
            })
            .collect();
        let mut archive = Cursor::new(zip_bytes(&intact, false)?);
        let found = entries(&mut archive, &TimeZone::UTC)?;
        check_eq(&found.len(), &intact.len(), "entries")?;
        for (listed, written) in found.iter().zip(&intact) {
            let mut bytes = Vec::new();
            open(&mut archive, listed)?.read_to_end(&mut bytes)?;
            check_eq(&bytes, &written.data, "contents")?;
        }
        Ok(())
    })
}
