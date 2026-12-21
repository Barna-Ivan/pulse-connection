/// Estimate remaining minutes from battery samples `(unix_seconds, percent)`.
/// Needs a downward trend spanning at least 10 minutes.
pub fn remaining_minutes(samples: &[(i64, u8)]) -> Option<u32> {
    if samples.len() < 2 {
        return None;
    }
    let mut ordered = samples.to_vec();
    ordered.sort_by_key(|s| s.0);
    let (start_at, start_pct) = *ordered.first()?;
    let (end_at, end_pct) = *ordered.last()?;
    let elapsed = end_at - start_at;
    if elapsed < 600 {
        return None;
    }
    if end_pct >= start_pct {
        return None;
    }
    let drop = (start_pct - end_pct) as f64;
    let hours = elapsed as f64 / 3600.0;
    if hours <= 0.0 || drop <= 0.0 {
        return None;
    }
    let per_hour = drop / hours;
    if per_hour < 0.2 {
        return None;
    }
    let minutes = ((end_pct as f64) / per_hour) * 60.0;
    if !minutes.is_finite() || minutes <= 0.0 {
        return None;
    }
    Some(minutes.round().clamp(1.0, 7.0 * 24.0 * 60.0) as u32)
}

pub fn is_low(battery: Option<u8>, threshold: u8) -> bool {
    battery.map(|v| v <= threshold).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forecasts_linear_drain() {
        let samples = vec![(0, 80), (3600, 70)];
        assert_eq!(remaining_minutes(&samples), Some(420));
    }

    #[test]
    fn ignores_short_or_charging_series() {
        assert_eq!(remaining_minutes(&[(0, 80), (120, 79)]), None);
        assert_eq!(remaining_minutes(&[(0, 50), (3600, 60)]), None);
        assert!(!is_low(Some(21), 20));
        assert!(is_low(Some(20), 20));
    }
}
