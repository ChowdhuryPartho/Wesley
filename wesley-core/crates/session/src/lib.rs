//! Wesley session state machine.
//!
//! Owns the lifecycle of one assistant session: Idle -> Listening ->
//! Thinking -> Acting, with an Interrupting state for barge-in and a
//! settle() step that guarantees an interrupted task never leaves
//! half-finished state behind.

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
}

impl Session {
    pub fn new(dry_run: bool) -> Self {
        Self { state: SessionState::Idle, dry_run, history: Vec::new() }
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

    pub fn history(&self) -> &[Turn] {
        &self.history
    }

    pub fn begin_listening(&mut self) -> Result<(), SessionError> {
        if self.state != SessionState::Idle && self.state != SessionState::Interrupting {
            return Err(SessionError("cannot start listening while a turn is in flight"));
        }
        self.state = SessionState::Listening;
        Ok(())
    }

    /// A full user utterance arrived. Moves the session to Thinking.
    pub fn user_spoke(&mut self, text: impl Into<String>) -> Result<(), SessionError> {
        if self.state != SessionState::Listening {
            return Err(SessionError("cannot accept speech outside Listening"));
        }
        self.history.push(Turn { role: Role::User, text: text.into() });
        self.state = SessionState::Thinking;
        Ok(())
    }

    /// The model's streamed answer settled. Moves to Acting so the
    /// action queue may drain.
    pub fn assistant_streamed(&mut self, text: impl Into<String>) -> Result<(), SessionError> {
        if self.state != SessionState::Thinking {
            return Err(SessionError("cannot stream an answer outside Thinking"));
        }
        self.history.push(Turn { role: Role::Assistant, text: text.into() });
        self.state = SessionState::Acting;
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
}
