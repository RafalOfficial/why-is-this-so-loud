//! Shortcuts: from text to Windows and back. Letters and signs are called what stands on them with the keyboard layout in use.
use crate::texts;
use base::{say, settings::Keys as Set};
use std::cell::{Cell, RefCell};
use windows::Win32::{Foundation::*, UI::Input::KeyboardAndMouse::*};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Windows' number of the key.
    pub key: u16,
}

/// What the keyboard layout says. Made up in tests.
pub trait Layout {
    /// The key with this sign on it.
    fn key(&self, sign: char) -> Option<u16>;
    /// The sign on this key.
    fn sign(&self, key: u16) -> Option<char>;
    /// What Ctrl+Alt with this key writes: ą in Poland, @ in Germany. With a shortcut on it nobody could write that any more.
    fn alt_gr(&self, key: u16, shift: bool) -> Option<char>;
}

/// Why keys don't work as a shortcut. The sentence is made when it's shown, so it follows the language.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    Windows,
    Unknown(String),
    NotHere(String),
    F12,
    OnlyWithAnother,
    NeedsCtrl(String),
    Writes(String, char),
    Everybody(String),
    /// The keys, and the field that has them already.
    Twice(String, &'static str),
    Taken(String),
    Failed(String),
}
impl Problem {
    pub fn say(&self) -> String {
        use Problem::*;
        match self {
            Windows => texts::key_windows(),
            Unknown(t) => texts::key_unknown(t),
            NotHere(sign) => texts::key_not_here(sign),
            F12 => texts::key_f12(),
            OnlyWithAnother => texts::key_only_with_another(),
            NeedsCtrl(k) => texts::key_needs_ctrl(k),
            Writes(k, sign) => texts::key_writes(k, *sign),
            Everybody(k) => texts::key_everybody(k),
            Twice(k, field) => texts::key_twice(k, field),
            Taken(k) => texts::key_taken(k),
            Failed(k) => texts::key_failed(k),
        }
    }
}
/// A field, and why its keys don't work.
pub type Bad = (&'static str, Problem);

const NAMED: &[(&str, u16)] = &[
    ("Home", 0x24), ("End", 0x23), ("PageUp", 0x21), ("PageDown", 0x22), ("Insert", 0x2D), ("Delete", 0x2E),
    ("Left", 0x25), ("Up", 0x26), ("Right", 0x27), ("Down", 0x28), ("Space", 0x20), ("Enter", 0x0D), ("Tab", 0x09), ("Backspace", 0x08), ("Esc", 0x1B),
    ("Pause", 0x13), ("ScrollLock", 0x91), ("PrintScreen", 0x2C), ("Menu", 0x5D),
    ("Num0", 0x60), ("Num1", 0x61), ("Num2", 0x62), ("Num3", 0x63), ("Num4", 0x64), ("Num5", 0x65), ("Num6", 0x66), ("Num7", 0x67), ("Num8", 0x68), ("Num9", 0x69),
    ("NumMultiply", 0x6A), ("NumPlus", 0x6B), ("NumMinus", 0x6D), ("NumComma", 0x6E), ("NumDivide", 0x6F),
    ("VolumeMute", 0xAD), ("VolumeDown", 0xAE), ("VolumeUp", 0xAF), ("NextTrack", 0xB0), ("PreviousTrack", 0xB1), ("StopMedia", 0xB2), ("PlayPause", 0xB3),
    ("Mail", 0xB4), ("MediaSelect", 0xB5), ("Launch1", 0xB6), ("Launch2", 0xB7), ("BrowserHome", 0xAC), ("Calculator", 0xB7),
];
/// Other ways people and other programs write them.
const ALSO: &[(&str, &str)] = &[
    ("pgup", "PageUp"), ("pgdn", "PageDown"), ("pagedn", "PageDown"), ("ins", "Insert"), ("del", "Delete"), ("escape", "Esc"), ("return", "Enter"), ("back", "Backspace"),
    ("arrowleft", "Left"), ("arrowright", "Right"), ("arrowup", "Up"), ("arrowdown", "Down"), ("leftarrow", "Left"), ("rightarrow", "Right"), ("uparrow", "Up"), ("downarrow", "Down"),
    ("spacebar", "Space"), ("break", "Pause"), ("scroll", "ScrollLock"), ("prtsc", "PrintScreen"), ("print", "PrintScreen"), ("snapshot", "PrintScreen"), ("apps", "Menu"),
    ("numadd", "NumPlus"), ("numsubtract", "NumMinus"), ("numdecimal", "NumComma"), ("mediaplaypause", "PlayPause"), ("medianext", "NextTrack"), ("mediaprevious", "PreviousTrack"), ("mediastop", "StopMedia"), ("mute", "VolumeMute"),
];

fn named(word: &str) -> Option<u16> {
    let w: String = word.to_lowercase().chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '_').collect();
    let w = w.replace("numpad", "num").replace("numeric", "num");
    let w = ALSO.iter().find(|(a, _)| *a == w).map(|(_, n)| n.to_lowercase()).unwrap_or(w);
    if let Some(n) = w.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=24).contains(n)) {
        return Some(0x6F + n);
    }
    NAMED.iter().find(|(n, _)| n.to_lowercase() == w).map(|(_, k)| *k)
}

