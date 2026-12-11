use super::*;
use crate::protocol::validate_wav;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Infer,
    Play,
    Display,
    Drain(Fault),
    End,
}

pub(super) struct Turn {
    ticket: Ticket,
    ready: [bool; 3],
    wav: Option<Vec<u8>>,
    user: String,
    from_speech: bool,
    reply: Option<Reply>,
    sentences: Vec<String>,
    segment: usize,
    segment_started: bool,
    heard: String,
    llm_route: Option<Route>,
    service: Service,
    pub(super) route: Option<Route>,
    alternate: Option<Route>,
    retried: bool,
    text_only: bool,
    pub(super) step: Step,
    pub(super) due: u64,
    pub(super) first_due: u64,
    pub(super) committed: bool,
}

impl Core {
    pub(super) fn begin(
        &mut self,
        id: Uuid,
        user: String,
        wav: Option<Vec<u8>>,
        out: &mut Vec<Effect>,
    ) {
        if self.recent_turns.len() == 256 {
            self.recent_turns.pop_front();
        }
        self.recent_turns.push_back(id);
        let service = if wav.is_some() {
            Service::Asr
        } else {
            Service::Llm
        };
        let ready = self.router.admitted(self.now);
        self.caption.clear();
        self.transcript.clone_from(&user);
        self.gesture = None;
        self.notice = None;
        self.affect.speech(self.now);
        let mut turn = Turn {
            ticket: Ticket {
                turn: id,
                generation: 0,
            },
            ready,
            from_speech: wav.is_some(),
            wav,
            user,
            reply: None,
            sentences: Vec::new(),
            segment: 0,
            segment_started: false,
            heard: String::new(),
            llm_route: None,
            service,
            route: None,
            alternate: None,
            retried: false,
            text_only: self.text_only,
            step: Step::Infer,
            due: self.now,
            first_due: self.now.saturating_add(12_000),
            committed: false,
        };
        self.start_stage(&mut turn, service, out);
        self.keep(turn, out);
    }
    pub(super) fn speech(&mut self, id: Uuid, wav: Vec<u8>, out: &mut Vec<Effect>) {
        if self.gate != Gate::Interaction || validate_wav(&wav).is_err() {
            return;
        }
        if self.recent_turns.contains(&id) || self.pending.iter().any(|p| p.1 == id) {
            return;
        }
        if self.turn.is_some() && self.boundary != Boundary::Immediate {
            if self.pending.len() == 3 {
                self.pending.pop_front();
            }
            self.pending.push_back((self.now, id, wav));
        } else {
            self.clear(out);
            self.begin(id, String::new(), Some(wav), out);
        }
    }
    pub(super) fn next_speech(&mut self, out: &mut Vec<Effect>) {
        while let Some((arrived, id, wav)) = self.pending.pop_front() {
            if self.now - arrived <= 8_000 {
                self.begin(id, String::new(), Some(wav), out);
                break;
            }
        }
    }
    fn start_stage(&mut self, t: &mut Turn, service: Service, out: &mut Vec<Effect>) {
        if t.committed && service == Service::Tts {
            // Already audible: the remaining sentences belong to the same route.
            self.infer(t, t.route, out);
            return;
        }
        t.service = service;
        t.retried = false;
        let [best, backup] = self.policy.routes(
            service,
            t.ready[service.index()] && self.router.lan(self.now, service),
        );
        t.alternate = backup;
        self.infer(t, best, out);
    }
    fn infer(&mut self, t: &mut Turn, route: Option<Route>, out: &mut Vec<Effect>) {
        t.ticket.generation = self.bump();
        t.route = route;
        let Some(route) = route else {
            self.fail_terminal(t, Fault::NoRoute, out);
            return;
        };
        t.step = Step::Infer;
        let (request, budget) = match t.service {
            Service::Asr => (
                Request::Asr(t.wav.clone().expect("verified WAV")),
                if route == Route::Lan { 2_000 } else { 2_500 },
            ),
            Service::Llm => (
                Request::Llm(t.user.clone()),
                if route == Route::Lan { 3_000 } else { 6_000 },
            ),
            Service::Tts => (
                Request::Tts {
                    text: t.sentences[t.segment].trim().to_owned(),
                    segment: t.segment,
                },
                12_000,
            ),
        };
        t.due = self.now.saturating_add(budget);
        out.push(Effect::Infer {
            ticket: t.ticket,
            route,
            request,
        });
    }
    pub(super) fn turn_event(&mut self, t: &mut Turn, event: Event, out: &mut Vec<Effect>) {
        match event {
            Event::Asr(key, value) if t.current(key, Step::Infer) && t.service == Service::Asr => {
                t.wav = None;
                t.user = value.text.trim().to_owned();
                if t.user.is_empty() {
                    t.step = Step::End;
                    self.notice = Some(Notice::NoSpeech);
                } else {
                    self.transcript.clone_from(&t.user);
                    self.start_stage(t, Service::Llm, out);
                }
            }
            Event::Reply(key, reply)
                if t.current(key, Step::Infer) && t.service == Service::Llm =>
            {
                t.llm_route = t.route;
                t.sentences = reply
                    .text()
                    .split_inclusive(['。', '！', '？', '.', '!', '?'])
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .collect();
                t.reply = Some(reply);
                if t.text_only {
                    t.step = Step::Display;
                    t.ticket.generation = self.bump();
                    t.due = t.first_due;
                    self.caption = t.reply.as_ref().expect("full reply").text().to_owned();
                    out.push(Effect::PresentText(t.ticket));
                } else {
                    self.start_stage(t, Service::Tts, out);
                }
            }
            Event::AudioReady(key) if t.current(key, Step::Infer) && t.service == Service::Tts => {
                t.step = Step::Play;
                t.segment_started = false;
                t.due = self.now.saturating_add(12_000);
                out.push(Effect::Play(t.ticket));
            }
            Event::FirstPcm(key) if t.current(key, Step::Play) && !t.segment_started => {
                t.segment_started = true;
                self.caption = t.sentences[t.segment].trim().to_owned();
                if !t.committed {
                    t.committed = true;
                    let (v, a, hint, intensity) =
                        t.reply.as_ref().expect("validated reply").suggestion();
                    self.affect.apply(v, a);
                    self.gesture = Some((hint, intensity, self.now));
                }
            }
            Event::SentenceEnd(key) if t.current(key, Step::Play) && t.segment_started => {
                // Preserve full text (including original sentence boundary whitespace) for complete turns.
                t.heard.push_str(&t.sentences[t.segment]);
                t.segment += 1;
                self.pending
                    .retain(|(arrived, _, _)| self.now - arrived <= 8_000);
                if t.segment == t.sentences.len() {
                    t.heard = t.reply.as_ref().expect("validated reply").text().to_owned();
                    t.finish(Outcome::Complete, out);
                } else if self.boundary == Boundary::Sentence && !self.pending.is_empty() {
                    self.notice = Some(Notice::Interrupted);
                    self.gesture = None;
                    t.finish(Outcome::Partial, out);
                } else {
                    self.start_stage(t, Service::Tts, out);
                }
            }
            Event::Displayed(key) if t.current(key, Step::Display) => {
                t.heard.clone_from(&self.caption);
                t.committed = true;
                t.finish(Outcome::Complete, out);
            }
            Event::Failed(key, fault)
                if key == t.ticket
                    && matches!(t.step, Step::Infer | Step::Play | Step::Display) =>
            {
                self.failure(t, fault, out);
            }
            Event::Flushed {
                ticket,
                first_consumed,
            } if ticket == t.ticket => {
                if let Step::Drain(fault) = t.step {
                    t.committed |= first_consumed;
                    self.retry_or_end(t, fault, out);
                }
            }
            _ => {} // old generations, wrong result types and repeats cannot commit
        }
    }
    pub(super) fn failure(&mut self, t: &mut Turn, fault: Fault, out: &mut Vec<Effect>) {
        out.push(Effect::Cancel(t.ticket));
        if t.route == Some(Route::Lan) && !matches!(fault, Fault::Cancelled | Fault::Transient) {
            self.router
                .reject(self.now, t.service, fault == Fault::Auth);
        }
        if t.step == Step::Play {
            let reconcile = !t.committed && fault != Fault::Cancelled;
            self.bump();
            out.push(Effect::Flush {
                ticket: t.ticket,
                reconcile,
            });
            if reconcile {
                t.step = Step::Drain(fault);
                t.due = self.now.saturating_add(300);
                return;
            }
        }
        self.retry_or_end(t, fault, out);
    }
    fn retry_or_end(&mut self, t: &mut Turn, fault: Fault, out: &mut Vec<Effect>) {
        let retry_safe = !t.committed && self.now.saturating_add(300) < t.first_due;
        if retry_safe && fault == Fault::Transient && !t.retried && t.step == Step::Infer {
            t.retried = true;
            self.infer(t, t.route, out);
        } else if retry_safe
            && !matches!(fault, Fault::Cancelled | Fault::Auth)
            && let Some(fallback) = t.alternate.take()
        {
            if t.route == Some(Route::Lan) && fault == Fault::Transient {
                self.router.reject(self.now, t.service, false);
            }
            self.notice = Some(Notice::FallBack(t.service));
            self.infer(t, Some(fallback), out);
        } else {
            self.fail_terminal(t, fault, out);
        }
    }
    fn fail_terminal(&mut self, t: &mut Turn, fault: Fault, out: &mut Vec<Effect>) {
        self.caption.clear();
        self.gesture = None;
        self.notice = Some(Notice::Failed(fault));
        t.finish(Outcome::Partial, out);
    }
    pub(super) fn cancel(&mut self, mut turn: Turn, out: &mut Vec<Effect>) {
        self.bump();
        self.caption.clear();
        self.gesture = None;
        out.push(Effect::Cancel(turn.ticket));
        if matches!(turn.step, Step::Play | Step::Drain(_)) {
            out.push(Effect::Flush {
                ticket: turn.ticket,
                reconcile: false,
            });
        }
        turn.finish(Outcome::Partial, out);
    }
    pub(super) fn keep(&mut self, turn: Turn, out: &mut Vec<Effect>) {
        if turn.step == Step::End {
            self.next_speech(out);
        } else {
            self.turn = Some(turn);
        }
    }
}
impl Turn {
    fn current(&self, key: Ticket, step: Step) -> bool {
        self.ticket == key && self.step == step
    }
    fn finish(&mut self, outcome: Outcome, out: &mut Vec<Effect>) {
        self.step = Step::End;
        if self.committed {
            out.push(Effect::Remember(Remembered {
                turn: self.ticket.turn,
                user: std::mem::take(&mut self.user),
                user_fix: self
                    .from_speech
                    .then(|| self.reply.as_ref()?.asr_fix().map(str::to_owned))
                    .flatten(),
                heard: std::mem::take(&mut self.heard),
                outcome,
                route: self.llm_route.expect("committed LLM route"),
            }));
        }
    }
}
