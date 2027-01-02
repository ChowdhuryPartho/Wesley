//! Wesley core: the engine that crosses the Kotlin bridge.
//!
//! One object, `SessionController`, is everything Android talks to. It
//! owns the session state machine, the action queue and the privacy
//! gate. Android never touches model providers directly and the core
//! never touches an Android API; this object is the seam.

uniffi::setup_scaffolding!("wesley_core");

use std::sync::Mutex;

use wesley_agent::{Action, ActionQueue, Risk};
use wesley_privacy::{FrameRequest, PrivacyGate, PrivacyMode};
use wesley_provider::protocol::{ProtocolAction, RiskLevel, Viewport, WesleyAction};
use wesley_session::Session;

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ActionKind {
    Tap,
    LongPress,
    Scroll,
    Type,
    Key,
    OpenApp,
    Wait,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct QueuedAction {
    pub id: u64,
    pub kind: ActionKind,
    pub payload: String,
    pub dry_run: bool,
}

#[derive(Debug, uniffi::Error)]
pub enum WesleyError {
    InvalidState { message: String },
}

impl std::fmt::Display for WesleyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WesleyError::InvalidState { message } => f.write_str(message),
        }
    }
}

impl WesleyError {
    fn state(msg: impl Into<String>) -> WesleyError {
        WesleyError::InvalidState {
            message: msg.into(),
        }
    }
}

fn flatten<T>(r: Result<T, wesley_session::SessionError>) -> Result<T, WesleyError> {
    r.map_err(|e| WesleyError::state(e.0))
}

/// What one ingest of model proposals produced. `queued` are ids ready
/// to run, `held` are ids waiting on the user's authorization, and
/// `meta` are session signals (`done`/`ask`/`fail`) that are never
/// actions. Refused events abort the whole ingest: nothing lands in
/// the queue on a bad batch.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ProtocolIngest {
    pub queued: Vec<u64>,
    pub held: Vec<u64>,
    pub meta: Vec<String>,
}

#[derive(uniffi::Object)]
pub struct SessionController {
    session: Mutex<Session>,
    queue: Mutex<ActionQueue>,
    gate: Mutex<PrivacyGate>,
}

#[uniffi::export]
impl SessionController {
    #[uniffi::constructor]
    pub fn new(dry_run: bool) -> Self {
        Self {
            session: Mutex::new(Session::new(dry_run)),
            queue: Mutex::new(ActionQueue::new(dry_run)),
            gate: Mutex::new(PrivacyGate::new(PrivacyMode::Cloud)),
        }
    }

    pub fn set_dry_run(&self, on: bool) {
        self.session.lock().unwrap().set_dry_run(on);
        self.queue.lock().unwrap().set_dry_run(on);
    }

    pub fn begin_listening(&self) -> Result<(), WesleyError> {
        flatten(self.session.lock().unwrap().begin_listening())
    }

    pub fn user_spoke(&self, text: String) -> Result<(), WesleyError> {
        flatten(self.session.lock().unwrap().user_spoke(text))
    }

    pub fn assistant_streamed(&self, text: String) -> Result<(), WesleyError> {
        flatten(self.session.lock().unwrap().assistant_streamed(text))
    }

    /// Barge-in: true when in-flight work was stopped.
    pub fn interrupt(&self) -> bool {
        self.session.lock().unwrap().interrupt()
    }

    pub fn settle(&self) -> Result<(), WesleyError> {
        flatten(self.session.lock().unwrap().settle())?;
        self.queue.lock().unwrap().cancel_all();
        Ok(())
    }

    pub fn finish(&self) -> Result<(), WesleyError> {
        flatten(self.session.lock().unwrap().finish())
    }

    pub fn state(&self) -> String {
        format!("{:?}", self.session.lock().unwrap().state())
    }

    pub fn queue_tap(&self, x: i32, y: i32) -> u64 {
        self.queue.lock().unwrap().push(Action::Tap { x, y })
    }

    pub fn queue_scroll(&self, dy: i32) -> u64 {
        self.queue.lock().unwrap().push(Action::Scroll { dy })
    }

    pub fn queue_type(&self, text: String) -> u64 {
        self.queue.lock().unwrap().push(Action::Type { text })
    }

    pub fn queue_open_app(&self, package: String) -> u64 {
        self.queue.lock().unwrap().push(Action::OpenApp { package })
    }

    pub fn cancel_action(&self, id: u64) {
        self.queue.lock().unwrap().cancel(id);
    }

    pub fn cancel_all(&self) {
        self.queue.lock().unwrap().cancel_all();
    }

    pub fn pending_actions(&self) -> u32 {
        self.queue.lock().unwrap().len() as u32
    }

