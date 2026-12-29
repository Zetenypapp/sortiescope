//! Writes an MP4 with the encoder that comes with Windows, on the graphics card where it can.
use std::path::Path;
use windows::core::{Result, HSTRING};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

pub struct Video {
    out: IMFSinkWriter,
    stream: u32,
    size: [usize; 2],
    rate: u32,
    n: i64,
}

impl Video {
    pub fn new(path: &Path, size: [u32; 2], rate: u32) -> Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let mut how = None;
            MFCreateAttributes(&mut how, 1)?;
            let how = how.unwrap();
            how.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            let out = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &how)?;
            let kind = |sub| -> Result<IMFMediaType> {
                let k = MFCreateMediaType()?;
                k.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                k.SetGUID(&MF_MT_SUBTYPE, sub)?;
                k.SetUINT64(&MF_MT_FRAME_SIZE, (size[0] as u64) << 32 | size[1] as u64)?;
                k.SetUINT64(&MF_MT_FRAME_RATE, (rate as u64) << 32 | 1)?;
                k.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
                k.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                // Without these a player may guess other colours.
                k.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                k.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                k.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                k.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                Ok(k)
            };
            let to = kind(&MFVideoFormat_H264)?;
            let bits = (size[0] as f64 * size[1] as f64 * rate as f64 * 0.2).clamp(8e6, 120e6);
            to.SetUINT32(&MF_MT_AVG_BITRATE, bits as u32)?;
            to.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            let stream = out.AddStream(&to)?;
            out.SetInputMediaType(stream, &kind(&MFVideoFormat_NV12)?, None)?;
            out.BeginWriting()?;
            Ok(Self { out, stream, size: size.map(|s| s as usize), rate, n: 0 })
        }
    }

    /// `rgba` holds rows of `row` bytes.
    pub fn add(&mut self, rgba: &[u8], row: usize) -> Result<()> {
        let [w, h] = self.size;
        let long = w * h * 3 / 2;
        unsafe {
            let b = MFCreateMemoryBuffer(long as u32)?;
            let mut to = std::ptr::null_mut();
            b.Lock(&mut to, None, None)?;
            nv12(rgba, row, w, h, std::slice::from_raw_parts_mut(to, long));
            b.Unlock()?;
            b.SetCurrentLength(long as u32)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&b)?;
            // Counted from the start, so rounding never adds up.
            let at = |n: i64| n * 10_000_000 / self.rate as i64;
            s.SetSampleTime(at(self.n))?;
            s.SetSampleDuration(at(self.n + 1) - at(self.n))?;
            self.out.WriteSample(self.stream, &s)?;
        }
        self.n += 1;
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        unsafe { self.out.Finalize() }
    }
}

/// Brightness for every pixel, colour for every four (BT.709, 16 to 235). Sizes are even.
fn nv12(rgba: &[u8], row: usize, w: usize, h: usize, out: &mut [u8]) {
    let (light, color) = out.split_at_mut(w * h);
    // Pairs of rows, shared out among a few threads.
    let many = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let part = (h / 2).div_ceil(many);
    std::thread::scope(|s| {
        for (k, (light, color)) in light.chunks_mut(w * 2 * part).zip(color.chunks_mut(w * part)).enumerate() {
            s.spawn(move || {
                for (j, (light, color)) in light.chunks_exact_mut(w * 2).zip(color.chunks_exact_mut(w)).enumerate() {
                    let y = (k * part + j) * 2;
                    let rows = [&rgba[y * row..][..w * 4], &rgba[(y + 1) * row..][..w * 4]];
                    for (r, light) in rows.iter().zip(light.chunks_exact_mut(w)) {
                        for (p, l) in r.chunks_exact(4).zip(light) {
                            *l = ((p[0] as u32 * 11966 + p[1] as u32 * 40254 + p[2] as u32 * 4064 + (16 << 16) + 32768) >> 16) as u8;
                        }
                    }
                    for (x, c) in color.chunks_exact_mut(2).enumerate() {
                        let sum = |i: usize| (rows[0][x * 8 + i] as i32 + rows[0][x * 8 + 4 + i] as i32 + rows[1][x * 8 + i] as i32 + rows[1][x * 8 + 4 + i] as i32) as i64;
                        let (r, g, b) = (sum(0), sum(1), sum(2));
                        c[0] = ((-6596 * r - 22189 * g + 28785 * b + (128 << 18) + 131_072) >> 18).clamp(16, 240) as u8;
                        c[1] = ((28785 * r - 26145 * g - 2640 * b + (128 << 18) + 131_072) >> 18).clamp(16, 240) as u8;
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn colours_become_what_a_player_expects() {
        let of = |p: [u8; 4]| { let mut out = vec![0; 6 * 4 * 3 / 2]; super::nv12(&[p; 7 * 4].concat(), 28, 6, 4, &mut out); assert!(out[..24].iter().all(|v| *v == out[0])); [out[0], out[24], out[25]] };
        assert_eq!(of([0, 0, 0, 255]), [16, 128, 128]);
        assert_eq!(of([255, 255, 255, 255]), [235, 128, 128]);
        assert_eq!(of([255, 0, 0, 255]), [63, 102, 240]);
        assert_eq!(of([0, 0, 255, 255]), [32, 240, 118]);
    }
}
