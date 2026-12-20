//! Tests for day ranges, transcript timestamps, and time zones.

mod properties;

use core::time::Duration;
use std::time::SystemTime;

use jiff::Timestamp;
use jiff::tz::{TimeZone, TimeZoneDatabase};

use super::{DayRange, Stamp, TimeFormat};
use crate::testing::{TestResult, check_eq, label_in, zone};

/// The zone the tests use, so day boundaries fall mid-UTC-day.
fn tokyo() -> Result<TimeZone, jiff::Error> {
    zone("Asia/Tokyo")
}

/// Parses an RFC 3339 instant for the test inputs.
fn at(text: &str) -> Result<Timestamp, jiff::Error> {
    text.parse()
}

#[test]
fn contains_uses_local_day_boundaries() -> TestResult {
    let range = DayRange::parse("2026-10-05", "2026-10-11", &tokyo()?)?;
    for (instant, want) in [
        ("2026-10-04T14:59:59.999Z", false),
        ("2026-10-04T15:00:00Z", true),
        ("2026-10-11T14:59:59.999Z", true),
        ("2026-10-11T15:00:00Z", false),
    ] {
        check_eq(&range.contains(at(instant)?), &want, instant)?;
    }
    Ok(())
}

#[test]
fn an_empty_bound_leaves_that_end_open() -> TestResult {
    let zone = tokyo()?;
    let early = at("2000-01-01T00:00:00Z")?;
    let late = at("2099-12-31T00:00:00Z")?;
    let inside = at("2026-10-08T03:00:00Z")?;
    for (name, since, until, want) in [
        ("no bounds", "", "", [true, true, true]),
        ("since only", "2026-10-05", "", [false, true, true]),
        ("until only", "", "2026-10-11", [true, false, true]),
    ] {
        let range = DayRange::parse(since, until, &zone)?;
        let got = [
            range.contains(early),
            range.contains(late),
            range.contains(inside),
        ];
        check_eq(&got, &want, name)?;
    }
    Ok(())
}

#[test]
fn parse_rejects_anything_but_a_real_yyyy_mm_dd_day_in_order() -> TestResult {
    let zone = tokyo()?;
    for (name, since, until, message) in [
        (
            "slashes",
            "2026/10/05",
            "",
            "parse since: \"2026/10/05\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00",
        ),
        (
            "not a date",
            "",
            "last week",
            "parse until: \"last week\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00",
        ),
        (
            "impossible day",
            "2026-02-30",
            "",
            "parse since: \"2026-02-30\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00",
        ),
        (
            "no zero padding",
            "2026-1-05",
            "",
            "parse since: \"2026-1-05\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00",
        ),
        (
            "trailing text",
            "",
            "2026-10-05x",
            "parse until: \"2026-10-05x\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00",
        ),
        (
            "since after until",
            "2026-10-12",
            "2026-10-11",
            "since is after until",
        ),
    ] {
        let Err(failure) = DayRange::parse(since, until, &zone) else {
            return Err(format!("{name}: parsed").into());
        };
        check_eq(failure.to_string().as_str(), message, name)?;
    }
    Ok(())
}

#[test]
fn a_bound_with_a_time_includes_the_whole_minute_or_second_it_names() -> TestResult {
    let zone = tokyo()?;
    for (name, since, until, instant, want) in [
        // 09:00 in Tokyo is 00:00 UTC.
        (
            "before a minute",
            "2026-10-05T09:00",
            "",
            "2026-10-04T23:59:59.999Z",
            false,
        ),
        (
            "at a minute",
            "2026-10-05T09:00",
            "",
            "2026-10-05T00:00:00Z",
            true,
        ),
        (
            "a space for the T",
            "2026-10-05 09:00",
            "",
            "2026-10-05T00:00:00Z",
            true,
        ),
        (
            "in the until minute",
            "",
            "2026-10-05T09:30",
            "2026-10-05T00:30:59.999Z",
            true,
        ),
        (
            "after the until minute",
            "",
            "2026-10-05T09:30",
            "2026-10-05T00:31:00Z",
            false,
        ),
        (
            "before a second",
            "2026-10-05T09:00:15",
            "",
            "2026-10-05T00:00:14.999Z",
            false,
        ),
        (
            "in the until second",
            "",
            "2026-10-05T09:30:15",
            "2026-10-05T00:30:15.999Z",
            true,
        ),
        (
            "after the until second",
            "",
            "2026-10-05T09:30:15",
            "2026-10-05T00:30:16Z",
            false,
        ),
        (
            "a day and a time",
            "2026-10-05",
            "2026-10-05T09:30",
            "2026-10-04T15:00:00Z",
            true,
        ),
    ] {
        let range = DayRange::parse(since, until, &zone)?;
        check_eq(&range.contains(at(instant)?), &want, name)?;
    }
    Ok(())
}

