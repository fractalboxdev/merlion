//! Table tests of the Gantt `dateFormat` tokens, `axisFormat` conversions, durations and
//! tick intervals (specs/gantt.md), through `model::gantt::calendar` and `render`.

use merlion_render::model::gantt::calendar::{
    add, date_parts, decimal_scaled, duration, format_axis, format_iso, from_parts, parse_date,
    tick_interval, time_only_format, uses_epoch_defaults, valid_date_format, weekday, weekday_name,
    DateParts, DAY_MS,
};
use merlion_render::model::gantt::{TickInterval, TimeUnit};
use merlion_render::{render, RenderOptions};

fn ms(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8, milli: u16) -> i64 {
    from_parts(DateParts {
        year,
        month,
        day,
        hour,
        minute,
        second,
        millisecond: milli,
    })
    .expect("valid date")
}

fn date(year: i32, month: u8, day: u8) -> i64 {
    ms(year, month, day, 0, 0, 0, 0)
}

/// Thursday 2026-03-05 07:08:09.045 UTC, day 64 of the year.
const AT: i64 = 1_772_694_489_045;

#[test]
fn axis_conversions() {
    assert_eq!(AT, ms(2026, 3, 5, 7, 8, 9, 45));
    let table: &[(&str, &str)] = &[
        ("plain text", "plain text"),
        ("%%", "%"),
        ("%a", "Thu"),
        ("%A", "Thursday"),
        ("%b", "Mar"),
        ("%h", "Mar"),
        ("%B", "March"),
        ("%c", "Thu Mar  5 07:08:09 2026"),
        ("%x", "03/05/2026"),
        ("%X", "07:08:09"),
        ("%p", "AM"),
        ("%Z", "+0000"),
        ("%d", "05"),
        ("%-d", "5"),
        ("%_d", " 5"),
        ("%0d", "05"),
        ("%e", " 5"),
        ("%-e", "5"),
        ("%m", "03"),
        ("%-m", "3"),
        ("%Y", "2026"),
        ("%y", "26"),
        ("%H", "07"),
        ("%I", "07"),
        ("%M", "08"),
        ("%S", "09"),
        ("%L", "045"),
        ("%-L", "45"),
        ("%j", "064"),
        ("%w", "4"),
        ("%u", "4"),
        ("%U", "09"),
        ("%W", "09"),
        ("%Q", "1772694489045"),
        ("%s", "1772694489"),
        ("%d/%m é", "05/03 é"),
    ];
    for (fmt, want) in table {
        assert_eq!(format_axis(AT, fmt).as_deref(), Some(*want), "{fmt}");
    }
}

#[test]
fn axis_clock_and_week_edges() {
    let table: &[(i64, &str, &str)] = &[
        (date(2026, 3, 5), "%I %p", "12 AM"),
        (ms(2026, 3, 5, 12, 0, 0, 0), "%I %p", "12 PM"),
        (ms(2026, 3, 5, 23, 0, 0, 0), "%I %p", "11 PM"),
        // Sunday is 0 for `%w` and 7 for `%u`.
        (date(2026, 3, 8), "%a %w %u", "Sun 0 7"),
        (date(2026, 1, 1), "%U %W %j", "00 00 001"),
        (date(2024, 12, 31), "%j", "366"),
        (date(1969, 12, 31), "%s %Q", "-86400 -86400000"),
    ];
    for (at, fmt, want) in table {
        assert_eq!(format_axis(*at, fmt).as_deref(), Some(*want), "{fmt}");
    }
}

#[test]
fn unsupported_axis_conversions_are_rejected() {
    for fmt in ["%q", "%f", "%", "%-", "%_", "%0", "abc %E"] {
        assert_eq!(format_axis(AT, fmt), None, "{fmt}");
    }
}