/// `Ctrl+Shift+F9`.
pub fn parse(text: &str, layout: &dyn Layout) -> Result<Combo, Problem> {
    let mut c = Combo::default();
    let text = text.trim();
    // The key itself can be "+".
    let (before, last) = match text.strip_suffix('+') {
        Some(b) if b.trim().is_empty() || b.trim_end().ends_with('+') => (b, "+"),
        _ => text.rsplit_once('+').unwrap_or(("", text)),
    };
    for m in before.split('+').map(str::trim).filter(|m| !m.is_empty()) {
        match m.to_lowercase().as_str() {
            "ctrl" | "control" | "strg" => c.ctrl = true,
            "alt" => c.alt = true,
            "shift" | "umschalt" => c.shift = true,
            "altgr" | "alt gr" => (c.ctrl, c.alt) = (true, true),
            "win" | "windows" | "super" | "meta" | "cmd" => return Err(Problem::Windows),
            _ => return Err(Problem::Unknown(text.into())),
        }
    }
    let last = last.trim();
    let mut signs = last.chars();
    c.key = match (signs.next(), signs.next()) {
        (Some(one), None) => match one.to_ascii_uppercase() {
            // These have the same number with every layout.
            k @ ('A'..='Z' | '0'..='9') => k as u16,
            _ => layout.key(one).ok_or_else(|| Problem::NotHere(last.into()))?,
        },
        _ if last.eq_ignore_ascii_case("plus") => layout.key('+').ok_or_else(|| Problem::NotHere("+".into()))?,
        _ => named(last).ok_or_else(|| Problem::Unknown(text.into()))?,
    };
    Ok(c)
}

pub fn text(c: Combo, layout: &dyn Layout) -> String {
    let mut s = String::new();
    for (on, name) in [(c.ctrl, "Ctrl+"), (c.alt, "Alt+"), (c.shift, "Shift+")] {
        if on {
            s += name;
        }
    }
    match c.key {
        k @ (0x30..=0x39 | 0x41..=0x5A) => s.push(k as u8 as char),
        k @ 0x70..=0x87 => s += &format!("F{}", k - 0x6F),
        k => match NAMED.iter().find(|(_, n)| *n == k) {
            Some((n, _)) => s += n,
            None => match layout.sign(k) {
                Some(c) => s.extend(c.to_uppercase()),
                None => s += &format!("Key{k:02X}"),
            },
        },
    }
    s
}