#[test]
fn a_bound_with_a_time_rejects_a_loose_or_impossible_time() -> TestResult {
    let zone = tokyo()?;
    for (name, since, until, message) in [
        (
            "an hour alone",
            "2026-10-05T09",
            "",
            "parse since: \"2026-10-05T09\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00",
        ),
        (
            "no such hour",
            "",
            "2026-10-05T24:00",
            "parse until: \"2026-10-05T24:00\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00",
        ),
        (
            "an offset without its minutes",
            "2026-10-05T09:00:00+09",
            "",
            "parse since: \"2026-10-05T09:00:00+09\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00",
        ),
        (
            "since after until within a day",
            "2026-10-05T10:00",
            "2026-10-05T09:59",
            "since is after until",
        ),
    ] {
        let Err(failure) = DayRange::parse(since, until, &zone) else {
            return Err(format!("{name}: parsed").into());
        };
        check_eq(failure.to_string().as_str(), message, name)?;
    }
    Ok(())
}

#[test]
fn the_same_day_twice_is_a_one_day_range() -> TestResult {
    let range = DayRange::parse("2026-10-05", "2026-10-05", &tokyo()?)?;
    check_eq(&range.contains(at("2026-10-05T03:00:00Z")?), &true, "noon")?;
    Ok(())
}

#[test]
fn starts_after_is_true_only_before_a_closed_start() -> TestResult {
    let zone = tokyo()?;
    let closed = DayRange::parse("2026-10-05", "", &zone)?;
    let open = DayRange::parse("", "2026-10-11", &zone)?;
    for (name, range, instant, want) in [
        (
            "just before the first day",
            &closed,
            "2026-10-04T14:59:59Z",
            true,
        ),
        (
            "at the first instant",
            &closed,
            "2026-10-04T15:00:00Z",
            false,
        ),
        ("open start", &open, "2000-01-01T00:00:00Z", false),
    ] {
        check_eq(&range.starts_after(at(instant)?), &want, name)?;
    }
    Ok(())
}

#[test]
fn parse_rfc3339_accepts_the_strict_form_only() -> TestResult {
    for (text, accepted) in [
        ("2026-10-13T01:02:03Z", true),
        ("2026-10-13T01:02:03.456Z", true),
        ("2026-10-13T10:02:03+09:00", true),
        ("2026-10-13T01:02:03-03:30", true),
        ("2026-10-13 01:02:03Z", false),
        ("2026-10-13t01:02:03Z", false),
        ("2026-10-13T01:02Z", false),
        ("2026-10-13T01:02:03", false),
        ("2026-10-13T01:02:03.Z", false),
        ("2026-02-30T00:00:00Z", false),
        ("2026-10-13T24:00:00Z", false),
        ("2026-10-13T00:00:60Z", false),
        ("2026-10-13T00:00:00+24:00", false),
        ("2026-10-13T00:00:00+0900", false),
        ("2026-10-13T00:00:00Z[UTC]", false),
    ] {
        check_eq(&Stamp::parse_rfc3339(text).is_some(), &accepted, text)?;
    }
    Ok(())
}

#[test]
fn rfc3339_keeps_the_offset_and_trims_the_fraction_like_go() -> TestResult {
    for (input, want) in [
        ("2026-10-13T01:02:03.456Z", "2026-10-13T01:02:03.456Z"),
        ("2026-10-13T10:02:03+09:00", "2026-10-13T10:02:03+09:00"),
        ("2026-10-13T01:02:03.100Z", "2026-10-13T01:02:03.1Z"),
        ("2026-10-13T01:02:03.000Z", "2026-10-13T01:02:03Z"),
        ("2026-10-13T01:02:03+00:00", "2026-10-13T01:02:03Z"),
        (
            "2026-10-13T01:02:03.1234567891Z",
            "2026-10-13T01:02:03.123456789Z",
        ),
    ] {
        let stamp = Stamp::parse_rfc3339(input).ok_or(input)?;
        check_eq(stamp.rfc3339().as_str(), want, input)?;
    }
    Ok(())
}

