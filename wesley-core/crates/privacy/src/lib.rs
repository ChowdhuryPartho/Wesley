//! Wesley privacy gate.
//!
//! The single choke point every captured screen frame and accessibility
//! tree passes through before anything may be used at all. Blocking is
//! decided here, at the source, never at the display layer.
//!
//! Layered rules, in the order they are applied by [`PrivacyGate::decide`]:
//!
//! 1. Hard signals: a password field or an OTP-looking screen blocks
//!    unconditionally. No allow-list can override these.
//! 2. Always-block apps: a user-or-policy list that wins over the
//!    default token list and over allow-lists.
//! 3. Default protected tokens (banking, MFS, authenticators).
//! 4. Always-allow apps: an explicit per-app exemption from the token
//!    lists. They exempt only the token lists, never the hard signals
//!    and never LocalOnly mode.
//! 5. Mode: LocalOnly blocks everything from being captured at all.

use std::collections::BTreeSet;

pub mod clipboard;
pub mod dedup;
pub mod privacy_log;
pub mod rate_limit;
pub mod secure;

pub use clipboard::ClipboardEnvelope;
pub use dedup::{fnv1a64, FrameDedup};
pub use privacy_log::{format_line, LogLevel};
pub use rate_limit::CaptureRateLimiter;
pub use secure::SecureBuffer;

/// Cloud mode streams filtered frames to the model; LocalOnly mode lets
/// nothing leave the device at all (and nothing is even captured).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyMode {
    Cloud,
    LocalOnly,
}

/// Case-insensitive tokens that mark an app as protected. Matched against
/// the foreground app id and window label, so "com.bkash.bkashapp" and a
/// window titled "bKash" both hit.
pub const DEFAULT_PROTECTED_TOKENS: &[&str] = &[
    "bkash",
    "nagad",
    "rocket",
    "upay",
    "cellfin",
    "astha",
    "citytouch",
    "brac",
    "dutchbang",
    "citybank",
    "dbbl",
    "guardian",
    "keepass",
    "password",
    "authenticator",
    "otp",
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

/// Zero-width characters an attacker can hide inside an app id or
/// window label to dodge token matching.
const ZERO_WIDTH: &[char] = &['\u{200B}', '\u{200C}', '\u{200D}', '\u{FEFF}'];

/// Bidirectional control characters: invisible, and an attacker can use
/// them to reorder what a label appears to say (a window titled
/// "esrever-htap" showing as something benign). Stripped before any
/// matching, same as zero-width.
const BIDI_CONTROLS: &[char] = &[
    '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}',
    '\u{2067}', '\u{2068}', '\u{2069}',
];

/// Fold one look-alike character to its Latin base. A Cyrillic а in
/// "bkаsh" must not slip past the gate.
fn fold_confusable(c: char) -> char {
    match c {
        '\u{0430}' => 'a', // а
        '\u{0435}' => 'e', // е
        '\u{043E}' => 'o', // о
        '\u{0441}' => 'c', // с
        '\u{0445}' => 'x', // х
        '\u{0443}' => 'y', // у
        '\u{0440}' => 'p', // р
        '\u{0456}' => 'i', // і
        '\u{0455}' => 's', // ѕ
        '\u{04BB}' => 'h', // һ
        '\u{043A}' => 'k', // к
        '\u{043C}' => 'm', // м
        '\u{0442}' => 't', // т
        '\u{0432}' => 'b', // в
        '\u{043D}' => 'h', // н
        '\u{0433}' => 'g', // г
        other => other,
    }
}

/// Fold a token to its matching form: zero-width characters removed,
/// homoglyph confusables folded to their Latin base, lowercased.
pub fn normalize_token(text: &str) -> String {
    text.chars()
        .filter(|c| !ZERO_WIDTH.contains(c) && !BIDI_CONTROLS.contains(c))
        .collect::<String>()
        .to_lowercase()
        .chars()
        .map(fold_confusable)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Block(BlockReason),
}

/// Coarse sensitivity class of a screen, derived from the same decision
/// the gate already made. Useful for logging and UI without leaking more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenClass {
    Ordinary,
    Sensitive,
}

#[derive(Debug, Clone)]
pub struct PrivacyGate {
    mode: PrivacyMode,
    protected_tokens: BTreeSet<String>,
    always_block: BTreeSet<String>,
    always_allow: BTreeSet<String>,
}

