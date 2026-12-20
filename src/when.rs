//! Times in transcripts, the ranges of --since and --until, and time zones.

use std::time::SystemTime;

use jiff::civil::{Date, DateTime};
use jiff::fmt::strtime;
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use serde::{Serialize, Serializer};

use crate::failure::Failure;

/// The last digit of a fraction that a nanosecond count can hold.
const MAX_FRACTION_DIGITS: usize = 9;

/// A span in a time zone from `--since` to `--until`, both included to the
/// day, minute, or second they name. A missing bound is open.
#[derive(Clone, Copy, Debug, Default)]
pub struct DayRange {
    /// The first instant `--since` names, included.
    from: Option<Timestamp>,
    /// The first instant after what `--until` names, excluded.
    to: Option<Timestamp>,
}

/// A `--since` or `--until` as written: a day, or a time to the minute or
/// the second, in the zone the range is read in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Bound {
    /// A whole day.
    Day(Date),
    /// An instant given with its offset, as RFC 3339 writes it: a whole
    /// second when it has no fraction, the instant alone when it has one.
    Instant(Timestamp, bool),
    /// A whole minute.
    Minute(DateTime),
    /// A whole second.
    Second(DateTime),
}

/// A transcript time: the instant and the offset to write it with, which is
/// the one in the transcript until `shown_in` moves it to the output's
/// zone, and how JSON writes it, which `written_as` sets. Two stamps are
/// equal when their instants and offsets are.
#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    /// When it happened.
    instant: Timestamp,
    /// The offset in the transcript, `Z` being zero.
    offset: Offset,
    /// How JSON writes it.
    written: TimeFormat,
}

/// How JSON writes a time, as `--time-format` names it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TimeFormat {
    /// RFC 3339 with the offset, as `2026-06-04T15:46:21.133+09:00`.
    #[default]
    Rfc3339,
    /// Seconds since the Unix epoch, with the fraction.
    Unix,
    /// Whole milliseconds since the Unix epoch.
    UnixMs,
}

impl Bound {
    /// The first instant after what the bound names, in `zone`: the next
    /// day, minute, or second.
    fn end(self, zone: &TimeZone) -> Result<Timestamp, jiff::Error> {
        match self {
            // The day after, not 24 hours later: a day is not 24 hours
            // across a DST change.
            Self::Day(day) => start_of(day.tomorrow()?, zone),
            Self::Instant(at, true) => at.checked_add(SignedDuration::from_secs(1)),
            Self::Instant(at, false) => at.checked_add(SignedDuration::from_nanos(1)),
            Self::Minute(_) => self.start(zone)?.checked_add(SignedDuration::from_secs(60)),
            Self::Second(_) => self.start(zone)?.checked_add(SignedDuration::from_secs(1)),
        }
    }

    /// The first instant of what the bound names, in `zone`.
    fn start(self, zone: &TimeZone) -> Result<Timestamp, jiff::Error> {
        match self {
            Self::Day(day) => start_of(day, zone),
            Self::Instant(at, _) => Ok(at),
            Self::Minute(time) | Self::Second(time) => start_of_time(time, zone),
        }
    }
}

impl DayRange {
    /// Whether `at` falls within the range.
    pub fn contains(&self, at: Timestamp) -> bool {
        self.from.is_none_or(|first| at >= first) && self.to.is_none_or(|end| at < end)
    }

    /// Builds the range from `since` to `until`, each a `YYYY-MM-DD` day
    /// or a `YYYY-MM-DDTHH:MM[:SS]` time in `zone`, with `T` or a space
    /// before the time, or an RFC 3339 time with its offset, which names an
    /// instant whatever `zone` is. `until` includes the whole day, minute,
    /// or second it names, or with a fraction, the instant. An empty string
    /// leaves that end open. A time of the right form past what jiff holds
    /// is reported as that, not as a wrong form.
    pub fn parse(since: &str, until: &str, zone: &TimeZone) -> Result<Self, Failure> {
        let unread = |text: &str| {
            if offset_shaped(text) {
                outside(text)
            } else {
                not_a_bound(text)
            }
        };
        let from = if since.is_empty() {
            None
        } else {
            let bound = parse_bound(since).ok_or_else(|| Failure::Since(unread(since)))?;
            Some(
                bound
                    .start(zone)
                    .ok()
                    .ok_or_else(|| Failure::Since(outside(since)))?,
            )
        };
        let to = if until.is_empty() {
            None
        } else {
            let bound = parse_bound(until).ok_or_else(|| Failure::Until(unread(until)))?;
            Some(
                bound
                    .end(zone)
                    .ok()
                    .ok_or_else(|| Failure::Until(outside(until)))?,
            )
        };
        if let (Some(first), Some(end)) = (from, to)
            && first >= end
        {
            return Err(Failure::SinceAfterUntil);
        }
        Ok(Self { from, to })
    }

