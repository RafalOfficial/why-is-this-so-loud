//! Made-up AirPods and a made-up player, to try the test without anybody. They behave as others have published it for the Pro 3: only one bud
//! is on air; the other one takes over 0.9 s after it came out; what is said about the silent one stays old until the sound stops or starts.
use crate::{Side, air, player, secs};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

struct Buds {
    /// Left, right: in the ear.
    ears: [bool; 2],
    /// What the one on air says about both.
    said: [bool; 2],
    left_leads: bool,
    /// The hand needs a moment.
    hand: Option<(Instant, usize, bool)>,
    /// The other one takes over at this time.
    change: Option<Instant>,
    player: Option<(Instant, bool)>,
}
static BUDS: Mutex<Option<Buds>> = Mutex::new(None);

pub fn moved(side: Side, out: bool) {
    if let Some(b) = BUDS.lock().unwrap().as_mut() {
        b.hand = Some((Instant::now() + secs(0.5), side as usize, !out));
    }
}
pub fn order(o: player::Order) {
    if let Some(b) = BUDS.lock().unwrap().as_mut() {
        b.player = Some((Instant::now() + secs(0.1), matches!(o, player::Order::Play)));
    }
}

/// One moment. Says what is on air.
fn step(b: &mut Buds, now: Instant) -> (u64, [u8; 27]) {
    if let Some((_, side, inside)) = b.hand.take_if(|h| now >= h.0) {
        b.ears[side] = inside;
        let leads = side == !b.left_leads as usize;
        if leads {
            b.said = b.ears;
            b.change = (!inside && b.ears != [false; 2]).then_some(now + secs(0.9));
        }
    }
    if b.change.take_if(|c| now >= *c).is_some() {
        b.left_leads = !b.left_leads;
        b.said = b.ears;
    }
    if let Some((_, on)) = b.player.take_if(|p| now >= p.0) {
        player::now_plays(on);
        b.said = b.ears;
    }
    let [left, right] = b.said;
    let (lead, second) = if b.left_leads { (left, right) } else { (right, left) };
    let place = 0x01 | (b.left_leads as u8) << 5 | (lead as u8) << 1 | (second as u8) << 3;
    let mut m = [0xEE; 27];
    m[..11].copy_from_slice(&[0x07, 0x19, 0x01, 0x27, 0x20, place, 0x88, 0x8F, 0x10, 0x00, if player::plays() { 5 } else { 4 }]);
    (if b.left_leads { 0xAAAA } else { 0xBBBB }, m)
}

pub fn start() {
    *BUDS.lock().unwrap() = Some(Buds { ears: [true; 2], said: [true; 2], left_leads: true, hand: None, change: None, player: None });
    player::now_plays(true);
    std::thread::spawn(|| {
        let mut dice = 7u32;
        let mut next = Instant::now();
        loop {
            next += secs(0.186);
            std::thread::sleep(next.saturating_duration_since(Instant::now()).max(Duration::from_micros(200)));
            let Some((who, m)) = BUDS.lock().unwrap().as_mut().map(|b| step(b, Instant::now())) else { return };
            // Most of it isn't heard.
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if dice >> 16 & 3 == 0 {
                air::hear(who, -58, 2, &m, 0.01);
            }
        }
    });
}
