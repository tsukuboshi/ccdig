//! Helpers shared by the unit tests.
//!
//! `panic_in_result_fn` forbids `assert_eq!` in tests that return `Result`,
//! so comparisons return an error instead of panicking.

#![expect(
    clippy::disallowed_methods,
    reason = "tests write synthetic transcripts to disk"
)]

use core::error::Error;
use core::fmt::{self, Debug, Display, Formatter};
use core::hash::BuildHasher as _;
use std::fs;
use std::fs::File;
use std::hash::RandomState;
use std::io::Write as _;
use std::path::Path;
use std::time::SystemTime;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use jiff::Timestamp;
use jiff::tz::{TimeZone, TimeZoneDatabase};
use proptest::arbitrary::any;
use proptest::char::range;
use proptest::collection::vec;
use proptest::option;
use proptest::prop_oneof;
use proptest::sample::select;
use proptest::strategy::{Just, Strategy};
use proptest::test_runner::{Config, RngSeed, TestCaseError, TestError, TestRunner};
use serde_json::Value;

use crate::when::Stamp;

/// Characters that sanitizers and parsers treat specially: line breaks,
/// terminal controls, bidi overrides, joiners, odd whitespace, inline
/// Markdown, both quotes an HTML attribute may end at, and the line
/// separators JavaScript does not allow in strings.
const HOSTILE: &[char] = &[
    '\r', '\n', '\t', ' ', '\u{1B}', '\u{7}', '\u{9B}', '\u{202E}', '\u{2066}', '\u{200B}',
    '\u{200C}', '\u{200D}', '\u{FEFF}', '\u{A0}', '\u{3000}', '\\', '`', '*', '_', '[', ']', '<',
    '>', '!', '&', '|', '#', '"', '\'', '{', '}', ':', '=', '\u{2028}', '\u{2029}',
];

/// The error a test returns, so `?` works on any error type.
pub type TestResult = Result<(), Box<dyn Error>>;

/// Two values a test expected to be equal.
pub struct Mismatch {
    /// What the comparison was checking.
    context: String,
    /// The value the code produced, in `Debug` form.
    got: String,
    /// The value the test expected, in `Debug` form.
    want: String,
}

impl Display for Mismatch {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}\n  got:  {}\n  want: {}",
            self.context, self.got, self.want
        )
    }
}

/// A failing test prints its error with `Debug`, so show the readable form.
impl Debug for Mismatch {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self, f)
    }
}

impl Error for Mismatch {}

/// Bytes written as the zip format writes numbers, little-endian.
#[derive(Default)]
pub struct Le(pub Vec<u8>);

#[expect(
    clippy::little_endian_bytes,
    reason = "the zip format writes every number little-endian"
)]
impl Le {
    /// Adds `bytes`.
    pub fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.extend_from_slice(bytes);
        self
    }

    /// Adds `value` in four bytes.
    pub fn i32(&mut self, value: i32) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Adds `value` in two bytes.
    pub fn u16(&mut self, value: u16) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Adds `value` in four bytes.
    pub fn u32(&mut self, value: u32) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    /// Adds `value` in eight bytes.
    pub fn u64(&mut self, value: u64) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }
}

/// One file a test zip holds, written by `zip_bytes`.
#[derive(Clone, Debug)]
pub struct ZipEntry {
    /// Where its central record says its local header is, with no local
    /// record of its own written; `None` writes one and points there.
    pub at: Option<u64>,
    /// The CRC-32 written for it; `None` writes the right one.
    pub crc: Option<u32>,
    /// What it holds.
    pub data: Vec<u8>,
    /// Whether it is compressed with deflate rather than stored.
    pub deflate: bool,
    /// The DOS date and time written for it, as `(date, time)`.
    pub dos: (u16, u16),
    /// The general purpose flags.
    pub flags: u16,
    /// The host written in "version made by" with `unix_mode`; `None`
    /// writes Unix, 3.
    pub host: Option<u16>,
    /// The compression method written; `None` writes the one `deflate`
    /// says.
    pub method: Option<u16>,
    /// The name, as its bytes.
    pub name: Vec<u8>,
    /// The size written for what it holds; `None` writes the right one.
    pub size: Option<u64>,
    /// The Unix mode in the external attributes, written as by a Unix
    /// host; `None` writes none, as by a DOS host.
    pub unix_mode: Option<u32>,
    /// The Unix time of an Info-ZIP extended timestamp; `None` writes
    /// none.
    pub ut: Option<i32>,
    /// Whether its sizes and offset are written in a zip64 extra field.
    pub zip64: bool,
}

