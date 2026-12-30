use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::Com::*,
    },
    core::Result,
};
const N: usize = 2048;
type Bands = [f32; 7];
fn bands(samples: &[f32; N], rate: f32) -> Bands {
    let mut a = [(0f32, 0f32); N];
    for (i, v) in samples.iter().enumerate() {
        let window = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos();
        a[i.reverse_bits() >> (usize::BITS - N.ilog2())].0 = v * window;
    }
    let mut k = 2;
    while k <= N {
        let (s, c) = (-std::f32::consts::TAU / k as f32).sin_cos();
        for chunk in a.chunks_mut(k) {
            let (mut x, mut y) = (1., 0.);
            for j in 0..k / 2 {
                let (p, q) = chunk[j + k / 2];
                let (u, v) = (p * x - q * y, p * y + q * x);
                let (l, r) = chunk[j];
                chunk[j] = (l + u, r + v);
                chunk[j + k / 2] = (l - u, r - v);
                (x, y) = (x * c - y * s, x * s + y * c);
            }
        }
        k *= 2;
    }
    let mut result = [0f32; 7];
    for (i, &(x, y)) in a.iter().enumerate().take(N / 2).skip(1) {
        let f = i as f32 * rate / N as f32;
        let j = [100., 220., 480., 1050., 2300., 5100., 15000.].partition_point(|v| *v < f);
        if j < 7 {
            result[j] += x * x + y * y;
        }
    }
    result.map(|v| ((20. * (v.sqrt() * 3.26 / N as f32).log10() + 64.) / 59.).clamp(0., 1.))
}
#[derive(Default)]
pub struct Spectrum {
    active: AtomicBool,
    value: Mutex<Bands>,
}
impl Spectrum {
    pub fn start() -> Arc<Self> {
        let state = Arc::new(Self::default());
        let inner = state.clone();
        thread::spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            while Arc::strong_count(&inner) > 1 {
                if inner.active.load(Ordering::Relaxed) {
                    let failed = inner.listen().is_err();
                    *inner.value.lock().unwrap() = [0.; 7];
                    if failed {
                        thread::sleep(Duration::from_millis(800));
                    }
                } else {
                    thread::sleep(Duration::from_millis(100));
                }
            }
            CoUninitialize();
        });
        state
    }
    pub fn read(&self, on: bool) -> Bands {
        self.active.store(on, Ordering::Relaxed);
        if on {
            *self.value.lock().unwrap()
        } else {
            [0.; 7]
        }
    }
    fn listen(&self) -> Result<()> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let endpoint = || devices.GetDefaultAudioEndpoint(eRender, eMultimedia);
            let device = endpoint()?;
            let id = |d: &IMMDevice| -> Result<Vec<u16>> {
                let p = d.GetId()?;
                let v = p.as_wide().to_vec();
                CoTaskMemFree(Some(p.0.cast()));
                Ok(v)
            };
            let initial = id(&device)?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let f = *format;
            let tag = if f.wFormatTag == 65534 && f.cbSize >= 22 {
                format.cast::<u8>().add(24).cast::<u16>().read_unaligned()
            } else {
                f.wFormatTag
            };
            let stride = f.nBlockAlign as usize;
            let width = f.wBitsPerSample as usize / 8;
            let init = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                1000000,
                0,
                format,
                None,
            );
            CoTaskMemFree(Some(format.cast()));
            init?;
            if !matches!((tag, width), (3, 4) | (1, 2..=4)) || stride < width || f.nChannels == 0 {
                return Err(E_FAIL.into());
            }
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            let mut samples = [0.; N];
            let mut levels = [0f32; 7];
            let mut check = Instant::now();
            let mut last = check;
            let mut muted =
                volume.GetMute()?.as_bool() || volume.GetMasterVolumeLevelScalar()? < 0.0001;
            let mut mute_check = check;
            while self.active.load(Ordering::Relaxed) {
                if check.elapsed().as_millis() > 500 {
                    if id(&endpoint()?)? != initial {
                        break;
                    }
                    check = Instant::now();
                }
                if mute_check.elapsed().as_millis() > 75 {
                    muted = volume.GetMute()?.as_bool()
                        || volume.GetMasterVolumeLevelScalar()? < 0.0001;
                    mute_check = Instant::now();
                }
                let mut fresh = false;
                while capture.GetNextPacketSize()? > 0 {
                    let (mut ptr, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                    capture.GetBuffer(&mut ptr, &mut count, &mut flags, None, None)?;
                    let n = N.min(count as usize);
                    samples.rotate_left(n);
                    for (i, dst) in samples[N - n..].iter_mut().enumerate() {
                        *dst = 0.;
                        if muted
                            || ptr.is_null()
                            || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0
                        {
                            continue;
                        }
                        let base = ptr.add((i + count as usize - n) * stride);
                        for c in 0..(stride / width).min(2) {
                            let p = base.add(c * width);
                            let v = match (tag, width) {
                                (3, _) => p.cast::<f32>().read_unaligned(),
                                (_, 2) => p.cast::<i16>().read_unaligned() as f32 / 32768.,
                                (_, 3) => {
                                    i32::from_le_bytes([0, *p, *p.add(1), *p.add(2)]) as f32
                                        / 2147483648.
                                }
                                _ => p.cast::<i32>().read_unaligned() as f32 / 2147483648.,
                            };
                            if v.is_finite() {
                                *dst += v / (stride / width).min(2) as f32;
                            }
                        }
                    }
                    capture.ReleaseBuffer(count)?;
                    fresh = true;
                }
                if fresh {
                    last = Instant::now();
                }
                if fresh || last.elapsed().as_millis() > 30 || muted {
                    let raw = if fresh && !muted {
                        bands(&samples, f.nSamplesPerSec as f32)
                    } else {
                        samples.fill(0.);
                        [0.; 7]
                    };
                    for (i, v) in levels.iter_mut().enumerate() {
                        *v += (raw[i] - *v) * if raw[i] > *v { 0.57 } else { 0.15 };
                        if *v < 0.003 {
                            *v = 0.;
                        }
                    }
                    *self.value.lock().unwrap() = levels;
                }
                thread::sleep(Duration::from_millis(12));
            }
            client.Stop()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_bins_and_silence() {
        assert_eq!(bands(&[0.; N], 48000.), [0.; 7]);
        for rate in [44100., 48000., 96000.] {
            for (bin, hz) in [65., 150., 330., 710., 1600., 3550., 8600.]
                .iter()
                .enumerate()
            {
                let v = bands(
                    &std::array::from_fn(|i| {
                        (std::f32::consts::TAU * i as f32 * hz / rate).sin() * 0.35
                    }),
                    rate,
                );
                assert_eq!(
                    v.iter()
                        .enumerate()
                        .max_by(|a, b| a.1.total_cmp(b.1))
                        .unwrap()
                        .0,
                    bin
                );
            }
        }
    }
    #[test]
    #[ignore]
    fn default_output() {
        let s = Arc::new(Spectrum::default());
        s.read(true);
        let stop = s.clone();
        let closer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(650));
            stop.read(false);
        });
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            s.listen().unwrap();
            closer.join().unwrap();
            CoUninitialize();
        }
    }
}
