//! Small harmless things that could make the AirPods say again who is in an ear, while the music goes on. Nobody knows yet whether one of
//! them does. None of them changes the sound or the connection. Only `Volume` touches Windows' volume, and only if the person said yes.
use crate::{air, note, player::OURS, secs};
use std::{sync::OnceLock, time::Instant};
use windows::{
    Devices::Bluetooth::Advertisement::BluetoothLEScanningMode,
    Media::{MediaPlaybackStatus, SystemMediaTransportControls},
    Win32::{
        Devices::Bluetooth::NS_BTH,
        Foundation::*,
        Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender},
        Networking::WinSock::*,
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            LibraryLoader::GetModuleHandleW,
            WinRT::ISystemMediaTransportControlsInterop,
        },
        UI::{Shell::SetCurrentProcessExplicitAppUserModelID, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// Windows tells headphones when its player stops or starts. A player of ours, without any sound, starts and stops.
    Media,
    /// The question which services they have, sent over the connection that is there.
    Services,
    /// Asks back after every advert.
    Active,
    /// Windows' volume goes down by one step and comes back.
    Volume,
}

pub struct Tools {
    address: Option<u64>,
    real: bool,
}
static CONTROLS: OnceLock<SystemMediaTransportControls> = OnceLock::new();

/// Our own player in Windows' media controls. It has no window that could be seen, and it isn't there until somebody switches it on.
pub fn controls() -> Option<&'static SystemMediaTransportControls> {
    CONTROLS.get()
}

impl Tools {
    pub fn new(address: Option<u64>, real: bool) -> Tools {
        if real {
            std::thread::spawn(|| {
                base::win::com();
                if let Err(e) = window() {
                    note("broken", &format!("our own player: {}", e.message()));
                }
            });
        }
        Tools { address, real }
    }
    pub fn go(&self, k: Kind) {
        note("nudge", &format!("{k:?}"));
        if !self.real {
            return;
        }
        let address = self.address;
        std::thread::spawn(move || {
            base::win::com();
            let t = Instant::now();
            let r = match k {
                Kind::Media => media(),
                Kind::Services => address.map_or(Ok("no address".into()), |a| services(a, true)),
                Kind::Active => active(),
                Kind::Volume => volume(),
            };
            note("nudge", &format!("{k:?} ended after {:.2} s: {}", t.elapsed().as_secs_f32(), r.unwrap_or_else(|e| e.message())));
        });
    }
}

/// Windows gives its media controls only to a program with a window. This one is never shown.
fn window() -> Result<()> {
    unsafe extern "system" fn nothing(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        DefWindowProcW(h, m, w, l)
    }
    unsafe {
        SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(OURS))?;
        let c = WNDCLASSW { lpfnWndProc: Some(nothing), hInstance: GetModuleHandleW(None)?.into(), lpszClassName: w!("PodsGuidedTest"), ..Default::default() };
        RegisterClassW(&c);
        let h = CreateWindowExW(Default::default(), w!("PodsGuidedTest"), w!("AirPods test"), WS_OVERLAPPEDWINDOW, 0, 0, 200, 100, None, None, Some(c.hInstance), None)?;
        let make: ISystemMediaTransportControlsInterop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let c: SystemMediaTransportControls = make.GetForWindow(h)?;
        c.SetIsPlayEnabled(true)?;
        c.SetIsPauseEnabled(true)?;
        c.SetIsEnabled(false)?;
        let _ = CONTROLS.set(c);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
    Ok(())
}
fn media() -> Result<String> {
    let Some(c) = CONTROLS.get() else { return Ok("not there".into()) };
    c.SetIsEnabled(true)?;
    c.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    std::thread::sleep(secs(0.2));
    c.SetPlaybackStatus(MediaPlaybackStatus::Paused)?;
    std::thread::sleep(secs(0.5));
    c.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
    c.SetIsEnabled(false)?;
    Ok("done".into())
}
/// Does everything here work on this PC? Asks the AirPods nothing and leaves the volume alone.
pub fn check(address: Option<u64>) {
    std::thread::sleep(std::time::Duration::from_millis(700));
    note("check", &format!("our own player: {:?}", media()));
    note("check", &format!("asking back: {:?}", active()));
    note("check", &format!("services that Windows remembers: {:?}", address.map(|a| services(a, false))));
}
/// `fresh`: not from Windows' memory, it has to ask them.
fn services(address: u64, fresh: bool) -> Result<String> {
    let b = address.to_be_bytes();
    let mut to = base::win::wide(&format!("({:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X})", b[2], b[3], b[4], b[5], b[6], b[7]));
    // Everything that is reached the usual way, L2CAP.
    let mut what = GUID::from_u128(0x00000100_0000_1000_8000_00805F9B34FB);
    unsafe {
        let mut d = WSADATA::default();
        WSAStartup(0x0202, &mut d);
        let q = WSAQUERYSETW { dwSize: size_of::<WSAQUERYSETW>() as u32, lpServiceClassId: &mut what, dwNameSpace: NS_BTH, lpszContext: PWSTR(to.as_mut_ptr()), ..Default::default() };
        let mut h = HANDLE::default();
        if WSALookupServiceBeginW(&q, if fresh { LUP_FLUSHCACHE } else { 0 }, &mut h) != 0 {
            return Ok(format!("refused, {}", WSAGetLastError().0));
        }
        let (mut n, mut buf) = (0, vec![0u64; 1024]);
        loop {
            let mut size = (buf.len() * 8) as u32;
            if WSALookupServiceNextW(h, LUP_RETURN_NAME, &mut size, Some(buf.as_mut_ptr() as *mut WSAQUERYSETW)) != 0 || n > 60 {
                break;
            }
            n += 1;
        }
        WSALookupServiceEnd(h);
        Ok(format!("{n} services"))
    }
}
pub fn volume() -> Result<String> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let was = v.GetMasterVolumeLevelScalar()?;
        if was < 0.05 {
            return Ok("too low already".into());
        }
        v.SetMasterVolumeLevelScalar(was - 0.01, std::ptr::null())?;
        std::thread::sleep(secs(0.4));
        v.SetMasterVolumeLevelScalar(was, std::ptr::null())?;
        Ok(format!("from {:.0} % and back to {:.0} %", was * 100.0, v.GetMasterVolumeLevelScalar()? * 100.0))
    }
}
fn active() -> Result<String> {
    let w = air::watcher(BluetoothLEScanningMode::Active, true)?;
    std::thread::sleep(secs(2.2));
    w.Stop()?;
    Ok("done".into())
}
