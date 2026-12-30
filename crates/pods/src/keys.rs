//! With the two keys that a Mac keeps for every pair (2.9) nothing has to be guessed: one tells whether a changing address belongs to
//! the pair, the other opens the encrypted end of the adverts, which has the battery in steps of 1 %.
//! Where the keys are on a Mac: Keychain, "MobileBluetooth", `MagicAccIRK` and `MagicAccEncKey`.
use crate::advert::Level;
use windows::{Win32::Security::Cryptography::*, core::w};

/// AES-128 on one block, done by Windows.
struct Aes(BCRYPT_KEY_HANDLE);
// Windows allows a finished key to be used from any thread.
unsafe impl Send for Aes {}
unsafe impl Sync for Aes {}
impl Aes {
    fn new(key: &[u8; 16]) -> Option<Aes> {
        unsafe {
            let (mut alg, mut h) = (BCRYPT_ALG_HANDLE::default(), BCRYPT_KEY_HANDLE::default());
            BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_AES_ALGORITHM, None, Default::default()).ok().ok()?;
            let r = BCryptSetProperty(alg.into(), BCRYPT_CHAINING_MODE, bytes_of(w!("ChainingModeECB").as_wide()), 0)
                .ok()
                .and_then(|_| BCryptGenerateSymmetricKey(alg, &mut h, None, key, 0).ok());
            // The key keeps what it needs of the provider.
            let _ = BCryptCloseAlgorithmProvider(alg, 0);
            r.ok().map(|_| Aes(h))
        }
    }
    fn run(&self, block: &[u8; 16], open: bool) -> Option<[u8; 16]> {
        let (mut out, mut n) = ([0u8; 16], 0u32);
        let r = unsafe {
            if open {
                BCryptDecrypt(self.0, Some(block), None, None, Some(&mut out), &mut n, Default::default())
            } else {
                BCryptEncrypt(self.0, Some(block), None, None, Some(&mut out), &mut n, Default::default())
            }
        };
        (r.is_ok() && n == 16).then_some(out)
    }
}
impl Drop for Aes {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyKey(self.0);
        }
    }
}
fn bytes_of(w: &[u16]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2) }
}

/// Battery from the encrypted end, in the order of the message: the talking bud, the other one, the case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exact {
    pub talking: Option<Level>,
    pub other: Option<Level>,
    pub case: Option<Level>,
}

/// What the case of newer models says by itself, also when it's shut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaseSays {
    pub open: bool,
    pub count: u8,
    pub case: Option<Level>,
    /// Only while they are inside.
    pub left: Option<Level>,
    pub right: Option<Level>,
}

#[derive(Default)]
pub struct Keys {
    /// Mac and AirPods write this key the other way round than the Bluetooth specification does, other sources don't. Both are tried.
    who: Option<[Aes; 2]>,
    what: Option<Aes>,
}

/// 32 hex digits, with dashes, spaces, colons or nothing between them.
pub fn from_text(t: &str) -> Option<[u8; 16]> {
    let d: Vec<u8> = t.chars().filter(|c| !matches!(c, '-' | ' ' | ':' | '\t' | '\r' | '\n')).map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    if d.len() != 32 {
        return None;
    }
    let mut k = [0; 16];
    for (k, p) in k.iter_mut().zip(d.chunks_exact(2)) {
        *k = p[0] << 4 | p[1];
    }
    Some(k)
}

fn level(b: u8) -> Option<Level> {
    // FF is "not known", not "127 % and charging".
    (b & 0x7F <= 100).then_some((b & 0x7F, b & 0x80 != 0))
}

