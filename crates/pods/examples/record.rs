//! Writes down what one model sends, for finding out how it behaves. Addresses never leave the program: every sender only gets a number,
//! and of the encrypted bytes only a short checksum is kept.
//!   cargo run -p pods --example record -- SECONDS MODEL_HEX coex|default|lowlat FILE
use std::{
    collections::HashMap,
    io::Write,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    Devices::Bluetooth::{Advertisement::*, BluetoothAddressType},
    Foundation::TypedEventHandler,
    Storage::Streams::{DataReader, DataWriter},
};

/// Seconds between the time Windows gives and now.
fn late(e: &BluetoothLEAdvertisementReceivedEventArgs) -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    e.Timestamp().map(|t| now - (t.UniversalTime as f64 / 1e7 - 11_644_473_600.0)).unwrap_or(-1.0)
}

fn main() -> windows::core::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let secs: u64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    let model = u16::from_str_radix(a.get(2).map(|s| s.as_str()).unwrap_or("2027"), 16).unwrap_or(0x2027);
    let mode = a.get(3).cloned().unwrap_or("default".into());
    let mut out = a.get(4).map(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).expect("file"));
    base::win::com();
    if let Ok(p) = std::env::var("PRIORITY") {
        use windows::Win32::System::Threading::*;
        let class = if p == "high" { HIGH_PRIORITY_CLASS } else { ABOVE_NORMAL_PRIORITY_CLASS };
        println!("priority {p}: {:?}", unsafe { SetPriorityClass(GetCurrentProcess(), class) });
    }
    let w = BluetoothLEAdvertisementWatcher::new()?;
    w.SetScanningMode(if mode.starts_with("active") { BluetoothLEScanningMode::Active } else { BluetoothLEScanningMode::Passive })?;
    let p = match mode.as_str() {
        "coex" => Some(BluetoothLEAdvertisementScanParameters::CoexistenceOptimized()),
        "lowlat" | "active-lowlat" => Some(BluetoothLEAdvertisementScanParameters::LowLatency()),
        _ => None,
    };
    if let Some(p) = p {
        match p {
            Ok(p) => println!("scan parameters {mode}: window {:?} interval {:?}, set: {:?}", p.ScanWindow(), p.ScanInterval(), w.SetScanParameters(&p)),
            Err(e) => println!("no scan parameters: {e}"),
        }
    }
    if let Ok(p) = w.ScanParameters() {
        println!("in use: window {:?} interval {:?}", p.ScanWindow(), p.ScanInterval());
    }
    println!("hardware filter {:?}, extended {:?}", w.UseHardwareFilter(), w.AllowExtendedAdvertisements());
    let d = DataWriter::new()?;
    d.WriteByte(7)?;
    let m = BluetoothLEManufacturerData::new()?;
    m.SetCompanyId(0x004C)?;
    m.SetData(&d.DetachBuffer()?)?;
    w.AdvertisementFilter()?.Advertisement()?.ManufacturerData()?.Append(&m)?;
    let t0 = Instant::now();
    let (tx, rx) = std::sync::mpsc::channel::<(f64, u64, i32, i16, i32, Vec<u8>, f64)>();
    let tx = Arc::new(Mutex::new(tx));
    w.Received(&TypedEventHandler::new(move |_, e: windows::core::Ref<'_, BluetoothLEAdvertisementReceivedEventArgs>| {
        let e = e.ok()?;
        for m in e.Advertisement()?.ManufacturerData()? {
            if m.CompanyId()? != 0x004C {
                continue;
            }
            let b = m.Data()?;
            let mut v = vec![0u8; b.Length()? as usize];
            DataReader::FromBuffer(&b)?.ReadBytes(&mut v)?;
            let _ = tx.lock().unwrap().send((t0.elapsed().as_secs_f64(), e.BluetoothAddress()?, e.BluetoothAddressType().unwrap_or(BluetoothAddressType(-1)).0, e.RawSignalStrengthInDBm()?, e.AdvertisementType()?.0, v, late(&e)));
        }
        Ok(())
    }))?;
    w.Stopped(&TypedEventHandler::new(move |_, e: windows::core::Ref<'_, BluetoothLEAdvertisementWatcherStoppedEventArgs>| {
        println!("stopped: {:?}", e.ok()?.Error()?);
        Ok(())
    }))?;
    w.Start()?;
    let salt = std::process::id() as u64 ^ 0x9E37_79B9_7F4A_7C15;
    let mut who: HashMap<u64, usize> = HashMap::new();
    let mut lates: Vec<f64> = vec![];
    let (mut n, mut strange, mut last): (u32, HashMap<u64, u32>, f64) = (0, HashMap::new(), 0.0);
    while t0.elapsed() < Duration::from_secs(secs) {
        let Ok((t, addr, kind, rssi, ty, v, late)) = rx.recv_timeout(Duration::from_millis(500)) else { continue };
        if v.len() < 11 || u16::from_le_bytes([v[3], v[4]]) != model {
            *strange.entry(addr).or_default() += 1;
            continue;
        }
        n += 1;
        lates.push(late);
        let k = who.len() + 1;
        let id = *who.entry(addr).or_insert(k);
        let sort = match (kind, addr >> 46) {
            (0, _) => "public",
            (_, 1) => "changing",
            (_, 3) => "static",
            _ => "other",
        };
        let sum = v[11..].iter().fold(salt, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01B3)) as u32;
        let l = format!("{} {t:9.3} +{:6.3} sender {id} {sort} type {ty} {rssi:4} dBm len {} | {} | {sum:08x} | late {late:.3}", base::win::clock_text(), t - last, v.len(), v[2..11].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
        last = t;
        match &mut out {
            Some(f) => {
                let _ = writeln!(f, "{l}");
            }
            None => println!("{l}"),
        }
    }
    w.Stop()?;
    lates.sort_by(f64::total_cmp);
    if let Some(m) = lates.last() {
        println!("late: median {:.3} s, 90 % {:.3} s, worst {m:.3} s", lates[lates.len() / 2], lates[lates.len() * 9 / 10]);
    }
    println!("{mode}: {n} messages of model {model:04X} from {} senders in {secs} s; {} other senders", who.len(), strange.len());
    Ok(())
}
