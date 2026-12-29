//! Reading a zip archive of the history root without extracting it.
//!
//! Only what ccdig needs is read: the central directory, and each entry's
//! data, stored or deflated. The archive is any `Read + Seek`, so this
//! module opens no file itself.

use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Take};
use std::time::SystemTime;

use flate2::Crc;
use flate2::read::DeflateDecoder;
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

/// The signature of the end of central directory record.
const END: u32 = 0x0605_4b50;

/// The size of the end of central directory record without its comment.
const END_BYTES: u64 = 22;

/// The longest comment the end of central directory record can carry.
const MAX_COMMENT: u64 = 0xFFFF;

/// The code points of the bytes 0x80 to 0xFF in code page 437, which the
/// zip format reads a name in when it is not flagged as UTF-8.
const CP437_HIGH: [u16; 128] = [
    199, 252, 233, 226, 228, 224, 229, 231, 234, 235, 232, 239, 238, 236, 196, 197, 201, 230, 198,
    244, 246, 242, 251, 249, 255, 214, 220, 162, 163, 165, 8359, 402, 225, 237, 243, 250, 241, 209,
    170, 186, 191, 8976, 172, 189, 188, 161, 171, 187, 9617, 9618, 9619, 9474, 9508, 9569, 9570,
    9558, 9557, 9571, 9553, 9559, 9565, 9564, 9563, 9488, 9492, 9524, 9516, 9500, 9472, 9532, 9566,
    9567, 9562, 9556, 9577, 9574, 9568, 9552, 9580, 9575, 9576, 9572, 9573, 9561, 9560, 9554, 9555,
    9579, 9578, 9496, 9484, 9608, 9604, 9612, 9616, 9600, 945, 223, 915, 960, 931, 963, 181, 964,
    934, 920, 937, 948, 8734, 966, 949, 8745, 8801, 177, 8805, 8804, 8992, 8993, 247, 8776, 176,
    8729, 183, 8730, 8319, 178, 9632, 160,
];

/// The signature of the zip64 end of central directory locator.
const ZIP64_LOCATOR: u32 = 0x0706_4b50;

/// The size of the zip64 end of central directory locator.
const LOCATOR_BYTES: usize = 20;

/// The signature of the zip64 end of central directory record.
const ZIP64_END: u32 = 0x0606_4b50;

/// The size of the zip64 end of central directory record without its
/// extensible data.
const ZIP64_END_BYTES: usize = 56;

/// The ID of the zip64 extended information extra field.
const ZIP64_EXTRA: u16 = 0x0001;

/// The signature of a central directory file header.
const CENTRAL: u32 = 0x0201_4b50;

/// The size of a central directory file header without its name, extra
/// field, and comment.
const CENTRAL_BYTES: usize = 46;

/// The ID of the Info-ZIP extended timestamp extra field.
const EXTENDED_TIMESTAMP: u16 = 0x5455;

/// The signature of a local file header.
const LOCAL: u32 = 0x0403_4b50;

/// The size of a local file header without its name and extra field.
const LOCAL_BYTES: usize = 30;

/// `LOCAL_BYTES`, to add to an offset in the archive.
const LOCAL_HEADER: u64 = 30;

/// Why an entry whose data overlaps another's is not read.
const OVERLAPS: &str = "its data overlaps another entry's";

/// The hosts that write a Unix mode in the external attributes, in the
/// high byte of "version made by": Unix and OS X.
const UNIX_HOSTS: [u16; 2] = [3, 19];

/// The bits of a Unix mode that give the file type.
const S_IFMT: u32 = 0o170_000;

/// The file type of a symlink in a Unix mode.
const S_IFLNK: u32 = 0o120_000;

/// The general purpose flag of an encrypted entry.
const ENCRYPTED: u16 = 0x0001;

/// The compression method that stores the data as it is.
const STORED: u16 = 0;

/// The compression method deflate.
const DEFLATED: u16 = 8;

