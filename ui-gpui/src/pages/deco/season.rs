//! The PC's civil date switches the artwork. Lunar holidays follow the Vietnamese
//! calendar (UTC+7), wherever that date is being displayed.
use crate::time::{civil, days_from_civil, now_secs, utc_offset_secs};
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Season {
    pub profile: Option<&'static str>,
    pub lock: &'static str,
}

pub(crate) fn today() -> Season {
    thread_local! {
        static LAST: Cell<Option<(i64,Season)>> = const { Cell::new(None) };
    }
    let day = (now_secs() + utc_offset_secs()).div_euclid(86400);
    LAST.with(|last| {
        if let Some((date, s)) = last.get()
            && date == day
        {
            return s;
        }
        #[allow(unused_mut)]
        let mut s = for_day(day);
        #[cfg(feature = "shot")]
        if let Ok(name) = std::env::var("BLOXKEEP_SHOT_SEASON")
            && let Some(key) = [
                "xmas",
                "party",
                "midautumn",
                "tet",
                "valentine",
                "halloween",
                "sakura",
                "summer",
                "autumn",
                "winter",
            ]
            .into_iter()
            .find(|&key| key == name)
        {
            s.lock = key;
        }
        last.set(Some((day, s)));
        s
    })
}

fn for_day(day: i64) -> Season {
    let (year, month, date) = civil(day);
    let (tet, mid) = lunar_holidays(year);
    let profile = match (month, date) {
        (12, _) => Some("xmas"),
        (1, 1..=5) => Some("party"),
        (10, 20..) | (11, 1) => Some("halloween"),
        _ if (-10..=7).contains(&(day - tet)) => Some("tet"),
        (2, 10..=14) => Some("valentine"),
        _ if (-7..=1).contains(&(day - mid)) => Some("midautumn"),
        _ => None,
    };
    let lock = match profile {
        None => match month {
            3..=5 => "sakura",
            6..=8 => "summer",
            9..=11 => "autumn",
            _ => "winter",
        },
        Some(event) => event,
    };
    Season { profile, lock }
}

// Meeus, Astronomical Algorithms, ch. 49. Truncated new-moon series for
// decorative dates. k counts lunations from 6 January 2000. Return the
// Vietnamese day containing conjunction, with approximate TT to UT correction.
const MONTH: f64 = 29.530588853;
const EPOCH: f64 = 2451550.09765 - 2440587.5;
const VN: f64 = 7. / 24.;
fn moon(k: i64) -> i64 {
    let k = k as f64;
    let t = k / 1236.85;
    let e = 1. - 0.002516 * t - 0.0000074 * t * t;
    let m = (2.5534 + 29.1053567 * k - 0.0000014 * t * t).to_radians();
    let n = (201.5643 + 385.81693528 * k + 0.0107582 * t * t + 0.00001238 * t * t * t).to_radians();
    let f = (160.7108 + 390.67050284 * k - 0.0016118 * t * t).to_radians();
    let om = (124.7746 - 1.5637558 * k + 0.0020672 * t * t).to_radians();
    let corr = -0.40720 * n.sin()
        + 0.17241 * e * m.sin()
        + 0.01608 * (2. * n).sin()
        + 0.01039 * (2. * f).sin()
        + 0.00739 * e * (n - m).sin()
        - 0.00514 * e * (n + m).sin()
        + 0.00208 * e * e * (2. * m).sin()
        - 0.00111 * (n - 2. * f).sin()
        - 0.00057 * (n + 2. * f).sin()
        + 0.00056 * e * (2. * n + m).sin()
        - 0.00042 * (3. * n).sin()
        + 0.00042 * e * (m + 2. * f).sin()
        + 0.00038 * e * (m - 2. * f).sin()
        - 0.00024 * e * (2. * n - m).sin()
        - 0.00017 * om.sin()
        - 0.00007 * (n + 2. * m).sin()
        + 0.00004 * (2. * n - 2. * f).sin()
        + 0.00004 * (3. * m).sin()
        + 0.00003 * (n + m - 2. * f).sin()
        + 0.00003 * (2. * n + 2. * f).sin()
        - 0.00003 * (n + m + 2. * f).sin()
        + 0.00003 * (n - m + 2. * f).sin()
        - 0.00002 * (n - m - 2. * f).sin()
        - 0.00002 * (3. * n + m).sin()
        + 0.00002 * (4. * n).sin()
        + 0.000325
            * (299.77 + 0.107408 * k - 0.009173 * t * t)
                .to_radians()
                .sin();
    (EPOCH + MONTH * k + 0.0001337 * t * t + corr + VN - 69. / 86400.).floor() as i64
}