#[test]
fn shown_in_writes_the_instant_with_the_zone_s_offset_at_that_time() -> TestResult {
    for (input, name, want) in [
        (
            "2026-10-13T01:00:01Z",
            "Asia/Tokyo",
            "2026-10-13T10:00:01+09:00",
        ),
        ("2026-10-13T10:00:01+09:00", "UTC", "2026-10-13T01:00:01Z"),
        (
            "2026-10-13T01:02:03.456Z",
            "Asia/Kolkata",
            "2026-10-13T06:32:03.456+05:30",
        ),
        // New York leaves daylight saving time on the first Sunday of
        // November.
        (
            "2026-11-01T05:59:59Z",
            "America/New_York",
            "2026-11-01T01:59:59-04:00",
        ),
        (
            "2026-11-01T06:00:00Z",
            "America/New_York",
            "2026-11-01T01:00:00-05:00",
        ),
    ] {
        let stamp = Stamp::parse_rfc3339(input).ok_or(input)?;
        let shown = stamp.shown_in(&zone(name)?);
        check_eq(shown.rfc3339().as_str(), want, name)?;
        check_eq(&shown.instant(), &stamp.instant(), "the same instant")?;
    }
    Ok(())
}

#[test]
fn an_offset_and_utc_spelling_of_one_instant_compare_by_instant() -> TestResult {
    let tokyo_spelling = Stamp::parse_rfc3339("2026-10-13T10:00:00+09:00").ok_or("tokyo")?;
    let utc_spelling = Stamp::parse_rfc3339("2026-10-13T01:00:00Z").ok_or("utc")?;
    check_eq(
        &tokyo_spelling.instant(),
        &utc_spelling.instant(),
        "instant",
    )?;
    Ok(())
}

#[test]
fn minute_label_shows_the_zone_abbreviation() -> TestResult {
    let stamp = Stamp::parse_rfc3339("2026-10-13T01:00:00Z").ok_or("fixture")?;
    for (name, want) in [
        ("Asia/Tokyo", "2026-10-13 10:00 JST"),
        ("UTC", "2026-10-13 01:00 UTC"),
        ("America/Sao_Paulo", "2026-10-12 22:00 -03"),
    ] {
        check_eq(stamp.minute_label(&zone(name)?)?.as_str(), want, name)?;
    }
    Ok(())
}

#[test]
fn second_label_tells_apart_times_within_a_minute() -> TestResult {
    let stamp = Stamp::parse_rfc3339("2026-10-13T01:02:03.999Z").ok_or("fixture")?;
    for (name, want) in [
        ("Asia/Tokyo", "2026-10-13 10:02:03 JST"),
        ("America/Sao_Paulo", "2026-10-12 22:02:03 -03"),
    ] {
        check_eq(stamp.second_label(&zone(name)?)?.as_str(), want, name)?;
    }
    Ok(())
}

#[test]
fn date_label_is_the_local_day() -> TestResult {
    let stamp = Stamp::parse_rfc3339("2026-10-12T15:00:00Z").ok_or("fixture")?;
    check_eq(stamp.date_label(&tokyo()?)?.as_str(), "2026-10-13", "Tokyo")?;
    check_eq(
        stamp.date_label(&TimeZone::UTC)?.as_str(),
        "2026-10-12",
        "UTC",
    )?;
    Ok(())
}

#[test]
fn week_label_is_the_iso_week_that_starts_on_monday_in_the_zone() -> TestResult {
    for (input, name, want) in [
        ("2026-11-25T03:00:00Z", "UTC", "2026-W48"),
        // 2026 starts on a Thursday, so it has 53 weeks and its first
        // week starts in 2025.
        ("2025-12-29T03:00:00Z", "UTC", "2026-W01"),
        ("2027-01-01T03:00:00Z", "UTC", "2026-W53"),
        ("2027-01-04T03:00:00Z", "UTC", "2027-W01"),
        // Sunday in UTC, Monday in Tokyo.
        ("2026-12-27T15:00:00Z", "UTC", "2026-W52"),
        ("2026-12-27T15:00:00Z", "Asia/Tokyo", "2026-W53"),
    ] {
        let stamp = Stamp::parse_rfc3339(input).ok_or(input)?;
        check_eq(
            stamp.week_label(&zone(name)?)?.as_str(),
            want,
            &format!("{input} in {name}"),
        )?;
    }
    Ok(())
}

