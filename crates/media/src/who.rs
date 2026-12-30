//! Turns the name of an artist or channel into a number that means nothing outside this PC. The volume half remembers loudness by
//! it, so no names end up on disk, and nobody can look them up from the numbers either: a secret made once per PC goes in, too.
use base::{paths, say};
use std::sync::OnceLock;
use windows::Win32::Security::Cryptography::*;

fn secret() -> &'static [u8] {
    static S: OnceLock<Vec<u8>> = OnceLock::new();
    S.get_or_init(|| {
        let p = paths::data().join("secret.bin");
        if let Ok(b) = std::fs::read(&p)
            && b.len() == 32
        {
            return b;
        }
        let mut b = vec![0u8; 32];
        if unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_err() || std::fs::write(&p, &b).is_err() {
            say!("media", "no lasting secret: what is learned about channels is forgotten at the next start");
        }
        b
    })
}

/// The same person in the ways players write them: spaces, capitals, and YouTube's automatic "- Topic" channels.
fn plain(name: &str) -> String {
    let n = name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    n.strip_suffix(" - topic").unwrap_or(&n).to_string()
}

/// `None` = the player doesn't say who it is.
pub fn who(name: &str) -> Option<u64> {
    number(secret(), name)
}
fn number(secret: &[u8], name: &str) -> Option<u64> {
    let n = plain(name);
    if n.is_empty() {
        return None;
    }
    let mut h = [0u8; 32];
    let ok = unsafe { BCryptHash(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(secret), n.as_bytes(), &mut h) }.is_ok();
    ok.then(|| u64::from_le_bytes([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]]))
}

/// "(3) Song" and "▶ Song" are the same song: pages write unread messages and their state in front.
fn bare(title: &str) -> &str {
    let t = title.trim_start();
    let t = t.strip_prefix('(').and_then(|r| r.split_once(')')).filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '+')).map_or(t, |(_, r)| r);
    t.trim_start_matches(|c: char| !c.is_alphanumeric()).trim_end()
}
/// For comparing titles within one run, and for the volume half to know a song again. Never leaves the memory. Never 0, which means "not known yet".
pub fn mark(title: &str, artist: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (bare(title), artist.trim()).hash(&mut h);
    h.finish().max(1)
}
/// Still the same thing, only written in another way? Pages without media information change their title when they are paused, like
/// "Paused - Some song". Title and artist, before and now.
pub fn same_thing(a: (&str, &str), b: (&str, &str)) -> bool {
    let (x, y) = (bare(a.0).to_lowercase(), bare(b.0).to_lowercase());
    let (long, short) = if x.len() >= y.len() { (x, y) } else { (y, x) };
    let artist = a.1.trim() == b.1.trim() || a.1.trim().is_empty() || b.1.trim().is_empty();
    // As whole words, or "Part 1" would be "Part 10".
    let inside = long.find(&short).is_some_and(|i| {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        !word(long[..i].chars().next_back()) && !word(long[i + short.len()..].chars().next())
    });
    artist && !short.is_empty() && inside && short.len() * 2 >= long.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_same_channel_is_the_same_number_and_only_on_this_pc() {
        let (a, b) = ([1u8; 32], [2u8; 32]);
        assert_eq!(number(&a, "Some Channel"), number(&a, "  some   channel "));
        assert_eq!(number(&a, "Some Channel - Topic"), number(&a, "Some Channel"));
        assert_ne!(number(&a, "Some Channel"), number(&a, "Other Channel"));
        assert_ne!(number(&a, "Some Channel"), number(&b, "Some Channel"));
        assert_eq!((number(&a, ""), number(&a, "  ")), (None, None));
        // HMAC-SHA256, test case 1 of RFC 4231.
        assert_eq!(number(&[0x0b; 20], "hi there").is_some(), true);
        let mut h = [0u8; 32];
        assert!(unsafe { BCryptHash(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(&[0x0b; 20]), b"Hi There", &mut h) }.is_ok());
        assert_eq!(h[..4], [0xb0, 0x34, 0x4c, 0x61]);
    }
    #[test]
    fn the_same_thing_written_differently() {
        assert!(same_thing(("Some long song", ""), ("Paused - Some long song", "")));
        assert!(same_thing(("▶ Some song", "A"), ("Some song", "A")));
        assert!(same_thing(("Some song", ""), ("Some song", "Now with an artist")));
        for (a, b) in [(("Some song", "A"), ("Other song", "A")), (("Some song", "A"), ("Some song", "B")), (("Part 1", "A"), ("Part 10", "A")), (("A video - YouTube", ""), ("YouTube", "")), (("Song", "A"), ("", "")), (("", ""), ("Song", "A"))] {
            assert!(!same_thing(a, b), "{a:?} {b:?}");
        }
    }
    #[test]
    fn small_changes_in_front_of_a_title_don_t_count() {
        assert_eq!(mark("(3) Song", "A"), mark("Song", "A"));
        assert_eq!(mark("▶ Song", "A"), mark("Song ", "A"));
        assert_ne!(mark("(Live) Song", "A"), mark("Song", "A"));
        assert_ne!(mark("Song", "A"), mark("Song", "B"));
    }
}
