//! 高保真原声实时麦克风二进制帧（D169）：`SK03` + session(16B) + sequence(u32 BE) + PCM16。
//!
//! 与 `SK01`（16 kHz ASR 麦克风）分开：本帧只用于 48 kHz 原声直通，不进入 ASR。

use crate::mic_protocol::session_id_string;
#[cfg(any(mobile, test))]
use crate::mic_protocol::parse_session_id;

pub const MAGIC: &[u8; 4] = b"SK03";
pub const HEADER_LEN: usize = 24;
pub const MAX_PAYLOAD: usize = 16 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct HiFiFrame<'a> {
    pub session: [u8; 16],
    pub sequence: u32,
    pub payload: &'a [u8],
}

impl HiFiFrame<'_> {
    pub fn session_string(&self) -> String {
        session_id_string(&self.session)
    }
}

#[cfg(any(mobile, test))]
pub fn build_frame(session: &str, sequence: u32, payload: &[u8]) -> Result<Vec<u8>, String> {
    let session = parse_session_id(session).ok_or_else(|| "invalid session".to_string())?;
    if payload.len() > MAX_PAYLOAD {
        return Err("hifi frame too large".into());
    }
    if payload.len() % 2 != 0 {
        return Err("hifi pcm16 payload must be even".into());
    }
    let mut frame = Vec::with_capacity(HEADER_LEN + payload.len());
    frame.extend_from_slice(MAGIC);
    frame.extend_from_slice(&session);
    frame.extend_from_slice(&sequence.to_be_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}

pub fn parse_frame(data: &[u8]) -> Result<HiFiFrame<'_>, &'static str> {
    if data.len() < HEADER_LEN {
        return Err("too_short");
    }
    if &data[0..4] != MAGIC {
        return Err("bad_magic");
    }
    let payload = &data[HEADER_LEN..];
    if payload.len() > MAX_PAYLOAD || payload.len() % 2 != 0 {
        return Err("bad_payload");
    }
    let mut session = [0u8; 16];
    session.copy_from_slice(&data[4..20]);
    let sequence = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    Ok(HiFiFrame { session, sequence, payload })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";

    #[test]
    fn round_trip_frame() {
        let frame = build_frame(SESSION, 7, &[1, 0, 2, 0, 3, 0]).unwrap();
        let parsed = parse_frame(&frame).unwrap();
        assert_eq!(parsed.session_string(), SESSION);
        assert_eq!(parsed.sequence, 7);
        assert_eq!(parsed.payload, &[1, 0, 2, 0, 3, 0]);
        assert_eq!(parse_frame(b"SK01").unwrap_err(), "too_short");
        assert!(build_frame(SESSION, 0, &[1]).is_err());
        let mut bad = frame;
        bad[0] = b'X';
        assert_eq!(parse_frame(&bad).unwrap_err(), "bad_magic");
    }
}
