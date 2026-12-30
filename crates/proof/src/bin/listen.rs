//! An independent ear: records what really comes out of a silent output and says how loud it is, twice a second.
//!   listen "Steam Streaming Speakers" SECONDS [FILE.wav]
//! It refuses the default output, and it knows nothing about the app.
use std::{io::Write, time::{Duration, Instant}};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::*,
        System::Com::*,
    },
    core::*,
};

/// K-weighting as in ITU-R BS.1770 at 48 kHz.
#[derive(Default)]
struct Weigh([[f64; 4]; 2]);
impl Weigh {
    fn step(&mut self, c: usize, x: f64) -> f64 {
        let z = &mut self.0[c];
        let w = x + 1.69065929318241 * z[0] - 0.73248077421585 * z[1];
        let y = 1.53512485958697 * w - 2.69169618940638 * z[0] + 1.19839281085285 * z[1];
        (z[1], z[0]) = (z[0], w);
        let v = y + 1.99004745483398 * z[2] - 0.99007225036621 * z[3];
        let o = v - 2.0 * z[2] + z[3];
        (z[3], z[2]) = (z[2], v);
        o * o
    }
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (name, secs) = (&a[0], a[1].parse::<f64>().expect("seconds"));
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut dev = None;
        for i in 0..all.GetCount()? {
            let d = all.Item(i)?;
            if d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string().contains(name.as_str()) {
                dev = Some(d);
            }
        }
        let dev = dev.expect("no such output");
        let id = dev.GetId()?.to_string().unwrap();
        for r in [eConsole, eMultimedia, eCommunications] {
            assert!(en.GetDefaultAudioEndpoint(eRender, r).and_then(|d| d.GetId()).map(|i| i.to_string().unwrap() != id).unwrap_or(true), "that output is the default, somebody could hear it");
        }
        let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 384000, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        let conv = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        // A silent stream of our own keeps the output running, so the recording has no holes.
        let hold: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        hold.Initialize(AUDCLNT_SHAREMODE_SHARED, conv | AUDCLNT_STREAMFLAGS_NOPERSIST, 2_000_000, 0, &f, None)?;
        let (n, out): (u32, IAudioRenderClient) = (hold.GetBufferSize()?, hold.GetService()?);
        let fill = || -> Result<()> {
            let k = n - hold.GetCurrentPadding()?;
            if k > 0 {
                out.GetBuffer(k)?;
                out.ReleaseBuffer(k, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            }
            Ok(())
        };
        fill()?;
        let rec: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        rec.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | conv, 5_000_000, 0, &f, None)?;
        let cap: IAudioCaptureClient = rec.GetService()?;
        hold.Start()?;
        rec.Start()?;
        let (t0, mut k, mut e, mut peak, mut m, mut wav) = (Instant::now(), Weigh::default(), 0f64, 0f32, 0usize, Vec::<f32>::new());
        while t0.elapsed().as_secs_f64() < secs {
            fill()?;
            while cap.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut fl) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.GetBuffer(&mut p, &mut n, &mut fl, None, None)?;
                let silent = fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let x = std::slice::from_raw_parts(p as *const f32, n as usize * 2);
                for s in x.chunks_exact(2) {
                    for c in 0..2 {
                        let v = if silent { 0.0 } else { s[c] };
                        e += k.step(c, v as f64);
                        peak = peak.max(v.abs());
                        if a.len() > 2 {
                            wav.push(v);
                        }
                    }
                    m += 1;
                    if m == 24000 {
                        println!("{:6.1} s  {:6.1} LUFS  peak {:6.1} dB", t0.elapsed().as_secs_f64(), -0.691 + 10.0 * (e / 24000.0).max(1e-12).log10(), 20.0 * peak.max(1e-6).log10());
                        let _ = std::io::stdout().flush();
                        (e, peak, m) = (0.0, 0.0, 0);
                    }
                }
                cap.ReleaseBuffer(n)?;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        if let Some(p) = a.get(2) {
            let mut b = vec![];
            let len = wav.len() as u32 * 4;
            b.extend(b"RIFF");
            b.extend((len + 36).to_le_bytes());
            b.extend(b"WAVEfmt ");
            for v in [16u32, 3 | 2 << 16, 48000, 384000, 8 | 32 << 16] {
                b.extend(v.to_le_bytes());
            }
            b.extend(b"data");
            b.extend(len.to_le_bytes());
            wav.iter().for_each(|v| b.extend(v.to_le_bytes()));
            std::fs::write(p, b).expect("the file can't be written");
        }
    }
    Ok(())
}
