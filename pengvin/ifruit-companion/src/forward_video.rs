// SPDX-License-Identifier: GPL-3.0-or-later
//! Wire framing and adaptive codec policy for optional forward H.264 video (`IFV1`)
//! and backward-compatible `IFCA` v2 audio flags.

pub const IFV1_MAGIC: [u8; 4] = *b"IFV1";
pub const IFV1_HEADER_LEN: usize = 24;
pub const MAX_FRAME_PAYLOAD: usize = 2 << 20;

pub const FLAG_KEYFRAME: u16 = 1 << 0;
pub const FLAG_ANNEX_B: u16 = 1 << 1;
pub const FLAG_CAMERA_MODE: u16 = 1 << 2;

#[allow(dead_code)]
pub const IFCA_FLAG_SPEECH_ACTIVE: u16 = 1 << 0;
#[allow(dead_code)]
pub const IFCA_FLAG_CODEC_OPUS: u16 = 1 << 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ForwardCodec {
    Jpeg = 0,
    H264 = 1,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AudioCodec {
    Pcm16 = 0,
    Opus = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ifv1Header {
    pub flags: u16,
    pub codec: ForwardCodec,
    pub route_id: u32,
    pub pts_us: u64,
    pub payload_len: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    Truncated,
    BadMagic,
    UnknownCodec(u8),
    InvalidLength(u32),
}

impl Ifv1Header {
    #[allow(dead_code)]
    pub fn is_keyframe(self) -> bool {
        self.flags & FLAG_KEYFRAME != 0
    }

    pub fn encode(self) -> [u8; IFV1_HEADER_LEN] {
        let mut out = [0u8; IFV1_HEADER_LEN];
        out[0..4].copy_from_slice(&IFV1_MAGIC);
        out[4..6].copy_from_slice(&self.flags.to_le_bytes());
        out[6] = self.codec as u8;
        out[7] = 0;
        out[8..12].copy_from_slice(&self.route_id.to_le_bytes());
        out[12..20].copy_from_slice(&self.pts_us.to_le_bytes());
        out[20..24].copy_from_slice(&self.payload_len.to_le_bytes());
        out
    }

    #[allow(dead_code)]
    pub fn decode(raw: &[u8]) -> Result<Self, FrameError> {
        if raw.len() < IFV1_HEADER_LEN {
            return Err(FrameError::Truncated);
        }
        if raw[0..4] != IFV1_MAGIC {
            return Err(FrameError::BadMagic);
        }
        let codec = match raw[6] {
            0 => ForwardCodec::Jpeg,
            1 => ForwardCodec::H264,
            other => return Err(FrameError::UnknownCodec(other)),
        };
        let payload_len = u32::from_le_bytes([raw[20], raw[21], raw[22], raw[23]]);
        if payload_len == 0 || payload_len as usize > MAX_FRAME_PAYLOAD {
            return Err(FrameError::InvalidLength(payload_len));
        }
        Ok(Self {
            flags: u16::from_le_bytes([raw[4], raw[5]]),
            codec,
            route_id: u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]),
            pts_us: u64::from_le_bytes([
                raw[12], raw[13], raw[14], raw[15], raw[16], raw[17], raw[18], raw[19],
            ]),
            payload_len,
        })
    }
}

pub fn encode_frame_packet(header: Ifv1Header, payload: &[u8]) -> Result<Vec<u8>, FrameError> {
    if payload.is_empty() || payload.len() > MAX_FRAME_PAYLOAD {
        return Err(FrameError::InvalidLength(payload.len() as u32));
    }
    let mut hdr = header;
    hdr.payload_len = payload.len() as u32;
    let mut out = Vec::with_capacity(IFV1_HEADER_LEN + payload.len());
    out.extend_from_slice(&hdr.encode());
    out.extend_from_slice(payload);
    Ok(out)
}

#[allow(dead_code)]
pub fn decode_frame_packet(packet: &[u8]) -> Result<(Ifv1Header, &[u8]), FrameError> {
    let hdr = Ifv1Header::decode(packet)?;
    let end = IFV1_HEADER_LEN + hdr.payload_len as usize;
    if packet.len() < end {
        return Err(FrameError::Truncated);
    }
    Ok((hdr, &packet[IFV1_HEADER_LEN..end]))
}

#[allow(dead_code)]
pub fn audio_codec_from_flags(flags: u16) -> AudioCodec {
    if flags & IFCA_FLAG_CODEC_OPUS != 0 {
        AudioCodec::Opus
    } else {
        AudioCodec::Pcm16
    }
}

