//! Every sentence of the app itself that a person reads: the menu, the tooltip, what is wrong with a shortcut, notes, checks, updates.
//! Short, plain, no blame. The windows have their own.
use base::t;

fn s(t: &'static str) -> String {
    t.to_string()
}

// ── the icon by the clock ───────────────────────────────────────────────────────────────────────────────────────────────────

pub fn about(db: f32) -> String {
    t!("About {} dB", db.round() as i32)
}
/// The person's own number, in the words of the panel.
pub fn limit(db: f32) -> String {
    t!("Limit {} dB", db.round() as i32)
}
pub fn pick_first() -> String {
    s(t!("Click to pick your limit"))
}
pub fn muted() -> String {
    s(t!("Muted"))
}
pub fn switched_off() -> String {
    s(t!("Switched off"))
}
pub fn hushed() -> String {
    s(t!("Hush: everything is quiet"))
}
/// `clock` is a time like 14:20, or nothing for "until I say so".
pub fn resting(clock: Option<&str>) -> String {
    match clock {
        Some(c) => t!("Resting until {}", c),
        None => s(t!("Resting until you wake me")),
    }
}
pub fn battery_buds(left: Option<u8>, right: Option<u8>, case: Option<u8>) -> String {
    let mut v = vec![];
    if let Some(l) = left {
        v.push(t!("left {} %", l));
    }
    if let Some(r) = right {
        v.push(t!("right {} %", r));
    }
    if let Some(c) = case {
        v.push(t!("case {} %", c));
    }
    v.join(", ")
}
pub fn battery_whole(p: u8) -> String {
    t!("{} %", p)
}
pub fn elsewhere(output: &str) -> String {
    t!("The sound comes from: {}", output)
}

// ── the menu ────────────────────────────────────────────────────────────────────────────────────────────────────────────────

pub fn menu_open() -> String {
    s(t!("Open"))
}
pub fn menu_hush() -> String {
    s(t!("Hush"))
}
pub fn menu_rest() -> String {
    s(t!("Let him rest"))
}
pub fn menu_rest_minutes(m: u32) -> String {
    if m == 60 { s(t!("For an hour")) } else { t!("For {} minutes", m) }
}
pub fn menu_rest_long() -> String {
    s(t!("Until I say so"))
}
pub fn menu_wake() -> String {
    s(t!("Wake him up"))
}
pub fn menu_sleep() -> String {
    s(t!("Sleep timer"))
}
pub fn menu_sleep_minutes(m: u32) -> String {
    t!("Fade out in {} minutes", m)
}
pub fn menu_sleep_off(clock: &str) -> String {
    t!("Don't pause at {}", clock)
}
pub fn menu_connect(name: &str) -> String {
    t!("Connect {}", name)
}
pub fn menu_disconnect(name: &str) -> String {
    t!("Disconnect {}", name)
}
pub fn menu_connecting(name: &str) -> String {
    t!("Connecting {} …", name)
}
pub fn menu_no_headphones() -> String {
    s(t!("Set up headphones in Windows …"))
}
pub fn menu_output() -> String {
    s(t!("Sound comes from"))
}
pub fn menu_settings() -> String {
    s(t!("Settings"))
}
pub fn menu_update(version: &str) -> String {
    t!("Update to {}", version)
}
pub fn menu_quit() -> String {
    s(t!("Quit"))
}

// ── shortcuts ───────────────────────────────────────────────────────────────────────────────────────────────────────────────

pub fn key_windows() -> String {
    s(t!("Windows keeps shortcuts with the Windows key for itself. Try Ctrl+Shift with an F key."))
}
pub fn key_unknown(text: &str) -> String {
    t!("I don't know the keys \"{}\".", text)
}
pub fn key_not_here(sign: &str) -> String {
    t!("Your keyboard has no key with {} on it.", sign)
}
pub fn key_f12() -> String {
    s(t!("F12 alone belongs to Windows. With Ctrl or Shift it works."))
}
pub fn key_only_with_another() -> String {
    s(t!("Press one more key together with it."))
}
pub fn key_needs_ctrl(keys: &str) -> String {
    t!("{} is needed for writing. Add Ctrl or Alt.", keys)
}
pub fn key_writes(keys: &str, sign: char) -> String {
    t!("{} writes {} on your keyboard. Better pick other keys.", keys, sign)
}
pub fn key_everybody(keys: &str) -> String {
    t!("Every program uses {}. Better pick other keys.", keys)
}
pub fn key_twice(keys: &str, field: &str) -> String {
    t!("You already use {} for: {}.", keys, key_field(field))
}
pub fn key_taken(keys: &str) -> String {
    t!("Another program already uses {}. Pick other keys, or free them there.", keys)
}
pub fn key_failed(keys: &str) -> String {
    t!("Windows didn't accept {}. Pick other keys.", keys)
}
pub fn key_field(field: &str) -> &'static str {
    match field {
        "panel" => t!("open the panel"),
        "connect" => t!("connect or disconnect"),
        "hush" => t!("hush"),
        "next_output" => t!("next output"),
        "fix_sound" => t!("fix the sound"),
        "card" => t!("show the battery"),
        "mute_mic" => t!("mute the microphone"),
        "louder" => t!("louder"),
        "quieter" => t!("quieter"),
        "bluetooth" => t!("Bluetooth on and off"),
        "phone_music" => t!("music from the phone"),
        _ => "?",
    }
}

