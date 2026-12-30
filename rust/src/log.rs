//! A small log file. The app has no console, so this is the only trace of a problem.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 256_000;

/// Problems with the log itself are ignored: the app is more use without a log than not at all.
pub fn write(message: &str) {
    eprintln!("{message}");
    if let Some(dir) = crate::platform::data_dir() {
        let _ = append(&dir.join("screen-draw.log"), message, MAX_BYTES);
    }
}

fn append(path: &Path, message: &str, max: u64) -> std::io::Result<()> {
    std::fs::create_dir_all(path.parent().expect("the log is in a folder"))?;
    if path.metadata().is_ok_and(|m| m.len() > max) {
        std::fs::rename(path, path.with_extension("log.1"))?;
    }
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{} {message}", utc(seconds))
}

/// `2026-12-29 13:05:09Z`, by the usual days-to-date arithmetic.
fn utc(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400 + 719_468, seconds % 86_400);
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    let year = year + era * 400 + u64::from(month <= 2);
    format!("{year}-{month:02}-{day:02} {:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right() {
        assert_eq!(utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(utc(1_709_210_096), "2024-02-29 12:34:56Z");
        assert_eq!(utc(1_798_761_599), "2026-12-31 23:59:59Z");
    }

    #[test]
    fn a_full_log_is_moved_aside_once() {
        let dir = std::env::temp_dir().join(format!("screen-draw-log-test-{}", std::process::id()));
        let path = dir.join("screen-draw.log");
        for i in 0..5 {
            append(&path, &format!("message {i}"), 100).unwrap();
        }
        let now = std::fs::read_to_string(&path).unwrap();
        let before = std::fs::read_to_string(dir.join("screen-draw.log.1")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(before.contains("message 0") && now.contains("message 4"));
    }
}
