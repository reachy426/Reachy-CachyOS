use reachy_core::{
    demo::Demo,
    protocol::{Probe, Reply, Service},
    routing::{Mode, Policy, Route},
    session::{Boundary, Command, Core, Effect, Event, Fault, Notice, Phase, Ticket},
};
use uuid::Uuid;

fn demo(policy: Policy) -> Demo {
    let mut d = Demo::new().unwrap();
    d.command(0, Command::Policy(policy));
    d.command(1, Command::Connect);
    d.advance(200);
    assert_eq!(d.core().phase(), Phase::Listening);
    d
}
const AUTO: Policy = Policy {
    mode: Mode::Auto,
    cloud_text: true,
    lan_audio: false,
};

#[test]
fn approved_fallback_retries_only_the_failed_service() {
    for fault in [
        Fault::Capacity,
        Fault::Queue,
        Fault::Disconnected,
        Fault::Timeout,
        Fault::Json,
    ] {
        let mut d = demo(AUTO);
        d.inject(Service::Llm, Route::Lan, fault);
        d.command(201, Command::Mute(true));
        d.text(202, "你好".into());
        d.advance(10_000);
        let paths: Vec<_> = d.trace.iter().map(|(_, s, r)| (*s, *r)).collect();
        assert_eq!(
            &paths[..2],
            &[(Service::Llm, Route::Lan), (Service::Llm, Route::Cloud)],
            "{fault:?}"
        );
        assert!(
            paths[2..]
                .iter()
                .all(|step| *step == (Service::Tts, Route::Lan))
        );
        assert_eq!(d.memory_count, 1, "{fault:?}");
        assert!(d.core().muted && !d.core().caption.is_empty());
        d.command(10_001, Command::Undo);
        assert_eq!(d.memory_count, 0);
    }
    for fault in [Fault::Pcm, Fault::BrokenStream] {
        let mut d = demo(AUTO);
        d.inject(Service::Tts, Route::Lan, fault);
        d.text(201, "你好".into());
        d.advance(10_000);
        assert_eq!(d.memory_count, 1);
        assert_eq!(d.trace[2].1, Service::Tts);
        assert_eq!(d.trace[2].2, Route::Local);
    }
}

#[test]
fn auth_and_explicit_cancel_never_start_a_backup() {
    for fault in [Fault::Auth, Fault::Cancelled] {
        let mut d = demo(AUTO);
        d.inject(Service::Llm, Route::Lan, fault);
        d.text(201, "Hello".into());
        d.advance(20_000);
        assert_eq!(d.trace.len(), 1);
        assert_eq!(d.memory_count, 0);
        assert_eq!(d.core().notice, Some(Notice::Failed(fault)));
    }
    let mut d = demo(AUTO);
    d.inject(Service::Llm, Route::Lan, Fault::Transient);
    d.inject(Service::Llm, Route::Lan, Fault::Transient);
    d.text(201, "Hello".into());
    d.advance(2000);
    assert_eq!(
        d.trace
            .iter()
            .filter(|(_, s, r)| *s == Service::Llm && *r == Route::Lan)
            .count(),
        2
    );
}

#[test]
fn three_interrupt_modes_use_playback_markers_not_generated_text() {
    for (boundary, starts_by) in [
        (Boundary::Immediate, 551),
        (Boundary::Sentence, 900),
        (Boundary::Turn, 1_500),
    ] {
        let mut d = demo(AUTO);
        d.command(201, Command::Boundary(boundary));
        d.text(202, "你好".into());
        d.advance(500);
        assert_eq!(d.core().phase(), Phase::Speaking);
        assert_eq!(d.core().caption, "这是模拟回复。");
        d.speech(550);
        let asr = |d: &Demo| {
            d.trace
                .iter()
                .any(|(_, s, r)| *s == Service::Asr && *r == Route::Local)
        };
        assert_eq!(asr(&d), boundary == Boundary::Immediate);
        d.advance(starts_by);
        assert!(asr(&d));
        d.advance(4_000);
        assert_eq!(d.memory_count, 2);
    }
}

#[test]
fn privacy_change_discards_pending_pcm_and_never_uses_cloud() {
    let mut d = demo(AUTO);
    d.text(201, "你好".into());
    d.advance(430); // synthesized but no output has been consumed
    d.command(
        431,
        Command::Policy(Policy {
            mode: Mode::Offline,
            ..AUTO
        }),
    );
    d.advance(4_000);
    assert!(d.core().caption.is_empty());
    assert_eq!(d.memory_count, 0);
    let n = d.trace.len();
    d.text(4_001, "Hello".into());
    d.advance(8_000);
    assert_eq!(d.trace.len(), n);
    assert_eq!(d.core().notice, Some(Notice::Failed(Fault::NoRoute)));
    d.command(8_001, Command::Stop);
    d.advance(8_300);
    assert_eq!(d.core().phase(), Phase::Off);
    d.command(8_301, Command::Connect);
    d.advance(8_500);
    assert_eq!(d.core().phase(), Phase::Listening);
}

