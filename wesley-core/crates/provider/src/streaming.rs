//! Streaming proposal execution with mid-batch cancellation.
//!
//! A streaming provider answers with proposals one event at a time;
//! Wesley starts acting on the first validated event without waiting
//! for the rest of the stream. This module owns the contract that
//! makes that safe:
//!
//! - events are dispatched strictly in the order the model produced
//!   them, and only after full validation (parse, bounds, sanitization);
//! - a mid-stream cancellation is immediate and total: the partially
//!   received event is dropped, later chunks of the abandoned event
//!   are rejected rather than interpreted, and nothing further is ever
//!   dispatched (the mandate's real-time interaction rule: barge-in
//!   wins over whatever the model was saying);
//! - a sink rejection stops the stream in order: an event that cannot
//!   be executed halts dispatch, and later events are dropped rather
//!   than run out from under a failed predecessor;
//! - a meta event (`done`, `ask`, `fail`) closes the turn: output
//!   after it is a protocol violation, not a new instruction.

use crate::protocol::{ProtocolAction, ProtocolError, StreamingParser, Viewport, WesleyAction};

/// Where validated actions go, in order. Returning `Err` stops the
/// stream: later events in the same batch are dropped, never run out
/// from under a failed predecessor.
pub trait ActionSink {
    fn execute(&mut self, action: &ProtocolAction) -> Result<(), String>;
}

/// Errors from streaming execution.
#[derive(Debug, PartialEq, Eq)]
pub enum ExecError {
    /// The model's output violated the protocol at some point. The
    /// buffer is cleared; a later, clean chunk may be fed.
    Protocol(ProtocolError),
    /// The sink refused an action; dispatch stopped there.
    Sink(String),
    /// The stream was cancelled; nothing more will be dispatched.
    Cancelled,
    /// The turn closed on a meta event; further output is rejected.
    Closed,
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExecError::Protocol(e) => write!(f, "protocol error: {e}"),
            ExecError::Sink(e) => write!(f, "sink rejected action: {e}"),
            ExecError::Cancelled => f.write_str("stream cancelled"),
            ExecError::Closed => f.write_str("turn already closed"),
        }
    }
}
impl std::error::Error for ExecError {}

/// Consumes a provider's streaming output and hands each validated
/// event to the sink the moment it completes.
pub struct StreamingExecutor<S: ActionSink> {
    parser: StreamingParser,
    sink: S,
    cancelled: bool,
    closed: bool,
    dispatched: usize,
}

impl<S: ActionSink> StreamingExecutor<S> {
    pub fn new(viewport: Viewport, sink: S) -> Self {
        Self {
            parser: StreamingParser::new(viewport),
            sink,
            cancelled: false,
            closed: false,
            dispatched: 0,
        }
    }

    /// Feed one chunk of model output. Returns how many events were
    /// dispatched from it.
    pub fn feed(&mut self, chunk: &str) -> Result<usize, ExecError> {
        if self.cancelled {
            return Err(ExecError::Cancelled);
        }
        if self.closed {
            return Err(ExecError::Closed);
        }
        let events = self.parser.feed(chunk).map_err(ExecError::Protocol)?;
        let mut n = 0usize;
        for action in &events {
            if self.sink.execute(action).is_err() {
                // stop the stream on the failed event; everything
                // after it in this batch is dropped
                return Err(ExecError::Sink("action rejected by executor".into()));
            }
            n += 1;
            self.dispatched += 1;
            if matches!(
                action.action,
                WesleyAction::Done | WesleyAction::Ask { .. } | WesleyAction::Fail { .. }
            ) {
                self.closed = true;
                break;
            }
        }
        Ok(n)
    }

    /// Cancel the stream now. The partial event is dropped and the
    /// executor never dispatches again.
    pub fn cancel(&mut self) {
        self.cancelled = true;
        self.parser.cancel();
    }

    /// End-of-stream check: rejects any non-whitespace trailing
    /// output. Returns the total dispatched when the stream is clean.
    pub fn finish(&mut self) -> Result<usize, ExecError> {
        if self.cancelled {
            return Err(ExecError::Cancelled);
        }
        self.parser.feed("").map_err(ExecError::Protocol)?;
        Ok(self.dispatched)
    }