/// Is this a good idea at all?
pub fn allowed(c: Combo, layout: &dyn Layout) -> Result<(), Problem> {
    const F12: u16 = 0x7B;
    if c.key == F12 && !c.ctrl && !c.alt && !c.shift {
        return Err(Problem::F12);
    }
    if matches!(c.key, 0x10..=0x12 | 0x14 | 0x5B | 0x5C | 0x90 | 0xA0..=0xA5) {
        return Err(Problem::OnlyWithAnother);
    }
    // F keys, Pause, media keys and the like write nothing, so they work alone.
    let writes_nothing = matches!(c.key, 0x70..=0x87 | 0x13 | 0x91 | 0xAC..=0xB7);
    if !writes_nothing && !c.ctrl && !c.alt {
        return Err(Problem::NeedsCtrl(text(c, layout)));
    }
    if c.ctrl && c.alt {
        if let Some(sign) = layout.alt_gr(c.key, c.shift) {
            return Err(Problem::Writes(text(c, layout), sign));
        }
    }
    // What every program and Windows itself lives from.
    let system = [(true, false, false, 0x43), (true, false, false, 0x56), (true, false, false, 0x58), (true, false, false, 0x5A), (true, false, false, 0x41), (true, false, false, 0x53), (false, true, false, 0x73), (false, true, false, 0x09), (true, true, false, 0x2E), (true, false, true, 0x1B)];
    if system.contains(&(c.ctrl, c.alt, c.shift, c.key)) {
        return Err(Problem::Everybody(text(c, layout)));
    }
    Ok(())
}

/// The names of the shortcuts in the settings, in the order of their numbers.
pub const FIELDS: [&str; 11] = ["panel", "connect", "hush", "next_output", "fix_sound", "card", "mute_mic", "louder", "quieter", "bluetooth", "phone_music"];
pub fn field<'a>(k: &'a mut Set, name: &str) -> Option<&'a mut Option<String>> {
    Some(match name {
        "panel" => &mut k.panel,
        "connect" => &mut k.connect,
        "hush" => &mut k.hush,
        "next_output" => &mut k.next_output,
        "fix_sound" => &mut k.fix_sound,
        "card" => &mut k.card,
        "mute_mic" => &mut k.mute_mic,
        "louder" => &mut k.louder,
        "quieter" => &mut k.quieter,
        "bluetooth" => &mut k.bluetooth,
        "phone_music" => &mut k.phone_music,
        _ => return None,
    })
}
pub fn all(k: &Set) -> [(&'static str, Option<String>); 11] {
    let mut k = k.clone();
    FIELDS.map(|f| (f, field(&mut k, f).and_then(|v| v.take())))
}

/// Checks new keys for a field and gives them back the way we write them.
pub fn check(set: &Set, name: &str, keys: &str, layout: &dyn Layout) -> Result<String, Problem> {
    let c = parse(keys, layout)?;
    allowed(c, layout)?;
    if let Some((other, _)) = all(set).iter().find(|(f, k)| *f != name && k.as_deref().is_some_and(|k| parse(k, layout) == Ok(c))) {
        return Err(Problem::Twice(text(c, layout), other));
    }
    Ok(text(c, layout))
}

// ── Windows ─────────────────────────────────────────────────────────────────────────────────────────────────────────────────

/// The layouts the person has. The one in front is asked first.
pub struct Real(Vec<HKL>);
impl Real {
    fn all() -> Vec<HKL> {
        let mut b = [HKL::default(); 32];
        let n = unsafe { GetKeyboardLayoutList(Some(&mut b)) }.clamp(0, 32) as usize;
        b[..n].to_vec()
    }
    pub fn now() -> Real {
        unsafe {
            let front = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
            let first = GetKeyboardLayout(windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(front, None));
            let mut l = vec![first];
            l.extend(Real::all().into_iter().filter(|h| *h != first));
            Real(l)
        }
    }
}
impl Layout for Real {
    fn key(&self, sign: char) -> Option<u16> {
        let sign = sign.to_lowercase().next().unwrap_or(sign);
        self.0.iter().find_map(|h| {
            let r = unsafe { VkKeyScanExW(u16::try_from(sign as u32).ok()?, *h) };
            // -1 = not on this keyboard. The upper half says which keys are needed with it: none may be.
            (r != -1 && r >> 8 == 0).then_some(r as u16 & 0xFF)
        })
    }
    fn sign(&self, key: u16) -> Option<char> {
        let c = unsafe { MapVirtualKeyExW(key as u32, MAPVK_VK_TO_CHAR, self.0.first().copied()) } & 0x7FFF_FFFF;
        char::from_u32(c).filter(|c| !c.is_control() && *c != ' ')
    }
    fn alt_gr(&self, key: u16, shift: bool) -> Option<char> {
        let mut state = [0u8; 256];
        for k in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
            state[k.0 as usize] = 0x80;
        }
        if shift {
            state[VK_SHIFT.0 as usize] = 0x80;
        }
        self.0.iter().find_map(|h| unsafe {
            let mut out = [0u16; 8];
            // 4 = don't remember it: a dead key would otherwise change the next letter somebody types.
            let n = ToUnicodeEx(key as u32, MapVirtualKeyExW(key as u32, MAPVK_VK_TO_VSC, Some(*h)), &state, &mut out, 4, Some(*h));
            let c = char::decode_utf16(out[..n.unsigned_abs().min(8) as usize].iter().copied()).next()?.ok()?;
            (!c.is_control()).then_some(c)
        })
    }
}

