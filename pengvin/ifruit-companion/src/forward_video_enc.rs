// SPDX-License-Identifier: GPL-3.0-or-later
//! Low-latency Annex-B H.264 encoder backed by the bundled `openh264` crate.

use openh264::{
    OpenH264API,
    encoder::{
        BitRate, Encoder, EncoderConfig, FrameRate, FrameType, IntraFramePeriod, RateControlMode,
        SpsPpsStrategy, UsageType,
    },
    formats::{RgbaSliceU8, YUVBuffer},
};

const DEFAULT_BITRATE_BPS: u32 = 2_500_000;
const DEFAULT_FPS: f32 = 60.0;
const DEFAULT_INTRA_PERIOD: u32 = 60;

pub struct ForwardH264Encoder {
    encoder: Encoder,
    yuv: YUVBuffer,
    buf: Vec<u8>,
    width: usize,
    height: usize,
}

impl ForwardH264Encoder {
    pub fn new(width: usize, height: usize) -> Option<Self> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return None;
        }
        let config = EncoderConfig::new()
            .usage_type(UsageType::CameraVideoRealTime)
            .rate_control_mode(RateControlMode::Bitrate)
            .bitrate(BitRate::from_bps(DEFAULT_BITRATE_BPS))
            .max_frame_rate(FrameRate::from_hz(DEFAULT_FPS))
            .sps_pps_strategy(SpsPpsStrategy::ConstantId)
            .intra_frame_period(IntraFramePeriod::from_num_frames(DEFAULT_INTRA_PERIOD))
            .skip_frames(false)
            .debug(false)
            .num_threads(2);
        let encoder = Encoder::with_api_config(OpenH264API::from_source(), config).ok()?;
        Some(Self {
            encoder,
            yuv: YUVBuffer::new(width, height),
            buf: Vec::with_capacity(64 * 1024),
            width,
            height,
        })
    }

    pub fn encode_rgba(&mut self, rgba: &[u8], force_idr: bool) -> Option<(&[u8], bool)> {
        let expected = self.width.checked_mul(self.height)?.checked_mul(4)?;
        if rgba.len() != expected {
            return None;
        }
        self.yuv
            .read_rgba8(RgbaSliceU8::new(rgba, (self.width, self.height)));
        if force_idr {
            self.encoder.force_intra_frame();
        }
        let bitstream = self.encoder.encode(&self.yuv).ok()?;
        let frame_type = bitstream.frame_type();
        if matches!(frame_type, FrameType::Skip | FrameType::Invalid) {
            return None;
        }
        self.buf.clear();
        bitstream.write_vec(&mut self.buf);
        if self.buf.is_empty() {
            return None;
        }
        let is_keyframe = matches!(frame_type, FrameType::IDR | FrameType::I);
        Some((&self.buf, is_keyframe))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openh264::{decoder::Decoder, formats::YUVSource};

    fn make_moving_frame(w: usize, h: usize, tick: usize) -> Vec<u8> {
        let mut rgba = vec![0u8; w * h * 4];
        let bar_x = (tick * 24) % w;
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) * 4;
                let in_bar = (x + w - bar_x) % w < 48;
                let tile = (((x / 32) + (y / 32)) % 2) as u8 * 48;
                rgba[idx] = if in_bar {
                    240
                } else {
                    (((x * 255) / w) as u8).saturating_add(tile)
                };
                rgba[idx + 1] = if in_bar {
                    180
                } else {
                    (((y * 255) / h) as u8).saturating_add(tile)
                };
                rgba[idx + 2] = if in_bar { 40 } else { 96 + tile };
                rgba[idx + 3] = 255;
            }
        }
        rgba
    }

    fn verify_round_trip(w: usize, h: usize) {
        let mut enc = ForwardH264Encoder::new(w, h).expect("create openh264 encoder");
        let mut dec = Decoder::new().expect("create openh264 decoder");

        let (idr_bytes, is_kf0) = enc
            .encode_rgba(&make_moving_frame(w, h, 0), true)
            .expect("encode IDR");
        assert!(is_kf0, "first frame must be keyframe");
        assert!(
            idr_bytes.starts_with(&[0, 0, 0, 1]) || idr_bytes.starts_with(&[0, 0, 1]),
            "expected Annex-B start code"
        );
        let idr_len = idr_bytes.len();
        let decoded0 = dec
            .decode(idr_bytes)
            .expect("decode IDR")
            .expect("IDR picture");
        assert_eq!(decoded0.dimensions(), (w, h));

        let mut p_len = 0;
        for t in 1..=5 {
            let (p_bytes, is_kf) = enc
                .encode_rgba(&make_moving_frame(w, h, t), false)
                .expect("encode P-frame");
            assert!(!is_kf, "frame {t} should be a P-frame");
            p_len = p_bytes.len();
            let decoded = dec
                .decode(p_bytes)
                .expect("decode P-frame")
                .expect("P picture");
            assert_eq!(decoded.dimensions(), (w, h));
        }
        assert!(
            p_len < idr_len,
            "expected P-frame ({p_len}) smaller than IDR ({idr_len})"
        );

        let (forced_bytes, forced_kf) = enc
            .encode_rgba(&make_moving_frame(w, h, 6), true)
            .expect("encode forced IDR");
        assert!(forced_kf, "force_idr must emit a keyframe");
        let decoded_forced = dec
            .decode(forced_bytes)
            .expect("decode forced IDR")
            .expect("forced IDR picture");
        assert_eq!(decoded_forced.dimensions(), (w, h));
    }

    #[test]
    fn encodes_and_decodes_512x1024_and_512x512() {
        verify_round_trip(512, 1024);
        verify_round_trip(512, 512);
    }

    #[test]
    fn rejects_odd_or_zero_dimensions() {
        assert!(ForwardH264Encoder::new(0, 512).is_none());
        assert!(ForwardH264Encoder::new(511, 512).is_none());
    }
}
