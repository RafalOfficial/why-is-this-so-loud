//! Players that don't use Windows' media controls (4.11). They get the message a media key would send, but only to their own window.
//!
//! The play/pause key is a blind switch: sent at the wrong moment it starts music. And a window that doesn't know the message hands it
//! on to Windows, which gives it to some other player. So a player is asked only while its sound can really be heard, the clear
//! "pause" comes before the switch, and whether it worked is heard, not assumed.
use base::{lab::lab, win::exe_of};
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::*,
        Media::Audio::{Endpoints::IAudioMeterInformation, *},
        System::{Com::*, SystemServices::*},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

/// File name without `.exe`, or how it begins.
/// VLC, MPC and mpv know "play" and "pause" (read in their code). Winamp has its own messages. About the others only the switch is known.
const KNOWN: &[(&str, How)] = &[
    ("vlc", How::Keys),
    ("mpv", How::Keys),
    ("mpc-hc", How::Keys),
    ("mpc-be", How::Keys),
    ("wmplayer", How::Keys),
    ("winamp", How::Winamp),
    ("potplayer", How::Keys),
    ("kmplayer", How::Keys),
    ("aimp", How::Keys),
    ("itunes", How::Keys),
    ("qqmusic", How::Keys),
    ("cloudmusic", How::Keys),
    ("kugou", How::Keys),
];
/// Is in Windows' media controls, but understands the switch at its window, too. Only for the time when there are no controls.
const MODERN: &str = "spotify";
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Keys,
    Winamp,
}
fn known(exe: &str, all: bool) -> Option<How> {
    let e = exe.to_lowercase();
    if lab().on() {
        // In the test mode real players are left alone. A copy of the test player with "old" in its name stands for them.
        return lab().only.as_ref().is_some_and(|o| e.contains(&o.to_lowercase()) && e.contains("old")).then_some(How::Keys);
    }
    KNOWN.iter().find(|(k, _)| e.starts_with(k)).map(|(_, h)| *h).or((all && e.starts_with(MODERN)).then_some(How::Keys))
}

/// An old player whose sound was heard a moment ago.
pub struct Old {
    pub exe: String,
    pid: u32,
    how: How,
    window: isize,
    pub meters: Meters,
    /// What made it pause, so that the same thing can make it go on.
    worked: Option<Key>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    Clear,
    Switch,
}

/// Quieter than this is silence, on a scale where 1 is as loud as it gets.
const HEARD: f32 = 0.0005;

/// The level meters of one program.
#[derive(Clone)]
pub struct Meters(Vec<IAudioMeterInformation>);
unsafe impl Send for Meters {}
impl Meters {
    /// Listens for this long. Music has gaps, so one look isn't enough.
    pub fn sound(&self, ms: u64) -> bool {
        for i in 0..=ms / 15 {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(15));
            }
            if self.0.iter().any(|m| unsafe { m.GetPeakValue() }.is_ok_and(|p| p > HEARD)) {
                return true;
            }
        }
        false
    }
}

