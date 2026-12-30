//! What works and what doesn't.
use super::{
    Now,
    parts::{GAP, LABEL, PAD, note, push, push_in, push_wide, topic},
};
use crate::pets::{self, Mood};
use base::{
    Cmd,
    hub::{AppCmd, Check, Health},
    t,
};
use kit::*;

pub fn page(ui: &mut Ui, n: &mut Now) {
    let app = n.app.clone();
    let mut all: Vec<Check> = app.checks.clone();
    if let Some(p) = &app.settings_problem {
        all.insert(0, Check { what: t!("Settings").into(), health: Health::Hint, text: p.clone(), fix: None });
    }
    // The bad ones first, the rest in the order the app gives them.
    all.sort_by_key(|c| std::cmp::Reverse(c.health));
    summary(ui, &all);
    if !all.is_empty() {
        ui.card("checks", PAD, |ui| {
            for (i, c) in all.iter().enumerate() {
                if i > 0 {
                    ui.space(16.0);
                }
                row(ui, n, c, i);
            }
        });
        ui.space(GAP);
    }
    topic(ui, "report", &signs::LIST, |ui| {
        let ink = ui.look.ink;
        ui.text(t!("Asking somebody for help?"), LABEL, ink);
        ui.space(1.0);
        note(ui, t!("Save a report as a file. No names, no addresses, no titles of songs or windows. Nothing is sent: you decide who gets it."));
        ui.space(12.0);
        if push(ui, &[("report/save", t!("Save a report"), None, Kind::Quiet)]).is_some() {
            n.hub.send(Cmd::App(AppCmd::SaveReport));
        }
    });
    n.more(ui, "checks", |ui, n| {
        topic(ui, "light", &signs::HEART, |ui| {
            let ink = ui.look.ink;
            ui.text(t!("How light the fox is"), LABEL, ink);
            ui.space(8.0);
            let (cpu, mem) = (n.app.cpu, n.app.memory);
            pair(ui, &t!("{}%", base::words::number((cpu * 10.0).round() / 10.0)), t!("of one processor core"), &t!("{} MB", mem.round()), t!("of memory"));
            ui.space(8.0);
            super::parts::note(ui, t!("With this window open. Without it he needs much less."));
        });
    });
}

/// Two numbers next to each other, with what they mean below them.
fn pair(ui: &mut Ui, a: &str, what_a: &str, b: &str, what_b: &str) {
    ui.columns(&[0.0, 0.0], 16.0, |ui, i| {
        let (big, small) = if i == 0 { (a, what_a) } else { (b, what_b) };
        let l = ui.look;
        ui.say(&format!("light/{i}"), Rect::new(ui.at.x, ui.at.y, ui.at.w, 48.0), Node::new(Role::Text, small).value(big));
        let at = ui.at;
        ui.write(big, Style::new(22.0).bold().digits().one_line(), l.ink, at.x, at.y, at.w);
        let h = ui.write(small, Style::new(13.5), l.soft, at.x, at.y + 30.0, at.w);
        ui.space(30.0 + h);
    });
}

/// One sentence for everybody who doesn't want to read the list.
fn summary(ui: &mut Ui, all: &[Check]) {
    let (bad, hints) = (all.iter().filter(|c| c.health == Health::Bad).count(), all.iter().filter(|c| c.health == Health::Hint).count());
    let words = match (bad, hints) {
        _ if all.is_empty() => t!("The fox is still looking around.").to_string(),
        (0, 0) => t!("Everything works.").into(),
        (0, 1) => t!("Everything works, with one hint for you.").into(),
        (0, h) => t!("Everything works, with {} hints for you.", h),
        (1, _) => t!("One thing doesn't work.").into(),
        (b, _) => t!("{} things don't work.", b),
    };
    ui.card("summary", 14.0, |ui| {
        let l = ui.look;
        let d = ui.d();
        let r = ui.take(17.0 * d);
        let mood = if bad > 0 { Mood::Wide } else if hints > 0 { Mood::Calm } else { Mood::Happy };
        ui.sprite_fine(&pets::face(mood), r.x + 2.0, r.y);
        ui.write_mid(&words, Style::new(17.0).bold(), l.ink, Rect::new(r.x + 26.0 * d + 20.0, r.y, r.w - 26.0 * d - 20.0, r.h));
        ui.say("summary/words", r, Node::new(Role::Heading, words));
    });
    ui.space(GAP);
}

fn row(ui: &mut Ui, n: &Now, c: &Check, i: usize) {
    let l = ui.look;
    let d = ui.d();
    let top = ui.at;
    // A sign with its own shape for each, not only its own colour.
    let (sign, back, ink, said) = match c.health {
        Health::Good => (&signs::CHECK, l.good, l.white, t!("good")),
        Health::Hint => (&signs::INFO, l.acc, l.btn_ink, t!("hint")),
        Health::Bad => (&signs::CLOSE, l.hot, if l.night { l.btn_ink } else { l.white }, t!("doesn't work")),
    };
    let b = Rect::new(top.x, top.y, 10.0 * d, 10.0 * d);
    ui.block(b, SMALL, back, 255);
    ui.sign(sign, b, ink);
    let x = b.right() + 16.0;
    let label = c.fix.as_ref().map(|f| f.0.clone());
    let bw = label.as_ref().map_or(0.0, |t| push_wide(ui, t, None));
    // The button stands on the right when the words keep enough room, else below them.
    let beside = bw > 0.0 && top.x + top.w - x - bw - 16.0 > 200.0;
    let w = top.x + top.w - x - if beside { bw + 16.0 } else { 0.0 };
    let h1 = ui.write(&c.what, LABEL, l.ink, x, top.y, w);
    let h2 = ui.write(&c.text, Style::new(13.5), l.soft, x, top.y + h1 + 1.0, w);
    let r = Rect::new(top.x, top.y, x - top.x + w, (h1 + h2 + 1.0).max(b.h));
    ui.say(&format!("check/{i}"), r, Node::new(Role::Text, c.what.as_str()).value(format!("{said}. {}", c.text)));
    ui.at.y = r.bottom();
    if let (Some(label), Some((_, cmd))) = (label, &c.fix) {
        let q = if beside {
            Rect::new(top.x + top.w - bw, top.y + 1.0, bw, 38.0)
        } else {
            ui.space(10.0);
            Rect::new(x, ui.at.y, bw.min(top.x + top.w - x), 38.0)
        };
        ui.at.y = ui.at.y.max(q.bottom());
        if push_in(ui, &format!("check/{i}/fix"), q, &label, None, Kind::Quiet) {
            n.hub.send(cmd.clone());
        }
    }
}
