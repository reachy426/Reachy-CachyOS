use reachy_core::{
    motion::{Affect, Gate, Owner, Pose, gesture, owner, project},
    protocol::Hint,
};

#[test]
fn conflicting_motion_has_one_owner_and_hard_bounds() {
    assert_eq!(
        owner(Gate::Missing, &[Owner::Manual, Owner::Clip]),
        Owner::Halt
    );
    assert_eq!(
        owner(Gate::Homing, &[Owner::Manual, Owner::Clip]),
        Owner::Home
    );
    assert_eq!(
        owner(Gate::Parked, &[Owner::Manual, Owner::Clip]),
        Owner::Manual
    );
    assert_eq!(
        owner(
            Gate::Interaction,
            &[Owner::Manual, Owner::Clip, Owner::Music]
        ),
        Owner::Clip
    );
    assert!(
        project(
            Pose::default(),
            Pose {
                yaw: f64::NAN,
                ..Pose::default()
            },
            Owner::Clip,
            20
        )
        .is_none()
    );
    let goal = Pose {
        yaw: 90.0,
        pitch: 40.0,
        roll: -60.0,
        body: -45.0,
        antenna: [600.0, -800.0],
    };
    let mut pose = Pose::default();
    for _ in 0..400 {
        let p = project(pose, goal, Owner::Manual, 20).unwrap();
        assert!((p.yaw - pose.yaw).hypot(p.pitch - pose.pitch) <= 0.400_000_01);
        assert!((p.antenna[0] - pose.antenna[0]).abs() <= 0.400_000_01);
        assert!(p.pitch.abs() + p.roll.abs() <= 24.0 && (p.yaw - p.body).abs() <= 60.0);
        pose = p;
    }
    assert_eq!(pose.antenna, [120.0, -120.0]);
    assert_eq!(pose.pitch, 12.0);
}

#[test]
fn baseline_gesture_and_decay_are_clock_driven() {
    assert_eq!(gesture(Hint::Agree, 1.0, 0), Pose::default());
    assert_eq!(gesture(Hint::Agree, 0.4, 350).antenna, [0.8, -0.8]);
    assert_eq!(gesture(Hint::Agree, 1.0, 700), Pose::default());
    let mut affect = Affect::default();
    affect.apply(0.2, 0.1);
    affect.tick(90_000, false);
    assert!((affect.valence - 0.2 / std::f64::consts::E).abs() < 1e-12);
    affect.tick(900_000, false);
    assert!(affect.dozing);
    affect.speech(900_001);
    assert!(!affect.dozing && affect.arousal >= 0.65);
}
