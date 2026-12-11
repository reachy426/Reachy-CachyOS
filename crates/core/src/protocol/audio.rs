use super::WireError;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use uuid::Uuid;

const RATE: u32 = 16_000;
const LIMIT: usize = RATE as usize * 30;
const MAX_LINE: usize = 16 * 1024;

#[derive(Deserialize)]
struct Frame {
    request_id: Uuid,
    segment_id: u32,
    #[serde(flatten)]
    kind: Kind,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Kind {
    Start {
        format: String,
        sample_rate_hz: u32,
        channels: u32,
    },
    Pcm {
        seq: u32,
        pcm_b64: String,
    },
    Done {
        total_samples: usize,
    },
    Error {
        error: Remote,
    },
}

#[derive(Deserialize)]
struct Remote {
    code: String,
    message: String,
    #[serde(rename = "retryable")]
    _retryable: bool,
}

#[derive(Default, PartialEq, Eq)]
enum Phase {
    #[default]
    AwaitStart,
    Receiving,
    Done,
    Failed,
}

pub struct TtsStream {
    request: Uuid,
    segment: u32,
    phase: Phase,
    samples: usize,
    next: u32,
    audible: bool,
    line: Vec<u8>,
}

impl TtsStream {
    pub fn new(request: Uuid, segment: u32) -> Self {
        Self {
            request,
            segment,
            phase: Phase::AwaitStart,
            samples: 0,
            next: 0,
            audible: false,
            line: Vec::new(),
        }
    }

    /// Count and validate samples, without opening a sink. One error poisons the stream.
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), WireError> {
        if self.phase == Phase::Failed {
            return Err(WireError::Pcm);
        }
        let result = self.push_inner(bytes);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }

    fn push_inner(&mut self, bytes: &[u8]) -> Result<(), WireError> {
        for chunk in bytes.split_inclusive(|b| *b == b'\n') {
            if self.phase == Phase::Done {
                return Err(WireError::Pcm);
            }
            let complete = chunk.ends_with(b"\n");
            let chunk = if complete {
                &chunk[..chunk.len() - 1]
            } else {
                chunk
            };
            if self.line.len() + chunk.len() > MAX_LINE {
                return Err(WireError::Pcm);
            }
            self.line.extend_from_slice(chunk);
            if complete {
                self.frame()?;
                self.line.clear();
            }
        }
        Ok(())
    }

    fn frame(&mut self) -> Result<(), WireError> {
        let frame: Frame = serde_json::from_slice(&self.line).map_err(|_| WireError::Pcm)?;
        if frame.request_id != self.request || frame.segment_id != self.segment {
            return Err(WireError::Pcm);
        }
        match frame.kind {
            Kind::Start {
                format,
                sample_rate_hz: RATE,
                channels: 1,
            } if self.phase == Phase::AwaitStart && format == "pcm_s16le" => {
                self.phase = Phase::Receiving
            }
            Kind::Pcm { seq, pcm_b64 } if self.phase == Phase::Receiving && seq == self.next => {
                let pcm = STANDARD.decode(pcm_b64).map_err(|_| WireError::Pcm)?;
                if pcm.is_empty() || pcm.len() % 2 != 0 || self.samples + pcm.len() / 2 > LIMIT {
                    return Err(WireError::Pcm);
                }
                self.audible |= pcm.iter().any(|b| *b != 0);
                self.samples += pcm.len() / 2;
                self.next += 1;
            }
            Kind::Done { total_samples }
                if self.phase == Phase::Receiving
                    && self.audible
                    && total_samples == self.samples =>
            {
                self.phase = Phase::Done
            }
            Kind::Error { error }
                if self.phase == Phase::Receiving
                    && !error.code.is_empty()
                    && !error.message.is_empty() =>
            {
                return Err(WireError::Remote);
            }
            _ => return Err(WireError::Pcm),
        }
        Ok(())
    }

    pub fn finish(self) -> Result<usize, WireError> {
        if self.phase != Phase::Done || !self.line.is_empty() {
            return Err(WireError::Pcm);
        }
        Ok(self.samples)
    }
}

/// Restricted Phase 1 WAV reader. The fake adapter accepts a canonical fmt/data layout only.
pub fn validate_wav(wav: &[u8]) -> Result<usize, WireError> {
    let n = wav.len();
    if !(46..=44 + 2 * LIMIT).contains(&n)
        || &wav[..4] != b"RIFF"
        || wav[4..8] != (n as u32 - 8).to_le_bytes()
        || &wav[8..12] != b"WAVE"
        || wav[12..40] != WAV_FORMAT[..]
        || wav[40..44] != (n as u32 - 44).to_le_bytes()
        || !n.is_multiple_of(2)
    {
        return Err(WireError::Pcm);
    }
    Ok((n - 44) / 2)
}

const WAV_FORMAT: &[u8] = b"fmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data";

pub fn synthetic_wav() -> Vec<u8> {
    const BYTES: u32 = 640;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + BYTES).to_le_bytes());
    wav.extend(b"WAVE");
    wav.extend(WAV_FORMAT);
    wav.extend(BYTES.to_le_bytes());
    for i in 0..320_i16 {
        wav.extend(((i % 32 - 16) * 127).to_le_bytes());
    }
    wav
}
