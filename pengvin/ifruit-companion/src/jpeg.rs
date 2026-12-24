//! Optional system TurboJPEG. The compressor and its buffer live on the encoder thread.
use super::{HEIGHT, RGBA_BYTES, WIDTH};
use libloading::Library;
use std::ffi::{c_int, c_ulong, c_void};
use std::ptr::NonNull;

type Handle = *mut c_void;
type Destroy = unsafe extern "C" fn(Handle) -> c_int;
type Compress = unsafe extern "C" fn(
    Handle,
    *const u8,
    c_int,
    c_int,
    c_int,
    c_int,
    *mut *mut u8,
    *mut c_ulong,
    c_int,
    c_int,
    c_int,
) -> c_int;
const RGBA: c_int = 7;
const SUBSAMP_444: c_int = 0;
const SUBSAMP_420: c_int = 2;
const NO_REALLOC: c_int = 1024;
const FASTDCT: c_int = 2048;

pub(super) struct Turbo {
    _library: Library,
    handle: NonNull<c_void>,
    compress: Compress,
    destroy: Destroy,
    buffer: Vec<u8>,
}

impl Turbo {
    pub fn new() -> Option<Self> {
        // SAFETY: use the versioned system ABI and keep the library alive until
        // after destroying the compressor. Function signatures follow turbojpeg.h.
        unsafe {
            let lib = Library::new("libturbojpeg.so.0").ok()?;
            let init = *lib
                .get::<unsafe extern "C" fn() -> Handle>(b"tjInitCompress")
                .ok()?;
            let size = *lib
                .get::<unsafe extern "C" fn(c_int, c_int, c_int) -> c_ulong>(b"tjBufSize")
                .ok()?;
            let destroy = *lib.get::<Destroy>(b"tjDestroy").ok()?;
            let compress = *lib.get::<Compress>(b"tjCompress2").ok()?;
            let bytes = size(WIDTH as _, HEIGHT as _, SUBSAMP_444) as usize;
            if bytes == 0 || bytes > RGBA_BYTES * 4 {
                return None;
            }
            Some(Self {
                _library: lib,
                handle: NonNull::new(init())?,
                compress,
                destroy,
                buffer: vec![0; bytes],
            })
        }
    }

    pub fn encode(&mut self, rgba: &[u8], quality: u8) -> Option<&[u8]> {
        if rgba.len() != RGBA_BYTES {
            return None;
        }
        let mut dest = self.buffer.as_mut_ptr();
        let mut bytes = self.buffer.len() as c_ulong;
        // SAFETY: tightly packed width*height*4 input, worst-case output storage
        // from tjBufSize, NO_REALLOC prevents the C library owning the Vec.
        let rc = unsafe {
            (self.compress)(
                self.handle.as_ptr(),
                rgba.as_ptr(),
                WIDTH as _,
                0,
                HEIGHT as _,
                RGBA,
                &mut dest,
                &mut bytes,
                SUBSAMP_420,
                quality.into(),
                NO_REALLOC | FASTDCT,
            )
        };
        if rc != 0 || dest != self.buffer.as_mut_ptr() {
            return None;
        }
        self.buffer.get(..bytes as usize)
    }
}

impl Drop for Turbo {
    fn drop(&mut self) {
        // SAFETY: this instance uniquely owns the initialized handle.
        unsafe {
            (self.destroy)(self.handle.as_ptr());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_rgba_keeps_dimensions_and_channels() {
        let Some(mut encoder) = Turbo::new() else {
            return;
        };
        let pixels = [220, 96, 16, 0].repeat(RGBA_BYTES / 4);
        assert!(encoder.encode(&pixels[1..], 80).is_none());
        let image = image::load_from_memory(encoder.encode(&pixels, 80).unwrap())
            .unwrap()
            .to_rgb8();
        assert_eq!(image.dimensions(), (WIDTH, HEIGHT));
        for (&value, want) in image.get_pixel(128, 512).0.iter().zip([220, 96, 16]) {
            assert!(value.abs_diff(want) <= 3);
        }
    }

    #[test]
    #[ignore = "set IFRUIT_FRAME to a 512x1024 frame for local timing"]
    fn compare_encoders() {
        let rgba = image::open(std::env::var("IFRUIT_FRAME").unwrap())
            .unwrap()
            .to_rgba8();
        let mut encoder = super::super::FrameEncoder::new();
        assert!(encoder.turbo.is_some());
        for name in ["TurboJPEG", "image"] {
            let start = std::time::Instant::now();
            for _ in 0..100 {
                std::hint::black_box(encoder.compress(&rgba, 80).unwrap());
            }
            eprintln!("{name} per frame {:?}", start.elapsed() / 100);
            encoder.turbo = None;
        }
    }
}