    /// Whether the whole range lies after `at`. A session file last written
    /// at `at` holds nothing inside such a range, so it need not be read.
    pub fn starts_after(&self, at: Timestamp) -> bool {
        self.from.is_some_and(|first| at < first)
    }
}

impl Stamp {
    /// Formats the date in `zone` as `2006-01-02`, for digest headings.
    pub fn date_label(&self, zone: &TimeZone) -> Result<String, Failure> {
        strtime::format("%Y-%m-%d", &self.in_zone(zone)).map_err(Failure::TimeFormat)
    }

    /// Converts a file's modification time, in UTC.
    pub fn from_system_time(time: SystemTime) -> Result<Self, Failure> {
        let instant = Timestamp::try_from(time).map_err(Failure::TimeFormat)?;
        Ok(Self {
            instant,
            offset: Offset::UTC,
            written: TimeFormat::Rfc3339,
        })
    }

    /// The time as seen in `zone`.
    fn in_zone(&self, zone: &TimeZone) -> ZonedDateTime {
        self.instant.to_zoned_datetime(zone.clone())
    }

    /// When it happened.
    pub const fn instant(&self) -> Timestamp {
        self.instant
    }

    /// How many whole milliseconds this is after `earlier`, `None` when it
    /// is before it.
    pub fn millis_after(&self, earlier: &Self) -> Option<u64> {
        let millis = self
            .instant
            .as_millisecond()
            .checked_sub(earlier.instant.as_millisecond())?;
        u64::try_from(millis).ok()
    }

    /// Formats the time in `zone` as `2006-01-02 15:04 MST`, for Markdown.
    pub fn minute_label(&self, zone: &TimeZone) -> Result<String, Failure> {
        strtime::format("%Y-%m-%d %H:%M %Z", &self.in_zone(zone)).map_err(Failure::TimeFormat)
    }

    /// Formats the month in `zone` as `2006-01`, for `stats --by month`.
    pub fn month_label(&self, zone: &TimeZone) -> Result<String, Failure> {
        strtime::format("%Y-%m", &self.in_zone(zone)).map_err(Failure::TimeFormat)
    }

    /// Parses the strict RFC 3339 form: `YYYY-MM-DDTHH:MM:SS`, an optional
    /// `.` and digits, then `Z` or `±HH:MM`. Looser forms (a one-digit hour,
    /// a comma before the fraction) are rejected; Claude Code writes
    /// `toISOString()`, which never needs them.
    pub fn parse_rfc3339(text: &str) -> Option<Self> {
        let &[
            y1,
            y2,
            y3,
            y4,
            b'-',
            mo1,
            mo2,
            b'-',
            d1,
            d2,
            b'T',
            h1,
            h2,
            b':',
            mi1,
            mi2,
            b':',
            s1,
            s2,
            ref rest @ ..,
        ] = text.as_bytes()
        else {
            return None;
        };
        let (nanosecond, zone) = match *rest {
            [b'.', ref tail @ ..] => {
                let digits = tail.iter().take_while(|byte| byte.is_ascii_digit()).count();
                if digits == 0 {
                    return None;
                }
                let (fraction, zone) = tail.split_at_checked(digits)?;
                (nanoseconds(fraction)?, zone)
            }
            _ => (0_i32, rest),
        };
        let offset = Offset::from_seconds(offset_seconds(zone)?).ok()?;
        let datetime = DateTime::new(
            i16::try_from(number(&[y1, y2, y3, y4])?).ok()?,
            i8::try_from(number(&[mo1, mo2])?).ok()?,
            i8::try_from(number(&[d1, d2])?).ok()?,
            i8::try_from(number(&[h1, h2])?).ok()?,
            i8::try_from(number(&[mi1, mi2])?).ok()?,
            i8::try_from(number(&[s1, s2])?).ok()?,
            nanosecond,
        )
        .ok()?;
        let instant = offset.to_timestamp(datetime).ok()?;
        Some(Self {
            instant,
            offset,
            written: TimeFormat::Rfc3339,
        })
    }

    /// Formats the time as RFC 3339: with its offset, `Z` for zero, and the
    /// fraction with its trailing zeros dropped.
    pub fn rfc3339(&self) -> String {
        if self.offset == Offset::UTC {
            return self.instant.to_string();
        }
        self.instant.display_with_offset(self.offset).to_string()
    }

