//! A named pipe that only this person can open, on this PC only: one line in, one line out. The command line and the test door use it.
use base::{
    say,
    win::{Own, wide},
};
use std::{
    io::{Error, ErrorKind, Result},
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::{IO::*, Pipes::*, Threading::*},
    },
    core::{HSTRING, PCWSTR},
};

fn io(e: windows::core::Error) -> Error {
    Error::from_raw_os_error(e.code().0 & 0xFFFF)
}
fn event() -> Result<Own> {
    unsafe { CreateEventW(None, true, false, None) }.map(Own).map_err(io)
}

/// Reads and writes with a time limit, and stops waiting when `stop` is set.
struct Wire {
    pipe: Own,
    done: Own,
    stop: Option<Arc<Own>>,
}
impl Wire {
    fn wait(&self, most: Option<Duration>, start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>) -> Result<usize> {
        unsafe {
            let _ = ResetEvent(self.done.0);
            let mut o = OVERLAPPED { hEvent: self.done.0, ..Default::default() };
            match start(&mut o) {
                Ok(()) => {}
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                    let on = [self.done.0, self.stop.as_ref().map(|s| s.0).unwrap_or_default()];
                    let r = WaitForMultipleObjects(&on[..1 + self.stop.is_some() as usize], false, most.map_or(INFINITE, |d| d.as_millis().min(u32::MAX as u128 - 1) as u32));
                    if r != WAIT_OBJECT_0 {
                        // `o` has to stay until Windows is done with it.
                        let _ = CancelIoEx(self.pipe.0, Some(&o));
                        let mut n = 0;
                        let _ = GetOverlappedResult(self.pipe.0, &o, &mut n, true);
                        return Err(if r == WAIT_TIMEOUT { ErrorKind::TimedOut } else { ErrorKind::Interrupted }.into());
                    }
                }
                Err(e) => return Err(io(e)),
            }
            let mut n = 0;
            GetOverlappedResult(self.pipe.0, &o, &mut n, false).map_err(io)?;
            Ok(n as usize)
        }
    }
    /// The next line without its end. `None` = the other side is gone. `rest` keeps what came after it.
    fn line(&self, rest: &mut Vec<u8>, most: Duration) -> Result<Option<String>> {
        let until = Instant::now() + most;
        loop {
            if let Some(i) = rest.iter().position(|b| *b == b'\n') {
                let l: Vec<u8> = rest.drain(..=i).collect();
                return Ok(Some(String::from_utf8_lossy(&l).trim().to_string()));
            }
            if rest.len() > 16 << 20 {
                return Err(ErrorKind::InvalidData.into());
            }
            let mut b = [0u8; 8192];
            let n = match self.wait(Some(until.saturating_duration_since(Instant::now())), |o| unsafe { ReadFile(self.pipe.0, Some(&mut b), None, Some(o)) }) {
                Ok(0) => return Ok(None),
                Ok(n) => n,
                Err(e) if matches!(e.raw_os_error().map(|c| WIN32_ERROR(c as u32)), Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_PIPE_NOT_CONNECTED)) => return Ok(None),
                Err(e) => return Err(e),
            };
            rest.extend_from_slice(&b[..n]);
        }
    }
    fn write(&self, text: &str, most: Duration) -> Result<()> {
        // A line end inside the text would be the end of the line.
        let b = (text.replace(['\r', '\n'], " ") + "\n").into_bytes();
        let mut at = 0;
        while at < b.len() {
            at += self.wait(Some(most), |o| unsafe { WriteFile(self.pipe.0, Some(&b[at..]), None, Some(o)) })?;
        }
        Ok(())
    }
}

pub struct Server {
    stop: Arc<Own>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Server {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.stop.0);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn make(name: &str) -> Result<Own> {
    let who = crate::os::person().ok_or(ErrorKind::PermissionDenied)?;
    // Only this person, and also a normal program of theirs when we run with administrator rights. It belongs to them and not to
    // "the administrators", so that whoever asks can see whose it is.
    let rule = HSTRING::from(format!("O:{who}D:P(A;;GA;;;{who})S:(ML;;NW;;;ME)"));
    unsafe {
        let mut d = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&rule, SDDL_REVISION_1, &mut d, None).map_err(io)?;
        let a = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: d.0, bInheritHandle: false.into() };
        let h = CreateNamedPipeW(&HSTRING::from(name), PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 1 << 16, 1 << 16, 0, Some(&a));
        let e = Error::last_os_error();
        LocalFree(Some(HLOCAL(d.0)));
        if h.is_invalid() { Err(e) } else { Ok(Own(h)) }
    }
}

/// Answers every line that comes in, one visitor after the other. `patience` is how long a visitor may be silent.
pub fn serve(name: &str, patience: Duration, answer: impl Fn(&str) -> String + Send + 'static) -> Result<Server> {
    let (stop, pipe) = (Arc::new(event()?), make(name)?);
    let w = Wire { pipe, done: event()?, stop: Some(stop.clone()) };
    let thread = std::thread::Builder::new().name("pipe".into()).stack_size(512 << 10).spawn(move || {
        loop {
            match w.wait(None, |o| unsafe { ConnectNamedPipe(w.pipe.0, Some(o)) }) {
                Err(e) if e.kind() == ErrorKind::Interrupted => return,
                // Somebody was faster than we were waiting.
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_CONNECTED.0 as i32) => {}
                Err(e) if e.raw_os_error() != Some(ERROR_NO_DATA.0 as i32) => {
                    say!("pipe", "{e}");
                    std::thread::sleep(Duration::from_secs(1));
                }
                _ => {}
            }
            let mut rest = vec![];
            while let Ok(Some(l)) = w.line(&mut rest, patience) {
                if l.is_empty() {
                    continue;
                }
                let said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer(&l))).unwrap_or_else(|_| "{\"ok\":false,\"text\":\"a mistake of ours\"}".into());
                if w.write(&said, Duration::from_secs(5)).is_err() {
                    break;
                }
            }
            unsafe {
                // Wait until the visitor has read everything, but not forever.
                let _ = DisconnectNamedPipe(w.pipe.0);
                if WaitForSingleObject(w.stop.as_ref().map(|s| s.0).unwrap_or_default(), 0) == WAIT_OBJECT_0 {
                    return;
                }
            }
        }
    })?;
    Ok(Server { stop, thread: Some(thread) })
}

