//! In-process fake adapters and monotonic script runner. No I/O except in-memory SQLite.
use crate::{
    protocol::{Asr, Probe, Reply, Service, TtsStream, synthetic_wav},
    routing::{Mode, Route},
    session::{Command, Core, Effect, Event, Fault, Request, Ticket},
    store::Store,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use std::collections::VecDeque;
use uuid::Uuid;

pub struct Demo {
    core: Core,
    now: u64,
    jobs: Vec<(u64, Option<Ticket>, Event)>,
    faults: VecDeque<(Service, Route, Fault)>,
    pub trace: VecDeque<(Ticket, Service, Route)>,
    lan: [bool; 3],
    last_probe: Option<u64>,
    consumed: Option<Ticket>,
    store: Store,
    pub memory_count: usize,
    pub storage_error: bool,
}
impl Demo {
    pub fn new() -> Result<Self, crate::store::StoreError> {
        Ok(Self {
            core: Core::default(),
            now: 0,
            jobs: Vec::new(),
            faults: VecDeque::new(),
            trace: VecDeque::new(),
            lan: [true; 3],
            last_probe: None,
            consumed: None,
            store: Store::memory()?,
            memory_count: 0,
            storage_error: false,
        })
    }
    pub fn core(&self) -> &Core {
        &self.core
    }
    pub fn command(&mut self, now: u64, command: Command) {
        if self.core.revokes(&command) {
            if now > self.now {
                self.advance(now - 1);
            }
            self.now = self.now.max(now);
        } else {
            self.advance(now);
        }
        // Startup/policy changes invalidate the cache, and first use triggers the synthetic probe.
        if matches!(&command, Command::Policy(p) if *p != self.core.policy()) {
            self.last_probe = None;
        }
        let effects = self.core.command(self.now, command);
        self.effects(effects);
    }
    pub fn text(&mut self, now: u64, text: String) {
        self.command(
            now,
            Command::Text {
                id: Uuid::new_v4(),
                text,
            },
        );
    }
    pub fn speech(&mut self, now: u64) {
        self.advance(now);
        let effects = self.core.event(
            self.now,
            Event::Speech {
                id: Uuid::new_v4(),
                wav: synthetic_wav(),
            },
        );
        self.effects(effects);
    }
    pub fn inject(&mut self, service: Service, route: Route, fault: Fault) {
        if self.faults.len() == 64 {
            self.faults.pop_front();
        }
        self.faults.push_back((service, route, fault));
    }
    pub fn set_lan(&mut self, alive: bool) {
        self.lan = [alive; 3];
        self.last_probe = None;
    }
    pub fn next_wake(&self) -> Option<u64> {
        self.jobs
            .iter()
            .map(|job| job.0)
            .chain(self.core.due())
            .min()
    }
    pub fn advance(&mut self, now: u64) {
        let now = now.max(self.now);
        while let Some(due) = self.next_wake().filter(|due| *due <= now) {
            self.now = due;
            let timer = self.core.tick(due);
            self.effects(timer);
            if let Some(i) = self.jobs.iter().position(|job| job.0 == due) {
                let (_, _, event) = self.jobs.remove(i);
                if let Event::FirstPcm(ticket) = &event {
                    self.consumed = Some(*ticket);
                }
                if let Event::SentenceEnd(_) = &event {
                    self.consumed = None;
                }
                let out = self.core.event(due, event);
                self.effects(out);
            }
        }
        self.now = now;
        if self.core.policy().mode != Mode::Offline
            && self.last_probe.is_none_or(|at| now - at >= 5_000)
        {
            self.last_probe = Some(now);
            let pair = Some(Probe {
                boot: Uuid::from_u128(1),
                age_ms: 0,
                ready: self.lan,
            });
            let effects = self.core.event(
                now,
                Event::Probe {
                    pair,
                    observed: now,
                },
            );
            self.effects(effects);
        } else {
            let effects = self.core.tick(now);
            self.effects(effects);
        }
    }
    fn after(&mut self, delay: u64, ticket: Option<Ticket>, event: Event) {
        self.jobs
            .push((self.now.saturating_add(delay), ticket, event));
    }
    fn effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Infer {
                    ticket,
                    route,
                    request,
                } => self.infer(ticket, route, request),
                Effect::Home(epoch) => self.after(160, None, Event::Homed { epoch, ok: true }),
                Effect::Cancel(ticket) => self.jobs.retain(|job| job.1 != Some(ticket)),
                Effect::Flush { ticket, reconcile } => {
                    let first_consumed = self.consumed.take() == Some(ticket);
                    if reconcile {
                        self.after(
                            5,
                            None,
                            Event::Flushed {
                                ticket,
                                first_consumed,
                            },
                        );
                    }
                }
                Effect::Play(ticket) => {
                    self.after(40, Some(ticket), Event::FirstPcm(ticket));
                    self.after(470, Some(ticket), Event::SentenceEnd(ticket));
                }
                Effect::PresentText(ticket) => {
                    self.after(24, Some(ticket), Event::Displayed(ticket))
                }
                Effect::Remember(row) => match self.store.remember(&row, self.now) {
                    Ok(true) => self.memory_count += 1,
                    Ok(false) => {}
                    Err(_) => self.storage_error = true,
                },
                Effect::Undo => match self.store.undo() {
                    Ok(true) => self.memory_count = self.memory_count.saturating_sub(1),
                    Ok(false) => {}
                    Err(_) => self.storage_error = true,
                },
            }
        }
    }
    fn infer(&mut self, ticket: Ticket, route: Route, request: Request) {
        let service = request.service();
        if self.trace.len() == 64 {
            self.trace.pop_front();
        }
        self.trace.push_back((ticket, service, route));
        let fault = self
            .faults
            .iter()
            .position(|(s, r, _)| *s == service && *r == route)
            .and_then(|i| self.faults.remove(i))
            .map(|(_, _, f)| f);
        if fault == Some(Fault::Timeout) {
            return;
        } // fake clock, no sleeps
        if let Some(f) = fault
            && !matches!(
                (service, f),
                (Service::Llm, Fault::Json) | (Service::Tts, Fault::Pcm | Fault::BrokenStream)
            )
        {
            self.after(45, Some(ticket), Event::Failed(ticket, f));
            return;
        }
        let result = match request {
            Request::Asr(wav) => match (
                crate::protocol::validate_wav(&wav),
                Asr::parse(r#"{"text":"合成插话","language":"zh","emotion":null}"#),
            ) {
                (Ok(_), Ok(value)) => Event::Asr(ticket, value),
                _ => Event::Failed(ticket, Fault::Pcm),
            },
            Request::Llm(text) => {
                let reply = if text.is_ascii() {
                    "This is a simulated reply. No model was called."
                } else {
                    "这是模拟回复。没有调用模型或音频设备。"
                };
                let raw = if fault.is_some() {
                    "{\"reply\":\"incomplete\"}".to_owned()
                } else {
                    json!({
                    "asr_fix":null,"emotion":"happy","intensity":0.4,"mood_delta":{"valence":0.1,"arousal":0.05},"action_hint":"nod","reply":reply
                }).to_string()
                };
                Reply::parse(&raw, true).map_or(Event::Failed(ticket, Fault::Json), |value| {
                    Event::Reply(ticket, value)
                })
            }
            Request::Tts { segment, .. } => {
                if fake_stream(segment as u32, fault).is_ok() {
                    Event::AudioReady(ticket)
                } else {
                    Event::Failed(ticket, fault.unwrap_or(Fault::Pcm))
                }
            }
        };
        self.after(110, Some(ticket), result);
    }
}

fn fake_stream(segment: u32, fault: Option<Fault>) -> Result<usize, crate::protocol::WireError> {
    let pcm = synthetic_wav();
    let id = Uuid::new_v4();
    let start = json!({"type":"start","request_id":id,"segment_id":segment,"format":"pcm_s16le","sample_rate_hz":16000,"channels":1});
    let pcm64 = if fault == Some(Fault::Pcm) {
        "!bad base64".to_owned()
    } else {
        STANDARD.encode(&pcm[44..])
    };
    let frame = json!({"type":"pcm","request_id":id,"segment_id":segment,"seq":0,"pcm_b64":pcm64});
    let end = json!({"type":"done","request_id":id,"segment_id":segment,"total_samples":320});
    let mut stream = TtsStream::new(id, segment);
    // Deliberately split a line across transport chunks.
    let lines = format!("{start}\n{frame}\n");
    for chunk in lines.as_bytes().chunks(79) {
        stream.push(chunk)?;
    }
    if fault != Some(Fault::BrokenStream) {
        stream.push(format!("{end}\n").as_bytes())?;
    }
    stream.finish()
}