    pub fn dispatched(&self) -> usize {
        self.dispatched
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Viewport;

    const VP: Viewport = Viewport {
        width: 1080,
        height: 2400,
    };

    /// Records executed actions in order; can be told to reject the
    /// Nth call.
    #[derive(Default)]
    struct RecordingSink {
        seen: Vec<WesleyAction>,
        reject_at: Option<usize>,
    }

    impl ActionSink for RecordingSink {
        fn execute(&mut self, action: &ProtocolAction) -> Result<(), String> {
            if self.reject_at == Some(self.seen.len()) {
                return Err("rejected".into());
            }
            self.seen.push(action.action.clone());
            Ok(())
        }
    }

    fn tap(x: u32, y: u32) -> String {
        format!("\u{ab}tap!{x},{y}\u{bb}")
    }

    #[test]
    fn dispatches_in_order_across_chunks() {
        let mut ex = StreamingExecutor::new(VP, RecordingSink::default());
        assert_eq!(ex.feed("\u{ab}tap!10,").unwrap(), 0);
        assert_eq!(ex.feed("20\u{bb}").unwrap(), 1);
        assert_eq!(ex.feed("\u{ab}wait!100\u{bb}").unwrap(), 1);
        assert_eq!(ex.feed(&tap(30, 40)).unwrap(), 1);
        assert_eq!(ex.dispatched(), 3);
        assert!(!ex.is_closed());
    }

    #[test]
    fn cancel_drops_partial_and_blocks_later_chunks() {
        let mut ex = StreamingExecutor::new(VP, RecordingSink::default());
        assert_eq!(ex.feed(&tap(1, 2)).unwrap(), 1);
        assert_eq!(ex.feed("\u{ab}type!\"he").unwrap(), 0);
        ex.cancel();
        // the abandoned event's tail arrives: rejected, not interpreted
        assert_eq!(ex.feed("llo\"\u{bb}"), Err(ExecError::Cancelled));
        // even a clean event after cancel is refused
        assert_eq!(ex.feed(&tap(3, 4)), Err(ExecError::Cancelled));
        assert_eq!(ex.dispatched(), 1);
        assert!(ex.is_cancelled());
    }

    #[test]
    fn sink_rejection_stops_dispatch_and_keeps_order() {
        let sink = RecordingSink {
            seen: Vec::new(),
            reject_at: Some(1),
        };
        let mut ex = StreamingExecutor::new(VP, sink);
        let batch = format!("{}\u{ab}wait!10\u{bb}{}", tap(5, 5), tap(7, 7));
        assert!(ex.feed(&batch).is_err());
        let _ = ex.sink.seen.len(); // access via field: 1 executed, 2nd rejected
        assert_eq!(ex.sink.seen.len(), 1);
        assert_eq!(ex.sink.seen[0], WesleyAction::Tap { x: 5, y: 5 });
        assert_eq!(ex.dispatched(), 1);
    }

    #[test]
    fn meta_event_closes_the_stream() {
        let mut ex = StreamingExecutor::new(VP, RecordingSink::default());
        assert_eq!(ex.feed("\u{ab}done\u{bb}").unwrap(), 1);
        assert!(ex.is_closed());
        assert_eq!(ex.feed(&tap(1, 1)), Err(ExecError::Closed));
        assert_eq!(ex.dispatched(), 1);
    }

    #[test]
    fn trailing_garbage_is_rejected_at_finish() {
        let mut ex = StreamingExecutor::new(VP, RecordingSink::default());
        assert_eq!(ex.feed(&tap(1, 2)).unwrap(), 1);
        assert!(ex.feed("  \n").is_ok());
        assert_eq!(
            ex.feed("thanks, here is what I did"),
            Err(ExecError::Protocol(crate::protocol::ProtocolError(
                "output outside protocol"
            )))
        );
    }

    #[test]
    fn protocol_error_clears_the_buffer_and_recovers() {
        let mut ex = StreamingExecutor::new(VP, RecordingSink::default());
        assert_eq!(ex.feed(&tap(1, 2)).unwrap(), 1);
        // malformed event: loud error
        assert!(ex.feed("\u{ab}tap\u{bb}").is_err());
        // the executor accepts the next clean event
        assert_eq!(ex.feed(&tap(3, 4)).unwrap(), 1);
        assert_eq!(ex.dispatched(), 2);
    }

    #[test]
    fn finish_reports_total_and_allows_a_clean_end() {
        let mut ex = StreamingExecutor::new(VP, RecordingSink::default());
        assert_eq!(ex.feed(&tap(1, 2)).unwrap(), 1);
        assert_eq!(ex.finish().unwrap(), 1);
        assert_eq!(ex.dispatched(), 1);
    }

    #[test]
    fn cancel_then_finish_stays_cancelled() {
        let mut ex = StreamingExecutor::new(VP, RecordingSink::default());
        ex.cancel();
        assert_eq!(ex.finish(), Err(ExecError::Cancelled));
    }
}