/// The data of an entry, as it is in the archive or inflated.
enum Body<'archive, R> {
    /// Deflated data.
    Deflated(DeflateDecoder<Take<&'archive mut R>>),
    /// Stored data.
    Stored(Take<&'archive mut R>),
}

impl<R> Read for Body<'_, R>
where
    R: Read,
{
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match *self {
            Self::Deflated(ref mut inner) => inner.read(buf),
            Self::Stored(ref mut inner) => inner.read(buf),
        }
    }
}

/// What an entry holds, checked against the size and CRC-32 the archive
/// declares: no more than that size is given out, and the end is an error
/// when there is more or less, or the CRC-32 differs.
struct Contents<'archive, R> {
    /// The data.
    body: Body<'archive, R>,
    /// The CRC-32 of what was given out.
    crc: Crc,
    /// Whether the end was checked.
    done: bool,
    /// The CRC-32 declared.
    expected: u32,
    /// How many bytes are left to give out.
    left: u64,
}

impl<R> Read for Contents<'_, R>
where
    R: Read,
{
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.done {
            return Ok(0);
        }
        if self.left == 0 {
            let mut probe = [0_u8; 1];
            if self.body.read(&mut probe)? > 0 {
                return Err(invalid("the entry holds more than its declared size"));
            }
            if self.crc.sum() != self.expected {
                return Err(invalid("the entry's CRC-32 does not match"));
            }
            self.done = true;
            return Ok(0);
        }
        let want = buf
            .len()
            .min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let part = buf.get_mut(..want).unwrap_or_default();
        let read = self.body.read(part)?;
        if read == 0 {
            return Err(invalid("the entry holds less than its declared size"));
        }
        self.crc.update(part.get(..read).unwrap_or_default());
        self.left = self
            .left
            .saturating_sub(u64::try_from(read).unwrap_or(u64::MAX));
        Ok(read)
    }
}

/// Where the central directory is, as the end of central directory record
/// says.
struct Directory {
    /// The number of entries.
    count: u64,
    /// Where it starts.
    offset: u64,
    /// Its size in bytes.
    size: u64,
}

/// One file in an archive.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    /// The size of its data in the archive.
    compressed: u64,
    /// The CRC-32 of what it holds.
    crc: u32,
    /// Whether `modified` is an instant, from an extended timestamp, and
    /// not a DOS time, a local time read in a zone the archive does not
    /// name.
    exact: bool,
    /// The general purpose flags.
    flags: u16,
    /// Where the next local header, or the central directory, starts:
    /// its local header and data end there at the latest.
    limit: u64,
    /// The compression method.
    method: u16,
    /// When it was last written to.
    modified: SystemTime,
    /// Its name, with `/` between the parts; a directory's ends in `/`.
    name: String,
    /// Where its local header starts.
    offset: u64,
    /// Why it must not be read, when it must not.
    problem: Option<&'static str>,
    /// The size of what it holds, as the archive declares it.
    size: u64,
}

impl Entry {
    /// Whether `modified` is an instant the archive wrote, from an
    /// Info-ZIP extended timestamp, rather than a DOS time, which is a
    /// local time in a zone the archive does not name, read in the zone
    /// given to `entries`, and which some writers set to 1980-01-01.
    pub const fn exact_time(&self) -> bool {
        self.exact
    }

    /// When it was last written to.
    pub const fn modified(&self) -> SystemTime {
        self.modified
    }

    /// Its name, with `/` between the parts; a directory's ends in `/`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Why it must not be read, as a symlink or a name that leads out of
    /// the archive does not; `None` when it may be.
    pub const fn problem(&self) -> Option<&'static str> {
        self.problem
    }

    /// The size of what it holds, as the archive declares it.
    #[cfg(test)]
    pub const fn size(&self) -> u64 {
        self.size
    }
}

/// Little-endian fields read one after another from a slice.
struct Fields<'bytes> {
    /// What is left to read.
    rest: &'bytes [u8],
}

