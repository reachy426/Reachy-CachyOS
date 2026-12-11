//! Wire validation; JSON Schema alone cannot enforce size, duplicate keys or stream order.

mod audio;
pub use audio::{TtsStream, synthetic_wav, validate_wav};

use serde::{Deserialize, Deserializer};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WireError {
    #[error("invalid or incomplete JSON reply")]
    Reply,
    #[error("invalid or incomplete PCM stream")]
    Pcm,
    #[error("gateway ended the PCM stream with an error")]
    Remote,
    #[error("invalid health or resources probe")]
    Probe,
    #[error("invalid ASR result")]
    Asr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Emotion {
    Neutral,
    Happy,
    Sad,
    Angry,
    Fearful,
    Disgusted,
    Surprised,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hint {
    #[default]
    None,
    Nod,
    Agree,
    Shake,
    Tilt,
    Perk,
    Laugh,
    Surprise,
    Think,
    Shy,
    Curious,
    Doze,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Mood {
    valence: f64,
    arousal: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReply {
    #[serde(deserialize_with = "required")]
    asr_fix: Option<String>,
    emotion: Emotion,
    intensity: f64,
    mood_delta: Mood,
    action_hint: Hint,
    reply: String,
}

#[derive(Debug, Clone)]
pub struct Reply(RawReply);

impl Reply {
    /// `terminal` means validated stop + [DONE] for SSE, or the completed non-streaming envelope.
    pub fn parse(raw: &str, terminal: bool) -> Result<Self, WireError> {
        if !terminal || raw.len() > 16 * 1024 {
            return Err(WireError::Reply);
        }
        let mut value: RawReply = serde_json::from_str(raw).map_err(|_| WireError::Reply)?;
        let valid = |s: &str| {
            s.chars().count() <= 600
                && !s.trim().is_empty()
                && !s.chars().any(char::is_control)
                && !s.contains(['[', ']', '`', '*', '<', '>'])
        };
        if !valid(&value.reply)
            || value.asr_fix.as_deref().is_some_and(|s| !valid(s))
            || !(0.0..=1.0).contains(&value.intensity)
            || !(-0.22..=0.22).contains(&value.mood_delta.valence)
            || !(-0.3..=0.3).contains(&value.mood_delta.arousal)
        {
            return Err(WireError::Reply);
        }
        value.reply = value.reply.trim().to_owned();
        Ok(Self(value))
    }

    pub fn text(&self) -> &str {
        &self.0.reply
    }
    pub fn asr_fix(&self) -> Option<&str> {
        self.0.asr_fix.as_deref().map(str::trim)
    }
    pub fn emotion(&self) -> Emotion {
        self.0.emotion
    }
    pub fn suggestion(&self) -> (f64, f64, Hint, f64) {
        (
            self.0.mood_delta.valence,
            self.0.mood_delta.arousal,
            self.0.action_hint,
            self.0.intensity,
        )
    }
}

fn required<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    T::deserialize(d)
}

#[derive(Debug, Deserialize)]
pub struct Asr {
    pub text: String,
    #[serde(deserialize_with = "required")]
    pub language: Option<String>,
    #[serde(deserialize_with = "required")]
    pub emotion: Option<Emotion>,
}

impl Asr {
    pub fn parse(raw: &str) -> Result<Self, WireError> {
        if raw.len() > 16 * 1024 {
            return Err(WireError::Asr);
        }
        let value: Self = serde_json::from_str(raw).map_err(|_| WireError::Asr)?;
        if value.text.chars().count() > 2000 || value.text.chars().any(char::is_control) {
            return Err(WireError::Asr);
        }
        Ok(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Service {
    Llm,
    Asr,
    Tts,
}
impl Service {
    pub const ALL: [Self; 3] = [Self::Llm, Self::Asr, Self::Tts];
    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Deserialize)]
struct Services<T> {
    llm: T,
    asr: T,
    tts: T,
}
impl<T> Services<T> {
    fn array(self) -> [T; 3] {
        [self.llm, self.asr, self.tts]
    }
}
#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum WorkerState {
    Ready,
    Warming,
    Busy,
    Unavailable,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum WorkerReason {
    ModelUnloaded,
    QueueFull,
    VramLow,
    EngineDown,
    Unknown,
}
#[derive(Deserialize)]
struct Worker {
    state: WorkerState,
    #[serde(rename = "model", deserialize_with = "required")]
    _model: Option<String>,
    #[serde(rename = "reason", deserialize_with = "required")]
    _reason: Option<WorkerReason>,
}
#[derive(Deserialize)]
struct Health {
    version: u32,
    boot_id: Uuid,
    services: Services<Worker>,
}
#[derive(Deserialize)]
struct Gpu {
    id: String,
    total_bytes: u64,
    free_bytes: u64,
    used_bytes: u64,
}
#[derive(Deserialize)]
struct Admission {
    #[serde(deserialize_with = "required")]
    can_accept: Option<bool>,
    #[serde(deserialize_with = "required")]
    min_headroom_bytes: Option<u64>,
}
#[derive(Deserialize)]
struct Resources {
    version: u32,
    boot_id: Uuid,
    sample_age_ms: u64,
    #[serde(deserialize_with = "required")]
    gpu: Option<Gpu>,
    admission: Services<Admission>,
}

#[derive(Debug)]
pub struct Probe {
    pub boot: Uuid,
    pub age_ms: u64,
    pub ready: [bool; 3],
}

impl Probe {
    pub fn parse(health: &str, resources: &str) -> Result<Self, WireError> {
        let fail = |_| WireError::Probe;
        if health.len().max(resources.len()) > 16 * 1024 {
            return Err(WireError::Probe);
        }
        let h: Health = serde_json::from_str(health).map_err(fail)?;
        let r: Resources = serde_json::from_str(resources).map_err(fail)?;
        if h.version != 1
            || r.version != 1
            || h.boot_id != r.boot_id
            || r.gpu.as_ref().is_some_and(|g| {
                g.total_bytes.checked_sub(g.used_bytes) != Some(g.free_bytes) || !pci_address(&g.id)
            })
        {
            return Err(WireError::Probe);
        }
        let a = r.admission.array();
        let w = h.services.array();
        let ready = std::array::from_fn(|i| {
            w[i].state == WorkerState::Ready
                && match a[i].can_accept {
                    Some(false) => false,
                    Some(true) => !r
                        .gpu
                        .as_ref()
                        .zip(a[i].min_headroom_bytes)
                        .is_some_and(|(g, min)| g.free_bytes < min),
                    None => r
                        .gpu
                        .as_ref()
                        .zip(a[i].min_headroom_bytes)
                        .is_some_and(|(g, min)| g.free_bytes >= min),
                }
        });
        Ok(Self {
            boot: h.boot_id,
            age_ms: r.sample_age_ms,
            ready,
        })
    }
}

fn pci_address(id: &str) -> bool {
    id.len() == 12
        && id.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b':',
            10 => b == b'.',
            11 => (b'0'..=b'7').contains(&b),
            _ => b.is_ascii_hexdigit(),
        })
}