/// The shortcuts as Windows knows them. Only for the window thread.
pub struct Keys {
    window: HWND,
    now: RefCell<Set>,
    there: RefCell<Vec<i32>>,
    held: Cell<bool>,
    /// The keyboard layouts they were checked with.
    layouts: RefCell<Vec<HKL>>,
}
impl Keys {
    pub fn new(window: HWND) -> Keys {
        Keys { window, now: RefCell::default(), there: RefCell::default(), held: Cell::new(false), layouts: RefCell::default() }
    }
    /// Takes over new shortcuts. Returns the ones that don't work.
    pub fn set(&self, k: &Set) -> Vec<Bad> {
        *self.now.borrow_mut() = k.clone();
        self.free();
        if self.held.get() { vec![] } else { self.take() }
    }
    /// While the person presses new keys, the old ones must not react.
    pub fn hold(&self, on: bool) -> Vec<Bad> {
        self.held.set(on);
        self.free();
        if on { vec![] } else { self.take() }
    }
    /// Checks them again if the person has other keyboard layouts now. `None` = nothing is different.
    pub fn again(&self) -> Option<Vec<Bad>> {
        self.with(Real::all())
    }
    fn with(&self, layouts: Vec<HKL>) -> Option<Vec<Bad>> {
        if self.held.get() || *self.layouts.borrow() == layouts {
            return None;
        }
        self.free();
        let bad = self.take();
        *self.layouts.borrow_mut() = layouts;
        Some(bad)
    }
    fn free(&self) {
        for id in self.there.borrow_mut().drain(..) {
            unsafe {
                let _ = UnregisterHotKey(Some(self.window), id);
            }
        }
    }
    fn take(&self) -> Vec<Bad> {
        *self.layouts.borrow_mut() = Real::all();
        let set = self.now.borrow().clone();
        let mut bad = vec![];
        if all(&set).iter().all(|(_, k)| k.is_none()) {
            return bad;
        }
        let layout = Real::now();
        for (i, (name, keys)) in all(&set).into_iter().enumerate() {
            let Some(keys) = keys else { continue };
            let c = match parse(&keys, &layout).and_then(|c| allowed(c, &layout).map(|()| c)) {
                Ok(c) => c,
                Err(e) => {
                    bad.push((name, e));
                    continue;
                }
            };
            let mut m = MOD_NOREPEAT;
            for (on, f) in [(c.ctrl, MOD_CONTROL), (c.alt, MOD_ALT), (c.shift, MOD_SHIFT)] {
                if on {
                    m |= f;
                }
            }
            let id = i as i32 + 1;
            match unsafe { RegisterHotKey(Some(self.window), id, m, c.key as u32) } {
                Ok(()) => self.there.borrow_mut().push(id),
                Err(e) => {
                    say!("keys", "{name}: {e}");
                    let taken = e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult();
                    let k = text(c, &layout);
                    bad.push((name, if taken { Problem::Taken(k) } else { Problem::Failed(k) }));
                }
            }
        }
        bad
    }
    /// Which shortcut has this number? None that we have given back meanwhile.
    pub fn name(&self, id: i32) -> Option<&'static str> {
        field_of(id).filter(|_| self.there.borrow().contains(&id))
    }
}
fn field_of(id: i32) -> Option<&'static str> {
    FIELDS.get(usize::try_from(id - 1).ok()?).copied()
}
impl Drop for Keys {
    fn drop(&mut self) {
        self.free();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Poland: Ctrl+Alt+A writes ą.
    struct Polish;
    impl Layout for Polish {
        fn key(&self, sign: char) -> Option<u16> {
            [(';', 0xBA), ('=', 0xBB), ('-', 0xBD), (',', 0xBC)].iter().find(|x| x.0 == sign).map(|x| x.1)
        }
        fn sign(&self, key: u16) -> Option<char> {
            [(';', 0xBA), ('=', 0xBB), ('-', 0xBD), (',', 0xBC)].iter().find(|x| x.1 == key).map(|x| x.0)
        }
        fn alt_gr(&self, key: u16, _: bool) -> Option<char> {
            [('ą', b'A'), ('ł', b'L'), ('ż', b'Z')].iter().find(|x| x.1 as u16 == key).map(|x| x.0)
        }
    }
    /// Germany: + and ö have keys of their own, AltGr+Q writes @.
    struct German;
    impl Layout for German {
        fn key(&self, sign: char) -> Option<u16> {
            [('+', 0xBB), ('ö', 0xC0), ('Ö', 0xC0)].iter().find(|x| x.0 == sign).map(|x| x.1)
        }
        fn sign(&self, key: u16) -> Option<char> {
            [('+', 0xBB), ('ö', 0xC0)].iter().find(|x| x.1 == key).map(|x| x.0)
        }
        fn alt_gr(&self, key: u16, _: bool) -> Option<char> {
            (key == b'Q' as u16).then_some('@')
        }
    }
    fn c(ctrl: bool, alt: bool, shift: bool, key: u16) -> Combo {
        Combo { ctrl, alt, shift, key }
    }

    #[test]
    fn text_becomes_keys_and_text_again() {
        for (t, k, back) in [
            ("Ctrl+Shift+F9", c(true, false, true, 0x78), "Ctrl+Shift+F9"),
            ("control + shift + f10", c(true, false, true, 0x79), "Ctrl+Shift+F10"),
            ("Ctrl+Alt+Page Up", c(true, true, false, 0x21), "Ctrl+Alt+PageUp"),
            ("alt+numpad 5", c(false, true, false, 0x65), "Alt+Num5"),
            ("F24", c(false, false, false, 0x87), "F24"),
            ("Ctrl+;", c(true, false, false, 0xBA), "Ctrl+;"),
            ("Shift+Ctrl+7", c(true, false, true, 0x37), "Ctrl+Shift+7"),
            ("Ctrl+a", c(true, false, false, 0x41), "Ctrl+A"),
        ] {
            assert_eq!(parse(t, &Polish), Ok(k), "{t}");
            assert_eq!(text(k, &Polish), back);
            assert_eq!(parse(back, &Polish), Ok(k), "{back}");
        }
        for t in ["Ctrl++", "Ctrl+Plus", "Ctrl + +"] {
            assert_eq!(parse(t, &German), Ok(c(true, false, false, 0xBB)), "{t}");
        }
        assert_eq!(text(c(true, false, true, 0xC0), &German), "Ctrl+Shift+Ö");
        assert_eq!(parse("Ctrl+Shift+Ö", &German), Ok(c(true, false, true, 0xC0)));
        // The same file on another keyboard: a sentence, not a wrong key.
        assert_eq!(parse("Ctrl+Shift+Ö", &Polish), Err(Problem::NotHere("Ö".into())));
    }
    #[test]
    fn nonsense_is_refused_with_a_sentence() {
        for t in ["", "+", "Ctrl", "Ctrl+", "Hyper+A", "Ctrl+Banana", "Win+H", "F25"] {
            assert!(parse(t, &Polish).is_err(), "{t}");
        }
        assert_eq!(parse("Win+H", &Polish), Err(Problem::Windows));
        assert!(Problem::Windows.say().contains("Windows key"));
    }
    #[test]
    fn keys_that_would_hurt_are_refused() {
        let ok = |t: &str, l: &dyn Layout| allowed(parse(t, l).unwrap(), l);
        assert!(ok("Ctrl+Shift+F9", &Polish).is_ok() && ok("F9", &Polish).is_ok() && ok("PlayPause", &Polish).is_ok() && ok("Ctrl+Alt+H", &Polish).is_ok());
        assert_eq!(ok("Ctrl+Alt+A", &Polish), Err(Problem::Writes("Ctrl+Alt+A".into(), 'ą')));
        assert!(ok("Ctrl+Alt+A", &German).is_ok());
        assert_eq!(ok("Ctrl+Alt+Q", &German), Err(Problem::Writes("Ctrl+Alt+Q".into(), '@')));
        for t in ["F12", "H", "Shift+H", "Space", "Shift+Num5", "Ctrl+C", "Alt+F4", "Left"] {
            assert!(ok(t, &Polish).is_err(), "{t}");
        }
        assert!(ok("Ctrl+F12", &Polish).is_ok());
    }
    #[test]
    fn the_same_keys_twice() {
        let set = Set { hush: Some("Ctrl+Shift+F9".into()), ..Default::default() };
        assert_eq!(check(&set, "hush", "ctrl+shift+f9", &Polish).unwrap(), "Ctrl+Shift+F9");
        assert_eq!(check(&set, "connect", "ctrl+shift+f9", &Polish), Err(Problem::Twice("Ctrl+Shift+F9".into(), "hush")));
        assert!(check(&set, "connect", "ctrl+shift+f10", &Polish).is_ok());
    }
    #[test]
    fn every_field_has_its_place() {
        let mut k = Set::default();
        for f in FIELDS {
            *field(&mut k, f).unwrap() = Some(f.to_string());
        }
        assert!(all(&k).iter().all(|(f, v)| v.as_deref() == Some(*f)));
        assert_eq!((field_of(1), field_of(11), field_of(12), field_of(0)), (Some("panel"), Some("phone_music"), None, None));
        assert!(field(&mut k, "nothing").is_none());
    }
    #[test]
    fn another_keyboard_layout_is_a_reason_to_look_again() {
        // Without any shortcut nothing is asked of Windows.
        let k = Keys::new(HWND::default());
        assert_eq!(k.set(&Set::default()), []);
        let (now, mut more) = (Real::all(), Real::all());
        more.push(HKL(5 as _));
        assert_eq!(k.with(now.clone()), None);
        assert_eq!(k.with(more.clone()), Some(vec![]));
        assert_eq!(k.with(more), None, "once is enough");
        // While the person presses new keys, nothing is taken back.
        k.hold(true);
        assert_eq!(k.with(now), None);
        assert_eq!(k.name(1), None, "it was never given to Windows");
    }
    #[test]
    fn the_real_layout_answers() {
        let l = Real::now();
        assert_eq!(parse("Ctrl+Shift+F9", &l).map(|c| text(c, &l)).as_deref(), Ok("Ctrl+Shift+F9"));
        assert_eq!(l.sign(0x41), Some('A'));
    }
}