#[test]
fn date_format_tokens() {
    let day = date(2026, 3, 5);
    let table: &[(&str, &str, i64)] = &[
        ("YYYY-MM-DD", "2026-03-05", day),
        ("YY-M-D", "26-3-5", day),
        ("YY-MM-DD", "68-01-01", date(2068, 1, 1)),
        ("YY-MM-DD", "69-01-01", date(1969, 1, 1)),
        ("D MMM YYYY", "5 mar 2026", day),
        ("MMMM D, YYYY", "March 5, 2026", day),
        ("Do MMMM YYYY", "5th March 2026", day),
        ("Do MMMM YYYY", "1st March 2026", date(2026, 3, 1)),
        ("Do MMMM YYYY", "2nd March 2026", date(2026, 3, 2)),
        ("Do MMMM YYYY", "3rd March 2026", date(2026, 3, 3)),
        ("YYYY-DDD", "2026-64", day),
        ("YYYY-DDDD", "2026-064", day),
        ("YYYY-DDD", "2024-366", date(2024, 12, 31)),
        ("YYYY-Q", "2026-2", date(2026, 4, 1)),
        ("HH:mm:ss", "07:08:09", ms(1970, 1, 1, 7, 8, 9, 0)),
        ("H:m:s", "7:8:9", ms(1970, 1, 1, 7, 8, 9, 0)),
        ("h:mm A", "12:00 AM", ms(1970, 1, 1, 0, 0, 0, 0)),
        ("hh:mm a", "12:30 pm", ms(1970, 1, 1, 12, 30, 0, 0)),
        ("h A", "3 PM", ms(1970, 1, 1, 15, 0, 0, 0)),
        ("ss.S", "01.2", ms(1970, 1, 1, 0, 0, 1, 200)),
        ("ss.SS", "01.23", ms(1970, 1, 1, 0, 0, 1, 230)),
        ("ss.SSS", "01.234", ms(1970, 1, 1, 0, 0, 1, 234)),
        ("YYYY-MM-DDTHH:mmZ", "2026-03-05T00:00Z", day),
        ("YYYY-MM-DD HH:mm Z", "2026-03-05 08:00 +08:00", day),
        ("YYYY-MM-DD HH:mm ZZ", "2026-03-04 19:30 -0430", day),
        ("[Day] D [of] MM YYYY", "Day 5 of 03 2026", day),
        ("x", "1772694489045", AT),
        ("x", "-1", -1),
        ("X", "1772694489.045", AT),
        ("X", "+1", 1_000),
        ("X", "-1.5", -1_500),
    ];
    for (fmt, input, want) in table {
        assert!(valid_date_format(fmt), "{fmt}");
        assert_eq!(parse_date(input, fmt), Some(*want), "{input} as {fmt}");
    }
}

#[test]
fn rejected_dates() {
    let table: &[(&str, &str)] = &[
        ("YYYY-MM-DD", "2026-02-29"),
        ("YYYY-MM-DD", "2026-13-01"),
        ("YYYY-MM-DD", "2026-00-01"),
        ("YYYY-MM-DD", "0000-01-01"),
        ("YYYY-MM-DD", "2026-03-05x"),
        ("YYYY-MM-DD", "2026/03/05"),
        ("YYYY-MM-DD", "26-03-05"),
        ("YYYY-MM-DD", ""),
        ("MMM YYYY", "Foo 2026"),
        ("MMM YYYY", "é"),
        ("Do", "5xx"),
        ("Do", "5"),
        ("YYYY-Q", "2026-5"),
        ("YYYY-DDD", "2026-366"),
        ("YYYY-DDD", "2026-0"),
        ("h A", "0 AM"),
        ("h A", "13 AM"),
        ("h A", "3 XM"),
        ("h", "3"),
        ("HH", "24"),
        ("mm", "60"),
        ("ss", "60"),
        ("HH Z", "01 0800"),
        ("HH Z", "01 +24:00"),
        ("HH Z", "01 +00:60"),
        ("HH Z", "01 +8:00"),
        ("HH ZZ", "01 +08:00"),
        ("HH Z", "01"),
        ("[Day] D", "Night 5"),
        ("[Day D", "Day 5"),
        ("[only]", "only"),
        ("YYYY-MM-DD Z", "0001-01-01 +01:00"),
        ("x", "nope"),
        ("x", "9223372036854775807"),
        ("X", "1."),
        ("X", "."),
        ("X", "1.0000000001"),
    ];
    for (fmt, input) in table {
        // "1." scales like "1": only the value's syntax decides it.
        if *fmt == "X" && *input == "1." {
            assert_eq!(parse_date(input, fmt), Some(1_000));
            continue;
        }
        assert_eq!(parse_date(input, fmt), None, "{input} as {fmt}");
    }
}

#[test]
fn date_format_validity_and_components() {
    for fmt in ["", "[x]", "[YYYY", "YYYY k", "-/:"] {
        assert!(!valid_date_format(fmt), "{fmt:?}");
    }
    // (format, time only, uses epoch defaults)
    let table: &[(&str, bool, bool)] = &[
        ("x", false, false),
        ("X", false, false),
        ("YYYY-MM-DD", false, false),
        ("YYYY-DDD", false, false),
        ("YYYY-Q", false, true),
        ("HH:mm", true, true),
        ("[YMD] HH", true, true),
        ("[YMD HH", true, true),
        ("MM-DD", false, true),
    ];
    for (fmt, time_only, epoch) in table {
        assert_eq!(time_only_format(fmt), *time_only, "{fmt}");
        assert_eq!(uses_epoch_defaults(fmt), *epoch, "{fmt}");
    }
}

