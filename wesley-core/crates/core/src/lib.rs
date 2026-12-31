//! Wesley core: the engine that crosses the Kotlin bridge.
//!
//! One object, `SessionController`, is everything Android talks to. It
//! owns the session state machine, the action queue and the privacy
//! gate. Android never touches model providers directly and the core
//! never touches an Android API; this object is the seam.

uniffi::setup_scaffolding!("wesley_core");

use std::sync::Mutex;

use wesley_agent::{Action, ActionQueue};
use wesley_privacy::{FrameRequest, PrivacyGate, PrivacyMode};
use wesley_session::Session;

#[derive(Debug, Clone, uniffi::Enum)]
pub enum ActionKind {
    Tap,
    Scroll,
    Type,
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
                    Action::Scroll { .. } => ActionKind::Scroll,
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
}