impl PrivacyGate {
    pub fn new(mode: PrivacyMode) -> Self {
        Self {
            mode,
            protected_tokens: DEFAULT_PROTECTED_TOKENS
                .iter()
                .map(|s| s.to_ascii_lowercase())
                .collect(),
            always_block: BTreeSet::new(),
            always_allow: BTreeSet::new(),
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

    /// An app id or window-label token that is always blocked, hard.
    pub fn add_always_block(&mut self, token: &str) {
        self.always_block.insert(token.to_ascii_lowercase());
    }

    /// An app id or window-label token exempt from the default token
    /// list. Never exempts a hard signal or LocalOnly mode.
    pub fn add_always_allow(&mut self, token: &str) {
        self.always_allow.insert(token.to_ascii_lowercase());
    }

    pub fn is_protected(&self, text: &str) -> bool {
        let hay = normalize_token(text);
        self.protected_tokens.iter().any(|t| hay.contains(t))
    }

    /// The one decision every frame must pass.
    pub fn decide(&self, req: &FrameRequest<'_>) -> Verdict {
        if req.has_password_field {
            return Verdict::Block(BlockReason::PasswordField);
        }
        if req.looks_like_otp {
            return Verdict::Block(BlockReason::OtpScreen);
        }
        for candidate in [req.foreground_app, req.window_label.unwrap_or("")] {
            let hay = normalize_token(candidate);
            if self.always_block.iter().any(|t| hay.contains(t)) {
                return Verdict::Block(BlockReason::ProtectedApp(candidate.to_string()));
            }
            if self.always_allow.iter().any(|t| hay.contains(t)) {
                continue;
            }
            if self.protected_tokens.iter().any(|t| hay.contains(t)) {
                return Verdict::Block(BlockReason::ProtectedApp(candidate.to_string()));
            }
        }
        if self.mode == PrivacyMode::LocalOnly {
            return Verdict::Block(BlockReason::LocalOnlyMode);
        }
        Verdict::Allow
    }

    /// Coarse class of the screen. Same decision, coarser answer.
    pub fn classify(&self, req: &FrameRequest<'_>) -> ScreenClass {
        match self.decide(req) {
            Verdict::Allow => ScreenClass::Ordinary,
            Verdict::Block(_) => ScreenClass::Sensitive,
        }
    }
}

/// Scrub free text before it may leave the device: every digit in a run
/// of four or more consecutive digits is replaced with a bullet
/// character, preserving length so layouts do not shift. Returns the
/// scrubbed text and how many runs were redacted. This is defense in
/// depth behind the gate, never a substitute for it.
pub fn scrub_text(text: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut redactions = 0usize;
    let mut pending: Vec<char> = Vec::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            pending.push(ch);
            continue;
        }
        flush_digits(&mut pending, &mut out, &mut redactions);
        out.push(ch);
    }
    flush_digits(&mut pending, &mut out, &mut redactions);
    (out, redactions)
}