#[expect(
    clippy::little_endian_bytes,
    reason = "the zip format writes every number little-endian"
)]
impl<'bytes> Fields<'bytes> {
    /// The next `N` bytes.
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }

    /// The next `count` bytes, or `None` when fewer are left.
    fn bytes(&mut self, count: usize) -> Option<&'bytes [u8]> {
        let (taken, rest) = self.rest.split_at_checked(count)?;
        self.rest = rest;
        Some(taken)
    }

    /// The next four bytes as a signed number.
    fn i32(&mut self) -> Option<i32> {
        self.array().map(i32::from_le_bytes)
    }

    /// The next two bytes as a number.
    fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    /// The next four bytes as a number.
    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    /// The next eight bytes as a number.
    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }

    /// The next byte.
    fn u8(&mut self) -> Option<u8> {
        self.array().map(u8::from_le_bytes)
    }
}

/// Finds the end of central directory record in the last bytes of
/// `archive`, and the zip64 one when there is one, and reads where the
/// central directory is.
fn directory<R>(archive: &mut R) -> io::Result<Directory>
where
    R: Read + Seek,
{
    let length = archive.seek(SeekFrom::End(0))?;
    let tail_bytes = length.min(END_BYTES.saturating_add(MAX_COMMENT));
    let tail_start = length.saturating_sub(tail_bytes);
    archive.seek(SeekFrom::Start(tail_start))?;
    let mut tail = Vec::new();
    archive.take(tail_bytes).read_to_end(&mut tail)?;
    // The last signature whose comment fits in what follows it.
    let (at, disks, plain) = (0..tail.len())
        .rev()
        .find_map(|at| Some((at, end_record(tail.get(at..)?)?)))
        .map(|(at, (disks, plain))| (at, disks, plain))
        .ok_or_else(|| invalid("not a zip archive: no end of central directory record"))?;
    let locator = at
        .checked_sub(LOCATOR_BYTES)
        .and_then(|start| zip64_locator(tail.get(start..at)?));
    let Some((record_offset, disk_count)) = locator else {
        if disks != (0, 0) {
            return Err(split());
        }
        return Ok(plain);
    };
    if disk_count > 1 {
        return Err(split());
    }
    archive.seek(SeekFrom::Start(record_offset))?;
    let mut record = [0_u8; ZIP64_END_BYTES];
    archive.read_exact(&mut record)?;
    let (zip64_disks, found) = zip64_end_record(&record).ok_or_else(|| {
        invalid("no zip64 end of central directory record where its locator says")
    })?;
    if zip64_disks != (0, 0) {
        return Err(split());
    }
    Ok(found)
}

/// The end of central directory record at the start of `bytes`: the
/// number of its disk and of the disk the central directory starts on,
/// and where that is; `None` when there is none, or its comment runs past
/// the end.
fn end_record(bytes: &[u8]) -> Option<((u16, u16), Directory)> {
    let mut fields = Fields { rest: bytes };
    (fields.u32()? == END).then_some(())?;
    let disk = fields.u16()?;
    let central_disk = fields.u16()?;
    let _on_disk = fields.u16()?;
    let count = fields.u16()?;
    let size = fields.u32()?;
    let offset = fields.u32()?;
    let comment = fields.u16()?;
    (usize::from(comment) <= fields.rest.len()).then_some((
        (disk, central_disk),
        Directory {
            count: count.into(),
            offset: offset.into(),
            size: size.into(),
        },
    ))
}