    /// Pop the next live action for Android to execute (or preview, in
    /// dry-run). None when the queue is empty.
    pub fn next_action(&self) -> Option<QueuedAction> {
        self.queue
            .lock()
            .unwrap()
            .take_next()
            .map(|qa| QueuedAction {
                id: qa.id,
                kind: match qa.action {
                    Action::Tap { .. } => ActionKind::Tap,
                    Action::LongPress { .. } => ActionKind::LongPress,
                    Action::Scroll { .. } => ActionKind::Scroll,
                    Action::Key { .. } => ActionKind::Key,
                    Action::Type { .. } => ActionKind::Type,
                    Action::OpenApp { .. } => ActionKind::OpenApp,
                    Action::Wait { .. } => ActionKind::Wait,
                },
                payload: qa.action.describe(),
                dry_run: qa.dry_run,
            })
    }

    /// Should the current screen be captured and sent anywhere?
    pub fn screen_allowed(
        &self,
        foreground_app: String,
        window_label: Option<String>,
        has_password_field: bool,
        looks_like_otp: bool,
    ) -> bool {
        self.gate.lock().unwrap().decide(&FrameRequest {
            foreground_app: &foreground_app,
            window_label: window_label.as_deref(),
            has_password_field,
            looks_like_otp,
        }) == wesley_privacy::Verdict::Allow
    }

    pub fn set_local_only(&self, local_only: bool) {
        let mode = if local_only {
            PrivacyMode::LocalOnly
        } else {
            PrivacyMode::Cloud
        };
        self.gate.lock().unwrap().set_mode(mode);
    }

    /// Teach the gate a new protected token (an app id or window-label
    /// fragment). Additive to the built-in list.
    pub fn add_protected_token(&self, token: String) {
        self.gate.lock().unwrap().add_protected_token(&token);
    }

    /// Hard-block an app for this session. Wins over allow-lists.
    pub fn add_always_block_app(&self, app: String) {
        self.gate.lock().unwrap().add_always_block(&app);
    }

    /// Exempt one app from the default protected-token list. Never
    /// exempts a password field, an OTP screen or LocalOnly mode.
    pub fn add_always_allow_app(&self, app: String) {
        self.gate.lock().unwrap().add_always_allow(&app);
    }

    /// Scrub free text before it may leave the device: digit runs of
    /// four or more are masked. Defense in depth behind the gate.
    pub fn scrub_text(&self, text: String) -> String {
        wesley_privacy::scrub_text(&text).0
    }

    /// Coarse class of the screen under the current policy: "Ordinary"
    /// or "Sensitive".
    pub fn classify_screen(
        &self,
        foreground_app: String,
        window_label: Option<String>,
        has_password_field: bool,
        looks_like_otp: bool,
    ) -> String {
        let g = self.gate.lock().unwrap();
        let class = g.classify(&FrameRequest {
            foreground_app: &foreground_app,
            window_label: window_label.as_deref(),
            has_password_field,
            looks_like_otp,
        });
        format!("{class:?}")
    }

    /// Ingest raw model output through the Wesley Action Protocol and
    /// map the proposals onto the queue. Every event is parsed and
    /// checked first; one refusal rejects the whole batch so a model
    /// can never smuggle a partial set past validation. Meta events
    /// surface to the caller instead of the queue; reversible actions
    /// queue immediately, sensitive ones are held for authorization.
    pub fn queue_from_protocol(
        &self,
        raw: String,
        viewport_width: u32,
        viewport_height: u32,
    ) -> Result<ProtocolIngest, WesleyError> {
        let viewport = Viewport {
            width: viewport_width,
            height: viewport_height,
        };
        let mut parser = wesley_provider::protocol::StreamingParser::new(viewport);
        let parsed: Vec<ProtocolAction> = parser.feed(&raw).map_err(|e| WesleyError::state(e.0))?;
        if parser.has_partial() {
            return Err(WesleyError::state("proposal stream ended mid-event"));
        }
        if parsed.is_empty() {
            return Err(WesleyError::state("no protocol events in proposal"));
        }
        let mut out = ProtocolIngest {
            queued: Vec::new(),
            held: Vec::new(),
            meta: Vec::new(),
        };
        let mut queue = self.queue.lock().unwrap();
        for pa in parsed {
            match pa.risk {
                RiskLevel::Meta => {
                    out.meta.push(describe_meta(&pa.action));
                    continue;
                }
                RiskLevel::Reversible => {}
                // WAP v1 cannot express a high-impact action; a parsed
                // one means a protocol regression, not a queue job.
                RiskLevel::HighImpact => {
                    return Err(WesleyError::state("protocol emitted a high-impact action"));
                }
                RiskLevel::Sensitive => {}
            }
            let action = map_to_action(&pa.action)
                .ok_or_else(|| WesleyError::state("unmappable protocol action"))?;
            let risk = match pa.risk {
                RiskLevel::Sensitive => Risk::Sensitive,
                _ => Risk::Reversible,
            };
            let id = queue.push_with_risk(action, wesley_agent::Priority::Normal, risk);
            if risk.needs_authorization() && !queue.is_dry_run() {
                out.held.push(id);
            } else {
                out.queued.push(id);
            }
        }
        Ok(out)
    }

    /// Release one held action: the user approved it.
    pub fn authorize_action(&self, id: u64) -> bool {
        self.queue.lock().unwrap().authorize(id)
    }

