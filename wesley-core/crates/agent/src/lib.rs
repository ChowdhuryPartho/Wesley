//! Wesley action layer.
//!
//! One typed vocabulary of device actions shared by every capability,
//! held in a queue the model can append to and the user can cancel at
//! any moment. Dry-run is a property of the queue, not of each action.

use std::collections::{BTreeSet, VecDeque};

pub mod retry;

pub use retry::RetryPolicy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Tap { x: i32, y: i32 },
    LongPress { x: i32, y: i32 },
    Scroll { dy: i32 },
    Type { text: String },
    Key { name: String },
    OpenApp { package: String },
    Wait { ms: u64 },
}

impl Action {
    pub fn describe(&self) -> String {
        match self {
            Action::Tap { x, y } => format!("tap {x},{y}"),
            Action::LongPress { x, y } => format!("long-press {x},{y}"),
            Action::Key { name } => format!("key {name}"),
            Action::Scroll { dy } => format!("scroll {dy}"),
            Action::Type { text } => format!("type \"{text}\""),
            Action::OpenApp { package } => format!("open {package}"),
            Action::Wait { ms } => format!("wait {ms}ms"),
        }
    }
}

/// Execution priority. `Now` actions jump the line (a user's "stop" or
/// an urgent reply), `Later` actions wait for everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Now,
    Normal,
    Later,
}

/// Authorization level a queued action carries. The protocol layer
/// classifies; the queue enforces: a `Sensitive` or `HighImpact` action
/// is held until the user authorizes it, and dry-run never holds
/// because a preview cannot touch the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// Navigation and gesture: reversible by nature. Runs immediately.
    Reversible,
    /// Puts content into the device (typed text) or launches an app.
    /// Held until authorized.
    Sensitive,
    /// Financial or irreversible. Held until authorized; the protocol
    /// layer refuses to express one, so holding one here is defense in
    /// depth, not the front line.
    HighImpact,
}

impl Risk {
    pub fn needs_authorization(self) -> bool {
        !matches!(self, Risk::Reversible)
    }
}

/// How long one queued action may take before the executor must treat it
/// as stuck and drop it. A defensive default; Android may lower it.
pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;

/// Hard ceiling on pending actions. A runaway model loop cannot queue the
/// device into oblivion; the queue simply refuses past this point.
pub const DEFAULT_CAPACITY: usize = 256;

/// Returned when the queue is at capacity and an action is refused.
#[derive(Debug)]
pub struct QueueFull;

impl std::fmt::Display for QueueFull {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("action queue is full")
    }
}
impl std::error::Error for QueueFull {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedAction {
    pub id: u64,
    pub action: Action,
    pub dry_run: bool,
    pub timeout_ms: u64,
}

#[derive(Debug)]
pub struct ActionQueue {
    dry_run: bool,
    next_id: u64,
    /// One lane per priority, drained Now -> Normal -> Later.
    lanes: [VecDeque<QueuedAction>; 3],
    /// Actions awaiting user authorization, in arrival order. Never
    /// drained by take_next; release moves them to their lane.
    held: Vec<(QueuedAction, Priority)>,
    cancelled: BTreeSet<u64>,
    capacity: usize,
}

impl ActionQueue {
    pub fn new(dry_run: bool) -> Self {
        Self {
            dry_run,
            next_id: 0,
            lanes: [VecDeque::new(), VecDeque::new(), VecDeque::new()],
            held: Vec::new(),
            cancelled: BTreeSet::new(),
            capacity: DEFAULT_CAPACITY,
        }
    }

    pub fn set_dry_run(&mut self, dry_run: bool) {
        self.dry_run = dry_run;
    }

    pub fn is_dry_run(&self) -> bool {
        self.dry_run
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity;
    }

    pub fn push(&mut self, action: Action) -> u64 {
        self.push_with_priority(action, Priority::Normal)
    }

