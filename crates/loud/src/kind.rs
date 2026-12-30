//! What sort of program is it? By file name and folder. Everything unknown is `Other`, which suits browsers and videos.
use crate::learn::Kind;
use std::path::Path;

/// Recorders and programs for making music: a moving slider would end up in somebody's recording.
const EXEMPT: &[&str] = &[
    "obs64", "obs32", "obs", "streamlabs", "streamlabs desktop", "xsplit.core", "audacity", "ableton", "fl", "fl64", "fl studio", "reaper", "cubase", "nuendo", "bitwig studio", "bitwig",
    "studio one", "voicemeeter", "voicemeeterpro", "voicemeeter8", "voicemeeter8x64", "protools", "adobe audition", "audition", "adobe premiere pro", "afterfx", "resolve", "reason", "cakewalk",
    "sonar", "waveform", "ardour", "lmms", "ocenaudio", "wavelab", "acid", "vegas", "camtasia", "bandicam", "vbcable_controlpanel", "guitar rig", "amplitube", "maschine", "traktor", "serato dj", "serato dj pro",
    "rekordbox", "virtualdj", "mixxx", "soundtrap", "gigperformer", "cantabile", "element", "renoise", "musescore", "sibelius", "dorico", "finale",
];
const MUSIC: &[&str] = &[
    "spotify", "applemusic", "amplibraryagent", "itunes", "foobar2000", "musicbee", "winamp", "aimp", "tidal", "deezer", "qobuz", "amazon music", "plexamp", "roon", "mediamonkey", "dopamine",
    "strawberry", "clementine", "soundcloud", "youtube music", "ytmdesktop", "cider", "audirvana", "nuclear", "music.ui", "microsoft.media.player", "wmplayer", "groove",
];
const BROWSERS: &[&str] = &[
    "chrome", "msedge", "firefox", "opera", "opera_gx", "brave", "vivaldi", "iexplore", "arc", "zen", "librewolf", "waterfox", "thorium", "chromium", "floorp", "palemoon", "seamonkey", "duckduckgo", "browser", "yandex",
    "helium", "comet", "dia", "tor",
];
/// They fill the screen without being games.
const NO_GAMES: &[&str] = &[
    "vlc", "mpv", "mpvnet", "mpc-hc", "mpc-hc64", "mpc-be", "mpc-be64", "potplayer", "potplayermini", "potplayermini64", "kmplayer", "gom", "plex", "plexhtpc", "kodi", "stremio", "jellyfinmediaplayer", "netflix", "disney+",
    "video.ui", "smplayer", "powerdvd", "powerpnt", "acrord32", "acrobat", "discord", "discordptb", "discordcanary", "ms-teams", "teams", "zoom", "slack", "skype", "whatsapp", "telegram", "signal", "explorer", "applicationframehost",
    "mstsc", "anydesk", "teamviewer", "parsec", "moonlight", "steam", "steamwebhelper", "epicgameslauncher", "eadesktop", "galaxyclient", "ubisoftconnect", "battle.net", "riotclientservices",
];
const GAME_FOLDERS: &[&str] = &[
    "\\steamapps\\common\\", "\\epic games\\", "\\ea games\\", "\\electronic arts\\", "\\origin games\\", "\\xboxgames\\", "\\gog galaxy\\games\\", "\\gog games\\", "\\riot games\\", "\\ubisoft game launcher\\games\\",
    "\\ubisoft\\ubisoft game launcher\\games\\", "\\roblox\\versions\\", "\\battlestate games\\", "\\wargaming.net\\", "\\world_of_tanks", "\\minecraft",
];
/// Helpers that play the sound of the program that started them.
const HELPERS: &[&str] = &["msedgewebview2", "steamwebhelper", "amplibraryagent", "qtwebengineprocess", "cefsharp.browsersubprocess", "cefprocess", "eawebhelper", "epicwebhelper", "webviewhost", "electron"];

fn stem(exe: &Path) -> String {
    exe.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}
/// "fl studio 24" is "fl studio" too.
fn known(list: &[&str], stem: &str) -> bool {
    let short = stem.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, ' ' | '.' | '-' | '_'));
    list.iter().any(|k| *k == stem || *k == short) || list.iter().any(|k| k.len() > 5 && stem.starts_with(k) && stem[k.len()..].starts_with([' ', '-', '_']))
}
pub fn exempt(exe: &Path) -> bool {
    known(EXEMPT, &stem(exe))
}
pub fn browser(exe: &Path) -> bool {
    known(BROWSERS, &stem(exe))
}
pub fn helper(exe: &Path) -> bool {
    known(HELPERS, &stem(exe))
}
/// It can be a game when it fills the screen.
pub fn may_be_game(exe: &Path) -> bool {
    let s = stem(exe);
    !(known(BROWSERS, &s) || known(NO_GAMES, &s) || known(MUSIC, &s) || known(EXEMPT, &s) || known(HELPERS, &s))
}
/// `games` are the exe paths in Windows' own list, in small letters.
pub fn kind(exe: &Path, games: &[String]) -> Kind {
    let (s, path) = (stem(exe), exe.to_string_lossy().to_lowercase());
    if known(MUSIC, &s) {
        Kind::Music
    } else if may_be_game(exe) && (GAME_FOLDERS.iter().any(|f| path.contains(f)) || games.contains(&path)) {
        Kind::Game
    } else {
        Kind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sorts_programs() {
        let k = |p: &str| kind(Path::new(p), &["d:\\my games\\thing.exe".into()]);
        assert_eq!(k(r"C:\Program Files (x86)\Steam\steamapps\common\Portal 2\portal2.exe"), Kind::Game);
        assert_eq!(k(r"D:\My Games\Thing.exe"), Kind::Game);
        assert_eq!(k(r"C:\Program Files (x86)\Steam\steam.exe"), Kind::Other);
        assert_eq!(k(r"C:\Program Files\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"), Kind::Other);
        assert_eq!(k(r"C:\Users\a\AppData\Roaming\Spotify\Spotify.exe"), Kind::Music);
        assert_eq!(k(r"C:\Program Files\Mozilla Firefox\firefox.exe"), Kind::Other);
        assert!(!may_be_game(Path::new("vlc.exe")) && !may_be_game(Path::new("chrome.exe")) && may_be_game(Path::new("cs2.exe")));
    }
    #[test]
    fn leaves_recorders_alone() {
        for e in ["obs64.exe", "Audacity.exe", "FL64.exe", "reaper.exe", "Cubase13.exe", "Ableton Live 12 Suite.exe", "Studio One.exe", "voicemeeter8x64.exe"] {
            assert!(exempt(Path::new(e)), "{e}");
        }
        for e in ["firefox.exe", "flux.exe", "elementary.exe", "Discord.exe"] {
            assert!(!exempt(Path::new(e)), "{e}");
        }
    }
}
