//! The records' time stamps, `YYYYMMDDTHHMMSSZ` in UTC (as `c2-regress`
//! names its runs).

pub use c2_regress::output::utc_stamp as now;

/// Days from 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The stamp of a time given in seconds since 1970.
pub fn stamp(secs: i64) -> String {
    // Hinnant's `civil_from_days`.
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let t = secs.rem_euclid(86_400);
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
        t / 3600,
        t / 60 % 60,
        t % 60
    )
}

/// Seconds since 1970 of a stamp; `None` when it is not one.
pub fn seconds(stamp: &str) -> Option<i64> {
    let b = stamp.as_bytes();
    if b.len() != 16 || b[8] != b'T' || b[15] != b'Z' {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<i64> {
        let digits = stamp.get(from..to)?;
        digits.bytes().all(|c| c.is_ascii_digit()).then_some(())?;
        digits.parse().ok()
    };
    let (y, mo, d) = (number(0, 4)?, number(4, 6)?, number(6, 8)?);
    let (h, mi, s) = (number(9, 11)?, number(11, 13)?, number(13, 15)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    Some(days(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_read_as_seconds() {
        assert_eq!(seconds("19700101T000000Z"), Some(0));
        assert_eq!(seconds("19700102T000001Z"), Some(86_401));
        assert_eq!(seconds("20000301T000000Z"), Some(951_868_800));
        assert_eq!(seconds("20261128T123456Z"), Some(1_795_869_296));
        assert!(seconds(&now()).is_some());
        for s in [0, 86_401, 951_868_800, 1_795_869_296] {
            assert_eq!(seconds(&stamp(s)), Some(s));
        }
        for bad in [
            "",
            "20261128",
            "20261328T000000Z",
            "20261128T000000",
            "+0261128T000000Z",
        ] {
            assert_eq!(seconds(bad), None, "{bad}");
        }
    }
}
