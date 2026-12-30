//! Which note is on the screen: one at a time. A newer one takes the place of an older one, but a trifle never takes the
//! place of something important. What can't be shown at once waits for a moment, or is dropped.
use base::hub::Show;

/// How much a note matters. Something the person asked for with a key matters, because they wait for the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    Trifle,
    Normal,
    Important,
}
pub fn weight(s: &Show) -> Weight {
    match s {
        Show::Volume { .. } | Show::OutputChanged { .. } | Show::Connected(_) | Show::Disconnected(_) | Show::BatteryFull(_) | Show::Several => Weight::Trifle,
        Show::Uneven { .. } | Show::Dropped(_) | Show::Caught(_) | Show::Update(_) => Weight::Normal,
        _ => Weight::Important,
    }
}

/// Seconds a note stays. Longer when there is something to read or to decide.
pub fn seconds(s: &Show, letters: usize) -> f64 {
    let least: f64 = match s {
        Show::Volume { .. } => return 1.5,
        Show::MicMuted(_) => 2.5,
        Show::Connected(_) | Show::Disconnected(_) => 4.0,
        Show::Moved(_) | Show::CallQuality { offer_mic: Some(_), .. } | Show::Update(_) => 10.0,
        Show::ConnectFailed(..) => 8.0,
        _ => 4.5,
    };
    // About 14 letters a second, and a second to notice it.
    least.max(1.0 + letters as f64 / 14.0).min(12.0)
}

/// Do these two tell about the same thing, so that the newer one makes the older one wrong?
fn same(a: &Show, b: &Show) -> bool {
    let link = |s: &Show| match s {
        Show::Connected(a) | Show::Disconnected(a) | Show::Moved(a) | Show::ConnectFailed(a, _) => Some(*a),
        _ => None,
    };
    let charge = |s: &Show| match s {
        Show::BatteryLow { address, .. } | Show::Uneven { address, .. } => Some(*address),
        Show::BatteryFull(a) => Some(*a),
        _ => None,
    };
    match (link(a), link(b), charge(a), charge(b)) {
        (Some(a), Some(b), ..) => a == b,
        (_, _, Some(a), Some(b)) => a == b,
        (None, None, None, None) => std::mem::discriminant(a) == std::mem::discriminant(b),
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub what: Show,
    pub weight: Weight,
    /// Counts up with every note that isn't only a newer value of the one before: the picture jumps up again then.
    pub number: u32,
    /// When it came onto the screen, and how long it still stays.
    pub since: f64,
    pub left: f64,
    secs: f64,
    born: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Took {
    /// It's on the screen now.
    Shown,
    /// The open one shows the new value.
    Updated,
    Waits,
    Dropped,
}

#[derive(Default)]
pub struct Queue {
    pub now: Option<Item>,
    waiting: Vec<Item>,
    count: u32,
    last: f64,
    /// The big card is open: everything waits.
    pub held: bool,
}
/// News older than this isn't news any more.
const STALE: f64 = 30.0;
/// Nobody has read it yet: it comes back later.
const UNREAD: f64 = 1.2;

impl Queue {
    pub fn offer(&mut self, what: Show, letters: usize, t: f64) -> Took {
        let w = weight(&what);
        let secs = seconds(&what, letters);
        // What waits and is no longer true goes.
        self.waiting.retain(|i| !same(&i.what, &what) && t - i.born < STALE);
        let new = |number, what| Item { what, weight: w, number, since: t, left: secs, secs, born: t };
        if let Some(i) = &mut self.now {
            if same(&i.what, &what) {
                let still = std::mem::discriminant(&i.what) == std::mem::discriminant(&what);
                if !still {
                    self.count += 1;
                }
                let since = if still { i.since } else { t };
                *i = Item { since, ..new(self.count, what) };
                return Took::Updated;
            }
        }
        let free = match &self.now {
            _ if self.held => false,
            None => true,
            Some(i) => w >= i.weight,
        };
        if !free {
            if w == Weight::Trifle {
                return Took::Dropped;
            }
            self.wait(new(0, what));
            return Took::Waits;
        }
        if let Some(old) = self.now.take() {
            if old.weight > Weight::Trifle && t - old.since < UNREAD {
                self.wait(old);
            }
        }
        self.count += 1;
        self.now = Some(new(self.count, what));
        self.last = t;
        Took::Shown
    }
    fn wait(&mut self, i: Item) {
        self.waiting.push(i);
        self.waiting.sort_by(|a, b| b.weight.cmp(&a.weight).then(a.born.total_cmp(&b.born)));
        self.waiting.truncate(3);
    }
    /// Time goes on. `mouse`: it's on the note, so nothing leaves. Returns whether something is still to be seen.
    pub fn step(&mut self, t: f64, mouse: bool) -> bool {
        let dt = (t - self.last).max(0.0);
        self.last = t;
        if let Some(i) = &mut self.now {
            if mouse {
                i.left = i.left.max(1.5);
            } else {
                i.left -= dt;
            }
            if i.left <= 0.0 {
                self.now = None;
            }
        }
        if self.now.is_none() {
            self.next(t);
        }
        self.now.is_some()
    }
    /// The one on the screen stays at least this long.
    pub fn hold(&mut self, secs: f64) {
        if let Some(i) = &mut self.now {
            i.left = i.left.max(secs);
        }
    }
    /// The big card comes: everything waits until it's gone. What nobody has read yet comes back then.
    pub fn pause(&mut self, t: f64) {
        self.held = true;
        if let Some(i) = self.now.take() {
            if i.weight > Weight::Trifle && t - i.since < UNREAD {
                self.wait(i);
            }
        }
    }
    /// The one on the screen is done with.
    pub fn away(&mut self, t: f64) {
        self.now = None;
        self.next(t);
    }
    /// The next one that waits comes onto the screen, if nothing is there.
    pub fn next(&mut self, t: f64) -> bool {
        self.waiting.retain(|i| t - i.born < STALE);
        if self.held || self.now.is_some() || self.waiting.is_empty() {
            return false;
        }
        let mut i = self.waiting.remove(0);
        self.count += 1;
        (i.number, i.since, i.left) = (self.count, t, i.secs);
        self.now = Some(i);
        self.last = t;
        true
    }
}
