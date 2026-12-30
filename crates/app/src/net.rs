//! The only file that ever talks to the internet, and only `update` calls it. Windows does the work (WinHTTP), with the person's proxy.
use windows::{
    Win32::{
        Foundation::GetLastError,
        Networking::WinHttp::*,
        Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash},
    },
    core::{HSTRING, PCWSTR, w},
};

#[derive(Debug, PartialEq)]
pub enum Trouble {
    /// No internet, or the other side doesn't answer.
    Offline,
    /// The other side said no, with this number.
    Status(u32),
    TooBig,
    /// We don't want to know the rest any more.
    Stopped,
    Other(u32),
}
fn last() -> Trouble {
    match unsafe { GetLastError() }.0 {
        // Timeout, unknown name, no connection, connection lost, no answer.
        12002 | 12007 | 12029 | 12030 | 12152 => Trouble::Offline,
        e => Trouble::Other(e),
    }
}

struct Handle(*mut core::ffi::c_void);
impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Result<Handle, Trouble> {
        if h.is_null() { Err(last()) } else { Ok(Handle(h)) }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// `https://host:port/path` in its parts. Plain http only for this PC itself, which is how it's tested.
fn parts(url: &str) -> Option<(bool, String, u16, String)> {
    let (safe, rest) = match url.split_once("://")? {
        ("https", r) => (true, r),
        ("http", r) if r.starts_with("127.0.0.1:") => (false, r),
        _ => return None,
    };
    let (host, path) = rest.split_once('/').map_or((rest, String::from("/")), |(h, p)| (h, format!("/{p}")));
    let (name, port) = match host.rsplit_once(':') {
        Some((n, p)) => (n, p.parse().ok()?),
        None => (host, if safe { 443 } else { 80 }),
    };
    (!name.is_empty() && !name.contains(['@', ' '])).then(|| (safe, name.to_string(), port, path))
}

/// Fetches a file into memory. `progress` hears how much is here and how much there will be, and returns `false` to stop.
pub fn fetch(url: &str, accept: &str, most: usize, progress: &mut dyn FnMut(usize, Option<usize>) -> bool) -> Result<Vec<u8>, Trouble> {
    let (safe, host, port, path) = parts(url).ok_or(Trouble::Other(0))?;
    unsafe {
        let agent = HSTRING::from(concat!("why-is-this-so-loud/", env!("CARGO_PKG_VERSION")));
        let session = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 20_000);
        let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
        let r = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if safe { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }))?;
        let head: Vec<u16> = format!("Accept: {accept}").encode_utf16().collect();
        let number = |what: u32| {
            let (mut v, mut n) = (0u32, 4u32);
            WinHttpQueryHeaders(r.0, what | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut v).cast()), &mut n, std::ptr::null_mut()).is_ok().then_some(v)
        };
        let mut status = 0;
        // The second time is for a proxy that wants to know who asks: Windows answers with the person's own sign-in.
        for again in [false, true] {
            WinHttpSendRequest(r.0, Some(&head), None, 0, 0, 0).map_err(|_| last())?;
            WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|_| last())?;
            status = number(WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
            if status != 407 || again {
                break;
            }
            let (mut all, mut first, mut target) = (0, 0, 0);
            WinHttpQueryAuthSchemes(r.0, &mut all, &mut first, &mut target).map_err(|_| Trouble::Status(407))?;
            let Some(scheme) = [WINHTTP_AUTH_SCHEME_NEGOTIATE.0, WINHTTP_AUTH_SCHEME_NTLM.0].into_iter().find(|s| all & s != 0) else { break };
            let _ = WinHttpSetCredentials(r.0, target, scheme, PCWSTR::null(), PCWSTR::null(), std::ptr::null_mut());
        }
        if status != 200 {
            return Err(Trouble::Status(status));
        }
        let all = number(WINHTTP_QUERY_CONTENT_LENGTH).map(|n| n as usize);
        if all.is_some_and(|n| n > most) {
            return Err(Trouble::TooBig);
        }
        let mut got = Vec::with_capacity(all.unwrap_or(0));
        let mut b = vec![0u8; 64 << 10];
        loop {
            let mut n = 0u32;
            WinHttpReadData(r.0, b.as_mut_ptr().cast(), b.len() as u32, &mut n).map_err(|_| last())?;
            if n == 0 {
                // Cut off in the middle isn't the end.
                return if all.is_none_or(|a| a == got.len()) { Ok(got) } else { Err(Trouble::Offline) };
            }
            got.extend_from_slice(&b[..n as usize]);
            if got.len() > most {
                return Err(Trouble::TooBig);
            }
            if !progress(got.len(), all) {
                return Err(Trouble::Stopped);
            }
        }
    }
}

pub fn sha256(data: &[u8]) -> Option<String> {
    let mut h = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut h) }.is_ok().then(|| h.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_safe_addresses() {
        assert_eq!(parts("https://api.github.com/repos/x"), Some((true, "api.github.com".into(), 443, "/repos/x".into())));
        assert_eq!(parts("http://127.0.0.1:8123/a?b"), Some((false, "127.0.0.1".into(), 8123, "/a?b".into())));
        for bad in ["http://github.com/x", "ftp://a/b", "github.com", "https://", "https://me@evil.com/x"] {
            assert_eq!(parts(bad), None, "{bad}");
        }
    }
    #[test]
    fn the_sum_is_the_known_one() {
        assert_eq!(sha256(b"abc").as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }
    #[test]
    fn nobody_there() {
        // A port of this PC where nobody listens.
        assert_eq!(fetch("http://127.0.0.1:1/x", "*/*", 100, &mut |_, _| true), Err(Trouble::Offline));
    }
}