    /// Formats the time in `zone` as RFC 3339 with whole seconds and the
    /// zone's offset, as `2026-10-15T09:01:00+09:00`, for Markdown, which an
    /// agent reads and may pass to `--since` as written.
    pub fn rfc3339_in(&self, zone: &TimeZone) -> Result<String, Failure> {
        strtime::format("%Y-%m-%dT%H:%M:%S%:z", &self.in_zone(zone)).map_err(Failure::TimeFormat)
    }

    /// Formats the time in `zone` as `2006-01-02 15:04:05 MST`, for the
    /// records in Markdown, where replies a few seconds apart must still
    /// read in order.
    pub fn second_label(&self, zone: &TimeZone) -> Result<String, Failure> {
        strtime::format("%Y-%m-%d %H:%M:%S %Z", &self.in_zone(zone)).map_err(Failure::TimeFormat)
    }

    /// The same instant with the offset `zone` has at that time, so JSON
    /// output writes it in the zone the day range was read in.
    pub fn shown_in(&self, zone: &TimeZone) -> Self {
        Self {
            instant: self.instant,
            offset: zone.to_offset(self.instant),
            written: self.written,
        }
    }

    /// The Monday and the Sunday of the ISO 8601 week in `zone`, each as
    /// `2006-01-02`, for `stats --by week`.
    pub fn week_bounds(&self, zone: &TimeZone) -> Result<(String, String), Failure> {
        let week = self.in_zone(zone).iso_week_date();
        let day = |date: Date| strtime::format("%Y-%m-%d", date).map_err(Failure::TimeFormat);
        Ok((
            day(week.first_of_week().map_err(Failure::TimeFormat)?.date())?,
            day(week.last_of_week().map_err(Failure::TimeFormat)?.date())?,
        ))
    }

    /// Formats the ISO 8601 week in `zone` as `2006-W01`, for `stats --by
    /// week`. Weeks start on Monday, and the year is the week's, which
    /// differs from the calendar year around New Year.
    pub fn week_label(&self, zone: &TimeZone) -> Result<String, Failure> {
        strtime::format("%G-W%V", &self.in_zone(zone)).map_err(Failure::TimeFormat)
    }

    /// The ISO 8601 week in `zone`, as its year and number, to tell weeks
    /// apart without formatting them.
    pub fn week_of(&self, zone: &TimeZone) -> (i16, i8) {
        let week = self.in_zone(zone).iso_week_date();
        (week.year(), week.week())
    }

    /// The same time, written in JSON as `format` says.
    pub const fn written_as(self, format: TimeFormat) -> Self {
        Self {
            written: format,
            ..self
        }
    }
}

/// Written as RFC 3339 with its offset.
impl Serialize for Stamp {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self.written {
            TimeFormat::Rfc3339 => serializer.serialize_str(&self.rfc3339()),
            TimeFormat::Unix => serializer.serialize_f64(self.instant.as_duration().as_secs_f64()),
            TimeFormat::UnixMs => serializer.serialize_i64(self.instant.as_millisecond()),
        }
    }
}

impl Eq for Stamp {}

impl PartialEq for Stamp {
    fn eq(&self, other: &Self) -> bool {
        self.instant == other.instant && self.offset == other.offset
    }
}

/// `text` with a space or a `t` before the time read as `T`, and a `z` at
/// its end as `Z`, as RFC 3339 allows them, so a time with its offset is
/// read in the strict form transcripts hold.
fn as_rfc3339(text: &str) -> String {
    text.char_indices()
        .map(|(index, ch)| match ch {
            ' ' | 't' if index == 10 => 'T',
            'z' if index.saturating_add(1) == text.len() => 'Z',
            _ => ch,
        })
        .collect()
}

/// Reads up to nine digits of a fraction as nanoseconds, dropping the rest
/// as Go did.
fn nanoseconds(fraction: &[u8]) -> Option<i32> {
    let mut nanosecond = 0_i32;
    let mut scale = 100_000_000_i32;
    for &byte in fraction.iter().take(MAX_FRACTION_DIGITS) {
        let digit = i32::try_from(char::from(byte).to_digit(10)?).ok()?;
        nanosecond = nanosecond.checked_add(digit.checked_mul(scale)?)?;
        scale = scale.checked_div(10)?;
    }
    Some(nanosecond)
}

/// The message for a `--since` or `--until` that is neither a calendar day
/// nor a time on one.
fn not_a_bound(text: &str) -> String {
    format!(
        "{text:?} is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00"
    )
}

/// Reads ASCII digits as a number; `None` if any byte is not a digit.
fn number(digits: &[u8]) -> Option<i32> {
    digits.iter().try_fold(0_i32, |value, &byte| {
        let digit = i32::try_from(char::from(byte).to_digit(10)?).ok()?;
        value.checked_mul(10)?.checked_add(digit)
    })
}