impl ZipEntry {
    /// What it holds as written, its CRC-32, and its compression method.
    fn body(&self) -> Result<(Vec<u8>, u32, u16), Box<dyn Error>> {
        let body = if self.deflate {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&self.data)?;
            encoder.finish()?
        } else {
            self.data.clone()
        };
        let mut crc = Crc::new();
        crc.update(&self.data);
        let method = self.method.unwrap_or(if self.deflate { 8 } else { 0 });
        Ok((body, self.crc.unwrap_or_else(|| crc.sum()), method))
    }

    /// A stored entry `name` holding `data`, with no extended timestamp,
    /// written at 1980-01-01 00:00.
    pub fn new(name: &str, data: &[u8]) -> Self {
        Self {
            at: None,
            crc: None,
            data: data.to_vec(),
            deflate: false,
            dos: (0x0021, 0),
            flags: 0,
            host: None,
            method: None,
            name: name.as_bytes().to_vec(),
            size: None,
            unix_mode: None,
            ut: None,
            zip64: false,
        }
    }

    /// The header fields a local and a central header share, from the
    /// version needed on.
    fn shared(&self, method: u16, crc: u32, sizes: (u32, u32)) -> Le {
        let mut fields = Le::default();
        fields
            .u16(20)
            .u16(self.flags)
            .u16(method)
            .u16(self.dos.1)
            .u16(self.dos.0)
            .u32(crc)
            .u32(sizes.0)
            .u32(sizes.1);
        fields
    }
}

/// Returns an error describing both values unless `got` equals `want`.
pub fn check_eq<T>(got: &T, want: &T, context: &str) -> Result<(), Mismatch>
where
    T: PartialEq + Debug + ?Sized,
{
    if got == want {
        return Ok(());
    }
    Err(Mismatch {
        context: context.to_owned(),
        got: format!("{got:?}"),
        want: format!("{want:?}"),
    })
}

/// Compares `got` with the snapshot `testdata/<name>.snap`, where `name` is
/// `<dir>/<file>`. Review a change with `cargo insta review` before
/// committing.
///
/// A mismatch panics inside insta, as no insta API returns it; the error
/// covers only a bad name and output insta would store changed.
pub fn snapshot(name: &str, got: &str) -> TestResult {
    // insta trims the end and reads CRLF as LF before comparing, and stores
    // the text with one final line break. Output in any other form would
    // match a snapshot it is not byte for byte.
    let stored = format!("{}\n", got.trim_end().replace("\r\n", "\n"));
    check_eq(got, stored.as_str(), name)?;
    let (dir, file) = name
        .rsplit_once('/')
        .ok_or("a snapshot name is `<dir>/<file>`")?;
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("testdata")
            .join(dir),
    );
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings.bind(|| insta::assert_snapshot!(file, got));
    Ok(())
}

/// `page` with what its style element holds put aside, so that a snapshot
/// of the page stays as it is when only the styles change.
pub fn without_style(page: &str) -> Result<String, String> {
    let (before, rest) = page
        .split_once("<style>\n")
        .ok_or_else(|| format!("no style:\n{page}"))?;
    let (_, after) = rest
        .split_once("</style>")
        .ok_or_else(|| format!("no end of style:\n{page}"))?;
    Ok(format!("{before}<style>\n/* style.css */\n</style>{after}"))
}

/// Runs `property` on values drawn from `strategy`, and on failure returns
/// the smallest input that still fails, with the property's error.
///
/// `PROPTEST_CASES` sets how many values to try and `PROPTEST_RNG_SEED`
/// replays a run. Failing inputs are not saved to disk, since they can look
/// like secrets; add the reported input to a table-driven test instead.
pub fn for_all<S, P>(strategy: &S, property: P) -> TestResult
where
    S: Strategy,
    P: Fn(S::Value) -> TestResult,
{
    for_all_cases(Config::default().cases, strategy, property)
}

/// `for_all` on `cases` values, whatever `PROPTEST_CASES` says, for a
/// property that builds something costly for each value.
pub fn for_all_cases<S, P>(cases: u32, strategy: &S, property: P) -> TestResult
where
    S: Strategy,
    P: Fn(S::Value) -> TestResult,
{
    let config = Config::default();
    // Pick the seed here, unless PROPTEST_RNG_SEED did, so that a failure
    // can say which one replays it.
    let seed = match config.rng_seed {
        RngSeed::Fixed(seed) => seed,
        RngSeed::Random => RandomState::new().hash_one("seed"),
    };
    let mut runner = TestRunner::new(Config {
        cases,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(seed),
        ..config
    });
    let outcome = runner.run(strategy, |value| {
        property(value).map_err(|error| TestCaseError::fail(error.to_string()))
    });
    match outcome {
        Ok(()) => Ok(()),
        Err(TestError::Fail(reason, value)) => Err(format!(
            "{reason}\n  input: {value:?}\n  replay with PROPTEST_RNG_SEED={seed}"
        )
        .into()),
        Err(TestError::Abort(reason)) => Err(format!("property aborted: {reason}").into()),
    }
}