impl Old {
    fn sounds(&self, ms: u64) -> bool {
        self.meters.sound(ms)
    }
    /// Waits until it's silent, at most this long.
    fn falls_silent(&self, ms: u64) -> bool {
        let since = Instant::now();
        while since.elapsed() < Duration::from_millis(ms) {
            if !self.sounds(60) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        false
    }
    fn press(&self, k: Key, play: bool) {
        let (h, soon) = (HWND(self.window as *mut _), SMTO_ABORTIFHUNG);
        unsafe {
            if self.how == How::Winamp {
                let mut state = 0usize;
                let _ = SendMessageTimeoutW(h, WM_USER, WPARAM(0), LPARAM(104), soon, 300, Some(&mut state));
                if state == if play { 3 } else { 1 } {
                    let _ = SendMessageTimeoutW(h, WM_COMMAND, WPARAM(40046), LPARAM(0), soon, 300, None);
                }
                return;
            }
            let cmd = match (k, play) {
                (Key::Switch, _) => APPCOMMAND_MEDIA_PLAY_PAUSE,
                (_, true) => APPCOMMAND_MEDIA_PLAY,
                (_, false) => APPCOMMAND_MEDIA_PAUSE,
            };
            let _ = SendMessageTimeoutW(h, WM_APPCOMMAND, WPARAM(h.0 as usize), LPARAM(((cmd.0 | FAPPCOMMAND_KEY) << 16) as isize), soon, 300, None);
        }
    }
    /// `true` = it is silent now, because of us. `alone`: no other player could be started by a switch that goes astray.
    pub fn pause(&mut self, alone: bool) -> bool {
        for k in [Key::Clear, Key::Switch] {
            if k == Key::Switch && !alone || !self.sounds(60) {
                return self.worked.is_some();
            }
            self.press(k, false);
            if self.falls_silent(400) {
                self.worked = Some(k);
                return true;
            }
        }
        false
    }
    /// Lets it go on, unless somebody has already done that.
    pub fn play(&mut self) -> bool {
        let Some(k) = self.worked.take() else { return false };
        // The player may have quit, and its window number may belong to somebody else by now.
        if owner(HWND(self.window as *mut _)) != self.pid {
            return false;
        }
        if !self.sounds(60) {
            self.press(k, true);
        }
        true
    }
}

fn owner(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// Every old player that can be heard right now. `modern`: programs that are already in Windows' media controls. `all`: there are no
/// such controls at the moment. Takes about 60 ms.
pub fn heard(modern: &[String], all: bool) -> Vec<Old> {
    let mut all = found(all).unwrap_or_default();
    all.retain(|o| !modern.iter().any(|m| m.eq_ignore_ascii_case(&o.exe)));
    all.retain(|o| o.window != 0 && o.sounds(60));
    all
}

fn found(every: bool) -> Result<Vec<Old>> {
    let mut all: Vec<Old> = vec![];
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let outs = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..outs.GetCount()? {
            let sessions = || -> Result<IAudioSessionEnumerator> { outs.Item(i)?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator() };
            let Ok(s) = sessions() else { continue };
            for k in 0..s.GetCount().unwrap_or(0) {
                let Ok(c) = s.GetSession(k).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
                if c.GetState() != Ok(AudioSessionStateActive) {
                    continue;
                }
                let Ok(pid) = c.GetProcessId() else { continue };
                let Some(exe) = exe_of(pid).and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string())) else { continue };
                let Some(how) = known(&exe, every) else { continue };
                let Ok(meter) = c.cast::<IAudioMeterInformation>() else { continue };
                match all.iter_mut().find(|o| o.pid == pid) {
                    Some(o) => o.meters.0.push(meter),
                    None => all.push(Old { window: window_of(pid), exe, pid, how, meters: Meters(vec![meter]), worked: None }),
                }
            }
        }
    }
    Ok(all)
}

/// The main window of a program: one that stands for itself and has a title. A player in the tray hides it, but it's still there.
fn window_of(pid: u32) -> isize {
    struct Search {
        pid: u32,
        best: (u32, isize),
    }
    unsafe extern "system" fn look(h: HWND, l: LPARAM) -> BOOL {
        let s = &mut *(l.0 as *mut Search);
        if owner(h) == s.pid && GetWindow(h, GW_OWNER).is_err() && GetWindowTextLengthW(h) > 0 {
            let mut c = [0u16; 64];
            let n = GetClassNameW(h, &mut c) as usize;
            let class = String::from_utf16_lossy(&c[..n]);
            let tool = GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
            // "MSCTFIME UI" and "Default IME" belong to Windows.
            let rank = if class.contains("IME") { 0 } else { 1 + 8 * class.starts_with("Winamp v1") as u32 + 4 * IsWindowVisible(h).as_bool() as u32 + 2 * !tool as u32 };
            if rank > s.best.0 {
                s.best = (rank, h.0 as isize);
            }
        }
        true.into()
    }
    let mut s = Search { pid, best: (0, 0) };
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&mut s as *mut _ as isize));
    }
    s.best.1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_players_we_know() {
        let is = |e: &str| KNOWN.iter().any(|(k, _)| e.to_lowercase().starts_with(k));
        assert!(["vlc.exe", "PotPlayerMini64.exe", "KMPlayer64.exe", "Winamp.exe", "mpc-hc64.exe", "QQMusic.exe", "iTunes.exe"].iter().all(|e| is(e)));
        // Games and call programs have no such key, and Spotify and browsers are in Windows' media controls.
        assert!(!["FortniteClient-Win64-Shipping.exe", "Discord.exe", "firefox.exe", "Spotify.exe", "explorer.exe"].iter().any(|e| is(e)));
    }
}