/// Reads `Z` or `±HH:MM`, with the hour below 24 and the minute below 60, as
/// seconds east of UTC.
fn offset_seconds(zone: &[u8]) -> Option<i32> {
    match *zone {
        [b'Z'] => Some(0),
        [sign @ (b'+' | b'-'), h1, h2, b':', m1, m2] => {
            let hours = number(&[h1, h2])?;
            let minutes = number(&[m1, m2])?;
            if hours > 23 || minutes > 59 {
                return None;
            }
            let seconds = hours
                .checked_mul(60)?
                .checked_add(minutes)?
                .checked_mul(60)?;
            if sign == b'-' {
                return seconds.checked_neg();
            }
            Some(seconds)
        }
        _ => None,
    }
}

/// Whether `text` has the form of a time with its offset, a day and a
/// time that exist, whether or not jiff holds the instant.
fn offset_shaped(text: &str) -> bool {
    let normalized = as_rfc3339(text);
    let (Some(civil), Some(rest)) = (normalized.get(..19), normalized.get(19..)) else {
        return false;
    };
    let zone = rest.strip_prefix('.').map_or(rest, |tail| {
        tail.trim_start_matches(|ch: char| ch.is_ascii_digit())
    });
    let fraction = rest.len().saturating_sub(zone.len());
    fraction != 1
        && matches!(parse_bound(civil), Some(Bound::Second(_)))
        && offset_seconds(zone.as_bytes()).is_some()
}

/// The message for a `--since` or `--until` of the right form past the
/// instants jiff holds, from the year -9999 to 9999.
fn outside(text: &str) -> String {
    format!("{text:?} is outside the times ccdig can handle")
}

/// Reads a `YYYY-MM-DD` day, or one followed by `T` or a space and a
/// zero-padded `HH:MM` or `HH:MM:SS`, rejecting times that do not exist;
/// or an RFC 3339 time with its offset, as JSON and Markdown write it, with
/// `T`, `t`, or a space before the time and `Z` or `z` for UTC.
fn parse_bound(text: &str) -> Option<Bound> {
    let normalized = as_rfc3339(text);
    if let Some(stamp) = Stamp::parse_rfc3339(&normalized) {
        // A fraction, even of zeros, names the instant; without one, the
        // whole second, as `HH:MM:SS` without an offset does.
        let whole = !normalized.contains('.');
        return Some(Bound::Instant(stamp.instant, whole));
    }
    let (date, time) = match text.as_bytes().get(10).copied() {
        None => return parse_day(text).map(Bound::Day),
        Some(b'T' | b' ') => (text.get(..10)?, text.get(11..)?),
        Some(_) => return None,
    };
    let day = parse_day(date)?;
    let (hour, minute, second, bound): (_, _, _, fn(DateTime) -> Bound) = match *time.as_bytes() {
        [h1, h2, b':', m1, m2] => (number(&[h1, h2])?, number(&[m1, m2])?, 0, Bound::Minute),
        [h1, h2, b':', m1, m2, b':', s1, s2] => (
            number(&[h1, h2])?,
            number(&[m1, m2])?,
            number(&[s1, s2])?,
            Bound::Second,
        ),
        _ => return None,
    };
    let at = DateTime::new(
        day.year(),
        day.month(),
        day.day(),
        i8::try_from(hour).ok()?,
        i8::try_from(minute).ok()?,
        i8::try_from(second).ok()?,
        0,
    )
    .ok()?;
    Some(bound(at))
}

/// Reads `YYYY-MM-DD` with four-digit years and zero-padded months and days,
/// rejecting days that do not exist.
fn parse_day(text: &str) -> Option<Date> {
    let &[y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2] = text.as_bytes() else {
        return None;
    };
    Date::new(
        i16::try_from(number(&[y1, y2, y3, y4])?).ok()?,
        i8::try_from(number(&[m1, m2])?).ok()?,
        i8::try_from(number(&[d1, d2])?).ok()?,
    )
    .ok()
}

/// The first instant of `day` in `zone`. When midnight falls in a DST gap,
/// this is the first instant after the gap.
fn start_of(day: Date, zone: &TimeZone) -> Result<Timestamp, jiff::Error> {
    Ok(day.to_zoned_datetime(zone.clone())?.timestamp())
}

/// The instant of `time` in `zone`. A time in a DST gap is moved forward by
/// the gap, and one in a fold is the earlier of the two.
fn start_of_time(time: DateTime, zone: &TimeZone) -> Result<Timestamp, jiff::Error> {
    Ok(time.to_zoned_datetime(zone.clone())?.timestamp())
}

#[cfg(test)]
mod tests;