/// Whether `ch` could drive a terminal or make text read differently from
/// what it is: a control character other than newline and tab, or a bidi
/// override or isolate.
pub fn drives_the_terminal(ch: char) -> bool {
    let control = ch.is_control() && ch != '\n' && ch != '\t';
    let bidi = matches!(ch, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    control || bidi
}

/// Text of up to 64 characters, any of Unicode but mostly the ones in
/// [`HOSTILE`] and ASCII, so that the inputs a sanitizer must handle come up
/// often.
pub fn hostile_text() -> impl Strategy<Value = String> {
    let ch = prop_oneof![
        2 => select(HOSTILE),
        2 => range('a', 'z'),
        1 => any::<char>(),
    ];
    vec(ch, 0..=64).prop_map(String::from_iter)
}

/// A strict RFC 3339 time as Claude Code writes it, with up to nine fraction
/// digits and an offset that is `Z` or `±HH:MM`. Days stop at 28, so every
/// date exists.
pub fn rfc3339_text() -> impl Strategy<Value = String> {
    let dates = (0_u16..=9999, 1_u8..=12, 1_u8..=28);
    let times = (0_u8..=23, 0_u8..=59, 0_u8..=59);
    let fractions = option::of("[0-9]{1,9}");
    let offsets = prop_oneof![
        Just("Z".to_owned()),
        ("[+-]", 0_u8..=23, 0_u8..=59)
            .prop_map(|(sign, hour, minute)| format!("{sign}{hour:02}:{minute:02}")),
    ];
    (dates, times, fractions, offsets).prop_map(
        |((year, month, day), (hour, minute, second), digits, offset)| {
            let fraction = digits.map_or_default(|text| format!(".{text}"));
            format!(
                "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{fraction}{offset}"
            )
        },
    )
}

/// Object keys: names that hold credentials, names that do not, and any
/// text.
pub fn json_key() -> impl Strategy<Value = String> {
    prop_oneof![
        select(&["password", "api_key", "token", "note", "path", "count"][..])
            .prop_map(str::to_owned),
        hostile_text(),
    ]
}

/// A JSON value up to three levels deep, with hostile strings and keys.
pub fn json_value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(Value::from),
        hostile_text().prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 32, 4, |inner| {
        prop_oneof![
            vec(inner.clone(), 0..4).prop_map(Value::Array),
            vec((json_key(), inner), 0..4)
                .prop_map(|fields| Value::Object(fields.into_iter().collect())),
        ]
    })
}

#[cfg(test)]
mod tests;

/// Formats a fixed instant in `zone`, to tell zones apart.
///
/// # Errors
///
/// When the instant cannot be shown in `zone`.
pub fn label_in(zone: &TimeZone) -> Result<String, Box<dyn Error>> {
    let stamp = Stamp::parse_rfc3339("2026-10-13T01:00:00Z").ok_or("bad fixture")?;
    Ok(stamp.minute_label(zone)?)
}

/// The zone `name` from the database bundled into the binary, so the tests
/// do not depend on the host's.
///
/// # Errors
///
/// When the bundled database has no such zone.
pub fn zone(name: &str) -> Result<TimeZone, jiff::Error> {
    TimeZoneDatabase::bundled().get(name)
}

/// The RFC 3339 instant `text`, as a file time.
///
/// # Errors
///
/// When `text` is not an instant a file time can hold.
pub fn time(text: &str) -> Result<SystemTime, jiff::Error> {
    let instant: Timestamp = text.parse()?;
    SystemTime::try_from(instant)
}

/// Writes a transcript of `lines` at `path`, with its directory, and sets
/// its modification time to `mtime`, since the code reads it.
///
/// # Errors
///
/// When the file cannot be written.
pub fn write_transcript(path: &Path, mtime: SystemTime, lines: &[&str]) -> TestResult {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut text = lines.join("\n");
    text.push('\n');
    fs::write(path, text)?;
    File::options()
        .write(true)
        .open(path)?
        .set_modified(mtime)?;
    Ok(())
}

