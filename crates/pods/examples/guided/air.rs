//! Hears and writes down what AirPods say. Every sender only gets a number, and of the encrypted bytes only a short checksum is kept.
use crate::{Side, note, since as passed};
use pods::advert::{self, Bud, Message};
use std::{collections::HashMap, sync::Mutex, time::Instant};
use windows::{
    Devices::{Bluetooth::Advertisement::*, Enumeration::*},
    Foundation::TypedEventHandler,
    Storage::Streams::DataReader,
    core::{HSTRING, Ref, Result},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// As the app does it now.
    Today,
    /// Windows' own search for new devices runs, too. Then its radio listens about three times as long.
    Harder,
}

/// One message of our model.
#[derive(Clone, Debug)]
pub struct Said {
    pub at: Instant,
    pub sender: usize,
    /// The left bud says it.
    pub left: bool,
    pub ears: [Option<bool>; 2],
    /// Sound arrives, says the last byte.
    pub sounding: bool,
    /// Stands for the whole message. Another one = they have made it anew.
    pub sum: u32,
}

struct Ear {
    model: u16,
    who: HashMap<u64, usize>,
    /// Sender, kind of message, length: how many.
    others: HashMap<(usize, u8, usize), u32>,
    all: Vec<Said>,
    way: Way,
    /// Messages of our model for each way, and since when that way is used.
    heard: [(u32, f32); 2],
    began: Instant,
    salt: u64,
}
static EAR: Mutex<Option<Ear>> = Mutex::new(None);

/// Weaker than this is somebody else's.
const NEAR: i16 = -88;

pub fn start(model: u16) {
    let salt = std::process::id() as u64 ^ 0x9E37_79B9_7F4A_7C15 ^ passed(Instant::now()).to_bits() as u64;
    *EAR.lock().unwrap() = Some(Ear { model, who: HashMap::new(), others: HashMap::new(), all: vec![], way: Way::Today, heard: [(0, 0.0); 2], began: Instant::now(), salt });
}
fn with<T>(f: impl FnOnce(&mut Ear) -> T) -> Option<T> {
    EAR.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(f)
}
pub fn since(t: Instant) -> Vec<Said> {
    with(|e| e.all.iter().filter(|s| s.at >= t).cloned().collect()).unwrap_or_default()
}
pub fn last() -> Option<Said> {
    with(|e| e.all.last().cloned()).flatten()
}
/// The first message after `from` that says this bud is in the ear, or out of it.
pub fn first(side: Side, inside: bool, from: Instant) -> Option<Said> {
    with(|e| e.all.iter().find(|s| s.at >= from && s.ears[side as usize] == Some(inside)).cloned()).flatten()
}
pub fn way(w: Way) {
    let count = with(|e| {
        e.heard[e.way as usize].1 += passed(e.began);
        (e.way, e.began) = (w, Instant::now());
    });
    if count.is_some() {
        note("listen", &format!("{w:?}"));
    }
}
/// At the end: how much was heard with each way, and who else was there.
pub fn counts() {
    way(Way::Today);
    let lines = with(|e| {
        let mut l: Vec<String> = [Way::Today, Way::Harder].iter().map(|w| (w, e.heard[*w as usize])).map(|(w, (n, s))| format!("{w:?}: {n} messages in {s:.0} s, {:.2} a second", n as f32 / s.max(0.1))).collect();
        let mut o: Vec<_> = e.others.iter().collect();
        o.sort();
        l.extend(o.into_iter().map(|((who, kind, len), n)| format!("others: sender {who}, message {kind:02X} with {len} bytes, {n} times")));
        l
    });
    lines.into_iter().flatten().for_each(|l| note("count", &l));
}

