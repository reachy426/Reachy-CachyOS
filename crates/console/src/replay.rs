use serde::Deserialize;

const SOURCE: &str = include_str!("../../../contracts/v1/replay.json");

#[derive(Deserialize)]
pub struct Replay {
    version: u32,
    pub duration_ms: u64,
    events: Vec<Timed>,
}
#[derive(Deserialize)]
struct Timed {
    at_ms: u64,
    #[serde(flatten)]
    event: Cue,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Cue {
    State { phase: Status },
    Transcript { text: String },
    Beat { strength: f32 },
    Caption { text: String },
    Interrupted,
}
#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Listening,
    Thinking,
    Speaking,
}
#[derive(Default)]
pub struct Frame<'a> {
    pub status: Status,
    pub transcript: &'a str,
    pub caption: &'a str,
    pub beat: f32,
}

impl Replay {
    pub fn bundled() -> Self {
        let r: Self = serde_json::from_str(SOURCE).expect("bundled replay asset");
        assert_eq!(r.version, 1);
        assert!(r.events.windows(2).all(|w| w[0].at_ms < w[1].at_ms));
        assert!(
            r.events
                .last()
                .is_some_and(|last| last.at_ms <= r.duration_ms)
        );
        r
    }
    pub fn at(&self, now: u64, reduce_motion: bool) -> Frame<'_> {
        let mut frame = Frame::default();
        for cue in self.events.iter().take_while(|cue| cue.at_ms <= now) {
            match &cue.event {
                Cue::State { phase } => frame.status = *phase,
                Cue::Transcript { text } => frame.transcript = text,
                Cue::Caption { text } => {
                    frame.status = Status::Speaking;
                    frame.caption = text;
                }
                Cue::Beat { strength } => {
                    frame.beat = if reduce_motion {
                        0.0
                    } else {
                        let t = (now - cue.at_ms) as f32 / 180.0;
                        strength * (1.0 - t.clamp(0.0, 1.0)).powi(3)
                    }
                }
                Cue::Interrupted => frame = Frame::default(),
            }
        }
        frame
    }
    pub fn next(&self, now: u64) -> u64 {
        self.events
            .iter()
            .find(|cue| cue.at_ms > now)
            .map_or(self.duration_ms, |cue| cue.at_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_replay_keeps_text_under_reduced_motion_and_clears_on_interrupt() {
        let replay = Replay::bundled();
        let full = replay.at(1610, false);
        let static_frame = replay.at(1610, true);
        assert_eq!(full.caption, "这是合成回放，没有使用麦克风。");
        assert_eq!(static_frame.caption, full.caption);
        assert!(full.beat > 0.0 && static_frame.beat == 0.0);
        let interrupted = replay.at(3180, false);
        assert!(
            interrupted.caption.is_empty()
                && interrupted.transcript.is_empty()
                && interrupted.beat == 0.0
        );
    }
}