/// The files in `archive`, in the order its central directory lists them,
/// those that must not be read with the reason why.
///
/// # Errors
///
/// When it cannot be read as a zip archive: it has no end of central
/// directory record, its central directory is cut short, or it is split
/// over several disks.
pub fn entries<R>(archive: &mut R, zone: &TimeZone) -> io::Result<Vec<Entry>>
where
    R: Read + Seek,
{
    let found = directory(archive)?;
    let truncated = || invalid("the central directory is cut short");
    archive.seek(SeekFrom::Start(found.offset))?;
    let mut bytes = Vec::new();
    archive.take(found.size).read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).ok() != Some(found.size) {
        return Err(truncated());
    }
    let mut fields = Fields { rest: &bytes };
    let mut listed = Vec::new();
    for _ in 0..found.count {
        listed.push(entry(&mut fields, zone).ok_or_else(truncated)?);
    }
    keep_apart(&mut listed, found.offset);
    Ok(listed)
}

/// Marks each of `listed` whose local header and data cannot be told
/// apart from another's, as an overlapping zip bomb has many central
/// records point at the same data to have it inflated again and again: one
/// whose header is where another's is, or past `central`, where the
/// central directory starts, or whose data cannot end before the next
/// header. Sets each one's `limit` for `open` to check the data against.
fn keep_apart(listed: &mut [Entry], central: u64) {
    let mut starts: Vec<u64> = listed.iter().map(|entry| entry.offset).collect();
    starts.sort_unstable();
    for entry in listed.iter_mut() {
        let at = starts.partition_point(|&start| start <= entry.offset);
        let shared = starts
            .get(at.saturating_sub(2))
            .is_some_and(|&before| at >= 2 && before == entry.offset);
        entry.limit = starts.get(at).copied().unwrap_or(central).min(central);
        let shortest = entry
            .offset
            .checked_add(LOCAL_HEADER)
            .and_then(|start| start.checked_add(entry.compressed));
        let spills = shortest.is_none_or(|end| end > entry.limit);
        if entry.problem.is_none() && (shared || spills) {
            entry.problem = Some(OVERLAPS);
        }
    }
}

/// The next central directory file header in `fields`, with what keeps
/// it from being read, if anything: being a symlink, or a name that leads
/// out of the archive; `None` when it is cut short.
fn entry(fields: &mut Fields<'_>, zone: &TimeZone) -> Option<Entry> {
    let mut head = Fields {
        rest: fields.bytes(CENTRAL_BYTES)?,
    };
    (head.u32()? == CENTRAL).then_some(())?;
    let made_by = head.u16()?;
    let _needed = head.u16()?;
    let flags = head.u16()?;
    let method = head.u16()?;
    let time = head.u16()?;
    let date = head.u16()?;
    let crc = head.u32()?;
    let compressed = head.u32()?;
    let size = head.u32()?;
    let name_bytes = head.u16()?;
    let extra_bytes = head.u16()?;
    let comment_bytes = head.u16()?;
    let _disk = head.u16()?;
    let _internal = head.u16()?;
    let external = head.u32()?;
    let offset = head.u32()?;
    let raw_name = fields.bytes(name_bytes.into())?;
    let extra = fields.bytes(extra_bytes.into())?;
    fields.bytes(comment_bytes.into())?;
    let name = decode_name(raw_name);
    // A Unix or OS X host keeps the mode in the high half of the
    // external attributes.
    let (wide_size, wide_compressed, wide_offset) = zip64_sizes(extra, (size, compressed, offset));
    let written = extended_time(extra);
    let link = UNIX_HOSTS.contains(&(made_by >> 8_u16)) && (external >> 16_u32) & S_IFMT == S_IFLNK;
    let problem = if link {
        Some("it is a symlink")
    } else if stays_inside(&name) {
        None
    } else {
        Some("its name leads out of the zip")
    };
    Some(Entry {
        compressed: wide_compressed,
        crc,
        flags,
        method,
        exact: written.is_some(),
        limit: u64::MAX,
        modified: written.unwrap_or_else(|| dos_time(date, time, zone)),
        name,
        offset: wide_offset,
        problem,
        size: wide_size,
    })
}