#[test]
fn week_bounds_are_the_monday_and_sunday_of_the_iso_week_in_the_zone() -> TestResult {
    for (input, name, want) in [
        ("2026-11-25T03:00:00Z", "UTC", ("2026-11-23", "2026-11-29")),
        // 2026-W53 starts in December and ends in January.
        ("2027-01-01T03:00:00Z", "UTC", ("2026-12-28", "2027-01-03")),
        ("2027-01-04T03:00:00Z", "UTC", ("2027-01-04", "2027-01-10")),
        // Sunday in UTC, Monday in Tokyo.
        ("2026-12-27T15:00:00Z", "UTC", ("2026-12-21", "2026-12-27")),
        (
            "2026-12-27T15:00:00Z",
            "Asia/Tokyo",
            ("2026-12-28", "2027-01-03"),
        ),
    ] {
        let stamp = Stamp::parse_rfc3339(input).ok_or(input)?;
        let (start, end) = stamp.week_bounds(&zone(name)?)?;
        check_eq(
            &(start.as_str(), end.as_str()),
            &want,
            &format!("{input} in {name}"),
        )?;
    }
    Ok(())
}

#[test]
fn month_label_is_the_local_month() -> TestResult {
    let stamp = Stamp::parse_rfc3339("2026-11-30T15:00:00Z").ok_or("fixture")?;
    check_eq(stamp.month_label(&tokyo()?)?.as_str(), "2026-12", "Tokyo")?;
    check_eq(
        stamp.month_label(&TimeZone::UTC)?.as_str(),
        "2026-11",
        "UTC",
    )?;
    Ok(())
}

#[test]
fn from_system_time_is_utc_with_nanoseconds() -> TestResult {
    let time = SystemTime::UNIX_EPOCH
        .checked_add(Duration::from_millis(1_500))
        .ok_or("overflow")?;
    check_eq(
        Stamp::from_system_time(time)?.rfc3339().as_str(),
        "1970-01-01T00:00:01.5Z",
        "epoch plus 1.5s",
    )?;
    Ok(())
}

#[test]
fn the_time_zone_database_is_bundled_into_the_binary() -> TestResult {
    let zone = TimeZoneDatabase::bundled().get("Asia/Tokyo")?;
    check_eq(
        label_in(&zone)?.as_str(),
        "2026-10-13 10:00 JST",
        "bundled Tokyo",
    )?;
    Ok(())
}

#[test]
fn millis_after_counts_whole_milliseconds_or_none_before() -> TestResult {
    let stamp =
        |text: &str| Stamp::parse_rfc3339(text).ok_or_else(|| format!("not RFC 3339: {text}"));
    for (later, earlier, want) in [
        (
            "2026-10-15T00:01:32.5Z",
            "2026-10-15T00:00:02Z",
            Some(90_500_u64),
        ),
        ("2026-10-15T09:00:00+09:00", "2026-10-15T00:00:00Z", Some(0)),
        ("2026-10-15T00:00:00.0019Z", "2026-10-15T00:00:00Z", Some(1)),
        ("2026-10-15T00:00:00Z", "2026-10-15T00:00:01Z", None),
    ] {
        check_eq(
            &stamp(later)?.millis_after(&stamp(earlier)?),
            &want,
            &format!("{later} after {earlier}"),
        )?;
    }
    Ok(())
}

#[test]
fn a_stamp_is_written_as_rfc3339_or_epoch_seconds_or_milliseconds() -> TestResult {
    let stamp = Stamp::parse_rfc3339("2026-10-15T09:01:32.5+09:00").ok_or("not RFC 3339")?;
    for (format, want) in [
        (TimeFormat::Rfc3339, r#""2026-10-15T09:01:32.5+09:00""#),
        (TimeFormat::Unix, "1792022492.5"),
        (TimeFormat::UnixMs, "1792022492500"),
    ] {
        let written = stamp.written_as(format);
        check_eq(
            &serde_json::to_string(&written)?.as_str(),
            &want,
            &format!("{format:?}"),
        )?;
        check_eq(&(written == stamp), &true, "the format is not compared")?;
    }
    Ok(())
}
