//! Sizes and times in the words people use. Sizes count in thousands, as Finder and System Settings do.

pub const KB: u64 = 1_000;
pub const MB: u64 = 1_000_000;
pub const GB: u64 = 1_000_000_000;

pub fn size(b: u64) -> String {
    let f = b as f64;
    let trim = |t: String| if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t };
    if b >= 1_000 * GB {
        format!("{} TB", trim(format!("{:.2}", f / 1e12)))
    } else if b >= 100 * GB {
        format!("{:.0} GB", f / 1e9)
    } else if b >= 10 * GB {
        format!("{} GB", trim(format!("{:.1}", f / 1e9)))
    } else if b >= 999_500_000 {
        format!("{} GB", trim(format!("{:.2}", f / 1e9)))
    } else if b >= MB {
        format!("{:.0} MB", f / 1e6)
    } else if b >= KB {
        format!("{:.0} KB", f / 1e3)
    } else if b == 0 {
        "nothing".into()
    } else {
        "under 1 KB".into()
    }
}

/// How long before `now` a time was, roughly.
pub fn ago(then: i64, now: i64) -> String {
    let d = (now - then).max(0) / 86_400;
    let many = |n: i64, w: &str| if n == 1 { format!("1 {w} ago") } else { format!("{n} {w}s ago") };
    match d {
        0 => "today".into(),
        1 => "yesterday".into(),
        2..=13 => many(d, "day"),
        14..=59 => many(d / 7, "week"),
        60..=729 => many(d / 30, "month"),
        _ => many(d / 365, "year"),
    }
}

/// Seconds this place is ahead of UTC. The Mac side sets it.
pub static ZONE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Year, month and day.
pub fn date(t: i64) -> (i64, u32, u32) {
    let z = (t + ZONE.load(std::sync::atomic::Ordering::Relaxed)).div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
}
/// "14 December 2026"
pub fn day(t: i64) -> String {
    const M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (y, m, d) = date(t);
    format!("{d} {} {y}", M[(m as usize).clamp(1, 12) - 1])
}

pub fn days(then: i64, now: i64) -> i64 {
    (now - then).max(0) / 86_400
}

/// 1,234,567
pub fn grouped(n: u64) -> String {
    let t = n.to_string();
    let mut s = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i) % 3 == 0 {
            s.push(',');
        }
        s.push(c);
    }
    s
}

pub fn count(n: u64, one: &str) -> String {
    if n == 1 {
        return format!("1 {one}");
    }
    let n = grouped(n);
    match one.strip_suffix('y').filter(|x| !x.ends_with(['a', 'e', 'o'])) {
        Some(x) => format!("{n} {x}ies"),
        None if one.ends_with('x') || one.ends_with("ch") => format!("{n} {one}es"),
        None => format!("{n} {one}s"),
    }
}

/// "a, b and c"
pub fn list(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A folder's or program's name as a person would write it: "kimi-desktop" gives "Kimi Desktop".
pub fn pretty(n: &str) -> String {
    let n = n.trim_start_matches('.');
    // com.foo.BarBaz gives BarBaz
    let parts: Vec<&str> = n.split('.').collect();
    let n = if parts.len() >= 3 && parts.iter().all(|p| !p.is_empty()) && parts[0].len() <= 6 && parts[0].chars().all(|c| c.is_ascii_lowercase()) { parts[parts.len() - 1] } else { n };
    let mut out = String::new();
    for w in n.split(['-', '_', ' ']).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        let mut c = w.chars();
        if let Some(f) = c.next() {
            if w.chars().any(|c| c.is_uppercase()) {
                out.push(f);
            } else {
                out.extend(f.to_uppercase());
            }
            out.extend(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes() {
        assert_eq!(size(215_620_000_000), "216 GB");
        assert_eq!(size(29_350_000_000), "29.4 GB");
        assert_eq!(size(4_890_000_000), "4.89 GB");
        assert_eq!(size(57_600_000), "58 MB");
        assert_eq!(size(0), "nothing");
    }
    #[test]
    fn times() {
        let n = 1_800_000_000;
        assert_eq!(ago(n, n), "today");
        assert_eq!(ago(n - 86_400 * 3, n), "3 days ago");
        assert_eq!(ago(n - 86_400 * 21, n), "3 weeks ago");
        assert_eq!(ago(n - 86_400 * 400, n), "13 months ago");
        assert_eq!(ago(n + 50, n), "today");
        assert_eq!(day(0), "1 January 1970");
        assert_eq!(day(1_798_675_200), "31 December 2026");
        assert_eq!(day(1_709_164_800), "29 February 2024");
    }
    #[test]
    fn names() {
        assert_eq!(pretty("kimi-desktop"), "Kimi Desktop");
        assert_eq!(pretty("com.figma.Desktop"), "Desktop");
        assert_eq!(pretty(".gradle"), "Gradle");
        assert_eq!(pretty("LM Studio"), "LM Studio");
        assert_eq!(count(2, "library"), "2 libraries");
        assert_eq!(count(3, "day"), "3 days");
        assert_eq!(list(&["a".into(), "b".into(), "c".into()]), "a, b and c");
    }
}
