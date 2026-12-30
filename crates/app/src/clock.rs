//! Times of day the way the person's Windows writes them.
use std::time::SystemTime;
use windows::Win32::{Globalization::*, System::SystemInformation::GetLocalTime};

/// `14:20` or `2:20 PM`, for a moment not far from now.
pub fn text(at: SystemTime) -> String {
    let now = unsafe { GetLocalTime() };
    let from_now = match at.duration_since(SystemTime::now()) {
        Ok(d) => d.as_secs_f64(),
        Err(e) => -e.duration().as_secs_f64(),
    };
    let today = now.wHour as f64 * 3600.0 + now.wMinute as f64 * 60.0 + now.wSecond as f64;
    // Half a minute more, so that "in an hour" isn't shown as one minute less.
    let s = (today + from_now + 30.0).rem_euclid(86_400.0) as u32;
    let mut t = now;
    (t.wHour, t.wMinute, t.wSecond) = ((s / 3600) as u16, (s / 60 % 60) as u16, 0);
    let mut b = [0u16; 32];
    let n = unsafe { GetTimeFormatEx(None, TIME_NOSECONDS, Some(&t), None, Some(&mut b)) };
    if n > 1 { String::from_utf16_lossy(&b[..n as usize - 1]) } else { format!("{:02}:{:02}", t.wHour, t.wMinute) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_hour_later_is_another_text() {
        let now = std::time::SystemTime::now();
        let (a, b) = (super::text(now), super::text(now + std::time::Duration::from_secs(3600)));
        assert!(a != b && a.contains(':'), "{a} {b}");
        // The same minute a day later.
        assert_eq!(super::text(now + std::time::Duration::from_secs(86_400)), a);
    }
}