/// A zip archive of `entries`, with a zip64 end of central directory when
/// `zip64` is set or an entry asks for one.
///
/// # Errors
///
/// When a value does not fit its field, or deflate fails.
pub fn zip_bytes(entries: &[ZipEntry], zip64: bool) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut out = Le::default();
    let mut central = Le::default();
    for entry in entries {
        let offset = entry.at.map_or_else(|| u64::try_from(out.0.len()), Ok)?;
        let (body, crc, method) = entry.body()?;
        let size = entry.size.unwrap_or(u64::try_from(entry.data.len())?);
        let compressed = u64::try_from(body.len())?;
        let mut extra = Le::default();
        if let Some(seconds) = entry.ut {
            extra.u16(0x5455).u16(5).bytes(&[1]).i32(seconds);
        }
        let mut central_extra = Le(extra.0.clone());
        let (size32, compressed32, offset32) = if entry.zip64 {
            central_extra
                .u16(1)
                .u16(24)
                .u64(size)
                .u64(compressed)
                .u64(offset);
            (u32::MAX, u32::MAX, u32::MAX)
        } else {
            (
                u32::try_from(size)?,
                u32::try_from(compressed)?,
                u32::try_from(offset)?,
            )
        };
        let shared = entry.shared(method, crc, (compressed32, size32));
        let name_bytes = u16::try_from(entry.name.len())?;
        if entry.at.is_none() {
            out.u32(0x0403_4b50)
                .bytes(&shared.0)
                .u16(name_bytes)
                .u16(u16::try_from(extra.0.len())?)
                .bytes(&entry.name)
                .bytes(&extra.0)
                .bytes(&body);
        }
        // Made by Unix (3), or the host given, or DOS (0), version 2.0.
        let host = entry.unix_mode.map_or(0, |_| entry.host.unwrap_or(3));
        let made_by: u16 = (host << 8_u16) | 0x1E;
        central
            .u32(0x0201_4b50)
            .u16(made_by)
            .bytes(&shared.0)
            .u16(name_bytes)
            .u16(u16::try_from(central_extra.0.len())?)
            .u16(0)
            .u16(0)
            .u16(0)
            .u32(entry.unix_mode.map_or(0, |mode| mode << 16_u32))
            .u32(offset32)
            .bytes(&entry.name)
            .bytes(&central_extra.0);
    }
    let central_offset = u64::try_from(out.0.len())?;
    let central_size = u64::try_from(central.0.len())?;
    let count = u64::try_from(entries.len())?;
    out.bytes(&central.0);
    if zip64 || entries.iter().any(|entry| entry.zip64) {
        let record = u64::try_from(out.0.len())?;
        out.u32(0x0606_4b50)
            .u64(44)
            .u16(45)
            .u16(45)
            .u32(0)
            .u32(0)
            .u64(count)
            .u64(count)
            .u64(central_size)
            .u64(central_offset)
            .u32(0x0706_4b50)
            .u32(0)
            .u64(record)
            .u32(1)
            .u32(0x0605_4b50)
            .u32(0)
            .u32(u32::MAX)
            .u32(u32::MAX)
            .u32(u32::MAX);
    } else {
        let listed = u16::try_from(entries.len())?;
        out.u32(0x0605_4b50)
            .u32(0)
            .u16(listed)
            .u16(listed)
            .u32(u32::try_from(central_size)?)
            .u32(u32::try_from(central_offset)?);
    }
    out.u16(0);
    Ok(out.0)
}

/// A zip of the files under `dir`, named by their paths below it after
/// `prefix`, deflated, each with its modification time as an extended
/// timestamp, and with an entry for each directory, as `zip -r` writes.
///
/// # Errors
///
/// When the tree cannot be read.
pub fn zip_tree(dir: &Path, prefix: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut entries = Vec::new();
    add_tree(dir, prefix, &mut entries)?;
    zip_bytes(&entries, false)
}

/// Adds the files under `dir` to `entries`, named after `prefix`.
fn add_tree(dir: &Path, prefix: &str, entries: &mut Vec<ZipEntry>) -> TestResult {
    let mut items: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    items.sort_by_key(fs::DirEntry::file_name);
    for item in items {
        let name = format!("{prefix}{}", item.file_name().to_string_lossy());
        let metadata = item.metadata()?;
        let seconds = metadata
            .modified()?
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs();
        let ut = Some(i32::try_from(seconds)?);
        if metadata.is_dir() {
            let folder = format!("{name}/");
            entries.push(ZipEntry {
                ut,
                unix_mode: Some(0o040_755),
                ..ZipEntry::new(&folder, b"")
            });
            add_tree(&item.path(), &folder, entries)?;
        } else {
            entries.push(ZipEntry {
                deflate: true,
                ut,
                unix_mode: Some(0o100_644),
                ..ZipEntry::new(&name, &fs::read(item.path())?)
            });
        }
    }
    Ok(())
}