impl Keys {
    pub fn new(who: Option<&str>, what: Option<&str>) -> Keys {
        Keys {
            who: who.and_then(from_text).and_then(|k| {
                let mut r = k;
                r.reverse();
                Some([Aes::new(&r)?, Aes::new(&k)?])
            }),
            what: what.and_then(from_text).and_then(|k| Aes::new(&k)),
        }
    }
    /// Does this changing address belong to the pair? `None`: no key, or an address of another kind.
    /// The lower half of such an address is a checksum of the upper half, made with the key (Bluetooth Core, Vol 3, Part H, 2.2.2).
    pub fn mine(&self, address: u64) -> Option<bool> {
        let who = self.who.as_ref()?;
        if address >> 46 != 0b01 {
            return None;
        }
        let mut b = [0u8; 16];
        b[13..].copy_from_slice(&address.to_be_bytes()[2..5]);
        let hash = &address.to_be_bytes()[5..8];
        Some(who.iter().any(|k| k.run(&b, false).is_some_and(|o| &o[13..] == hash)))
    }
    /// One of the addresses that this pair would use.
    #[cfg(test)]
    pub fn an_address(&self, n: u16) -> u64 {
        let mut b = [0u8; 16];
        b[13..].copy_from_slice(&[0x55, (n >> 8) as u8, n as u8]);
        let o = self.who.as_ref().and_then(|k| k[1].run(&b, false)).unwrap();
        u64::from_be_bytes([0, 0, b[13], b[14], b[15], o[13], o[14], o[15]])
    }
    pub fn can_open(&self) -> bool {
        self.what.is_some()
    }
    pub fn open(&self, sealed: &[u8; 16]) -> Option<Exact> {
        let p = self.what.as_ref()?.run(sealed, true)?;
        Some(Exact { talking: level(p[1]), other: level(p[2]), case: level(p[3]) })
    }
    /// The message of the case (`07 11 06`). Its address can't be checked, but three bytes that are always zero can
    /// (stuffz/airpods, `docs/ble.md`).
    pub fn open_case(&self, sealed: &[u8; 16]) -> Option<CaseSays> {
        let p = self.what.as_ref()?.run(sealed, true)?;
        if (p[8], p[10], p[11]) != (0, 0, 0) || p[3..6].iter().any(|b| *b != 0xFF && b & 0x7F > 100) {
            return None;
        }
        Some(CaseSays { open: p[2] & 8 == 0, count: p[2] & 7, case: level(p[3]), left: level(p[4]), right: level(p[5]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> [u8; 16] {
        from_text(s).unwrap()
    }

    #[test]
    fn aes_does_what_the_standard_says() {
        // FIPS 197, appendix C.1
        let k = Aes::new(&hex("000102030405060708090a0b0c0d0e0f")).unwrap();
        let (clear, sealed) = (hex("00112233445566778899aabbccddeeff"), hex("69c4e0d86a7b0430d8cdb78070b4c55a"));
        assert_eq!((k.run(&clear, false), k.run(&sealed, true)), (Some(sealed), Some(clear)));
    }

    #[test]
    fn the_address_checksum_of_the_bluetooth_specification() {
        // Bluetooth Core, Vol 3, Part H, appendix D.7: key ec02…7d9b, upper half 708194, checksum 0dfbaa.
        let spec = Keys::new(Some("ec0234a3 57c8ad05 341010a6 0a397d9b"), None);
        let mac = Keys::new(Some("9B-7D-39-0A-A6-10-10-34-05-AD-C8-57-A3-34-02-EC"), None);
        for k in [&spec, &mac] {
            assert_eq!(k.mine(0x7081_940D_FBAA), Some(true));
            assert_eq!(k.mine(0x7081_940D_FBAB), Some(false));
            assert_eq!(k.mine(0x4081_940D_FBAA), Some(false));
            assert_eq!(k.mine(k.an_address(7)), Some(true));
        }
        assert_eq!(spec.mine(0xC081_940D_FBAA), None, "not a changing address");
        assert_eq!(Keys::new(None, Some("ec0234a357c8ad05341010a60a397d9b")).mine(0x7081_940D_FBAA), None);
    }

    #[test]
    fn keys_as_people_paste_them() {
        assert_eq!(from_text(" 00:11-22 33445566778899aabbCCDDEEff\r\n"), Some(hex("00112233445566778899aabbccddeeff")));
        for bad in ["", "0011", "00112233445566778899aabbccddeefg", "00112233445566778899aabbccddeeff00", "zażółć gęślą jaźń"] {
            assert_eq!(from_text(bad), None, "{bad}");
        }
        assert!(!Keys::new(Some("nonsense"), Some("")).can_open());
    }

    /// Sealed with OpenSSL and a made-up key, in the layout that stuffz/airpods (MIT) recorded.
    #[test]
    fn exact_battery() {
        let k = Keys::new(None, Some("0f1e2d3c4b5a69788796a5b4c3d2e1f0"));
        assert_eq!(k.open(&hex(SEALED_BUDS)), Some(Exact { talking: Some((94, true)), other: Some((93, true)), case: Some((61, true)) }));
        assert_eq!(k.open(&hex(SEALED_OUT)), Some(Exact { talking: Some((94, false)), other: Some((93, false)), case: None }));
        let c = k.open_case(&hex(SEALED_CASE)).unwrap();
        assert_eq!(c, CaseSays { open: false, count: 0, case: Some((61, false)), left: Some((94, true)), right: Some((93, true)) });
        let c = k.open_case(&hex(SEALED_CASE_OPEN)).unwrap();
        assert_eq!(c, CaseSays { open: true, count: 3, case: Some((61, false)), left: Some((94, true)), right: None });
        // Somebody else's case, or a wrong key.
        assert_eq!(Keys::new(None, Some("0f1e2d3c4b5a69788796a5b4c3d2e1f1")).open_case(&hex(SEALED_CASE)), None);
        assert_eq!(Keys::default().open(&[0; 16]), None);
    }
    const SEALED_BUDS: &str = "15a7a3e55f8a1e92706dc93b4d07dc1d";
    const SEALED_OUT: &str = "fc2a6ed1037a1246cbc12d57238ea6bb";
    const SEALED_CASE: &str = "3f67ba83dfe4333f45d2b78ba965e6ee";
    const SEALED_CASE_OPEN: &str = "3881e888e29aaa0818bdf5b08228432e";
}
