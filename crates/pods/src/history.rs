//! Battery over time (2.7), for the chart in the settings window. One line per change, no header:
//! `unix seconds;address;left;right;case;whole` in percent, empty = unknown. The address is written as in the settings file.
use crate::whose::Time;
use std::{
    fs::OpenOptions,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

/// Left, right, case, whole.
pub type Row = [Option<u8>; 4];

/// The file stays below this. When it's reached, the oldest quarter goes.
const MOST: usize = 1_000_000;

pub fn line(at: Time, address: u64, row: &Row) -> String {
    let v = |i: usize| row[i].map(|p| p.to_string()).unwrap_or_default();
    format!("{};{};{};{};{};{}\n", at.as_secs(), base::settings::address_key(address), v(0), v(1), v(2), v(3))
}

/// The newest whole lines that fit.
fn newest(text: &str, most: usize) -> &str {
    let Some(mut cut) = text.len().checked_sub(most).filter(|c| *c > 0) else { return text };
    while !text.is_char_boundary(cut) {
        cut += 1;
    }
    // A line that begins exactly at the cut is whole.
    if text.as_bytes()[cut - 1] == b'\n' {
        return &text[cut..];
    }
    text[cut..].find('\n').map(|i| &text[cut + i + 1..]).unwrap_or("")
}

pub fn add(path: &Path, line: &str) -> std::io::Result<()> {
    add_below(path, line, MOST)
}
fn add_below(path: &Path, line: &str, most: usize) -> std::io::Result<()> {
    if std::fs::metadata(path).is_ok_and(|m| m.len() as usize + line.len() > most) {
        let old = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
        base::paths::write_whole(path, newest(&old, most / 4 * 3))?;
    }
    let mut f = OpenOptions::new().read(true).append(true).create(true).open(path)?;
    // A power cut can leave half a line behind. The next one still starts on its own line.
    let mut last = [b'\n'];
    if f.seek(SeekFrom::End(-1)).is_ok() {
        f.read_exact(&mut last)?;
    }
    let gap = if last == [b'\n'] { "" } else { "\n" };
    f.write_all(format!("{gap}{line}").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_line_is_what_the_chart_expects() {
        let t = Duration::from_millis(1_798_517_641_500);
        assert_eq!(line(t, 0x00AA_BBCC_DDEE, &[Some(80), Some(0), None, None]), "1798517641;00AABBCCDDEE;80;0;;\n");
        assert_eq!(line(t, 0xFFAA_BBCC_DDEE, &[None, None, None, Some(100)]), "1798517641;FFAABBCCDDEE;;;;100\n");
    }

    #[test]
    fn the_oldest_lines_go_first() {
        assert_eq!(newest("1\n2\n3\n", 100), "1\n2\n3\n");
        assert_eq!(newest("1\n2\n3\n", 4), "2\n3\n");
        assert_eq!(newest("11\n22\n33\n", 5), "33\n");
        assert_eq!(newest("no line at all", 5), "");

        let p = std::env::temp_dir().join(format!("pods-history-{}.csv", std::process::id()));
        let _ = std::fs::remove_file(&p);
        for i in 0..200 {
            add_below(&p, &line(Duration::from_secs(1000 + i), 1, &[Some(50), None, None, None]), 1000).unwrap();
            assert!(std::fs::metadata(&p).unwrap().len() <= 1000);
        }
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.ends_with("1199;000000000001;50;;;\n") && t.lines().count() > 25);
        assert!(t.lines().all(|l| l.split(';').count() == 6 && l.starts_with('1')), "{t}");

        // Half a line, as after a power cut, doesn't swallow the next one.
        std::fs::write(&p, "1000;0000000000").unwrap();
        add(&p, "2000;000000000001;1;2;3;\n").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap().lines().last(), Some("2000;000000000001;1;2;3;"));
        std::fs::remove_file(&p).unwrap();
    }
}