#[allow(dead_code)]
pub fn encode_ifca_flags(speech_active: bool, codec: AudioCodec) -> u16 {
    let mut flags = 0u16;
    if speech_active {
        flags |= IFCA_FLAG_SPEECH_ACTIVE;
    }
    if codec == AudioCodec::Opus {
        flags |= IFCA_FLAG_CODEC_OPUS;
    }
    flags
}

/// Hysteresis policy that keeps static screens on sharp JPEG and switches to H.264 during motion.
#[derive(Debug, Default)]
pub struct CodecPolicy {
    current: Option<ForwardCodec>,
}

impl CodecPolicy {
    pub fn select_codec(
        &mut self,
        camera_active: bool,
        motion_fps: u32,
        client_supports_avc: bool,
        consecutive_drops: u32,
    ) -> ForwardCodec {
        if !client_supports_avc || consecutive_drops >= 3 {
            self.current = Some(ForwardCodec::Jpeg);
            return ForwardCodec::Jpeg;
        }
        let next = match self.current.unwrap_or(ForwardCodec::Jpeg) {
            ForwardCodec::Jpeg => {
                if camera_active || motion_fps >= 18 {
                    ForwardCodec::H264
                } else {
                    ForwardCodec::Jpeg
                }
            }
            ForwardCodec::H264 => {
                if camera_active || motion_fps >= 12 {
                    ForwardCodec::H264
                } else {
                    ForwardCodec::Jpeg
                }
            }
        };
        self.current = Some(next);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_reject_corrupt_packets() {
        let hdr = Ifv1Header {
            flags: FLAG_KEYFRAME | FLAG_ANNEX_B | FLAG_CAMERA_MODE,
            codec: ForwardCodec::H264,
            route_id: 7,
            pts_us: 987_654,
            payload_len: 0,
        };
        let payload = [0x00, 0x00, 0x00, 0x01, 0x65, 0x88];
        let pkt = encode_frame_packet(hdr, &payload).unwrap();
        let (decoded, body) = decode_frame_packet(&pkt).unwrap();
        assert!(decoded.is_keyframe());
        assert_eq!(decoded.codec, ForwardCodec::H264);
        assert_eq!(decoded.route_id, 7);
        assert_eq!(decoded.pts_us, 987_654);
        assert_eq!(body, &payload);

        assert_eq!(decode_frame_packet(&pkt[..10]), Err(FrameError::Truncated));
        assert_eq!(
            decode_frame_packet(&pkt[..pkt.len() - 1]),
            Err(FrameError::Truncated)
        );
        let mut bad = pkt.clone();
        bad[0] = b'X';
        assert_eq!(decode_frame_packet(&bad), Err(FrameError::BadMagic));
        let mut bad_codec = pkt;
        bad_codec[6] = 4;
        assert_eq!(
            decode_frame_packet(&bad_codec),
            Err(FrameError::UnknownCodec(4))
        );
    }

    #[test]
    fn codec_hysteresis_and_drop_fallback() {
        let mut policy = CodecPolicy::default();
        assert_eq!(policy.select_codec(false, 10, true, 0), ForwardCodec::Jpeg);
        assert_eq!(policy.select_codec(false, 20, true, 0), ForwardCodec::H264);
        assert_eq!(policy.select_codec(false, 14, true, 0), ForwardCodec::H264);
        assert_eq!(policy.select_codec(false, 10, true, 0), ForwardCodec::Jpeg);
        assert_eq!(policy.select_codec(true, 0, true, 0), ForwardCodec::H264);
        assert_eq!(policy.select_codec(true, 30, true, 3), ForwardCodec::Jpeg);
        assert_eq!(policy.select_codec(true, 30, false, 0), ForwardCodec::Jpeg);
    }

    #[test]
    fn ifca_v2_flags_preserve_v1_pcm16() {
        assert_eq!(audio_codec_from_flags(0), AudioCodec::Pcm16);
        assert_eq!(
            audio_codec_from_flags(IFCA_FLAG_SPEECH_ACTIVE),
            AudioCodec::Pcm16
        );
        let opus_flags = encode_ifca_flags(true, AudioCodec::Opus);
        assert_eq!(
            opus_flags & IFCA_FLAG_SPEECH_ACTIVE,
            IFCA_FLAG_SPEECH_ACTIVE
        );
        assert_eq!(audio_codec_from_flags(opus_flags), AudioCodec::Opus);
    }
}
