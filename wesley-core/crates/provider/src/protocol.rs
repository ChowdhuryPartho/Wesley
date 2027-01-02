//! The Wesley Action Protocol (WAP) v1.
//!
//! The compact, typed boundary between a model's output and the device.
//! Inspired by FlashCUA's RIL (a click goes from ~50 structured tokens
//! to under 10), but re-engineered for safety on Android: model output
//! is *proposals only*. Text is parsed through a strict grammar,
//! normalized, bounds-checked against the live viewport, classified by
//! risk, and only then mapped onto the executor's queue. There is no
//! best-effort interpretation: anything that does not parse exactly is
//! rejected.
//!
//! Wire form, one event per proposal:
//!
//! ```text
//! «tap!512,413»            «long!300,900»
//! «swipe!540,1800>540,600»
//! «type!"hello world"»     «key!back»
//! «open!com.android.settings»   «wait!450»
//! «done»   «ask!"Which account?"»   «fail!"button not found"»
//! ```
//!
//! Nothing in v1 can express a payment, a purchase, a deletion or a
//! settings change: those are HighImpact and deliberately have no wire
//! representation yet, so a model cannot propose them in any encoding.

/// Opening/closing guillemets of one protocol event.
const OPEN: char = '\u{ab}';
const CLOSE: char = '\u{bb}';

/// Free-text caps. Generous for real use, small enough that a runaway
/// model cannot flood the device with a single proposal.
pub const MAX_TEXT_CHARS: usize = 4_096;
pub const MAX_META_CHARS: usize = 512;
pub const MAX_PACKAGE_CHARS: usize = 128;
pub const MAX_WAIT_MS: u64 = 60_000;

/// The live screen size actions are validated against. Coordinates
/// outside it are rejected, never clamped: a clamped tap near an edge
/// is still a tap the model did not mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
}

/// Risk level of a proposed action, from the mandate's ladder. The
/// authorization layer decides what each level requires; the protocol
/// only classifies honestly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RiskLevel {
    /// Meta events: task finished, a question for the user, a failure.
    Meta,
    /// Navigation and gesture: reversible by nature.
    Reversible,
    /// Puts content into the device (typed text) or launches an app.
    Sensitive,
    /// Financial or irreversible. Not expressible in WAP v1.
    HighImpact,
}