/// The name `raw`, read as UTF-8, or as code page 437 when it is not
/// UTF-8, with `/` between its parts, as some writers on Windows put
/// `\`, and without the `./` bsdtar starts it with. Info-ZIP writes a
/// UTF-8 name without the flag that says so, so the flag is not looked
/// at.
fn decode_name(raw: &[u8]) -> String {
    let decoded = str::from_utf8(raw).map_or_else(
        |_| {
            raw.iter()
                .map(|&byte| {
                    if byte.is_ascii() {
                        char::from(byte)
                    } else {
                        CP437_HIGH
                            .get(usize::from(byte.saturating_sub(0x80)))
                            .and_then(|&code| char::from_u32(code.into()))
                            .unwrap_or(char::REPLACEMENT_CHARACTER)
                    }
                })
                .collect()
        },
        str::to_owned,
    );
    let slashed = decoded.replace('\\', "/");
    let mut name = slashed.as_str();
    while let Some(rest) = name.strip_prefix("./") {
        name = rest;
    }
    name.to_owned()
}

/// The time of a DOS `date` and `time`, local times in `zone`; a date or
/// time that is not one, as a zero date, is read as the earliest DOS time,
/// 1980-01-01 00:00.
fn dos_time(date: u16, time: u16, zone: &TimeZone) -> SystemTime {
    let part = |value: u16, shift: u16, mask: u16| (value >> shift) & mask;
    let civil = |year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16| {
        let small = |value: u16| i8::try_from(value).ok();
        DateTime::new(
            i16::try_from(year.saturating_add(1980)).ok()?,
            small(month)?,
            small(day)?,
            small(hour)?,
            small(minute)?,
            small(second)?,
            0,
        )
        .ok()
    };
    civil(
        part(date, 9, 0x7F),
        part(date, 5, 0x0F),
        part(date, 0, 0x1F),
        part(time, 11, 0x1F),
        part(time, 5, 0x3F),
        part(time, 0, 0x1F).saturating_mul(2),
    )
    .or_else(|| civil(0, 1, 1, 0, 0, 0))
    .and_then(|local| zone.to_timestamp(local).ok())
    .and_then(|instant| SystemTime::try_from(instant).ok())
    .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// The modification time an Info-ZIP extended timestamp in `extra`, the
/// extra field of a central directory header, gives; `None` when it has
/// none.
fn extended_time(extra: &[u8]) -> Option<SystemTime> {
    let data = extra_field(extra, EXTENDED_TIMESTAMP)?;
    let mut fields = Fields { rest: data };
    let flags = fields.u8()?;
    (flags & 1 == 1).then_some(())?;
    let seconds = fields.i32()?;
    let instant = Timestamp::from_second(seconds.into()).ok()?;
    SystemTime::try_from(instant).ok()
}

/// The data of the field `id` in `extra`, an extra field; `None` when it
/// has none.
fn extra_field(extra: &[u8], id: u16) -> Option<&[u8]> {
    let mut fields = Fields { rest: extra };
    loop {
        let found = fields.u16()?;
        let length = fields.u16()?;
        let data = fields.bytes(length.into())?;
        if found == id {
            return Some(data);
        }
    }
}

/// Whether `name` stays inside the directory it is extracted to: it is
/// not absolute, as `/x`, `\x`, or `C:x`, and no part of it is `..`,
/// with `/` or `\` between the parts.
fn stays_inside(name: &str) -> bool {
    let absolute = name.starts_with(['/', '\\'])
        || name
            .split_once(':')
            .is_some_and(|(drive, _)| drive.len() == 1);
    !absolute && !name.split(['/', '\\']).any(|part| part == "..")
}

/// The error for an archive split over several disks.
fn split() -> io::Error {
    invalid("a zip archive split over several disks is not supported")
}

/// The zip64 end of central directory locator in `bytes`: where the zip64
/// record is and how many disks there are; `None` when there is none.
fn zip64_locator(bytes: &[u8]) -> Option<(u64, u32)> {
    let mut fields = Fields { rest: bytes };
    (fields.u32()? == ZIP64_LOCATOR).then_some(())?;
    let _disk = fields.u32()?;
    let offset = fields.u64()?;
    let disks = fields.u32()?;
    Some((offset, disks))
}

/// The zip64 end of central directory record at the start of `bytes`: the
/// number of its disk and of the disk the central directory starts on,
/// and where that is; `None` when there is none.
fn zip64_end_record(bytes: &[u8]) -> Option<((u32, u32), Directory)> {
    let mut fields = Fields { rest: bytes };
    (fields.u32()? == ZIP64_END).then_some(())?;
    let _record_size = fields.u64()?;
    let _made_by = fields.u16()?;
    let _needed = fields.u16()?;
    let disk = fields.u32()?;
    let central_disk = fields.u32()?;
    let _on_disk = fields.u64()?;
    let count = fields.u64()?;
    let size = fields.u64()?;
    let offset = fields.u64()?;
    Some((
        (disk, central_disk),
        Directory {
            count,
            offset,
            size,
        },
    ))
}

/// The sizes and offset of an entry whose central header has `u32::MAX`
/// for them, from the zip64 extra field in `extra`, which holds only
/// those, in this order; the others are kept.
fn zip64_sizes(extra: &[u8], (size, compressed, offset): (u32, u32, u32)) -> (u64, u64, u64) {
    let mut fields = Fields {
        rest: extra_field(extra, ZIP64_EXTRA).unwrap_or_default(),
    };
    let mut wide = |value: u32| {
        if value == u32::MAX {
            fields.u64().unwrap_or_else(|| value.into())
        } else {
            value.into()
        }
    };
    let size_wide = wide(size);
    let compressed_wide = wide(compressed);
    (size_wide, compressed_wide, wide(offset))
}

/// An error for an archive or entry that cannot be read as `reason` says.
fn invalid(reason: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, reason.to_owned())
}