    /// Ids of actions awaiting authorization, in arrival order.
    pub fn held_action_ids(&self) -> Vec<u64> {
        self.queue.lock().unwrap().held_ids()
    }

    /// One-line description of every action awaiting authorization.
    pub fn held_action_summaries(&self) -> Vec<String> {
        self.queue.lock().unwrap().held_descriptions()
    }
}

/// Meta events are signals, not actions; give them a readable form.
fn describe_meta(action: &WesleyAction) -> String {
    match action {
        WesleyAction::Done => "done".to_string(),
        WesleyAction::Ask { question } => format!("ask: {question}"),
        WesleyAction::Fail { reason } => format!("fail: {reason}"),
        other => format!("meta?: {other:?}"),
    }
}

/// The executor's mapping from protocol verbs to queue actions. Swipe
/// maps to a vertical scroll in v1; anything the queue cannot express
/// returns None rather than being approximated silently.
fn map_to_action(action: &WesleyAction) -> Option<Action> {
    match action {
        WesleyAction::Tap { x, y } => Some(Action::Tap {
            x: *x as i32,
            y: *y as i32,
        }),
        WesleyAction::LongPress { x, y } => Some(Action::LongPress {
            x: *x as i32,
            y: *y as i32,
        }),
        WesleyAction::Swipe {
            x1: _,
            y1,
            x2: _,
            y2,
        } => Some(Action::Scroll {
            dy: *y2 as i64 as i32 - *y1 as i64 as i32,
        }),
        WesleyAction::Type { text } => Some(Action::Type { text: text.clone() }),
        WesleyAction::Key { name } => Some(Action::Key { name: name.clone() }),
        WesleyAction::OpenApp { package } => Some(Action::OpenApp {
            package: package.clone(),
        }),
        WesleyAction::Wait { ms } => Some(Action::Wait { ms: *ms }),
        WesleyAction::Done | WesleyAction::Ask { .. } | WesleyAction::Fail { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_batch_maps_onto_the_queue_with_risk() {
        let c = SessionController::new(false);
        let raw = concat!(
            "\u{ab}tap!120,340\u{bb}\n",
            "\u{ab}type!\"hello\"\u{bb}\n",
            "\u{ab}open!com.android.calculator2\u{bb}\n",
            "\u{ab}done\u{bb}",
        );
        let ingest = c.queue_from_protocol(raw.to_string(), 1080, 2400).unwrap();
        assert_eq!(ingest.queued.len(), 1, "only the tap runs at once");
        assert_eq!(
            ingest.held.len(),
            2,
            "type and open are held for authorization"
        );
        assert_eq!(ingest.meta, vec!["done".to_string()]);
        assert_eq!(c.held_action_ids(), ingest.held);
        assert_eq!(
            c.held_action_summaries(),
            vec![
                "type \"hello\"".to_string(),
                "open com.android.calculator2".to_string()
            ]
        );
        assert!(c.authorize_action(ingest.held[0]));
        assert_eq!(c.pending_actions(), 3);
    }

    #[test]
    fn swipes_map_to_scrolls() {
        let c = SessionController::new(false);
        let ingest = c
            .queue_from_protocol("\u{ab}swipe!540,1800>540,600\u{bb}".to_string(), 1080, 2400)
            .unwrap();
        assert_eq!(ingest.queued.len(), 1);
        let qa = c.next_action().unwrap();
        assert_eq!(qa.kind, ActionKind::Scroll);
        assert_eq!(qa.payload, "scroll -1200");
    }

    #[test]
    fn one_bad_event_refuses_the_whole_batch() {
        let c = SessionController::new(false);
        let raw = "\u{ab}tap!10,10\u{bb}\nlet me click the button";
        assert!(c.queue_from_protocol(raw.to_string(), 1080, 2400).is_err());
        assert_eq!(c.pending_actions(), 0, "nothing landed on a refused batch");
    }

    #[test]
    fn out_of_viewport_coordinate_refuses_the_batch() {
        let c = SessionController::new(false);
        assert!(c
            .queue_from_protocol("\u{ab}tap!2000,10\u{bb}".to_string(), 1080, 2400)
            .is_err());
    }

    #[test]
    fn dry_run_queues_sensitive_actions_without_holding() {
        let c = SessionController::new(true);
        let ingest = c
            .queue_from_protocol("\u{ab}type!\"x\"\u{bb}".to_string(), 1080, 2400)
            .unwrap();
        assert!(ingest.held.is_empty());
        assert_eq!(ingest.queued.len(), 1);
    }

    #[test]
    fn keys_and_long_presses_map_through() {
        let c = SessionController::new(false);
        let ingest = c
            .queue_from_protocol(
                "\u{ab}key!back\u{bb}\n\u{ab}long!100,200\u{bb}".to_string(),
                1080,
                2400,
            )
            .unwrap();
        assert_eq!(ingest.queued.len(), 2);
        assert_eq!(c.next_action().unwrap().kind, ActionKind::Key);
        assert_eq!(c.next_action().unwrap().kind, ActionKind::LongPress);
    }
}
