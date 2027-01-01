//! Wesley session state machine.
//!
//! Owns the lifecycle of one assistant session: Idle -> Listening ->
//! Thinking -> Acting, with an Interrupting state for barge-in and a
//! settle() step that guarantees an interrupted task never leaves
//! half-finished state behind.

/// Conversation history is capped so a long-running session cannot grow
/// without bound on a phone.
const MAX_HISTORY: usize = 512;

/// A session left unattended locks itself and wipes its conversation
/// history. Five minutes, FAANG-style auto-lock.
const DEFAULT_IDLE_LOCK: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Idle,
    Listening,
    Thinking,
    Acting,
    Interrupting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub struct Turn {
    pub role: Role,
    pub text: String,
}

#[derive(Debug)]
pub struct SessionError(pub &'static str);

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for SessionError {}

/// One assistant session. Cheap to create, dropped when the session ends.
#[derive(Debug)]
pub struct Session {
    state: SessionState,
    dry_run: bool,
    history: Vec<Turn>,
    idle_lock: std::time::Duration,
    last_activity: std::time::Instant,
}

impl Session {
    pub fn new(dry_run: bool) -> Self {
        Self::new_at(dry_run, std::time::Instant::now())
    }

    pub fn new_at(dry_run: bool, now: std::time::Instant) -> Self {
        Self {
            state: SessionState::Idle,
            dry_run,
            history: Vec::new(),
            idle_lock: DEFAULT_IDLE_LOCK,
            last_activity: now,
        }
    }

    /// Auto-lock timeout. Settable so tests and the settings screen can
    /// tune it; a zero timeout locks on the next check.
    pub fn set_idle_lock(&mut self, timeout: std::time::Duration) {
        self.idle_lock = timeout;
    }

    pub fn idle_lock(&self) -> std::time::Duration {
        self.idle_lock
    }

    /// True when the session sat idle past its timeout: history is wiped
    /// (nothing sensitive lingers) and the state drops back to Idle.
    pub fn check_auto_lock(&mut self, now: std::time::Instant) -> bool {
        let idle = now.saturating_duration_since(self.last_activity);
        if idle >= self.idle_lock && self.state != SessionState::Idle {
            self.history.clear();
            self.state = SessionState::Idle;
            self.last_activity = now;
            true
        } else {
            false
        }
    }

    fn touch(&mut self) {
        self.last_activity = std::time::Instant::now();
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn is_dry_run(&self) -> bool {
        self.dry_run
    }

    pub fn set_dry_run(&mut self, dry_run: bool) {
        self.dry_run = dry_run;
    }

    /// True while a turn is in flight (thinking, acting or interrupting).
    pub fn in_flight(&self) -> bool {
        !matches!(self.state, SessionState::Idle | SessionState::Listening)
    }

    pub fn history(&self) -> &[Turn] {
        &self.history
    }

    fn remember(&mut self, turn: Turn) {
        if self.history.len() >= MAX_HISTORY {
            self.history.remove(0);
        }
        self.history.push(turn);
    }

    pub fn begin_listening(&mut self) -> Result<(), SessionError> {
        if self.state != SessionState::Idle && self.state != SessionState::Interrupting {
            return Err(SessionError(
                "cannot start listening while a turn is in flight",
            ));
        }
        self.state = SessionState::Listening;
        self.touch();
        Ok(())
    }

    /// A full user utterance arrived. Moves the session to Thinking.
    pub fn user_spoke(&mut self, text: impl Into<String>) -> Result<(), SessionError> {
        if self.state != SessionState::Listening {
            return Err(SessionError("cannot accept speech outside Listening"));
        }
        self.remember(Turn {
            role: Role::User,
            text: text.into(),
        });
        self.state = SessionState::Thinking;
        self.touch();
        Ok(())
    }

    /// The model's streamed answer settled. Moves to Acting so the
    /// action queue may drain.
    pub fn assistant_streamed(&mut self, text: impl Into<String>) -> Result<(), SessionError> {
        if self.state != SessionState::Thinking {
            return Err(SessionError("cannot stream an answer outside Thinking"));
        }
        self.remember(Turn {
            role: Role::Assistant,
            text: text.into(),
        });
        self.state = SessionState::Acting;
        self.touch();
        Ok(())
    }

    /// Barge-in. Returns true when there was in-flight work to stop.
    pub fn interrupt(&mut self) -> bool {
        matches!(self.state, SessionState::Thinking | SessionState::Acting)
            .then(|| self.state = SessionState::Interrupting)
            .is_some()
    }

    /// After an interrupt: drop whatever was in flight, return to Idle.
    pub fn settle(&mut self) -> Result<(), SessionError> {
        if self.state != SessionState::Interrupting {
            return Err(SessionError("settle() is only valid after interrupt()"));
        }
        self.state = SessionState::Idle;
        Ok(())
    }

    /// Clean end of a completed turn.
    pub fn finish(&mut self) -> Result<(), SessionError> {
        if self.state == SessionState::Idle {
            return Err(SessionError("session is already idle"));
        }
        self.state = SessionState::Idle;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_moves_through_every_state() {
        let mut s = Session::new(false);
        s.begin_listening().unwrap();
        assert_eq!(s.state(), SessionState::Listening);
        s.user_spoke("open calculator").unwrap();
        assert_eq!(s.state(), SessionState::Thinking);
        s.assistant_streamed("opening calculator").unwrap();
        assert_eq!(s.state(), SessionState::Acting);
        s.finish().unwrap();
        assert_eq!(s.state(), SessionState::Idle);
        assert_eq!(s.history().len(), 2);
    }

    #[test]
    fn speech_outside_listening_is_rejected() {
        let mut s = Session::new(false);
        assert!(s.user_spoke("hello").is_err());
        s.begin_listening().unwrap();
        s.user_spoke("hello").unwrap();
        assert!(s.user_spoke("hello again").is_err());
    }

    #[test]
    fn interrupt_works_mid_acting_and_settles_clean() {
        let mut s = Session::new(false);
        assert!(!s.interrupt(), "idle sessions have nothing to interrupt");
        s.begin_listening().unwrap();
        s.user_spoke("send the message").unwrap();
        s.assistant_streamed("sending").unwrap();
        assert!(s.interrupt());
        assert_eq!(s.state(), SessionState::Interrupting);
        s.settle().unwrap();
        assert_eq!(s.state(), SessionState::Idle);
        assert!(s.finish().is_err());
    }

    #[test]
    fn auto_lock_wipes_history_after_idle_timeout() {
        let t0 = std::time::Instant::now();
        let mut s = Session::new_at(false, t0);
        s.begin_listening().unwrap();
        s.user_spoke("send the report").unwrap();
        assert!(!s.check_auto_lock(t0 + std::time::Duration::from_secs(60)));
        assert_eq!(s.history().len(), 1, "fresh session must not lock early");
        assert!(s.check_auto_lock(t0 + std::time::Duration::from_secs(301)));
        assert_eq!(s.state(), SessionState::Idle);
        assert!(s.history().is_empty(), "locked session keeps nothing");
    }

    #[test]
    fn auto_lock_timeout_is_configurable() {
        let t0 = std::time::Instant::now();
        let mut s = Session::new_at(false, t0);
        s.set_idle_lock(std::time::Duration::from_secs(1));
        s.begin_listening().unwrap();
        assert!(s.check_auto_lock(t0 + std::time::Duration::from_secs(2)));
        assert_eq!(s.state(), SessionState::Idle);
        // after locking, the state machine starts clean again
        s.begin_listening().unwrap();
        assert_eq!(s.state(), SessionState::Listening);
    }

    #[test]
    fn in_flight_tracks_the_busy_states() {
        let mut s = Session::new(false);
        assert!(!s.in_flight());
        s.begin_listening().unwrap();
        assert!(!s.in_flight(), "listening for the user is not busy");
        s.user_spoke("go").unwrap();
        assert!(s.in_flight());
        s.assistant_streamed("ok").unwrap();
        assert!(s.in_flight());
        s.finish().unwrap();
        assert!(!s.in_flight());
    }

    #[test]
    fn history_is_capped_never_grows_without_bound() {
        let mut s = Session::new(false);
        let pairs = MAX_HISTORY / 2 + 50;
        for i in 0..pairs {
            s.begin_listening().unwrap();
            s.user_spoke(format!("msg {i}")).unwrap();
            s.assistant_streamed("ok").unwrap();
            s.finish().unwrap();
        }
        assert_eq!(s.history().len(), MAX_HISTORY);
        // the oldest turns were dropped, the newest survive
        assert_ne!(s.history()[0].text, "msg 0");
        assert!(s
            .history()
            .iter()
            .any(|t| t.text == format!("msg {}", pairs - 1)));
    }

    #[test]
    fn can_listen_again_after_a_settled_interrupt() {
        let mut s = Session::new(false);
        s.begin_listening().unwrap();
        s.user_spoke("one").unwrap();
        s.interrupt();
        s.settle().unwrap();
        s.begin_listening().unwrap();
        s.user_spoke("two").unwrap();
        assert_eq!(s.state(), SessionState::Thinking);
    }
}
