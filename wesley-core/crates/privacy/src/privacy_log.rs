//! Privacy-scrubbed structured logging.
//!
//! Logs are how debug information becomes a data leak: someone pastes a
//! log into a bug report and ships an OTP with it. Every line this
//! module produces has had its free-text digits scrubbed through the
//! same [`scrub_text`] the captured frames use, and its length is
//! capped so one bad line cannot flood storage.

use crate::scrub_text;

/// Hard cap on one log line, in characters.
pub const MAX_LINE_CHARS: usize = 512;

/// Which level an event is. Deliberately coarse: no per-module detail
/// worth leaking lives in the level name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            LogLevel::Info => "info",
            LogLevel::Warn => "warn",
            LogLevel::Error => "error",
        }
    }
}

/// Build one scrubbed, bounded log line.
///
/// `app` is the foreground app id (an identifier, passed through
/// normalized), `message` is free text and is scrubbed before it is
/// embedded. Returns the finished line, ready for any sink.
pub fn format_line(level: LogLevel, app: &str, message: &str) -> String {
    let (scrubbed, _) = scrub_text(message);
    let mut line = format!("wesley {} app={} {}", level.as_str(), app, scrubbed);
    if line.chars().count() > MAX_LINE_CHARS {
        line = line.chars().take(MAX_LINE_CHARS).collect();
        line.push('…');
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otp_digits_in_a_message_are_scrubbed() {
        let line = format_line(
            LogLevel::Info,
            "com.example.sms",
            "user typed 483920 as code",
        );
        assert!(line.contains("••••••"), "{line}");
        assert!(!line.contains("483920"), "{line}");
    }

    #[test]
    fn long_messages_are_capped() {
        let msg = "x".repeat(10_000);
        let line = format_line(LogLevel::Warn, "com.a", &msg);
        assert!(line.chars().count() <= MAX_LINE_CHARS + 1);
    }

    #[test]
    fn levels_render_in_lowercase() {
        assert!(format_line(LogLevel::Error, "com.a", "boom").starts_with("wesley error app=com.a"));
    }

    #[test]
    fn ordinary_log_text_survives() {
        let line = format_line(
            LogLevel::Info,
            "com.facebook.katana",
            "session started, 120 ms",
        );
        assert!(line.contains("120"), "{line}");
    }
}
