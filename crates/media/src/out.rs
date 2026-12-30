//! Our own sounds reach a loudspeaker only through here, so this is also the one place that keeps a copy for tests quiet.
use base::{
    lab::lab,
    win::{Own, com, taken},
};
use std::time::Duration;
use windows::{
    Win32::{
        Devices::FunctionDiscovery::{PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName},
        Foundation::*,
        Media::Audio::{Endpoints::IAudioMeterInformation, *},
        System::{Com::*, Performance::*, Threading::*},
    },
    core::*,
};

/// Everything we make is 48 kHz stereo; Windows converts it for the output.
pub const RATE: u32 = 48_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
    /// It is the default for at least one of Windows' three purposes.
    pub default: bool,
}

fn devices() -> Result<IMMDeviceEnumerator> {
    com();
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn id_of(d: &IMMDevice) -> Result<String> {
    unsafe { Ok(taken(d.GetId()?)) }
}

/// Every output that is there right now.
pub fn outputs() -> Result<Vec<Output>> {
    unsafe {
        let e = devices()?;
        let defaults: Vec<String> = [eConsole, eMultimedia, eCommunications].iter().filter_map(|r| id_of(&e.GetDefaultAudioEndpoint(eRender, *r).ok()?).ok()).collect();
        let all = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut v = vec![];
        for i in 0..all.GetCount()? {
            let d = all.Item(i)?;
            let id = id_of(&d)?;
            let name = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName)).map(|n| n.to_string()).unwrap_or_default();
            v.push(Output { default: defaults.contains(&id), id, name });
        }
        Ok(v)
    }
}

/// Which output a sound of ours may go to. `wanted` is an endpoint id, `None` means the one the person hears.
/// In the test mode only the output named there counts, and never one that is a default: somebody could hear it.
pub fn allowed(wanted: Option<&str>) -> std::result::Result<String, String> {
    let l = lab();
    if l.on() {
        let name = l.output.as_deref().ok_or("no output was named")?;
        return pick(&outputs().map_err(|e| e.message())?, name, wanted);
    }
    if let Some(w) = wanted {
        return Ok(w.into());
    }
    unsafe { devices().and_then(|e| e.GetDefaultAudioEndpoint(eRender, eMultimedia)).and_then(|d| id_of(&d)).map_err(|e| e.message()) }
}
fn pick(all: &[Output], name: &str, wanted: Option<&str>) -> std::result::Result<String, String> {
    let o = all.iter().find(|o| o.name.contains(name)).ok_or("the output for tests isn't there")?;
    if o.default {
        return Err("the output for tests is in use as the default".into());
    }
    if wanted.is_some_and(|w| w != o.id) {
        return Err("that isn't the output for tests".into());
    }
    Ok(o.id.clone())
}

/// Bluetooth headphones sleep between sounds and swallow up to a second when they wake up.
pub fn is_bluetooth(id: &str) -> bool {
    let read = || unsafe { devices()?.GetDevice(&HSTRING::from(id))?.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_EnumeratorName) };
    read().is_ok_and(|v| v.to_string().starts_with("BTH"))
}

/// The level of everything that plays on an output, 0 to 1.
pub struct Meter(IAudioMeterInformation);
impl Meter {
    pub fn now(&self) -> f32 {
        unsafe { self.0.GetPeakValue().unwrap_or(0.0) }
    }
}
pub fn meter(id: &str) -> Result<Meter> {
    unsafe { Ok(Meter(devices()?.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)?)) }
}

/// Windows' precise clock, in units of 100 ns. The same for all programs.
pub fn clock() -> u64 {
    let (mut q, mut f) = (0i64, 1i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut q);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    (q as i128 * 10_000_000 / f.max(1) as i128) as u64
}

/// One open stream.
pub struct Stream {
    client: IAudioClient,
    render: IAudioRenderClient,
    ready: Option<Own>,
    /// How much fits into Windows' buffer, in frames.
    pub size: u32,
}
impl Stream {
    /// `wake`: Windows wakes us for every step of 10 ms. Without it we look after the buffer ourselves, much less often.
    pub fn open(id: &str, buffer: Duration, wake: bool) -> Result<Stream> {
        let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        // Windows must not remember a volume for us: our clips have to come out exactly as loud as they were made.
        let mut flags = AUDCLNT_STREAMFLAGS_NOPERSIST | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if wake {
            flags |= AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
        }
        unsafe {
            let client: IAudioClient = devices()?.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)?;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, (buffer.as_nanos() / 100) as i64, 0, &f, None)?;
            let ready = if wake {
                let e = Own(CreateEventW(None, false, false, None)?);
                client.SetEventHandle(e.0)?;
                Some(e)
            } else {
                None
            };
            Ok(Stream { render: client.GetService()?, size: client.GetBufferSize()?, client, ready })
        }
    }
    /// Frames that are waiting to be played.
    pub fn queued(&self) -> Result<u32> {
        unsafe { self.client.GetCurrentPadding() }
    }
    /// Writes up to `most` frames (left, right, left, right …) and says how many it was.
    pub fn write(&self, most: u32, fill: impl FnOnce(&mut [f32])) -> Result<u32> {
        let n = (self.size - self.queued()?.min(self.size)).min(most);
        if n > 0 {
            unsafe {
                let p = self.render.GetBuffer(n)? as *mut f32;
                fill(std::slice::from_raw_parts_mut(p, n as usize * 2));
                self.render.ReleaseBuffer(n, 0)?;
            }
        }
        Ok(n)
    }
    pub fn start(&self) -> Result<()> {
        unsafe { self.client.Start() }
    }
    /// Cuts off whatever is still waiting.
    pub fn stop(&self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
    /// Waits until everything has been played, then stops. Windows still holds a step or two after the buffer is empty.
    pub fn finish(&self) {
        for _ in 0..100 {
            if self.queued().unwrap_or(0) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(25));
        self.stop();
    }
    /// The event of `wake`.
    pub fn ready(&self) -> HANDLE {
        self.ready.as_ref().map(|e| e.0).unwrap_or_default()
    }
    /// Our own slider in Windows' mixer, all the way up.
    pub fn full_volume(&self) {
        unsafe {
            if let Ok(v) = self.client.GetService::<ISimpleAudioVolume>() {
                let _ = v.SetMasterVolume(1.0, &GUID::zeroed());
                let _ = v.SetMute(false, &GUID::zeroed());
            }
        }
    }
}

/// Real-time priority for the thread that feeds a stream, as long as this value lives.
pub struct Fast(HANDLE);
impl Fast {
    pub fn new() -> Fast {
        let mut i = 0;
        Fast(unsafe { AvSetMmThreadCharacteristicsW(w!("Audio"), &mut i) }.unwrap_or_default())
    }
}
impl Default for Fast {
    fn default() -> Self {
        Self::new()
    }
}
impl Drop for Fast {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = AvRevertMmThreadCharacteristics(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_test_copy_never_reaches_an_output_somebody_hears() {
        let o = |id: &str, name: &str, default| Output { id: id.into(), name: name.into(), default };
        let all = [o("1", "Speakers (Real)", true), o("2", "Speakers (Silent One)", false)];
        assert_eq!(pick(&all, "Silent", None).unwrap(), "2");
        assert_eq!(pick(&all, "Silent", Some("2")).unwrap(), "2");
        assert!(pick(&all, "Silent", Some("1")).is_err());
        assert!(pick(&all, "Real", None).is_err());
        assert!(pick(&all, "Gone", None).is_err());
    }
}