fn flush_digits(pending: &mut Vec<char>, out: &mut String, redactions: &mut usize) {
    if pending.len() >= 4 {
        for _ in 0..pending.len() {
            out.push('•');
        }
        *redactions += 1;
    } else {
        for d in pending.drain(..) {
            out.push(d);
        }
        return;
    }
    pending.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate() -> PrivacyGate {
        PrivacyGate::new(PrivacyMode::Cloud)
    }

    fn req<'a>(app: &'a str, label: Option<&'a str>, pw: bool, otp: bool) -> FrameRequest<'a> {
        FrameRequest {
            foreground_app: app,
            window_label: label,
            has_password_field: pw,
            looks_like_otp: otp,
        }
    }

    #[test]
    fn ordinary_apps_pass() {
        assert_eq!(
            gate().decide(&req("com.facebook.katana", None, false, false)),
            Verdict::Allow
        );
        assert_eq!(
            gate().decide(&req("com.android.settings", Some("Settings"), false, false)),
            Verdict::Allow
        );
    }

    #[test]
    fn bangladeshi_mfs_apps_are_blocked_by_name() {
        let g = gate();
        for app in ["com.bkash.bkashapp", "com.nagad.android", "com.rocket.pro"] {
            assert!(
                matches!(g.decide(&req(app, None, false, false)), Verdict::Block(_)),
                "{app}"
            );
        }
        assert!(matches!(
            g.decide(&req("com.example.app", Some("bKash Pay"), false, false)),
            Verdict::Block(BlockReason::ProtectedApp(_))
        ));
    }

    #[test]
    fn password_and_otp_never_pass_regardless_of_app() {
        let g = gate();
        assert_eq!(
            g.decide(&req("com.example.notes", None, true, false)),
            Verdict::Block(BlockReason::PasswordField)
        );
        assert_eq!(
            g.decide(&req("com.example.sms", None, false, true)),
            Verdict::Block(BlockReason::OtpScreen)
        );
    }

    #[test]
    fn local_only_blocks_everything() {
        let mut g = gate();
        g.set_mode(PrivacyMode::LocalOnly);
        assert_eq!(
            g.decide(&req("com.facebook.katana", None, false, false)),
            Verdict::Block(BlockReason::LocalOnlyMode)
        );
    }

    #[test]
    fn always_allow_exempts_the_token_list_but_nothing_else() {
        let mut g = gate();
        g.add_always_allow("com.bankx.partner");
        assert_eq!(
            g.decide(&req("com.bankx.partner", None, false, false)),
            Verdict::Allow
        );
        // a hard signal still blocks inside an allow-listed app
        assert_eq!(
            g.decide(&req("com.bankx.partner", None, true, false)),
            Verdict::Block(BlockReason::PasswordField)
        );
        // local-only still blocks inside an allow-listed app
        g.set_mode(PrivacyMode::LocalOnly);
        assert_eq!(
            g.decide(&req("com.bankx.partner", None, false, false)),
            Verdict::Block(BlockReason::LocalOnlyMode)
        );
    }

    #[test]
    fn always_block_wins_over_the_default_list_and_over_allow() {
        let mut g = gate();
        g.add_always_allow("com.shadywallet");
        g.add_always_block("shadywallet");
        assert!(matches!(
            g.decide(&req("com.shadywallet", None, false, false)),
            Verdict::Block(BlockReason::ProtectedApp(_))
        ));
        // always_block also catches a window label the token list misses
        g.add_always_block("insider trader");
        assert!(matches!(
            g.decide(&req(
                "com.example.notes",
                Some("Insider Trader"),
                false,
                false
            )),
            Verdict::Block(_)
        ));
    }

    #[test]
    fn custom_token_extends_the_default_list() {
        let mut g = gate();
        assert_eq!(
            g.decide(&req("com.mypaybd.app", None, false, false)),
            Verdict::Allow
        );
        g.add_protected_token("mypaybd");
        assert!(matches!(
            g.decide(&req("com.mypaybd.app", None, false, false)),
            Verdict::Block(_)
        ));
    }

    #[test]
    fn classify_matches_decide() {
        let g = gate();
        assert_eq!(
            g.classify(&req("com.facebook.katana", None, false, false)),
            ScreenClass::Ordinary
        );
        assert_eq!(
            g.classify(&req("com.bkash.bkashapp", None, false, false)),
            ScreenClass::Sensitive
        );
    }

    #[test]
    fn scrub_text_masks_digit_runs_of_four_or_more() {
        let (out, n) = scrub_text("send 1700 to 01712345678 ok");
        assert_eq!(out, "send •••• to ••••••••••• ok");
        assert_eq!(n, 2);
        // short digit runs survive: prices like 120 are not secrets
        let (out, n) = scrub_text("total 120 taka, order 7");
        assert_eq!(out, "total 120 taka, order 7");
        assert_eq!(n, 0);
        // a run at end of string is caught too
        let (out, n) = scrub_text("code 998877");
        assert_eq!(out, "code ••••••");
        assert_eq!(n, 1);
    }

    #[test]
    fn homoglyph_spoofs_cannot_slip_past_the_gate() {
        let g = gate();
        // "bkаsh" with a Cyrillic а, and "bkash" with a zero-width joiner
        let spoofed = "bk\u{0430}sh";
        assert!(matches!(
            g.decide(&req(spoofed, None, false, false)),
            Verdict::Block(_)
        ));
        let invisible = "bk\u{200B}ash";
        assert!(matches!(
            g.decide(&req(invisible, None, false, false)),
            Verdict::Block(_)
        ));
        assert_eq!(normalize_token("BK\u{0410}SH"), "bkash");
    }

    #[test]
    fn bidi_control_characters_cannot_hide_a_protected_app() {
        let g = gate();
        // Bidi controls planted INSIDE the token: strip them and the
        // real token falls out. Controls outside the token cannot help
        // an attacker anyway, since they change the logical string.
        let rtl = "b\u{202E}k\u{202C}ash";
        assert!(matches!(
            g.decide(&req(rtl, None, false, false)),
            Verdict::Block(_)
        ));
        assert_eq!(normalize_token("\u{200F}NAGAD\u{200E}"), "nagad");
    }

    #[test]
    fn adversarial_app_ids_are_all_caught() {
        let g = gate();
        // Hostile variants an attacker might present as their package id
        // or window label. Every one of them must hit the gate.
        let hostile = [
            "BKASH",                 // case
            "bkash ",                // trailing space padding
            "bk\u{0430}sh",          // Cyrillic homoglyph
            "bk\u{200B}ash",         // zero-width space
            "bk\u{200D}a\u{200C}sh", // multiple zero-width
            "b\u{202E}k\u{202C}ash", // bidi controls inside the token
            "com.bkash.payments",    // real package id
            "My bKash Wallet",       // label phrasing
            "nagad-withdraw",        // token embedded in words
        ];
        for app in hostile {
            assert!(
                matches!(g.decide(&req(app, None, false, false)), Verdict::Block(_)),
                "missed: {app:?}"
            );
        }
    }

    #[test]
    fn adversarial_spoofs_cannot_smuggle_through_a_label() {
        let g = gate();
        // An innocent-looking app id whose window label carries the
        // protected token behind bidi controls.
        assert!(matches!(
            g.decide(&req(
                "com.example.reader",
                Some("reading \u{200B}OTP \u{200B}entry"),
                false,
                false
            )),
            Verdict::Block(BlockReason::ProtectedApp(_))
        ));
    }

    #[test]
    fn decide_is_fast_even_under_load() {
        let g = gate();
        let r = req("com.facebook.katana", None, false, false);
        let start = std::time::Instant::now();
        for _ in 0..10_000 {
            let _ = g.decide(&r);
        }
        let elapsed = start.elapsed();
        assert!(
            elapsed.as_millis() < 250,
            "privacy gate too slow: {elapsed:?}"
        );
    }
}