// ── notes ───────────────────────────────────────────────────────────────────────────────────────────────────────────────────

pub fn hush_on() -> String {
    s(t!("Hush. Everything is quiet now."))
}
pub fn hush_off() -> String {
    s(t!("Everything is back."))
}
pub fn bluetooth(on: bool) -> String {
    s(if on { t!("Bluetooth is on.") } else { t!("Bluetooth is off.") })
}
pub fn no_headphones() -> String {
    s(t!("No headphones are set up on this PC yet."))
}
/// What Fix sound was about.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Broken {
    #[default]
    Speakers,
    Headphones,
    /// Headphones with a case.
    Buds,
    /// Windows' sound system itself.
    Windows,
}
/// `step` is the way that helped. Nothing at all leaves it at "The sound is back" or "That didn't help".
pub fn fixed(ok: bool, step: u8, what: Broken) -> String {
    s(match (ok, what, step) {
        (_, Broken::Windows, _) => t!("All outputs are gone. Restart the PC if they don't come back."),
        (_, Broken::Speakers, _) | (false, Broken::Headphones, _) => "",
        (true, _, 1 | 3) => t!("The sound is back. Windows had lost the way to your headphones."),
        (true, _, 2) => t!("The sound is back. A stuck call connection was the reason."),
        (true, ..) => t!("The sound is back. Your headphones were connected again."),
        (false, ..) => t!("That didn't help. Put them in the case for ten seconds, take them out and connect again."),
    })
}
pub fn sound_back() -> String {
    s(t!("Windows' sound works again."))
}
/// From here on, in dB, somebody notices that the output went down.
pub const WORTH_A_WORD: f32 = 3.0;
pub fn volume_went_down() -> String {
    s(t!("Windows' volume went down with me, so that nothing is suddenly loud. Turn it up as you like."))
}
pub fn sleep_started(minutes: u32) -> String {
    t!("Everything fades out in {} minutes.", minutes)
}
pub fn sleep_stopped() -> String {
    s(t!("The sleep timer is off."))
}
pub fn rest_over() -> String {
    s(t!("I'm awake again."))
}
pub fn no_phone() -> String {
    s(t!("No phone is set up on this PC for music."))
}

// ── files ───────────────────────────────────────────────────────────────────────────────────────────────────────────────────

pub fn not_ours() -> String {
    s(t!("That isn't a settings file of this app."))
}
pub fn unreadable() -> String {
    s(t!("The file can't be read."))
}
pub fn damaged() -> String {
    s(t!("This settings file is damaged, so nothing was changed."))
}
pub fn cant_save() -> String {
    s(t!("Your settings can't be saved right now. Is the disk full?"))
}
pub fn loaded() -> String {
    s(t!("Your settings are loaded."))
}
pub fn saved() -> String {
    s(t!("Saved."))
}
pub fn not_saved() -> String {
    s(t!("The file couldn't be written. Try another folder."))
}

// ── checks ──────────────────────────────────────────────────────────────────────────────────────────────────────────────────

