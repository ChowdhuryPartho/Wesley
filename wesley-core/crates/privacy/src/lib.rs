//! Wesley privacy gate.
//!
//! The single choke point every captured screen frame and accessibility
//! tree passes through before anything may leave the device. Blocking is
//! decided here, at the source, never at the display layer.

use std::collections::BTreeSet;

/// Cloud mode streams filtered frames to the model; LocalOnly mode lets
/// nothing leave the device at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyMode {
    Cloud,
    LocalOnly,
}

/// Case-insensitive tokens that mark an app as protected. Matched against
/// the foreground app id and window label, so "com.bkash.bkashapp" and a
/// window titled "bKash" both hit.
pub const DEFAULT_PROTECTED_TOKENS: &[&str] = &[
    "bkash", "nagad", "rocket", "upay", "cellfin", "astha", "citytouch",
    "brac", "dutchbang", "citybank", "dbbl", "guardian", "keepass",
    "password", "authenticator", "otp",
];

#[derive(Debug, Clone)]
pub struct FrameRequest<'a> {
    /// Android package id of the foreground app, e.g. "com.facebook.katana".
    pub foreground_app: &'a str,
    /// Window label when available.
    pub window_label: Option<&'a str>,
    /// The accessibility tree contains a password field.
    pub has_password_field: bool,
    /// Text on screen looks like an OTP entry (six digits, "OTP", "PIN").
    pub looks_like_otp: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockReason {
    ProtectedApp(String),
    PasswordField,
    OtpScreen,
    LocalOnlyMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Block(BlockReason),
}

#[derive(Debug, Clone)]
pub struct PrivacyGate {
    mode: PrivacyMode,
    protected_tokens: BTreeSet<String>,
}

impl PrivacyGate {
    pub fn new(mode: PrivacyMode) -> Self {
        Self {
            mode,
            protected_tokens: DEFAULT_PROTECTED_TOKENS.iter().map(|s| s.to_ascii_lowercase()).collect(),
        }
    }

    pub fn mode(&self) -> PrivacyMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: PrivacyMode) {
        self.mode = mode;
    }

    pub fn add_protected_token(&mut self, token: &str) {
        self.protected_tokens.insert(token.to_ascii_lowercase());
    }

    pub fn is_protected(&self, text: &str) -> bool {
        let hay = text.to_ascii_lowercase();
        self.protected_tokens.iter().any(|t| hay.contains(t))
    }

    /// The one decision every frame must pass. Order matters: hard
    /// signals first, then the protected-app list, then the mode.
    pub fn decide(&self, req: &FrameRequest<'_>) -> Verdict {
        if req.has_password_field {
            return Verdict::Block(BlockReason::PasswordField);
        }
        if req.looks_like_otp {
            return Verdict::Block(BlockReason::OtpScreen);
        }
        for candidate in [req.foreground_app, req.window_label.unwrap_or("")] {
            if self.is_protected(candidate) {
                return Verdict::Block(BlockReason::ProtectedApp(candidate.to_string()));
            }
        }
        if self.mode == PrivacyMode::LocalOnly {
            return Verdict::Block(BlockReason::LocalOnlyMode);
        }
        Verdict::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate() -> PrivacyGate {
        PrivacyGate::new(PrivacyMode::Cloud)
    }

    fn req<'a>(app: &'a str, label: Option<&'a str>, pw: bool, otp: bool) -> FrameRequest<'a> {
        FrameRequest { foreground_app: app, window_label: label, has_password_field: pw, looks_like_otp: otp }
    }

    #[test]
    fn ordinary_apps_pass() {
        assert_eq!(gate().decide(&req("com.facebook.katana", None, false, false)), Verdict::Allow);
        assert_eq!(gate().decide(&req("com.android.settings", Some("Settings"), false, false)), Verdict::Allow);
    }

    #[test]
    fn bangladeshi_mfs_apps_are_blocked_by_name() {
        let g = gate();
        for app in ["com.bkash.bkashapp", "com.nagad.android", "com.rocket.pro"] {
            assert!(matches!(g.decide(&req(app, None, false, false)), Verdict::Block(_)), "{app}");
        }
        assert!(matches!(
            g.decide(&req("com.example.app", Some("bKash Pay"), false, false)),
            Verdict::Block(BlockReason::ProtectedApp(_))
        ));
    }

    #[test]
    fn password_and_otp_never_pass_regardless_of_app() {
        let g = gate();
        assert_eq!(g.decide(&req("com.example.notes", None, true, false)), Verdict::Block(BlockReason::PasswordField));
        assert_eq!(g.decide(&req("com.example.sms", None, false, true)), Verdict::Block(BlockReason::OtpScreen));
    }

    #[test]
    fn local_only_blocks_everything() {
        let mut g = gate();
        g.set_mode(PrivacyMode::LocalOnly);
        assert_eq!(g.decide(&req("com.facebook.katana", None, false, false)), Verdict::Block(BlockReason::LocalOnlyMode));
    }
}