// Sector of the apparent solar longitude at local midnight (ch. 25).
fn sector(day: i64) -> i32 {
    let t = (day as f64 - 10957.5 - VN) / 36525.;
    let m = (357.52911 + t * (35999.05029 - 0.0001537 * t)).to_radians();
    let center = (1.914602 - 0.004817 * t - 0.000014 * t * t) * m.sin()
        + (0.019993 - 0.000101 * t) * (2. * m).sin()
        + 0.000289 * (3. * m).sin();
    let lon = 280.46646 + 36000.76983 * t + 0.0003032 * t * t + center
        - 0.00569
        - 0.00478 * (125.04 - 1934.136 * t).to_radians().sin();
    (lon.rem_euclid(360.) / 30.) as i32
}

// Month eleven contains the December solstice (270 degrees).
fn eleven(year: i64) -> i64 {
    let end = days_from_civil(year, 12, 31);
    let mut k = ((end as f64 - EPOCH) / MONTH).floor() as i64;
    if moon(k) > end {
        k -= 1;
    } else if moon(k + 1) <= end {
        k += 1;
    }
    if sector(moon(k)) >= 9 {
        k -= 1;
    }
    k
}

fn lunar_holidays(year: i64) -> (i64, i64) {
    let (a, b) = (eleven(year - 1), eleven(year));
    // In a 13-month cycle the first month without a principal term
    // repeats the previous month's number. Use the first regular occurrence.
    let leap = if b - a == 13 {
        (a + 1..b).find(|&k| sector(moon(k)) == sector(moon(k + 1)))
    } else {
        None
    };
    let regular = |offset| moon(a + offset + i64::from(leap.is_some_and(|k| k <= a + offset)));
    (regular(2), regular(9) + 14)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lunar_dates() {
        for (y, m, d, mm, dd) in [
            (2026, 2, 17, 9, 25),
            (2027, 2, 6, 9, 15),
            (2028, 1, 26, 10, 3),
            (2029, 2, 13, 9, 22),
            (2030, 2, 2, 9, 12),
            (2031, 1, 23, 10, 1),
            (2032, 2, 11, 9, 19),
            (2033, 1, 31, 9, 8),
            (2034, 2, 19, 9, 26),
        ] {
            let (a, b) = lunar_holidays(y);
            assert_eq!((civil(a), civil(b)), ((y, m, d), (y, mm, dd)));
        }
    }
    #[test]
    fn calendar_edges() {
        let pick = |m, d| for_day(days_from_civil(2027, m, d)).lock;
        for (m, d, key) in [
            (1, 1, "party"),
            (1, 6, "winter"),
            (1, 26, "winter"),
            (1, 27, "tet"),
            (2, 13, "tet"),
            (2, 14, "valentine"),
            (2, 15, "winter"),
            (3, 1, "sakura"),
            (6, 1, "summer"),
            (9, 15, "midautumn"),
            (9, 20, "autumn"),
            (10, 19, "autumn"),
            (10, 20, "halloween"),
            (11, 1, "halloween"),
            (11, 2, "autumn"),
            (12, 1, "xmas"),
            (12, 31, "xmas"),
        ] {
            assert_eq!(pick(m, d), key);
        }
        assert_eq!(for_day(days_from_civil(2034, 2, 19)).lock, "tet");
        assert_eq!(
            for_day(days_from_civil(2027, 9, 15)).profile,
            Some("midautumn")
        );
    }
}
