use reachy_core::{
    protocol::{Probe, Service},
    routing::{Mode, Policy, Route, Router},
};
use serde_json::Value;
use uuid::Uuid;

#[test]
fn health_does_not_override_capacity_or_other_boot() {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../../contracts/v1/gateway-fixtures.json")).unwrap();
    let mut h = fixtures["health"].clone();
    let mut r = fixtures["resources"].clone();
    h["services"]["tts"]["state"] = "ready".into();
    assert_eq!(
        Probe::parse(&h.to_string(), &r.to_string()).unwrap().ready,
        [true, true, false]
    );
    r["admission"]["tts"]["can_accept"] = true.into();
    assert!(!Probe::parse(&h.to_string(), &r.to_string()).unwrap().ready[2]);
    r["gpu"] = Value::Null;
    assert!(Probe::parse(&h.to_string(), &r.to_string()).unwrap().ready[2]);
    r["admission"]["tts"]["can_accept"] = Value::Null;
    assert!(!Probe::parse(&h.to_string(), &r.to_string()).unwrap().ready[2]);
    r["boot_id"] = "5aba20fb-34d4-4f7a-9cb7-8b59b3a0bb57".into();
    assert!(Probe::parse(&h.to_string(), &r.to_string()).is_err());
}

#[test]
fn age_cooldown_distinct_probes_boot_and_auth_are_independent() {
    let mut router = Router::default();
    let pair = |boot, age_ms| {
        Some(Probe {
            boot: Uuid::from_u128(boot),
            age_ms,
            ready: [true; 3],
        })
    };
    router.observe(1_000, 1_000, pair(1, 5_000));
    assert!(router.lan(11_000, Service::Tts));
    assert!(!router.lan(11_001, Service::Tts));
    router.observe(12_000, 12_000, pair(1, 0));
    router.reject(12_001, Service::Tts, false);
    assert!(router.lan(12_002, Service::Llm));
    router.observe(13_000, 13_000, pair(1, 5));
    router.observe(13_001, 13_000, pair(1, 5));
    assert!(!router.lan(18_000, Service::Tts));
    router.observe(18_000, 18_000, pair(1, 5));
    assert!(router.lan(18_000, Service::Tts));
    router.reject(18_001, Service::Llm, true);
    router.observe(23_001, 23_001, pair(2, 0));
    assert!(!router.lan(23_001, Service::Tts));
    router.observe(28_001, 28_001, pair(2, 0));
    assert!(router.lan(28_001, Service::Tts));
    assert!(!router.lan(28_001, Service::Llm));
    router.observe(28_002, 28_002, None);
    assert!(!router.lan(28_002, Service::Tts));
}

#[test]
fn cloud_permission_applies_to_llm_text_only() {
    let policy = Policy {
        mode: Mode::Auto,
        cloud_text: true,
        lan_audio: false,
    };
    assert_eq!(
        policy.routes(Service::Llm, true),
        [Some(Route::Lan), Some(Route::Cloud)]
    );
    assert_eq!(
        policy.routes(Service::Asr, true),
        [Some(Route::Local), None]
    );
    assert_eq!(
        policy.routes(Service::Tts, true),
        [Some(Route::Lan), Some(Route::Local)]
    );
    let offline = Policy {
        mode: Mode::Offline,
        lan_audio: true,
        ..policy
    };
    assert_eq!(offline.routes(Service::Llm, true), [None, None]);
    assert_eq!(
        offline.routes(Service::Asr, true),
        [Some(Route::Local), None]
    );
    let lan_only = Policy {
        mode: Mode::LanOnly,
        ..policy
    };
    assert_eq!(lan_only.routes(Service::Llm, false), [None, None]);
}
