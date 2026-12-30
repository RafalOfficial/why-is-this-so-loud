//! Listens to what one program plays, or to a whole output. Nothing is kept: the samples are measured and forgotten.
use std::mem::ManuallyDrop;
use windows::{
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::{
            Com::{StructuredStorage::*, *},
            Threading::*,
            Variant::VT_BLOB,
        },
    },
    core::*,
};

/// How long after a slider moved the recording of a program shows it, in ms by the recording's own clock. Measured: 30.3 to 40.3,
/// because the change waits for Windows' next 10 ms step.
pub const LAG: f64 = 30.3;

pub struct Tape {
    client: IAudioClient,
    data: IAudioCaptureClient,
    ready: HANDLE,
}
unsafe impl Send for Tape {}

fn format() -> WAVEFORMATEX {
    WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 48000 * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 }
}
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(std::sync::Arc<crate::sys::Signal>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        self.0.set();
        Ok(())
    }
}

impl Tape {
    fn start(client: IAudioClient, ms: i64) -> Result<Tape> {
        unsafe {
            let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, ms * 10_000, 0, &format(), None)?;
            let ready = CreateEventW(None, false, false, None)?;
            let t = Tape { data: client.GetService()?, client, ready };
            t.client.SetEventHandle(ready)?;
            t.client.Start()?;
            Ok(t)
        }
    }
    /// Everything that comes out of an output, behind all sliders. Windows signals [`Tape::ready`] right after each of its 10 ms steps.
    pub fn output(d: &IMMDevice) -> Result<Tape> {
        Tape::start(unsafe { d.Activate(CLSCTX_ALL, None)? }, 40)
    }
    /// What one process and everything it started plays, behind its slider. This can hang on some Windows 10, so call it from a
    /// thread that has time. It gives up after 3 s.
    pub fn program(pid: u32) -> Result<Tape> {
        unsafe {
            let done = std::sync::Arc::new(crate::sys::Signal::new());
            let handler: IActivateAudioInterfaceCompletionHandler = Done(done.clone()).into();
            let mut p = AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE },
                },
            };
            let mut v: ManuallyDrop<PROPVARIANT> = ManuallyDrop::new(std::mem::zeroed());
            let inner = &mut *v.Anonymous.Anonymous;
            inner.vt = VT_BLOB;
            inner.Anonymous.blob = BLOB { cbSize: size_of_val(&p) as u32, pBlobData: &mut p as *mut _ as *mut u8 };
            let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*v), &handler)?;
            if WaitForSingleObject(done.handle(), 3000) != WAIT_OBJECT_0 {
                return Err(Error::from_hresult(HRESULT::from_win32(ERROR_TIMEOUT.0)));
            }
            let (mut hr, mut got) = (HRESULT(0), None);
            op.GetActivateResult(&mut hr, &mut got)?;
            hr.ok()?;
            Tape::start(got.ok_or(Error::from_hresult(E_NOINTERFACE))?.cast()?, 20)
        }
    }
    pub fn ready(&self) -> HANDLE {
        self.ready
    }
    /// Hands over everything new: samples of two channels, or `None` for silence, how many, and the time of the first one in ms.
    /// An error means that the output is gone.
    pub fn read(&self, mut f: impl FnMut(Option<&[f32]>, usize, f64)) -> Result<()> {
        unsafe {
            // Never more than half a second at once.
            for _ in 0..50 {
                if self.data.GetNextPacketSize()? == 0 {
                    break;
                }
                let (mut p, mut n, mut flags, mut at) = (std::ptr::null_mut(), 0, 0, 0u64);
                self.data.GetBuffer(&mut p, &mut n, &mut flags, None, Some(&mut at))?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null();
                f((!silent).then(|| std::slice::from_raw_parts(p as *const f32, n as usize * 2)), n as usize, at as f64 / 1e4);
                self.data.ReleaseBuffer(n)?;
            }
        }
        Ok(())
    }
}
impl Drop for Tape {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.ready);
        }
    }
}