/// What `entry` of `archive` holds, read as it is asked for.
///
/// # Errors
///
/// When it is encrypted, compressed with a method other than stored or
/// deflate, or its local header is not where the central directory says.
/// Reading gives an error when what it holds does not match the size or
/// CRC-32 the archive declares.
pub fn open<'archive, R>(
    archive: &'archive mut R,
    entry: &Entry,
) -> io::Result<Box<dyn Read + 'archive>>
where
    R: Read + Seek,
{
    if let Some(problem) = entry.problem {
        return Err(invalid(problem));
    }
    if entry.flags & ENCRYPTED != 0 {
        return Err(invalid("the entry is encrypted"));
    }
    archive.seek(SeekFrom::Start(entry.offset))?;
    let mut header = [0_u8; LOCAL_BYTES];
    archive.read_exact(&mut header)?;
    let mut fields = Fields { rest: &header };
    let lengths = (fields.u32() == Some(LOCAL))
        .then(|| {
            fields.bytes(22)?;
            Some((fields.u16()?, fields.u16()?))
        })
        .flatten()
        .ok_or_else(|| invalid("no local file header where the central directory says"))?;
    let skip = i64::from(lengths.0).saturating_add(lengths.1.into());
    let end = entry
        .offset
        .checked_add(LOCAL_HEADER)
        .and_then(|start| start.checked_add(u64::from(lengths.0)))
        .and_then(|start| start.checked_add(u64::from(lengths.1)))
        .and_then(|start| start.checked_add(entry.compressed));
    if end.is_none_or(|last| last > entry.limit) {
        return Err(invalid(OVERLAPS));
    }
    archive.seek(SeekFrom::Current(skip))?;
    let data = archive.take(entry.compressed);
    let body = match entry.method {
        STORED => Body::Stored(data),
        DEFLATED => Body::Deflated(DeflateDecoder::new(data)),
        other => {
            return Err(invalid(&format!(
                "compression method {other} is not supported"
            )));
        }
    };
    Ok(Box::new(Contents {
        body,
        crc: Crc::new(),
        done: false,
        expected: entry.crc,
        left: entry.size,
    }))
}

#[cfg(test)]
mod tests;
