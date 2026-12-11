//! Deterministic session reducer. Commands and observations in; data-only effects out.
mod turn;
use crate::{
    motion::{self, Affect, Gate, Owner, Pose},
    protocol::{Asr, Hint, Probe, Reply, Service},
    routing::{Mode, Policy, Route, Router},
};
use std::collections::VecDeque;
use turn::{Step, Turn};
use uuid::Uuid;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    Immediate,
    Sentence,
    #[default]
    Turn,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Capacity,
    Queue,
    Disconnected,
    Transient,
    Timeout,
    Auth,
    Json,
    Pcm,
    Cancelled,
    BrokenStream,
    NoRoute,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Off,
    Homing,
    Listening,
    Thinking,
    Speaking,
    Clearing,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Complete,
    Partial,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ticket {
    pub turn: Uuid,
    pub generation: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remembered {
    pub turn: Uuid,
    pub user: String,
    pub user_fix: Option<String>,
    pub heard: String,
    pub outcome: Outcome,
    pub route: Route,
}

pub enum Command {
    Connect,
    Stop,
    DeviceLost,
    Mute(bool),
    Boundary(Boundary),
    Policy(Policy),
    TextOnly(bool),
    Text { id: Uuid, text: String },
    Undo,
}
pub enum Event {
    Probe {
        observed: u64,
        pair: Option<Probe>,
    },
    Homed {
        epoch: u64,
        ok: bool,
    },
    /// Already confirmed by the local filter/allowlist. Phase 1 only supplies a generated WAV.
    Speech {
        id: Uuid,
        wav: Vec<u8>,
    },
    Asr(Ticket, Asr),
    Reply(Ticket, Reply),
    AudioReady(Ticket),
    FirstPcm(Ticket),
    SentenceEnd(Ticket),
    Displayed(Ticket),
    Failed(Ticket, Fault),
    Flushed {
        ticket: Ticket,
        first_consumed: bool,
    },
}
#[derive(Debug)]
pub enum Request {
    Asr(Vec<u8>),
    Llm(String),
    Tts { text: String, segment: usize },
}
impl Request {
    pub fn service(&self) -> Service {
        match self {
            Self::Asr(_) => Service::Asr,
            Self::Llm(_) => Service::Llm,
            Self::Tts { .. } => Service::Tts,
        }
    }
}
#[derive(Debug)]
pub enum Effect {
    Infer {
        ticket: Ticket,
        route: Route,
        request: Request,
    },
    Home(u64),
    Cancel(Ticket),
    Flush {
        ticket: Ticket,
        reconcile: bool,
    },
    Play(Ticket),
    PresentText(Ticket),
    Remember(Remembered),
    Undo,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Stopped,
    Disconnected,
    CannotHome,
    EmptyInput,
    Busy,
    Duplicate,
    NotConnected,
    NoSpeech,
    Interrupted,
    FallBack(Service),
    Failed(Fault),
}

pub struct Core {
    now: u64,
    epoch: u64,
    gate: Gate,
    start_after_home: bool,
    router: Router,
    policy: Policy,
    turn: Option<Turn>,
    pending: VecDeque<(u64, Uuid, Vec<u8>)>,
    recent_turns: VecDeque<Uuid>,
    affect: Affect,
    gesture: Option<(Hint, f64, u64)>,
    pub muted: bool,
    pub text_only: bool,
    pub boundary: Boundary,
    pub caption: String,
    pub transcript: String,
    pub notice: Option<Notice>,
}
impl Default for Core {
    fn default() -> Self {
        Self {
            now: 0,
            epoch: 0,
            gate: Gate::Missing,
            start_after_home: false,
            router: Router::default(),
            policy: Policy::default(),
            turn: None,
            pending: VecDeque::new(),
            recent_turns: VecDeque::new(),
            affect: Affect::default(),
            gesture: None,
            muted: false,
            text_only: false,
            boundary: Boundary::Turn,
            caption: String::new(),
            transcript: String::new(),
            notice: None,
        }
    }
}
impl Core {
    pub fn phase(&self) -> Phase {
        match self.gate {
            Gate::Homing => Phase::Homing,
            Gate::Interaction => match self.turn.as_ref().map(|t| t.step) {
                Some(Step::Play) => Phase::Speaking,
                Some(Step::Drain(_)) => Phase::Clearing,
                Some(_) => Phase::Thinking,
                None => Phase::Listening,
            },
            _ => Phase::Off,
        }
    }
    pub fn affect(&self) -> Affect {
        self.affect
    }
    pub fn pose(&self, previous: Pose, dt_ms: u64) -> Option<Pose> {
        let owner = motion::owner(self.gate, &[Owner::Dialogue]);
        let pose = self
            .gesture
            .map_or_else(Pose::default, |(hint, amp, start)| {
                motion::gesture(hint, amp, self.now - start)
            });
        motion::project(previous, pose, owner, dt_ms)
    }
    pub fn policy(&self) -> Policy {
        self.policy
    }
    pub fn route(&self) -> Option<Route> {
        self.turn.as_ref().and_then(|t| t.route)
    }
    pub fn due(&self) -> Option<u64> {
        self.turn.as_ref().map(|t| {
            if t.committed {
                t.due
            } else {
                t.due.min(t.first_due)
            }
        })
    }
    fn update_clock(&mut self, now: u64) {
        self.now = self.now.max(now);
        self.affect.tick(self.now, self.turn.is_some());
    }
    pub fn tick(&mut self, now: u64) -> Vec<Effect> {
        self.update_clock(now);
        let mut out = Vec::new();
        if self.due().is_some_and(|due| self.now >= due) {
            let mut t = self.turn.take().expect("due turn");
            if self.now >= t.first_due && !t.committed || matches!(t.step, Step::Drain(_)) {
                self.cancel(t, &mut out);
                self.notice = Some(Notice::Failed(Fault::Timeout));
                self.next_speech(&mut out);
            } else {
                self.failure(&mut t, Fault::Timeout, &mut out);
                self.keep(t, &mut out);
            }
        }
        out
    }
    pub(crate) fn revokes(&self, command: &Command) -> bool {
        matches!(command, Command::Stop | Command::DeviceLost)
            || matches!(command, Command::Policy(policy) if *policy != self.policy)
    }
    pub fn command(&mut self, now: u64, command: Command) -> Vec<Effect> {
        let mut out = if self.revokes(&command) {
            // A stop or narrower policy wins over a timer that would start a new attempt.
            self.update_clock(now);
            Vec::new()
        } else {
            self.tick(now)
        };
        match command {
            Command::Connect if !matches!(self.gate, Gate::Interaction | Gate::Homing) => {
                self.notice = None;
                self.home(true, &mut out);
            }
            Command::Connect => {}
            Command::Stop | Command::DeviceLost => {
                self.clear(&mut out);
                if matches!(command, Command::DeviceLost) {
                    self.gate = Gate::Missing;
                    self.notice = Some(Notice::Disconnected);
                } else {
                    self.notice = Some(Notice::Stopped);
                    if self.gate != Gate::Missing {
                        self.home(false, &mut out);
                    }
                }
            }
            Command::Mute(muted) => self.muted = muted,
            Command::Boundary(boundary) => self.boundary = boundary,
            Command::Policy(policy) if policy != self.policy => {
                self.clear(&mut out); // privacy changes revoke the active generation before changing routes
                self.router.reconfigure();
                self.policy = policy;
            }
            Command::Policy(_) => {}
            Command::TextOnly(text_only) => self.text_only = text_only,
            Command::Text { id, text } => {
                let text = text.trim();
                if self.gate != Gate::Interaction {
                    self.notice = Some(Notice::NotConnected);
                } else if self.turn.is_some() {
                    self.notice = Some(Notice::Busy);
                } else if text.is_empty()
                    || text.chars().count() > 600
                    || text.chars().any(char::is_control)
                {
                    self.notice = Some(Notice::EmptyInput);
                } else if self.recent_turns.contains(&id) {
                    self.notice = Some(Notice::Duplicate);
                } else {
                    self.begin(id, text.to_owned(), None, &mut out);
                }
            }
            Command::Undo if self.turn.is_none() => {
                self.caption.clear();
                out.push(Effect::Undo);
            }
            Command::Undo => self.notice = Some(Notice::Busy),
        }
        out
    }
    pub fn event(&mut self, now: u64, event: Event) -> Vec<Effect> {
        let mut out = self.tick(now);
        match event {
            Event::Probe { observed, pair } if self.policy.mode != Mode::Offline => {
                self.router.observe(self.now, observed, pair)
            }
            Event::Probe { .. } => {}
            Event::Homed { epoch, ok } if self.epoch == epoch && self.gate == Gate::Homing => {
                self.gate = if !ok {
                    Gate::Halted
                } else if self.start_after_home {
                    Gate::Interaction
                } else {
                    Gate::Parked
                };
                if !ok {
                    self.notice = Some(Notice::CannotHome);
                }
            }
            Event::Homed { .. } => {}
            Event::Speech { id, wav } => self.speech(id, wav, &mut out),
            event => {
                if let Some(mut turn) = self.turn.take() {
                    self.turn_event(&mut turn, event, &mut out);
                    self.keep(turn, &mut out);
                }
            }
        }
        out
    }
    fn bump(&mut self) -> u64 {
        self.epoch = self.epoch.checked_add(1).expect("generation exhausted");
        self.epoch
    }
    fn home(&mut self, start: bool, out: &mut Vec<Effect>) {
        self.gate = Gate::Homing;
        self.start_after_home = start;
        out.push(Effect::Home(self.bump()));
    }
    fn clear(&mut self, out: &mut Vec<Effect>) {
        self.pending.clear();
        self.transcript.clear();
        self.caption.clear();
        self.gesture = None;
        if let Some(t) = self.turn.take() {
            self.cancel(t, out);
        }
    }
}
