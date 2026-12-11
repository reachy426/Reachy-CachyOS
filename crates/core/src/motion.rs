//! Pure, degree-space projection; no device can consume this in Phase 1.
use crate::protocol::Hint;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pose {
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    pub body: f64,
    pub antenna: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    Idle,
    Music,
    Dialogue,
    Clip,
    Manual,
    Home,
    Halt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Missing,
    Homing,
    Parked,
    Interaction,
    Halted,
}

pub fn owner(gate: Gate, active: &[Owner]) -> Owner {
    match gate {
        Gate::Missing | Gate::Halted => Owner::Halt,
        Gate::Homing => Owner::Home,
        Gate::Parked => {
            if active.contains(&Owner::Manual) {
                Owner::Manual
            } else {
                Owner::Idle
            }
        }
        Gate::Interaction => active
            .iter()
            .copied()
            .filter(|o| *o <= Owner::Clip)
            .max()
            .unwrap_or(Owner::Idle),
    }
}

pub fn project(previous: Pose, mut goal: Pose, owner: Owner, dt_ms: u64) -> Option<Pose> {
    if owner == Owner::Halt || !finite(previous) || !finite(goal) || !within_envelope(previous) {
        return None;
    }
    if owner == Owner::Home {
        goal = Pose::default();
    }
    let dialogue = matches!(owner, Owner::Idle | Owner::Dialogue);
    let yaw_limit = if dialogue {
        6.0
    } else if owner == Owner::Music {
        15.0
    } else {
        30.0
    };
    let pitch_limit = if dialogue { 4.0 } else { 16.0 };
    goal.body = goal.body.clamp(-30.0, 30.0);
    goal.yaw = goal
        .yaw
        .clamp(-yaw_limit, yaw_limit)
        .clamp(goal.body - 60.0, goal.body + 60.0);
    goal.pitch = goal.pitch.clamp(-pitch_limit, pitch_limit);
    goal.roll = goal.roll.clamp(-16.0, 16.0);
    let total_tilt = goal.pitch.abs() + goal.roll.abs();
    if total_tilt > 24.0 {
        goal.pitch *= 24.0 / total_tilt;
        goal.roll *= 24.0 / total_tilt;
    }
    goal.antenna = goal.antenna.map(|angle| angle.clamp(-120.0, 120.0));
    let speed = if dialogue {
        12.0
    } else if owner == Owner::Music {
        180.0
    } else {
        20.0
    };
    let budget = speed * dt_ms.min(50) as f64 / 1000.0;
    let max_delta = (goal.pitch - previous.pitch)
        .hypot(goal.yaw - previous.yaw)
        .max((goal.roll - previous.roll).abs())
        .max((goal.body - previous.body).abs())
        .max((goal.antenna[0] - previous.antenna[0]).abs())
        .max((goal.antenna[1] - previous.antenna[1]).abs());
    let f = if max_delta > budget {
        budget / max_delta
    } else {
        1.0
    };
    let lerp = |from, to| from + (to - from) * f;
    Some(Pose {
        yaw: lerp(previous.yaw, goal.yaw),
        pitch: lerp(previous.pitch, goal.pitch),
        roll: lerp(previous.roll, goal.roll),
        body: lerp(previous.body, goal.body),
        antenna: [
            lerp(previous.antenna[0], goal.antenna[0]),
            lerp(previous.antenna[1], goal.antenna[1]),
        ],
    })
}

fn finite(p: Pose) -> bool {
    [p.yaw, p.pitch, p.roll, p.body, p.antenna[0], p.antenna[1]]
        .iter()
        .all(|x| x.is_finite())
}
fn within_envelope(p: Pose) -> bool {
    p.pitch.abs() <= 16.0
        && p.roll.abs() <= 16.0
        && p.pitch.abs() + p.roll.abs() <= 24.0 + 1e-9
        && p.yaw.abs() <= 30.0
        && p.body.abs() <= 30.0
        && (p.yaw - p.body).abs() <= 60.0
        && p.antenna.iter().all(|a| a.abs() <= 120.0)
}

/// Additive baseline gesture targets. Call `project` to combine them with other layers.
pub fn gesture(hint: Hint, intensity: f64, elapsed_ms: u64) -> Pose {
    use Hint::*;
    let (yaw, pitch, antenna, duration) = match hint {
        None => return Pose::default(),
        Nod => (0., 3., 0., 800),
        Agree => (0., 2.5, 2., 700),
        Shake => (5., 0., 0., 800),
        Tilt => (3., -2., 0., 1000),
        Perk => (0., 0., 8., 800),
        Laugh => (0., 2., 6., 600),
        Surprise => (0., -2.5, 9., 700),
        Think => (2., -1., 3., 1200),
        Shy => (2., 3., -8., 1400),
        Curious => (4., -1., 5., 1500),
        Doze => (0., 4., -10., 1600),
    };
    if !intensity.is_finite() || elapsed_ms >= duration {
        return Pose::default();
    }
    let phase = std::f64::consts::PI * elapsed_ms as f64 / duration as f64;
    let f = phase.sin().powi(2) * intensity.clamp(0.0, 1.0);
    let sway = if hint == Shake {
        (2.0 * phase).sin()
    } else {
        1.0
    };
    Pose {
        yaw: yaw * sway * f,
        pitch: pitch * f,
        antenna: [antenna * f, -antenna * f],
        ..Pose::default()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Affect {
    pub valence: f64,
    pub arousal: f64,
    pub dozing: bool,
    last: u64,
    last_touch: u64,
}
impl Default for Affect {
    fn default() -> Self {
        Self {
            valence: 0.0,
            arousal: 0.35,
            dozing: false,
            last: 0,
            last_touch: 0,
        }
    }
}
impl Affect {
    pub fn tick(&mut self, now: u64, busy: bool) {
        let now = now.max(self.last);
        let dt = (now - self.last) as f64 / 1000.0;
        if busy {
            self.last_touch = now;
        }
        self.dozing = now - self.last_touch >= 900_000;
        let target = if self.dozing { 0.05 } else { 0.35 };
        self.valence *= (-dt / 90.0).exp();
        self.arousal = target + (self.arousal - target) * (-dt / 120.0).exp();
        self.last = now;
    }
    pub fn speech(&mut self, now: u64) {
        self.last_touch = now.max(self.last);
        self.dozing = false;
        self.arousal = (self.arousal.max(0.55) + 0.10).min(1.0);
    }
    pub fn apply(&mut self, valence: f64, arousal: f64) {
        if valence.is_finite() && arousal.is_finite() {
            self.valence = (self.valence + valence.clamp(-0.22, 0.22)).clamp(-1.0, 1.0);
            self.arousal = (self.arousal + arousal.clamp(-0.3, 0.3)).clamp(0.0, 1.0);
        }
    }
}
