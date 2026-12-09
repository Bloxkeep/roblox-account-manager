/// Abbreviate a value without rounding it past the next displayed threshold.
pub fn compact(value: f64) -> String {
    const UNITS: [(f64, &str); 9] = [
        (1e24, "Sp"), (1e21, "Sx"), (1e18, "Qi"), (1e15, "Qa"), (1e12, "T"),
        (1e9, "B"), (1e6, "M"), (1e3, "K"), (1.0, ""),
    ];
    let absolute = value.abs();
    if !absolute.is_finite() {
        return "—".to_string();
    }
    let (unit, suffix) = if absolute < 100_000.0 {
        (1.0, "")
    } else {
        UNITS.iter().copied().find(|(unit, _)| absolute >= *unit).unwrap()
    };
    let truncated = (absolute / (unit / 100.0)).floor() / 100.0;
    let number = format!("{truncated:.2}");
    let number = number.trim_end_matches('0').trim_end_matches('.');
    let sign = if value.is_sign_negative() && truncated != 0.0 { "-" } else { "" };
    format!("{sign}{number}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::compact;

    #[test]
    fn preserves_observed_precision_without_crossing_milestones() {
        assert_eq!(compact(19_980_000_000.0), "19.98B");
        assert_eq!(compact(19_999_999_999.0), "19.99B");
        assert_eq!(compact(20_000_000_000.0), "20B");
        assert_eq!(compact(111_260_000_000.0), "111.26B");
        assert_eq!(compact(26_500_000_000_000_000.0), "26.5Qa");
        assert_eq!(compact(-19_989_000_000.0), "-19.98B");
        assert_eq!(compact(999_999_999_999.0), "999.99B");
    }
}