#[test]
fn durations() {
    use TimeUnit::*;
    let table: &[(&str, Option<(i64, TimeUnit)>)] = &[
        ("5ms", Some((5, Millisecond))),
        ("2s", Some((2_000, Millisecond))),
        ("1.5m", Some((90_000, Millisecond))),
        ("2h", Some((7_200_000, Millisecond))),
        ("3d", Some((3, Day))),
        ("1.5d", Some((2, Day))),
        ("2w", Some((14, Day))),
        ("2M", Some((2, Month))),
        ("2.9y", Some((2, Year))),
        ("d", None),
        ("-1d", None),
        ("1.d", None),
        ("1..d", None),
        ("1x", None),
        ("1", None),
        ("99999999999999999999d", None),
    ];
    for (text, want) in table {
        assert_eq!(duration(text), *want, "{text}");
    }
    assert_eq!(decimal_scaled("9223372036854775807", 2), None);
}

#[test]
fn tick_intervals_and_weekdays() {
    use TimeUnit::*;
    for (name, unit) in [
        ("millisecond", Millisecond),
        ("second", Second),
        ("minute", Minute),
        ("hour", Hour),
        ("day", Day),
        ("week", Week),
        ("month", Month),
        ("year", Year),
    ] {
        assert_eq!(
            tick_interval(&format!("3{name}")),
            Some(TickInterval { count: 3, unit }),
        );
    }
    for bad in ["", "3", "day", "0day", "3days", "99999999999day"] {
        assert_eq!(tick_interval(bad), None, "{bad}");
    }
    assert_eq!(weekday_name("sunday"), Some(0));
    assert_eq!(weekday_name("Saturday"), Some(6));
    assert_eq!(weekday_name("sun"), None);
    assert_eq!(weekday(date(1969, 12, 28)), 0);
}

#[test]
fn calendar_arithmetic_and_iso_text() {
    use TimeUnit::*;
    let jan31 = date(2024, 1, 31);
    assert_eq!(add(jan31, 1, Month), Some(date(2024, 2, 29)));
    assert_eq!(add(date(2024, 2, 29), 1, Year), Some(date(2025, 2, 28)));
    assert_eq!(add(jan31, -2, Month), Some(date(2023, 11, 30)));
    for (unit, step) in [
        (Millisecond, 1),
        (Second, 1_000),
        (Minute, 60_000),
        (Hour, 3_600_000),
        (Day, DAY_MS),
        (Week, 7 * DAY_MS),
    ] {
        assert_eq!(add(jan31, 2, unit), Some(jan31 + 2 * step));
    }
    assert_eq!(add(jan31, i64::MAX, Day), None);
    assert_eq!(add(jan31, i64::MAX, Year), None);
    assert_eq!(add(date(9999, 12, 31), 1, Day), None);
    assert_eq!(add(date(9999, 12, 31), 1, Month), None);
    assert_eq!(format_iso(jan31), "2024-01-31");
    assert_eq!(format_iso(AT), "2026-03-05T07:08:09.045Z");
    assert_eq!(date_parts(-1).year, 1969);
}

#[test]
fn render_applies_formats_and_rejects_unsupported_ones() {
    let svg_of = |directives: &str, start: &str| {
        let source = format!("gantt\n{directives}\nTask: a, {start}, 2d\n");
        render(&source, &RenderOptions::default())
    };
    let ok = svg_of(
        "dateFormat D MMM YYYY\naxisFormat %-d/%-m\ntickInterval 1day",
        "5 Mar 2026",
    );
    let svg = ok.svg.expect("renders");
    assert!(svg.contains(">5/3</tspan>"), "{svg}");
    for (directives, start) in [
        ("axisFormat %q", "2026-03-05"),
        ("dateFormat YYYY-kk", "2026-03-05"),
        ("tickInterval 0day", "2026-03-05"),
        ("dateFormat DD-MM-YYYY", "2026-03-05"),
    ] {
        let result = svg_of(directives, start);
        assert!(result.svg.is_none(), "{directives}");
        assert!(
            result.diagnostics.iter().any(|d| d.code == "E002"),
            "{directives}: {:?}",
            result.diagnostics
        );
    }
}
