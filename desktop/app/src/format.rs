// SPDX-License-Identifier: AGPL-3.0-or-later

//! Times and sizes written the way `packages/shared` writes them on the web.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

/// "1.5 KB", "250 MB" (`bytes()`).
pub fn bytes(n: i64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut value, mut unit) = (n as f64, 0);
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if value >= 100.0 || unit == 0 {
        format!("{} {}", value.round(), UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// "3 h 12 min", "45 s" (`duration()`).
pub fn duration(seconds: i64) -> String {
    let s = seconds.max(0);
    let (d, h, m) = (s / 86400, s % 86400 / 3600, s % 3600 / 60);
    match (d, h, m) {
        (0, 0, 0) => format!("{s} s"),
        (0, 0, m) => format!("{m} min"),
        (0, h, 0) => format!("{h} h"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, 0, _) => format!("{d} d"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

/// "5 min ago", "in 2 d 4 h", "now" (`relative()`).
pub fn relative(at: i64) -> String {
    let diff = at - now();
    if diff.abs() < 45 {
        "now".into()
    } else if diff > 0 {
        format!("in {}", duration(diff))
    } else {
        format!("{} ago", duration(-diff))
    }
}

/// `1:02:03` or `2:03` (`clock()`).
pub fn clock(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "0:00".into();
    }
    let s = seconds.max(0.0).floor() as u64;
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{sec:02}") } else { format!("{m}:{sec:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_like_the_web() {
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(250_000_000), "250 MB");
        assert_eq!(bytes(999), "999 B");
        assert_eq!(duration(45), "45 s");
        assert_eq!(duration(5 * 60), "5 min");
        assert_eq!(duration(3 * 3600), "3 h");
        assert_eq!(duration(3 * 3600 + 12 * 60), "3 h 12 min");
        assert_eq!(duration(2 * 86400 + 4 * 3600 + 59), "2 d 4 h");
        assert_eq!(duration(86400 + 30 * 60), "1 d");
        assert_eq!(relative(now() - 10), "now");
        assert_eq!(relative(now() - 300), "5 min ago");
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(65.9), "1:05");
        assert_eq!(clock(3723.0), "1:02:03");
    }
}
