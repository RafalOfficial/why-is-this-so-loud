//! The battery of the last days as a small chart in dots. The file is read on a thread and only while somebody looks.
use super::parts::when;
use base::{paths, t};
use kit::*;
use std::{
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub at: u64,
    pub key: String,
    /// Left, right, case, or the only battery there is.
    pub parts: [Option<u8>; 4],
}

/// The lines of the file, `unix seconds;address key;left;right;case;whole`. What can't be read is left out.
pub fn parse(text: &str, since: u64) -> Vec<Point> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.trim_start_matches('\u{feff}').split(';').map(str::trim);
            let at = f.next()?.parse().ok().filter(|t| *t >= since)?;
            let key = f.next()?.to_uppercase();
            let mut parts = [None; 4];
            for p in &mut parts {
                *p = f.next().and_then(|v| v.parse::<u8>().ok()).filter(|v| *v <= 100);
            }
            Some(Point { at, key, parts })
        })
        .collect()
}

/// What each column of the chart shows: the last known level at its time, and nothing when that is too long ago.
pub fn columns(all: &[Point], key: &str, now: u64, secs: u64, n: usize) -> Vec<[Option<u8>; 4]> {
    const OLD: u64 = 12 * 3600;
    let mine: Vec<&Point> = all.iter().filter(|p| p.key == key).collect();
    (0..n as u64)
        .map(|i| {
            let t = now - secs + secs * (i + 1) / n as u64;
            let mut v = [None; 4];
            for (k, v) in v.iter_mut().enumerate() {
                *v = mine.iter().rev().find(|p| p.at <= t && p.parts[k].is_some()).filter(|p| t - p.at < OLD).and_then(|p| p.parts[k]);
            }
            v
        })
        .collect()
}

#[derive(Default)]
pub struct History {
    asked: Option<Instant>,
    slot: Arc<Mutex<Option<Vec<Point>>>>,
    all: Rc<Vec<Point>>,
}
const DAYS: u64 = 3;

impl History {
    fn get(&mut self) -> Rc<Vec<Point>> {
        if let Some(v) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
            self.all = Rc::new(v);
        }
        if self.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            self.asked = Some(Instant::now());
            let slot = self.slot.clone();
            std::thread::spawn(move || {
                let since = secs(SystemTime::now()).saturating_sub((DAYS + 1) * 86_400);
                let v = parse(&std::fs::read_to_string(paths::history()).unwrap_or_default(), since);
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(v);
                kit::post(window::redraw_all);
            });
        }
        self.all.clone()
    }
}
fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// As everywhere: 0 means "less than 10".
fn said(percent: u8) -> String {
    crate::panel::percent(&base::pods::Battery { percent, charging: false, at: UNIX_EPOCH, exact: false })
}

const HIGH: i32 = 25;