fn output_turn() -> (Core, Ticket) {
    let mut c = Core::default();
    let [Effect::Home(epoch)] = c.command(0, Command::Connect)[..] else {
        panic!("expected home")
    };
    c.event(1, Event::Homed { epoch, ok: true });
    c.event(
        2,
        Event::Probe {
            observed: 2,
            pair: Some(Probe {
                boot: Uuid::from_u128(1),
                age_ms: 0,
                ready: [true; 3],
            }),
        },
    );
    let [Effect::Infer { ticket, .. }] = c.command(
        3,
        Command::Text {
            id: Uuid::from_u128(4),
            text: "hi".into(),
        },
    )[..] else {
        panic!("expected infer")
    };
    let raw = serde_json::from_str::<serde_json::Value>(include_str!(
        "../../../contracts/v1/gateway-fixtures.json"
    ))
    .unwrap()["reply"]
        .to_string();
    let [Effect::Infer { ticket, .. }] =
        c.event(5, Event::Reply(ticket, Reply::parse(&raw, true).unwrap()))[..]
    else {
        panic!("expected tts")
    };
    assert!(matches!(
        c.event(6, Event::AudioReady(ticket))[..],
        [Effect::Play(_)]
    ));
    (c, ticket)
}

#[test]
fn fallback_reconciles_output_and_drops_late_generations() {
    for first_consumed in [false, true] {
        let (mut c, old) = output_turn();
        let effects = c.event(7, Event::Failed(old, Fault::BrokenStream));
        assert!(matches!(
            effects[..],
            [
                Effect::Cancel(_),
                Effect::Flush {
                    reconcile: true,
                    ..
                }
            ]
        ));
        assert!(c.event(8, Event::FirstPcm(old)).is_empty());
        assert!(c.caption.is_empty());
        let effects = c.event(
            9,
            Event::Flushed {
                ticket: old,
                first_consumed,
            },
        );
        if first_consumed {
            assert!(matches!(effects[..], [Effect::Remember(_)]));
        } else {
            assert!(
                matches!(effects[..], [Effect::Infer { ticket, route: Route::Local, .. }] if ticket.generation > old.generation && ticket.turn == old.turn)
            );
        }
        assert!(c.event(10, Event::SentenceEnd(old)).is_empty());
        c.command(11, Command::Stop);
        assert!(c.event(12, Event::AudioReady(old)).is_empty());
        assert!(c.caption.is_empty());
    }
}

#[test]
fn duplicate_markers_and_requests_cannot_repeat_commit() {
    let (mut c, key) = output_turn();
    c.event(10, Event::FirstPcm(key));
    let v = c.affect().valence;
    c.event(10, Event::FirstPcm(key));
    assert_eq!(c.affect().valence, v);
    assert!(matches!(
        c.event(11, Event::SentenceEnd(key))[..],
        [Effect::Remember(_)]
    ));
    assert!(c.event(12, Event::SentenceEnd(key)).is_empty());
    assert!(
        c.command(
            13,
            Command::Text {
                id: key.turn,
                text: "hi".into()
            }
        )
        .is_empty()
    );
    assert_eq!(c.notice, Some(Notice::Duplicate));
}

#[test]
fn text_only_does_not_synthesize_or_apply_action_hints() {
    let mut d = demo(AUTO);
    d.command(201, Command::TextOnly(true));
    d.text(202, "Hello".into());
    d.advance(550);
    assert_eq!(d.trace.len(), 1);
    assert!(d.core().caption.ends_with("No model was called."));
    assert_eq!(d.core().affect().valence, 0.0);
    assert_eq!(d.memory_count, 1);
}

#[test]
fn stop_takes_precedence_over_a_fallback_due_in_the_same_tick() {
    let mut d = demo(AUTO);
    d.inject(Service::Llm, Route::Lan, Fault::Timeout);
    d.text(201, "Hello".into());
    d.command(3_201, Command::Stop);
    d.advance(4_000);
    assert_eq!(d.trace.len(), 1);
    assert_eq!(d.core().phase(), Phase::Off);
    assert_eq!(d.memory_count, 0);
}

#[test]
fn hard_deadline_never_resets_when_a_route_changes() {
    let (mut c, key) = output_turn();
    let effects = c.event(12_003, Event::FirstPcm(key));
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Remember(_) | Effect::Infer { .. }))
    );
    assert!(c.caption.is_empty());
    assert_eq!(c.notice, Some(Notice::Failed(Fault::Timeout)));
}