/// A typed proposal. The executor maps what it supports onto queue
/// actions; meta events (`done`, `ask`, `fail`) are session signals,
/// never queue actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WesleyAction {
    Tap { x: u32, y: u32 },
    LongPress { x: u32, y: u32 },
    Swipe { x1: u32, y1: u32, x2: u32, y2: u32 },
    Type { text: String },
    Key { name: String },
    OpenApp { package: String },
    Wait { ms: u64 },
    Done,
    Ask { question: String },
    Fail { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolAction {
    pub action: WesleyAction,
    pub risk: RiskLevel,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProtocolError(pub &'static str);

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for ProtocolError {}

/// Characters that are invisible or reorder text. They are stripped
/// from free text so a model cannot smuggle spoofed labels through a
/// `type` proposal either (the same defense the privacy gate applies
/// to app tokens).
const DANGEROUS_CHARS: &[char] = &[
    '\u{200B}', '\u{200C}', '\u{200D}', '\u{FEFF}', '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}',
    '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
];

/// Sanitize free text: strip invisible/reordering characters and other
/// control characters except tab and newline.
pub fn sanitize_free_text(text: &str) -> String {
    text.chars()
        .filter(|c| !DANGEROUS_CHARS.contains(c) && (!c.is_control() || *c == '\n' || *c == '\t'))
        .collect()
}

/// Keyboard events a proposal may name. Anything else is refused: a
/// model cannot invent system commands through the key field.
const KEY_ALLOWLIST: &[&str] = &[
    "back", "home", "enter", "return", "tab", "delete", "recents",
];

fn parse_i64(s: &str) -> Result<i64, ProtocolError> {
    s.parse::<i64>()
        .map_err(|_| ProtocolError("number malformed"))
}

fn coord(s: &str, viewport: &Viewport, horizontal: bool) -> Result<u32, ProtocolError> {
    let v = parse_i64(s.trim())?;
    let max = if horizontal {
        viewport.width
    } else {
        viewport.height
    };
    if v < 0 || v >= i64::from(max) {
        return Err(ProtocolError("coordinate outside viewport"));
    }
    Ok(v as u32)
}

fn two_coords(s: &str, viewport: &Viewport) -> Result<(u32, u32), ProtocolError> {
    let (xs, ys) = s.split_once(',').ok_or(ProtocolError("coords malformed"))?;
    Ok((coord(xs, viewport, true)?, coord(ys, viewport, false)?))
}

/// Text inside double quotes; no escapes in v1, quotes inside text are
/// refused rather than interpreted.
fn quoted(s: &str) -> Result<String, ProtocolError> {
    let t = s.trim();
    if t.len() < 2 || !t.starts_with('"') || !t.ends_with('"') {
        return Err(ProtocolError("text must be quoted"));
    }
    if t[1..t.len() - 1].contains('"') {
        return Err(ProtocolError("quote inside text"));
    }
    Ok(t[1..t.len() - 1].to_string())
}

fn capped(s: String, max: usize, what: &'static str) -> Result<String, ProtocolError> {
    if s.is_empty() {
        return Err(ProtocolError(what));
    }
    if s.chars().count() > max {
        return Err(ProtocolError(what));
    }
    Ok(s)
}

/// Parse one event body (the text between the guillemets) into a typed,
/// risk-classified, viewport-checked action.
pub fn parse_event_body(body: &str, viewport: &Viewport) -> Result<ProtocolAction, ProtocolError> {
    let (verb, rest) = match body.find('!') {
        Some(b) => {
            let (v, r) = body.split_at(b);
            (v, &r[1..])
        }
        // the only argument-less event is "done"
        None => {
            if body.trim() == "done" {
                return Ok(ProtocolAction {
                    action: WesleyAction::Done,
                    risk: RiskLevel::Meta,
                });
            }
            return Err(ProtocolError("event has no operator"));
        }
    };
    let (action, risk) = match verb {
        "tap" => {
            let (x, y) = two_coords(rest, viewport)?;
            (WesleyAction::Tap { x, y }, RiskLevel::Reversible)
        }
        "long" => {
            let (x, y) = two_coords(rest, viewport)?;
            (WesleyAction::LongPress { x, y }, RiskLevel::Reversible)
        }
        "swipe" => {
            let (a, b) = rest
                .split_once('>')
                .ok_or(ProtocolError("swipe needs two points"))?;
            let (x1, y1) = two_coords(a, viewport)?;
            let (x2, y2) = two_coords(b, viewport)?;
            (
                WesleyAction::Swipe { x1, y1, x2, y2 },
                RiskLevel::Reversible,
            )
        }
        "type" => {
            let text = capped(
                sanitize_free_text(&quoted(rest)?),
                MAX_TEXT_CHARS,
                "type text malformed",
            )?;
            (WesleyAction::Type { text }, RiskLevel::Sensitive)
        }
        "key" => {
            let k = rest.trim().to_lowercase();
            if !KEY_ALLOWLIST.contains(&k.as_str()) {
                return Err(ProtocolError("key not allowed"));
            }
            (WesleyAction::Key { name: k }, RiskLevel::Reversible)
        }
        "open" => {
            let pkg = rest.trim();
            if pkg.is_empty() || pkg.len() > MAX_PACKAGE_CHARS {
                return Err(ProtocolError("package malformed"));
            }
            if !pkg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
            {
                return Err(ProtocolError("package malformed"));
            }
            (
                WesleyAction::OpenApp {
                    package: pkg.to_string(),
                },
                RiskLevel::Sensitive,
            )
        }
        "wait" => {
            let ms = parse_i64(rest.trim())?;
            if !(1..=MAX_WAIT_MS as i64).contains(&ms) {
                return Err(ProtocolError("wait out of range"));
            }
            (WesleyAction::Wait { ms: ms as u64 }, RiskLevel::Reversible)
        }
        "done" => {
            if !rest.is_empty() {
                return Err(ProtocolError("done takes no argument"));
            }
            (WesleyAction::Done, RiskLevel::Meta)
        }
        "ask" => {
            let q = capped(
                sanitize_free_text(&quoted(rest)?),
                MAX_META_CHARS,
                "ask malformed",
            )?;
            (WesleyAction::Ask { question: q }, RiskLevel::Meta)
        }
        "fail" => {
            let r = capped(
                sanitize_free_text(&quoted(rest)?),
                MAX_META_CHARS,
                "fail malformed",
            )?;
            (WesleyAction::Fail { reason: r }, RiskLevel::Meta)
        }
        _ => return Err(ProtocolError("unknown verb")),
    };
    Ok(ProtocolAction { action, risk })
}

/// Parse one full proposal: a single event, optional whitespace around
/// it. Anything else in the output — prose, a second event, markdown —
/// is a rejection, never a guess.
pub fn parse_proposal(raw: &str, viewport: &Viewport) -> Result<ProtocolAction, ProtocolError> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(ProtocolError("empty proposal"));
    }
    if !t.starts_with(OPEN) || !t.ends_with(CLOSE) {
        return Err(ProtocolError("proposal not one protocol event"));
    }
    // char-safe strip: guillemets are multi-byte
    let inner = t
        .strip_prefix(OPEN)
        .and_then(|s| s.strip_suffix(CLOSE))
        .ok_or(ProtocolError("proposal not one protocol event"))?;
    parse_event_body(inner, viewport)
}

/// Streaming parser for providers that stream tokens. Feed chunks; a
/// complete, valid event is emitted the moment its closing guillemet
/// arrives. A malformed event fails loudly and clears the buffer, and
/// [`StreamingParser::cancel`] drops any partial event: a sensitive
/// action is never executed from a half-received proposal.
#[derive(Debug)]
pub struct StreamingParser {
    buffer: String,
    viewport: Viewport,
}

impl StreamingParser {
    pub fn new(viewport: Viewport) -> Self {
        Self {
            buffer: String::new(),
            viewport,
        }
    }

    pub fn cancel(&mut self) {
        self.buffer.clear();
    }

    pub fn has_partial(&self) -> bool {
        !self.buffer.is_empty()
    }

    /// Feed one chunk of model output. Returns every complete event
    /// found in order. Any non-whitespace outside an event, or a
    /// malformed event, is an error and clears the buffer.
    pub fn feed(&mut self, chunk: &str) -> Result<Vec<ProtocolAction>, ProtocolError> {
        self.buffer.push_str(chunk);
        let mut out = Vec::new();
        loop {
            let Some(open) = self.buffer.find(OPEN) else {
                // no event started yet: only whitespace may be present
                if self.buffer.chars().any(|c| !c.is_whitespace()) {
                    self.buffer.clear();
                    return Err(ProtocolError("output outside protocol"));
                }
                return Ok(out);
            };
            if self.buffer[..open].chars().any(|c| !c.is_whitespace()) {
                self.buffer.clear();
                return Err(ProtocolError("output outside protocol"));
            }
            let Some(close_rel) = self.buffer[open..].find(CLOSE) else {
                // event still streaming; cap the buffer so a broken
                // stream cannot grow it forever
                if self.buffer.len() > MAX_TEXT_CHARS + 64 {
                    self.buffer.clear();
                    return Err(ProtocolError("event too long"));
                }
                return Ok(out);
            };
            let body: String = self.buffer[open + OPEN.len_utf8()..open + close_rel]
                .chars()
                .collect();
            let action = match parse_event_body(&body, &self.viewport) {
                Ok(a) => a,
                Err(e) => {
                    // a malformed event fails loudly and clears the
                    // buffer, so the next chunk starts clean
                    self.buffer.clear();
                    return Err(e);
                }
            };
            out.push(action);
            self.buffer.drain(..open + close_rel + CLOSE.len_utf8());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VP: Viewport = Viewport {
        width: 1080,
        height: 2400,
    };

    #[test]
    fn tap_parses_and_classifies() {
        let a = parse_proposal("\u{ab}tap!512,413\u{bb}", &VP).unwrap();
        assert_eq!(a.action, WesleyAction::Tap { x: 512, y: 413 });
        assert_eq!(a.risk, RiskLevel::Reversible);
    }

    #[test]
    fn coords_outside_viewport_are_rejected_not_clamped() {
        assert!(parse_proposal("\u{ab}tap!1080,100\u{bb}", &VP).is_err());
        assert!(parse_proposal("\u{ab}tap!-1,100\u{bb}", &VP).is_err());
        assert!(parse_proposal("\u{ab}tap!0,2400\u{bb}", &VP).is_err());
        assert!(parse_proposal("\u{ab}long!99999,1\u{bb}", &VP).is_err());
    }

    #[test]
    fn malformed_output_never_parses() {
        for bad in [
            "click the button",
            "\u{ab}tap\u{bb}",
            "\u{ab}tap!1,2\u{bb}\u{bb}",
            "\u{ab}tap!1,2\u{bb} then \u{ab}wait!10\u{bb}",
            "\u{ab}payment!500\u{bb}",
            "\u{ab}type!hello\u{bb}",
            "\u{ab}type!\"\"\u{bb}",
            "\u{ab}key!sudo\u{bb}",
            "\u{ab}open!com.bad..pkg;\u{bb}",
            "\u{ab}wait!0\u{bb}",
            "\u{ab}wait!999999\u{bb}",
            "",
        ] {
            assert!(parse_proposal(bad, &VP).is_err(), "should reject: {bad}");
        }
    }

    #[test]
    fn swipe_keeps_both_points_and_is_reversible() {
        let a = parse_proposal("\u{ab}swipe!540,1800>540,600\u{bb}", &VP).unwrap();
        assert_eq!(
            a.action,
            WesleyAction::Swipe {
                x1: 540,
                y1: 1800,
                x2: 540,
                y2: 600
            }
        );
        assert_eq!(a.risk, RiskLevel::Reversible);
    }

    #[test]
    fn type_text_is_sanitized_and_sensitive() {
        let a = parse_proposal("\u{ab}type!\"hi\u{202e}there\"\u{bb}", &VP).unwrap();
        match &a.action {
            WesleyAction::Type { text } => assert_eq!(text, "hithere"),
            other => panic!("wrong action: {other:?}"),
        }
        assert_eq!(a.risk, RiskLevel::Sensitive);
    }

    #[test]
    fn open_validates_package_and_is_sensitive() {
        let a = parse_proposal("\u{ab}open!com.android.settings\u{bb}", &VP).unwrap();
        assert_eq!(
            a.action,
            WesleyAction::OpenApp {
                package: "com.android.settings".into()
            }
        );
        assert_eq!(a.risk, RiskLevel::Sensitive);
    }

    #[test]
    fn key_allowlist_holds() {
        assert!(parse_proposal("\u{ab}key!back\u{bb}", &VP).is_ok());
        assert!(parse_proposal("\u{ab}key!BACK\u{bb}", &VP).is_ok());
        assert!(parse_proposal("\u{ab}key!format_disk\u{bb}", &VP).is_err());
    }

    #[test]
    fn meta_events_parse() {
        assert!(parse_proposal("\u{ab}done\u{bb}", &VP).is_ok());
        let a = parse_proposal("\u{ab}ask!\"Which account?\"\u{bb}", &VP).unwrap();
        assert_eq!(a.risk, RiskLevel::Meta);
        assert!(parse_proposal("\u{ab}fail!\"not found\"\u{bb}", &VP).is_ok());
    }

    #[test]
    fn no_highimpact_verb_exists() {
        // the protocol cannot express a payment or a deletion at all
        assert!(parse_proposal("\u{ab}pay!100\u{bb}", &VP).is_err());
        assert!(parse_proposal("\u{ab}delete!everything\u{bb}", &VP).is_err());
    }

    #[test]
    fn streaming_emits_on_close_and_cancels_cleanly() {
        let mut s = StreamingParser::new(VP);
        assert!(s.feed("\u{ab}tap!10,").unwrap().is_empty());
        assert!(s.has_partial());
        let events = s.feed("20\u{bb}").unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, WesleyAction::Tap { x: 10, y: 20 });
        assert!(!s.has_partial());
        s.feed("\u{ab}type!\"hel").unwrap();
        s.cancel();
        assert!(!s.has_partial());
        // after a cancel, the orphan tail of the dropped event is a
        // protocol violation, not something to interpret
        assert!(s.feed("lo\"\u{bb}").is_err());
    }

    #[test]
    fn streaming_rejects_prose_and_broken_events_loudly() {
        let mut s = StreamingParser::new(VP);
        assert!(s.feed("let me click ").is_err());
        let mut s2 = StreamingParser::new(VP);
        assert!(s2.feed("\u{ab}tap!1\u{bb}").is_err());
    }

    #[test]
    fn streaming_survives_a_huge_broken_stream() {
        let mut s = StreamingParser::new(VP);
        let chunk = format!("\u{ab}type!\"{}", "x".repeat(MAX_TEXT_CHARS + 100));
        assert!(s.feed(&chunk).is_err());
        assert!(!s.has_partial());
    }
}