    pub fn push_with_priority(&mut self, action: Action, priority: Priority) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.lanes[priority as usize].push_back(QueuedAction {
            id,
            action,
            dry_run: self.dry_run,
            timeout_ms: DEFAULT_TIMEOUT_MS,
        });
        id
    }

    /// Push with the capacity ceiling enforced. Refuses rather than
    /// silently dropping when the queue is full.
    pub fn push_checked(&mut self, action: Action, priority: Priority) -> Result<u64, QueueFull> {
        if self.len() >= self.capacity {
            return Err(QueueFull);
        }
        Ok(self.push_with_priority(action, priority))
    }

    /// Queue an action at an explicit risk level. A `Sensitive` or
    /// `HighImpact` action on a live (non-dry-run) queue is held for
    /// authorization instead of entering its lane; in dry-run every
    /// action runs without authorization because nothing can touch the
    /// device. Unchecked variant; prefer [`Self::push_risk_checked`]
    /// when the capacity ceiling must hold.
    pub fn push_with_risk(&mut self, action: Action, priority: Priority, risk: Risk) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let qa = QueuedAction {
            id,
            action,
            dry_run: self.dry_run,
            timeout_ms: DEFAULT_TIMEOUT_MS,
        };
        if risk.needs_authorization() && !self.dry_run {
            self.held.push((qa, priority));
        } else {
            self.lanes[priority as usize].push_back(qa);
        }
        id
    }

    /// [`Self::push_with_risk`] with the capacity ceiling enforced.
    pub fn push_risk_checked(
        &mut self,
        action: Action,
        priority: Priority,
        risk: Risk,
    ) -> Result<u64, QueueFull> {
        if self.len() >= self.capacity {
            return Err(QueueFull);
        }
        Ok(self.push_with_risk(action, priority, risk))
    }

    /// Release one held action for execution. Returns false when the id
    /// is not held (never queued, already released, or cancelled). The
    /// action re-enters at the back of its priority lane: authorization
    /// should be quick, but a reversible action queued behind it does
    /// not wait for a person.
    pub fn authorize(&mut self, id: u64) -> bool {
        if let Some(pos) = self.held.iter().position(|(qa, _)| qa.id == id) {
            let (qa, priority) = self.held.remove(pos);
            self.lanes[priority as usize].push_back(qa);
            true
        } else {
            false
        }
    }

    /// Ids of actions awaiting authorization, in arrival order.
    pub fn held_ids(&self) -> Vec<u64> {
        self.held.iter().map(|(qa, _)| qa.id).collect()
    }

    /// How many actions are awaiting authorization.
    pub fn held_len(&self) -> usize {
        self.held.len()
    }

    /// One-line description of every held action, in arrival order.
    pub fn held_descriptions(&self) -> Vec<String> {
        self.held
            .iter()
            .map(|(qa, _)| qa.action.describe())
            .collect()
    }

    /// Pop the next live action, highest priority first, skipping
    /// anything cancelled earlier.
    pub fn take_next(&mut self) -> Option<QueuedAction> {
        for lane in &mut self.lanes {
            while let Some(qa) = lane.pop_front() {
                if self.cancelled.remove(&qa.id) {
                    continue;
                }
                return Some(qa);
            }
        }
        None
    }

    pub fn cancel(&mut self, id: u64) {
        self.held.retain(|(qa, _)| qa.id != id);
        self.cancelled.insert(id);
    }

    pub fn cancel_all(&mut self) {
        for lane in &mut self.lanes {
            self.cancelled.extend(lane.iter().map(|q| q.id));
            lane.clear();
        }
        for (qa, _) in self.held.drain(..) {
            self.cancelled.insert(qa.id);
        }
    }

    pub fn len(&self) -> usize {
        self.lanes.iter().map(|l| l.len()).sum::<usize>() + self.held.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_round_trip_and_describe() {
        let mut q = ActionQueue::new(false);
        let a = q.push(Action::Tap { x: 100, y: 200 });
        q.push(Action::Type {
            text: "hello".into(),
        });
        assert_eq!(q.len(), 2);
        let first = q.take_next().unwrap();
        assert_eq!(first.id, a);
        assert_eq!(first.action, Action::Tap { x: 100, y: 200 });
        assert_eq!(first.action.describe(), "tap 100,200");
        let second = q.take_next().unwrap();
        assert_eq!(second.action.describe(), "type \"hello\"");
        assert!(q.take_next().is_none());
    }

    #[test]
    fn cancelled_actions_are_skipped_never_executed() {
        let mut q = ActionQueue::new(false);
        let a = q.push(Action::Tap { x: 1, y: 2 });
        let b = q.push(Action::Scroll { dy: -300 });
        let c = q.push(Action::OpenApp {
            package: "com.android.calculator2".into(),
        });
        q.cancel(b);
        assert_eq!(q.take_next().unwrap().id, a);
        assert_eq!(q.take_next().unwrap().id, c);
        assert!(q.take_next().is_none());
        q.cancel_all();
        assert!(q.take_next().is_none());
    }

    #[test]
    fn dry_run_flag_rides_on_each_queued_action() {
        let mut q = ActionQueue::new(true);
        q.push(Action::Tap { x: 0, y: 0 });
        assert!(q.take_next().unwrap().dry_run);
        q.set_dry_run(false);
        q.push(Action::Wait { ms: 250 });
        assert!(!q.take_next().unwrap().dry_run);
    }

    #[test]
    fn priority_lanes_drain_in_order() {
        let mut q = ActionQueue::new(false);
        let later = q.push_with_priority(Action::Wait { ms: 1 }, Priority::Later);
        let normal = q.push(Action::Scroll { dy: 10 });
        let now = q.push_with_priority(Action::Tap { x: 5, y: 5 }, Priority::Now);
        // a normal action pushed after `now` still waits behind it
        let normal2 = q.push(Action::Wait { ms: 2 });
        assert_eq!(q.take_next().unwrap().id, now);
        assert_eq!(q.take_next().unwrap().id, normal);
        assert_eq!(q.take_next().unwrap().id, normal2);
        assert_eq!(q.take_next().unwrap().id, later);
    }

    #[test]
    fn capacity_refuses_instead_of_dropping() {
        let mut q = ActionQueue::new(false);
        q.set_capacity(2);
        q.push_checked(Action::Tap { x: 0, y: 0 }, Priority::Normal)
            .unwrap();
        q.push_checked(Action::Tap { x: 1, y: 1 }, Priority::Normal)
            .unwrap();
        assert!(q
            .push_checked(Action::Tap { x: 2, y: 2 }, Priority::Normal)
            .is_err());
        // draining frees room again
        q.take_next().unwrap();
        assert!(q
            .push_checked(Action::Tap { x: 3, y: 3 }, Priority::Normal)
            .is_ok());
        assert_eq!(q.capacity(), 2);
    }

    #[test]
    fn every_action_carries_a_timeout() {
        let mut q = ActionQueue::new(false);
        q.push(Action::Wait { ms: 5 });
        let qa = q.take_next().unwrap();
        assert_eq!(qa.timeout_ms, DEFAULT_TIMEOUT_MS);
        assert!(qa.timeout_ms > 0);
    }

    #[test]
    fn empty_queue_is_empty_and_len_counts_all_lanes() {
        let mut q = ActionQueue::new(false);
        assert!(q.is_empty());
        q.push_with_priority(Action::Wait { ms: 1 }, Priority::Later);
        q.push_with_priority(Action::Wait { ms: 1 }, Priority::Now);
        assert_eq!(q.len(), 2);
        assert!(!q.is_empty());
        q.cancel_all();
        assert_eq!(q.len(), 0);
    }
    #[test]
    fn sensitive_action_is_held_until_authorized() {
        let mut q = ActionQueue::new(false);
        let id = q.push_with_risk(
            Action::Type { text: "hi".into() },
            Priority::Normal,
            Risk::Sensitive,
        );
        assert!(q.take_next().is_none(), "held action must not execute");
        assert_eq!(q.len(), 1);
        assert_eq!(q.held_ids(), vec![id]);
        assert_eq!(q.held_descriptions(), vec!["type \"hi\"".to_string()]);
        assert!(q.authorize(id));
        let qa = q.take_next().unwrap();
        assert_eq!(qa.id, id);
        assert!(q.take_next().is_none());
    }

    #[test]
    fn dry_run_executes_sensitive_actions_without_authorization() {
        let mut q = ActionQueue::new(true);
        let id = q.push_with_risk(
            Action::OpenApp {
                package: "com.x".into(),
            },
            Priority::Normal,
            Risk::Sensitive,
        );
        assert!(q.held_len() == 0);
        let qa = q.take_next().unwrap();
        assert_eq!(qa.id, id);
        assert!(qa.dry_run);
    }

    #[test]
    fn high_impact_is_held_like_sensitive() {
        let mut q = ActionQueue::new(false);
        let id = q.push_with_risk(
            Action::Tap { x: 1, y: 1 },
            Priority::Normal,
            Risk::HighImpact,
        );
        assert_eq!(q.held_ids(), vec![id]);
        assert!(q.take_next().is_none());
        assert!(q.authorize(id));
        assert!(q.take_next().is_some());
    }

    #[test]
    fn cancelling_a_held_action_drops_it_without_release() {
        let mut q = ActionQueue::new(false);
        let id = q.push_with_risk(
            Action::Type { text: "pw".into() },
            Priority::Normal,
            Risk::Sensitive,
        );
        q.cancel(id);
        assert_eq!(q.held_len(), 0);
        assert_eq!(q.len(), 0);
        assert!(!q.authorize(id));
        assert!(q.take_next().is_none());
    }

    #[test]
    fn cancel_all_also_clears_held() {
        let mut q = ActionQueue::new(false);
        q.push_with_risk(
            Action::Type { text: "a".into() },
            Priority::Normal,
            Risk::Sensitive,
        );
        q.push(Action::Tap { x: 0, y: 0 });
        q.cancel_all();
        assert_eq!(q.len(), 0);
        assert!(q.take_next().is_none());
    }

    #[test]
    fn released_action_keeps_its_priority_lane() {
        let mut q = ActionQueue::new(false);
        let held = q.push_with_risk(
            Action::Type { text: "x".into() },
            Priority::Later,
            Risk::Sensitive,
        );
        let now = q.push_with_priority(Action::Tap { x: 5, y: 5 }, Priority::Now);
        assert!(q.authorize(held));
        assert_eq!(q.take_next().unwrap().id, now);
        assert_eq!(q.take_next().unwrap().id, held);
    }

    #[test]
    fn authorize_of_unknown_or_released_id_is_false() {
        let mut q = ActionQueue::new(false);
        let id = q.push_with_risk(
            Action::Tap { x: 0, y: 0 },
            Priority::Normal,
            Risk::Sensitive,
        );
        assert!(q.authorize(id));
        assert!(!q.authorize(id));
        assert!(!q.authorize(9999));
    }

    #[test]
    fn risk_checked_push_counts_held_toward_capacity() {
        let mut q = ActionQueue::new(false);
        q.set_capacity(1);
        assert!(q
            .push_risk_checked(
                Action::Tap { x: 0, y: 0 },
                Priority::Normal,
                Risk::Sensitive
            )
            .is_ok());
        assert!(q
            .push_risk_checked(
                Action::Tap { x: 1, y: 1 },
                Priority::Normal,
                Risk::Reversible
            )
            .is_err());
        let held = q.held_ids()[0];
        q.authorize(held);
        q.take_next().unwrap();
        assert!(q
            .push_risk_checked(
                Action::Tap { x: 2, y: 2 },
                Priority::Normal,
                Risk::Reversible
            )
            .is_ok());
    }
}