/// Buds as filled columns, the case as a line above or below them. The mouse shows the numbers of a moment.
pub fn chart(ui: &mut Ui, h: &mut History, key: &str, name: &str) {
    let all = h.get();
    let l = ui.look;
    let d = ui.d();
    let r = ui.take(HIGH as f32 * d);
    let label = 44.0;
    let n = (((r.w - label) / d) as usize / 3).max(8);
    let now = secs(SystemTime::now());
    let cols = columns(&all, key, now, DAYS * 86_400, n);
    let known = cols.iter().filter(|c| c.iter().any(|v| v.is_some())).count();
    let small = Style::new(12.0).digits().one_line();
    if known < 2 {
        ui.block(r, SMALL, l.air.mix(l.lift, 0.5), 255);
        ui.write_mid(t!("The fox has just begun to write it down."), Style::new(13.5).center().lines(2), l.soft, r.shrink(12.0, 0.0));
        ui.say(&format!("history/{key}"), r, Node::new(Role::Picture, t!("Battery of the last days")).value(t!("Nothing yet")));
        return;
    }
    let plot = Rect::new(r.x + label, r.y, n as f32 * 3.0 * d, r.h);
    let y = |p: u8| r.bottom() - (p as f32 / 100.0 * (HIGH - 1) as f32).round() * d;
    for p in [0u8, 50, 100] {
        ui.block(Rect::new(plot.x, y(p) - d / 2.0, plot.w, 1.0), &[], l.line, 255);
        ui.write_mid(&format!("{p}%"), small.right(), l.soft, Rect::new(r.x, y(p) - 9.0, label - 8.0, 18.0));
    }
    // The lower bud is the one that counts.
    let low = |c: &[Option<u8>; 4]| c[3].or(match (c[0], c[1]) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    });
    for (i, c) in cols.iter().enumerate() {
        let x = plot.x + i as f32 * 3.0 * d;
        if let Some(p) = low(c) {
            let top = y(p.max(4));
            ui.block(Rect::new(x, top, 2.0 * d, r.bottom() - top), &[], if p <= 20 { l.hot } else { l.acc }, 255);
        }
        if let Some(p) = c[2] {
            ui.block(Rect::new(x, y(p) - d, 3.0 * d, d), &[], if low(c).is_some_and(|b| b > p) { l.white } else { l.soft }, 255);
        }
    }
    // The moment below the mouse.
    let over = ui.mem.pointer.filter(|(x, py)| plot.has(*x, *py)).map(|(x, _)| (((x - plot.x) / 3.0 / d) as usize).min(n - 1));
    if let Some(i) = over {
        let at = UNIX_EPOCH + Duration::from_secs(now - DAYS * 86_400 + DAYS * 86_400 * (i as u64 + 1) / n as u64);
        let words: Vec<String> = [t!("left"), t!("right"), t!("case"), t!("battery")].iter().zip(cols[i]).filter_map(|(n, v)| Some(format!("{n} {}", said(v?)))).collect();
        let text = format!("{}: {}", when(at), if words.is_empty() { t!("not heard").to_string() } else { words.join(", ") });
        let x = plot.x + i as f32 * 3.0 * d;
        ui.block(Rect::new(x + d / 2.0, r.y, d, r.h), &[], l.ink, 90);
        let st = Style::new(12.5);
        let w = ui.wide(&text, st) + 18.0;
        let b = Rect::new((x - w / 2.0).clamp(r.x, (r.right() - w).max(r.x)), r.y - 30.0, w, 25.0);
        ui.block(b, SMALL, l.ink, 255);
        ui.write_mid(&text, st.center().one_line(), l.pan, b);
    }
    // Days below, and what is what.
    ui.space(4.0);
    let f = ui.take(18.0);
    for k in 0..DAYS {
        let x = plot.x + plot.w * k as f32 / DAYS as f32;
        let words = if DAYS - k == 1 { t!("a day ago").to_string() } else { t!("{} days ago", DAYS - k) };
        ui.write(&words, small, l.soft, x, f.y, plot.w / DAYS as f32 - 6.0);
    }
    ui.space(6.0);
    let g = ui.take(18.0);
    let mut x = plot.x;
    let whole = cols.iter().any(|c| c[3].is_some());
    for (i, w) in [if whole { t!("Battery") } else { t!("The lower bud") }, t!("Case")].into_iter().enumerate().take(if whole { 1 } else { 2 }) {
        ui.block(Rect::new(x, g.y + if i == 0 { 5.0 } else { 7.0 }, 3.0 * d, if i == 0 { 3.0 } else { 1.0 } * d), &[], if i == 0 { l.acc } else { l.soft }, 255);
        let tw = ui.wide(w, small);
        ui.write(w, small, l.soft, x + 4.0 * d + 2.0, g.y, tw + 2.0);
        x += tw + 4.0 * d + 26.0;
    }
    let last = cols.last().and_then(low);
    ui.say(&format!("history/{key}"), r, Node::new(Role::Picture, t!("Battery of the last days")).value(last.map_or(String::new(), |p| t!("{}, now {}", name, said(p)))));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_damaged_file_loses_only_its_damaged_lines() {
        let t = "100;AABB;80;70;60;\nnonsense\n200;aabb;;65;;\n300;AABB;200;x;;\n400;CCDD;;;;90\n5;AABB;1;1;1;";
        let p = parse(t, 50);
        assert_eq!(p.len(), 4);
        assert_eq!(p[0].parts, [Some(80), Some(70), Some(60), None]);
        assert_eq!((p[1].key.as_str(), p[1].parts), ("AABB", [None, Some(65), None, None]));
        assert_eq!(p[2].parts, [None; 4]);
        assert_eq!(p[3].parts[3], Some(90));
    }
    #[test]
    fn every_column_shows_the_last_known_level() {
        let p = parse("1000;A;80;;;\n2000;A;60;;;\n1500;B;10;;;", 0);
        let c = columns(&p, "A", 3000, 3000, 6);
        assert_eq!(c.iter().map(|c| c[0]).collect::<Vec<_>>(), [None, Some(80), Some(80), Some(60), Some(60), Some(60)]);
        // Half a day without a word: nothing is known any more.
        let c = columns(&p, "A", 2000 + 13 * 3600, 3600, 2);
        assert_eq!(c[1][0], None);
    }
}