/// "hush" → "Hush"
pub fn capital(t: &str) -> String {
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
pub fn check_loudness() -> String {
    s(t!("Your limit"))
}
pub fn check_even(output: &str) -> String {
    t!("Works on this output: {}.", output)
}
pub fn check_even_off() -> String {
    s(t!("Switched off. Every program is as loud as it wants to be."))
}
/// The guard is off, too.
pub fn check_nobody() -> String {
    format!("{}. {}", t!("Switched off"), t!("Nothing protects your ears right now."))
}
pub fn check_even_stuck() -> String {
    s(t!("Windows doesn't let me measure this output. Starting the PC again usually helps."))
}
pub fn check_no_output() -> String {
    s(t!("This PC has no speakers or headphones right now."))
}
pub fn check_resting() -> String {
    s(t!("Taking a rest. Every program is as you left it."))
}
pub fn check_first_run() -> String {
    s(t!("Pick your limit first. Until then nothing is changed."))
}
pub fn check_sound() -> String {
    s(t!("Windows' sound"))
}
pub fn sound_is_gone() -> String {
    s(t!("Windows' sound system isn't running, so no program can be heard. Start the PC again."))
}
pub fn check_guard() -> String {
    s(t!("Blast guard"))
}
pub fn check_guard_on() -> String {
    s(t!("Watching. Sudden loud sounds are cut at once."))
}
pub fn check_guard_off() -> String {
    s(t!("Switched off. Sudden loud sounds reach your ears."))
}
pub fn check_spatial() -> String {
    s(t!("Spatial sound"))
}
pub fn spatial_on(name: &str) -> String {
    t!("{} is on. Some games hide their level then, and the fox can't hear them.", name)
}
pub fn check_equalization() -> String {
    s(t!("Windows' loudness equalization"))
}
pub fn equalization_on() -> String {
    s(t!("It's on, and the two of us push against each other. Switch it off for this output."))
}
pub fn exclusive() -> String {
    s(t!("It takes the output for itself and goes past every slider. Look for \"exclusive mode\" in its settings."))
}
pub fn ducked() -> String {
    s(t!("Another program keeps turning it down, most likely Discord. There it's called \"attenuation\"."))
}
pub fn old_windows() -> String {
    s(t!("This Windows can't measure single programs exactly, so they may end up a little above or below your limit."))
}
pub fn no_room() -> String {
    s(t!("Windows' volume is at its end. Quiet programs can't get any louder."))
}
pub fn check_bluetooth() -> String {
    "Bluetooth".into()
}
pub fn no_radio() -> String {
    s(t!("This PC has no Bluetooth, or its adapter can't hear headphones."))
}
pub fn radio_unknown() -> String {
    s(t!("Windows doesn't say whether Bluetooth is on."))
}
pub fn connected_but_elsewhere(output: &str) -> String {
    t!("Connected, but the sound comes from: {}.", output)
}
pub fn connected_without_sound() -> String {
    s(t!("Connected, but Windows has no output for them."))
}
pub fn connected_fine() -> String {
    s(t!("Connected, and the sound is on them."))
}
pub fn several_nearby() -> String {
    s(t!("Several AirPods of the same model are nearby, so nothing happens by itself."))
}
pub fn heard_nearby() -> String {
    s(t!("Nearby and ready to connect."))
}
pub fn not_nearby() -> String {
    s(t!("Not nearby, or asleep in the closed case."))
}
pub fn check_microphone() -> String {
    s(t!("Microphone"))
}
pub fn call_quality(program: &str) -> String {
    t!("{} uses the microphone of your headphones, so everything sounds like a phone call.", program)
}
pub fn check_shortcuts() -> String {
    s(t!("Shortcuts"))
}
pub fn shortcuts_work() -> String {
    s(t!("All of them work."))
}
pub fn shortcuts_none() -> String {
    s(t!("None yet. Ctrl+Shift+F9 is good for your headphones, Ctrl+Shift+F10 for hush."))
}
pub fn check_start() -> String {
    s(t!("Start with Windows"))
}
pub fn start_on() -> String {
    s(t!("Yes, quietly by the clock."))
}
pub fn start_off() -> String {
    s(t!("No. Until you start it, nothing protects your ears."))
}
pub fn start_off_in_windows() -> String {
    s(t!("Switched off in Windows' Task Manager."))
}
pub fn check_crashes() -> String {
    s(t!("Crashes"))
}
pub fn crashes(n: usize) -> String {
    if n == 1 { s(t!("It had to start itself again once this week. A report helps to find out why.")) } else { t!("It had to start itself again {} times this week. A report helps to find out why.", n) }
}
pub fn check_light() -> String {
    s(t!("Light on your PC"))
}
pub fn too_busy() -> String {
    s(t!("Something in here worked far too much, twice. It has been slowed down. A report helps to find out why."))
}
pub fn check_update() -> String {
    s(t!("Updates"))
}
pub fn update_there(version: &str) -> String {
    t!("Version {} is there.", version)
}
pub fn fix_first_run() -> String {
    s(t!("Pick my limit"))
}
pub fn fix_page() -> String {
    s(t!("Show me"))
}
pub fn fix_windows() -> String {
    s(t!("Open Windows' page"))
}
pub fn fix_switch_on() -> String {
    s(t!("Switch on"))
}
pub fn fix_bring_sound() -> String {
    s(t!("Bring the sound over"))
}
pub fn fix_sound() -> String {
    s(t!("Fix sound"))
}
pub fn fix_use_mic(name: &str) -> String {
    t!("Use {}", name)
}
pub fn fix_report() -> String {
    s(t!("Save a report"))
}
pub fn kind_report() -> String {
    s(t!("Report"))
}
pub fn kind_settings() -> String {
    s(t!("Settings"))
}
pub fn kind_picture() -> String {
    s(t!("Pictures"))
}
pub fn not_a_picture() -> String {
    s(t!("That picture can't be read. Try a PNG or JPG."))
}

// ── updates ─────────────────────────────────────────────────────────────────────────────────────────────────────────────────

pub fn update_offline() -> String {
    s(t!("I couldn't ask for a new version. Is the internet there?"))
}
pub fn update_not_loaded() -> String {
    s(t!("The new version couldn't be loaded. Nothing has changed, try again later."))
}
pub fn update_wrong_sum() -> String {
    s(t!("What was loaded isn't what it should be, so it was thrown away. Try again later."))
}
pub fn update_not_started() -> String {
    s(t!("The setup couldn't be started. Nothing has changed."))
}
pub fn updated(version: &str) -> String {
    t!("Updated to version {}.", version)
}