/// Whose pipe is it? Anybody on this PC can take a name that is still free.
fn owner(pipe: HANDLE) -> Option<String> {
    unsafe {
        let (mut who, mut d) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
        GetSecurityInfo(pipe, SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut who), None, None, None, Some(&mut d)).ok().ok()?;
        let text = crate::os::sid(who);
        LocalFree(Some(HLOCAL(d.0)));
        text
    }
}
const ADMINISTRATORS: &str = "S-1-5-32-544";

/// Sends one line and waits for the answer. Also gives the number of the process that answered, and that comes from Windows.
/// `NotFound` = nobody is there. `PermissionDenied` = somebody else has taken our name.
pub fn ask(name: &str, line: &str, most: Duration) -> Result<(String, u32)> {
    let me = crate::os::person().ok_or(ErrorKind::PermissionDenied)?;
    ask_one_of(&[&me, ADMINISTRATORS], name, line, most)
}
fn ask_one_of(who: &[&str], name: &str, line: &str, most: Duration) -> Result<(String, u32)> {
    let until = Instant::now() + most;
    let n = wide(name);
    let pipe = loop {
        // The other side may know who we are, but not act in our name.
        let r = unsafe { CreateFileW(PCWSTR(n.as_ptr()), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None) };
        match r {
            Ok(h) => break Own(h),
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && Instant::now() < until => unsafe {
                let _ = WaitNamedPipeW(PCWSTR(n.as_ptr()), until.saturating_duration_since(Instant::now()).as_millis().clamp(1, 60_000) as u32);
            },
            Err(e) => return Err(io(e)),
        }
    };
    if !owner(pipe.0).is_some_and(|o| who.contains(&o.as_str())) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    let mut pid = 0;
    unsafe { GetNamedPipeServerProcessId(pipe.0, &mut pid) }.map_err(io)?;
    let w = Wire { pipe, done: event()?, stop: None };
    w.write(line, most)?;
    let said = w.line(&mut vec![], until.saturating_duration_since(Instant::now()))?.ok_or(ErrorKind::BrokenPipe)?;
    Ok((said, pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(t: &str) -> String {
        format!(r"\\.\pipe\wits-test-{}-{t}", std::process::id())
    }
    #[test]
    fn questions_get_answers() {
        let n = name("a");
        assert_eq!(ask(&n, "x", Duration::from_secs(1)).unwrap_err().kind(), ErrorKind::NotFound);
        let s = serve(&n, Duration::from_secs(2), |l| format!("{l}\nyes ą {}", "x".repeat(100_000))).unwrap();
        let many: Vec<_> = (0..8).map(|i| {
            let n = n.clone();
            std::thread::spawn(move || ask(&n, &format!("q{i}"), Duration::from_secs(30)).unwrap().0)
        }).collect();
        for (i, t) in many.into_iter().enumerate() {
            let a = t.join().unwrap();
            assert!(a.starts_with(&format!("q{i} yes ą x")) && a.len() > 100_000, "{}", &a[..20]);
        }
        // The name is taken, so nobody can pretend to be us.
        assert!(serve(&n, Duration::from_secs(2), |_| String::new()).is_err());
        let t = Instant::now();
        drop(s);
        assert!(t.elapsed() < Duration::from_secs(1));
        assert!(ask(&n, "x", Duration::from_secs(1)).is_err());
    }
    #[test]
    fn a_silent_visitor_does_not_block_the_others() {
        let n = name("b");
        let _s = serve(&n, Duration::from_millis(200), |_| "ok".into()).unwrap();
        let _silent = std::fs::OpenOptions::new().read(true).write(true).open(&n).unwrap();
        assert_eq!(ask(&n, "x", Duration::from_secs(20)).unwrap(), ("ok".into(), std::process::id()));
    }
    #[test]
    fn a_name_that_somebody_else_has_taken_is_not_ours() {
        let n = name("d");
        let _s = serve(&n, Duration::from_secs(2), |_| "give me your words".into()).unwrap();
        assert_eq!(ask_one_of(&["S-1-5-21-1-2-3-1001"], &n, "x", Duration::from_secs(5)).unwrap_err().kind(), ErrorKind::PermissionDenied);
    }
    #[test]
    fn a_mistake_in_an_answer_is_an_answer() {
        let n = name("c");
        let _s = serve(&n, Duration::from_secs(1), |l| if l == "bad" { panic!("on purpose") } else { "fine".into() }).unwrap();
        assert!(ask(&n, "bad", Duration::from_secs(5)).unwrap().0.contains("mistake"));
        assert_eq!(ask(&n, "good", Duration::from_secs(5)).unwrap().0, "fine");
    }
}
