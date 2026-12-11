use reachy_core::protocol::{Reply, TtsStream, synthetic_wav, validate_wav};
use serde_json::Value;
use uuid::Uuid;

const FIXTURES: &str = include_str!("../../../contracts/v1/gateway-fixtures.json");

#[test]
fn reply_requires_a_whole_strict_object() {
    let samples: Value = serde_json::from_str(FIXTURES).unwrap();
    let valid = samples["reply"].to_string();
    assert!(Reply::parse(&valid, true).is_ok());
    assert!(Reply::parse(&valid, false).is_err());
    for invalid in [
        valid.replace("\"asr_fix\":null,", ""),
        valid.replace("\"intensity\":0.4", "\"intensity\":0.4,\"intensity\":0.6"),
        valid.replace("\"intensity\":0.4", "\"intensity\":1.1"),
        valid.replace("\"intensity\":0.4", "\"intensity\":NaN"),
        valid.replace("\"action_hint\":\"nod\"", "\"action_hint\":\"drive\""),
        format!("{valid} 看这里"),
        format!("{}{}", " ".repeat(16_384), valid),
    ] {
        assert!(Reply::parse(&invalid, true).is_err(), "{invalid:.120}");
    }
}

#[test]
fn tts_http_chunks_are_not_frames_and_eof_is_not_done() {
    let samples: Value = serde_json::from_str(FIXTURES).unwrap();
    let frames = samples["tts_frames"].as_array().unwrap();
    let request = Uuid::parse_str(frames[0]["request_id"].as_str().unwrap()).unwrap();
    let mut stream = TtsStream::new(request, 0);
    let lines: String = frames.iter().map(|f| format!("{f}\n")).collect();
    for chunk in lines.as_bytes().chunks(7) {
        stream.push(chunk).unwrap();
    }
    assert_eq!(stream.finish().unwrap(), 2);

    for bad in [
        format!("{}\n{}\n", frames[0], frames[1]),
        lines.replace("\"seq\":0", "\"seq\":2"),
        lines.replace("AQD//w==", "AA=="),
        lines.replace("AQD//w==", "AAAAAA=="),
        lines.replace("\"total_samples\":2", "\"total_samples\":1"),
        format!("{lines}{}\n", frames[2]),
    ] {
        let mut stream = TtsStream::new(request, 0);
        assert!(
            stream
                .push(bad.as_bytes())
                .and_then(|_| stream.finish())
                .is_err()
        );
    }
}

#[test]
fn synthetic_audio_has_no_devices_and_obeys_wav_contract() {
    let mut wav = synthetic_wav();
    assert_eq!(validate_wav(&wav).unwrap(), 320);
    wav[22] = 2; // stereo header, invalid regardless of sample bytes
    assert!(validate_wav(&wav).is_err());
    assert!(validate_wav(&wav[..12]).is_err());
}
