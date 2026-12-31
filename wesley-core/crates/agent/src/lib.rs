//! Wesley action layer.
//!
//! One typed vocabulary of device actions shared by every capability,
//! held in a queue the model can append to and the user can cancel at
//! any moment. Dry-run is a property of the queue, not of each action.

use std::collections::{BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Tap { x: i32, y: i32 },
    Scroll { dy: i32 },
    Type { text: String },
    OpenApp { package: String },
    Wait { ms: u64 },
}

impl Action {
    pub fn describe(&self) -> String {
        match self {
            Action::Tap { x, y } => format!("tap {x},{y}"),
            Action::Scroll { dy } => format!("scroll {dy}"),
            Action::Type { text } => format!("type \"{}\"", text),
            Action::OpenApp { package } => format!("open {package}"),
            Action::Wait { ms } => format!("wait {ms}ms"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedAction {
    pub id: u64,
    pub action: Action,
    pub dry_run: bool,
}

#[derive(Debug, Default)]
pub struct ActionQueue {
    dry_run: bool,
    next_id: u64,
    pending: VecDeque<QueuedAction>,
    cancelled: BTreeSet<u64>,
}

impl ActionQueue {
    pub fn new(dry_run: bool) -> Self {
        Self { dry_run, ..Self::default() }
    }

    pub fn set_dry_run(&mut self, dry_run: bool) {
        self.dry_run = dry_run;
    }

    pub fn is_dry_run(&self) -> bool {
        self.dry_run
    }

    pub fn push(&mut self, action: Action) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.pending.push_back(QueuedAction { id, action, dry_run: self.dry_run });
        id
    }

    /// Pop the next live action, skipping anything cancelled earlier.
    pub fn next(&mut self) -> Option<QueuedAction> {
        while let Some(qa) = self.pending.pop_front() {
            if self.cancelled.remove(&qa.id) {
                continue;
            }
            return Some(qa);
        }
        None
    }

    pub fn cancel(&mut self, id: u64) {
        self.cancelled.insert(id);
    }

    pub fn cancel_all(&mut self) {
        self.cancelled.extend(self.pending.iter().map(|q| q.id));
        self.pending.clear();
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_round_trip_and_describe() {
        let mut q = ActionQueue::new(false);
        let a = q.push(Action::Tap { x: 100, y: 200 });
        q.push(Action::Type { text: "hello".into() });
        assert_eq!(q.len(), 2);
        let first = q.next().unwrap();
        assert_eq!(first.id, a);
        assert_eq!(first.action, Action::Tap { x: 100, y: 200 });
        assert_eq!(first.action.describe(), "tap 100,200");
        let second = q.next().unwrap();
        assert_eq!(second.action.describe(), "type \"hello\"");
        assert!(q.next().is_none());
    }

    #[test]
    fn cancelled_actions_are_skipped_never_executed() {
        let mut q = ActionQueue::new(false);
        let a = q.push(Action::Tap { x: 1, y: 2 });
        let b = q.push(Action::Scroll { dy: -300 });
        let c = q.push(Action::OpenApp { package: "com.android.calculator2".into() });
        q.cancel(b);
        assert_eq!(q.next().unwrap().id, a);
        assert_eq!(q.next().unwrap().id, c);
        assert!(q.next().is_none());
        q.cancel_all();
        assert!(q.next().is_none());
    }

    #[test]
    fn dry_run_flag_rides_on_each_queued_action() {
        let mut q = ActionQueue::new(true);
        q.push(Action::Tap { x: 0, y: 0 });
        assert!(q.next().unwrap().dry_run);
        q.set_dry_run(false);
        q.push(Action::Wait { ms: 250 });
        assert!(!q.next().unwrap().dry_run);
    }
}