/// A message, from the radio or made up.
pub fn hear(address: u64, signal: i16, kind: i32, data: &[u8], late: f64) {
    let text = with(|e| {
        let n = e.who.len() + 1;
        let sender = *e.who.entry(address).or_insert(n);
        let ours = data.first() == Some(&7) && data.len() >= 11 && u16::from_le_bytes([data[3], data[4]]) == e.model;
        if !ours {
            if signal < -70 {
                return None;
            }
            let c = e.others.entry((sender, data.first().copied().unwrap_or(0), data.len())).or_default();
            *c += 1;
            // Only that it's there, not what it says.
            return (*c == 1).then(|| format!("sender {sender} says something else: message {:02X}, {} bytes, type {kind}, {signal} dBm", data.first().copied().unwrap_or(0), data.len()));
        }
        let gap = e.all.last().map_or(0.0, |l| passed(l.at));
        let sum = data[5..].iter().fold(e.salt, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01B3)) as u32;
        let what = match advert::read(data) {
            Some(Message::Status(a)) => {
                if signal > NEAR {
                    e.all.push(Said { at: Instant::now(), sender, left: a.from_left, ears: [a.left.in_ear, a.right.in_ear], sounding: advert::sounding(a.state), sum });
                    e.heard[e.way as usize].0 += 1;
                }
                let bud = |b: &Bud| match (b.in_case, b.in_ear) {
                    (true, _) => "case",
                    (_, Some(true)) => "in",
                    (_, Some(false)) => "out",
                    _ => "?",
                };
                format!("{} on air{}, left {}, right {}", if a.from_left { "left" } else { "right" }, if a.second { " (second)" } else { "" }, bud(&a.left), bud(&a.right))
            }
            _ => "another kind".into(),
        };
        let end = data[11..].iter().fold(e.salt, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01B3)) as u32;
        let hex = data[2..11].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ");
        Some(format!("+{gap:6.3} sender {sender} changing type {kind} {signal:4} dBm len {} | {hex} | {end:08x} | late {late:.3} | {what}", data.len()))
    });
    if let Some(Some(t)) = text {
        note("advert", &t);
    }
}

/// Seconds between the time Windows gives and now.
fn late(e: &BluetoothLEAdvertisementReceivedEventArgs) -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64();
    e.Timestamp().map(|t| now - (t.UniversalTime as f64 / 1e7 - 11_644_473_600.0)).unwrap_or(-1.0)
}
/// `answers`: only what comes back when we ask.
pub fn watcher(mode: BluetoothLEScanningMode, answers: bool) -> Result<BluetoothLEAdvertisementWatcher> {
    let w = BluetoothLEAdvertisementWatcher::new()?;
    w.SetScanningMode(mode)?;
    let m = BluetoothLEManufacturerData::new()?;
    m.SetCompanyId(0x004C)?;
    if !answers {
        w.AdvertisementFilter()?.Advertisement()?.ManufacturerData()?.Append(&m)?;
    }
    w.Received(&TypedEventHandler::new(move |_, e: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
        let e = e.ok()?;
        let (kind, signal) = (e.AdvertisementType()?, e.RawSignalStrengthInDBm()?);
        // Windows repeats an old message with this strength when a sender has been silent for a while.
        if signal <= -127 || answers != (kind == BluetoothLEAdvertisementType::ScanResponse) {
            return Ok(());
        }
        let all = e.Advertisement()?.ManufacturerData()?;
        for i in 0..all.Size()? {
            let m = all.GetAt(i)?;
            if m.CompanyId()? == 0x004C {
                let b = m.Data()?;
                let mut data = vec![0u8; b.Length()?.min(64) as usize];
                DataReader::FromBuffer(&b)?.ReadBytes(&mut data)?;
                hear(e.BluetoothAddress()?, signal, kind.0, &data, late(e));
            }
        }
        Ok(())
    }))?;
    w.Stopped(&TypedEventHandler::new(|_, e: Ref<BluetoothLEAdvertisementWatcherStoppedEventArgs>| {
        note("listen", &format!("a watcher ended: {}", e.ok()?.Error()?.0));
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}

/// Windows' own search for new Bluetooth LE devices, as in its settings.
fn search() -> Result<DeviceWatcher> {
    let q = HSTRING::from("System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\"");
    let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(&q, None, DeviceInformationKind::AssociationEndpoint)?;
    w.Added(&TypedEventHandler::new(|_, _| Ok(())))?;
    w.Updated(&TypedEventHandler::new(|_, _| Ok(())))?;
    w.Removed(&TypedEventHandler::new(|_, _| Ok(())))?;
    w.EnumerationCompleted(&TypedEventHandler::new(|_, _| {
        note("listen", "Windows' search has finished its first round");
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}

pub struct Air {
    watcher: BluetoothLEAdvertisementWatcher,
    search: Option<DeviceWatcher>,
}
impl Air {
    pub fn start() -> Result<Air> {
        Ok(Air { watcher: watcher(BluetoothLEScanningMode::Passive, false)?, search: None })
    }
    pub fn way(&mut self, w: Way) {
        match (w, &self.search) {
            (Way::Harder, None) => self.search = search().map_err(|e| note("broken", &format!("the search: {}", e.message()))).ok(),
            (Way::Today, Some(s)) => {
                let _ = s.Stop();
                self.search = None;
            }
            _ => {}
        }
    }
}
impl Drop for Air {
    fn drop(&mut self) {
        self.way(Way::Today);
        let _ = self.watcher.Stop();
    }
}
