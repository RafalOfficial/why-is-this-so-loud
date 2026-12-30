//! How much does Windows hear with which settings? Counts everybody's adverts, one setting after the other, again and again, so that
//! all of them see the same neighbourhood. Prints numbers only, nothing about who sends.
//!   cargo run -p pods --example scan -- SECONDS_EACH ROUNDS [WHICH ...]     which: numbers from 0 to 8, all of them if none is given
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};
use windows::{
    Devices::{Bluetooth::Advertisement::*, Enumeration::*},
    Foundation::TypedEventHandler,
    core::{HSTRING, Ref, Result},
};

fn watcher(count: &Arc<AtomicU32>, f: impl Fn(&BluetoothLEAdvertisementWatcher) -> Result<()>) -> Result<BluetoothLEAdvertisementWatcher> {
    let w = BluetoothLEAdvertisementWatcher::new()?;
    w.SetScanningMode(BluetoothLEScanningMode::Passive)?;
    f(&w)?;
    let c = count.clone();
    w.Received(&TypedEventHandler::new(move |_, e: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
        let e = e.ok()?;
        // Answers to a question of ours are not more adverts, they are other ones.
        if e.RawSignalStrengthInDBm()? > -127 && e.AdvertisementType()? != BluetoothLEAdvertisementType::ScanResponse {
            c.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}
fn apple(w: &BluetoothLEAdvertisementWatcher) -> Result<()> {
    let m = BluetoothLEManufacturerData::new()?;
    m.SetCompanyId(0x004C)?;
    w.AdvertisementFilter()?.Advertisement()?.ManufacturerData()?.Append(&m)
}
/// Windows' own search for new Bluetooth LE devices, as in its settings.
fn discovery() -> Result<DeviceWatcher> {
    let q = HSTRING::from("System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\"");
    let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(&q, None, DeviceInformationKind::AssociationEndpoint)?;
    w.Added(&TypedEventHandler::new(|_, _| Ok(())))?;
    w.Updated(&TypedEventHandler::new(|_, _| Ok(())))?;
    w.Removed(&TypedEventHandler::new(|_, _| Ok(())))?;
    w.Start()?;
    Ok(w)
}

fn main() -> Result<()> {
    let a: Vec<u64> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
    let (secs, rounds) = (a.first().copied().unwrap_or(10), a.get(1).copied().unwrap_or(5));
    base::win::com();
    let plain = |_: &BluetoothLEAdvertisementWatcher| Ok(());
    let names = ["default", "gentle", "extended", "three at once", "default and gentle", "with Windows' search", "low latency", "Apple only", "Apple only, filter in the adapter"];
    for (name, p) in [("gentle", BluetoothLEAdvertisementScanParameters::CoexistenceOptimized()?), ("low latency", BluetoothLEAdvertisementScanParameters::LowLatency()?)] {
        // In steps of 0.625 ms.
        let ms = |x: u16| x as f64 * 0.625;
        println!("{name}: listens {:.1} of {:.1} ms = {:.1} %", ms(p.ScanWindow()?), ms(p.ScanInterval()?), 100.0 * p.ScanWindow()? as f64 / p.ScanInterval()? as f64);
    }
    let mut all = vec![vec![]; names.len()];
    for _ in 0..rounds {
        for (i, sums) in all.iter_mut().enumerate().filter(|(i, _)| a.len() < 3 || a[2..].contains(&(*i as u64))) {
            let n = Arc::new(AtomicU32::new(0));
            let mut search = None;
            let r: Result<Vec<_>> = match i {
                1 => watcher(&n, |w| w.SetScanParameters(&BluetoothLEAdvertisementScanParameters::CoexistenceOptimized()?)).map(|w| vec![w]),
                2 => watcher(&n, |w| w.SetAllowExtendedAdvertisements(true)).map(|w| vec![w]),
                // The others only keep the radio busy. Counted is one.
                3 => (0..3).map(|k| watcher(&if k == 0 { n.clone() } else { Arc::default() }, plain)).collect(),
                4 => (0..2).map(|k| if k == 0 { watcher(&n, plain) } else { watcher(&Arc::default(), |w| w.SetScanParameters(&BluetoothLEAdvertisementScanParameters::CoexistenceOptimized()?)) }).collect(),
                5 => {
                    search = discovery().ok();
                    watcher(&n, plain).map(|w| vec![w])
                }
                6 => watcher(&n, |w| w.SetScanParameters(&BluetoothLEAdvertisementScanParameters::LowLatency()?)).map(|w| vec![w]),
                7 => watcher(&n, apple).map(|w| vec![w]),
                8 => watcher(&n, |w| {
                    apple(w)?;
                    w.SetUseHardwareFilter(true)
                })
                .map(|w| vec![w]),
                _ => watcher(&n, plain).map(|w| vec![w]),
            };
            match r {
                Ok(ws) => {
                    // The start itself doesn't count.
                    std::thread::sleep(Duration::from_millis(500));
                    n.store(0, Ordering::Relaxed);
                    let t = std::time::Instant::now();
                    std::thread::sleep(Duration::from_secs(secs));
                    sums.push(n.load(Ordering::Relaxed) as f64 / t.elapsed().as_secs_f64());
                    ws.iter().for_each(|w| drop(w.Stop()));
                }
                Err(e) => println!("{}: refused, {}", names[i], e.message()),
            }
            if let Some(s) = search {
                let _ = s.Stop();
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    }
    for (name, s) in names.iter().zip(&all).filter(|x| !x.1.is_empty()) {
        let mean = s.iter().sum::<f64>() / s.len() as f64;
        let error = (s.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / s.len() as f64 / s.len() as f64).sqrt();
        println!("{name:34} {mean:6.1} a second, +-{error:.1}");
    }
    Ok(())
}
