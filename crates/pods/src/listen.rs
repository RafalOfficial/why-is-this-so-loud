//! The edge to Windows: hearing adverts, and knowing whether there is a Bluetooth radio that is switched on.
use base::pods::Radio;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Devices::{
        Bluetooth::{Advertisement::*, BluetoothAdapter, BluetoothError},
        Radios::{self, RadioKind, RadioState},
    },
    Foundation::TypedEventHandler,
    Storage::Streams::{DataReader, DataWriter},
    Win32::{
        Devices::{Bluetooth::GUID_BTHPORT_DEVICE_INTERFACE, DeviceAndDriverInstallation::*},
        Foundation::ERROR_INVALID_STATE,
    },
    core::{Ref, Result},
};

/// What the edge reports.
#[derive(Debug)]
pub enum Heard {
    /// `at` is when the radio got it. Under full load Windows hands messages over up to 11 s later (measured), many at once.
    Advert { sender: u64, signal: i16, data: Vec<u8>, at: Instant },
    /// This listener was ended by Windows.
    Ended { id: u32, why: BluetoothError },
    /// Something about the radio changed: look again.
    RadioChanged,
    RadioIs(Radio, Option<RadioWatch>),
}

pub struct Listener {
    pub id: u32,
    pub gentle: bool,
    watcher: BluetoothLEAdvertisementWatcher,
    received: i64,
    stopped: i64,
    on: Arc<AtomicBool>,
}

impl Listener {
    /// Passive: nothing is sent, neither to the AirPods nor to anybody else. Windows itself drops everything that isn't Apple's message
    /// `07`, so a crowded place doesn't wake us for every phone.
    ///
    /// Windows listens 18 of every 118 ms. `gentle` (Windows 11 24H2 and later) leaves the radio alone a bit more, 37 of 367 ms, but its
    /// rhythm nearly matches that of the AirPods: on a Pro 3 the next message came after 4.6 s instead of 0.7 s, sometimes after 21 s.
    /// So it is only for music over a weak connection.
    pub fn start<T: From<Heard> + Send + 'static>(id: u32, gentle: bool, to: Sender<T>) -> Result<Listener> {
        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;
        let gentle = gentle && base::win::build() >= 26100 && BluetoothLEAdvertisementScanParameters::CoexistenceOptimized().and_then(|p| watcher.SetScanParameters(&p)).is_ok();
        let first = DataWriter::new()?;
        first.WriteByte(0x07)?;
        let filter = BluetoothLEManufacturerData::new()?;
        filter.SetCompanyId(0x004C)?;
        filter.SetData(&first.DetachBuffer()?)?;
        watcher.AdvertisementFilter()?.Advertisement()?.ManufacturerData()?.Append(&filter)?;

        let on = Arc::new(AtomicBool::new(true));
        let (tx, live) = (to.clone(), on.clone());
        let received = watcher.Received(&TypedEventHandler::new(move |_, e: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
            if live.load(Ordering::Relaxed) {
                // One that can't be read is dropped. The next one comes in a second.
                let _ = read(e, &tx);
            }
            Ok(())
        }))?;
        let (tx, live) = (to, on.clone());
        let stopped = watcher.Stopped(&TypedEventHandler::new(move |_, e: Ref<BluetoothLEAdvertisementWatcherStoppedEventArgs>| {
            if live.load(Ordering::Relaxed) {
                let why = e.ok().and_then(|e| e.Error()).unwrap_or(BluetoothError::OtherError);
                let _ = tx.send(Heard::Ended { id, why }.into());
            }
            Ok(())
        }))?;
        let l = Listener { id, gentle, watcher, received, stopped, on };
        l.watcher.Start()?;
        // A radio that is off shows here at once.
        match l.watcher.Status()? {
            BluetoothLEAdvertisementWatcherStatus::Aborted => Err(ERROR_INVALID_STATE.to_hresult().into()),
            _ => Ok(l),
        }
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        self.on.store(false, Ordering::Relaxed);
        let _ = self.watcher.RemoveReceived(self.received);
        let _ = self.watcher.RemoveStopped(self.stopped);
        let _ = self.watcher.Stop();
    }
}

fn read<T: From<Heard>>(e: Ref<BluetoothLEAdvertisementReceivedEventArgs>, to: &Sender<T>) -> Result<()> {
    let e = e.ok()?;
    let at = Instant::now().checked_sub(late(e)).unwrap_or_else(Instant::now);
    let all = e.Advertisement()?.ManufacturerData()?;
    for i in 0..all.Size()? {
        let m = all.GetAt(i)?;
        if m.CompanyId()? != 0x004C {
            continue;
        }
        let b = m.Data()?;
        let mut data = vec![0u8; b.Length()?.min(64) as usize];
        DataReader::FromBuffer(&b)?.ReadBytes(&mut data)?;
        let _ = to.send(Heard::Advert { sender: e.BluetoothAddress()?, signal: e.RawSignalStrengthInDBm()?, data, at }.into());
    }
    Ok(())
}

/// How long ago the radio got it. Windows counts from 1601.
fn late(e: &BluetoothLEAdvertisementReceivedEventArgs) -> Duration {
    let Ok(t) = e.Timestamp() else { return Duration::ZERO };
    let since_1970 = Duration::from_micros((t.UniversalTime / 10 - 11_644_473_600_000_000).max(0) as u64);
    // Somebody may have set the clock.
    SystemTime::now().duration_since(UNIX_EPOCH + since_1970).ok().filter(|d| *d < Duration::from_secs(60)).unwrap_or_default()
}

/// Tells when the radio is switched on or off. Ends when it's dropped.
#[derive(Debug)]
pub struct RadioWatch {
    radio: Radios::Radio,
    token: i64,
}
impl Drop for RadioWatch {
    fn drop(&mut self) {
        let _ = self.radio.RemoveStateChanged(self.token);
    }
}

/// Asks Windows about the radio on a thread of its own, because these calls can take long or hang.
#[derive(Default)]
pub struct AskRadio(Option<std::thread::JoinHandle<()>>);
impl AskRadio {
    /// Says no while the last question isn't answered.
    pub fn ask<T: From<Heard> + Send + 'static>(&mut self, to: Sender<T>) -> bool {
        if self.0.as_ref().is_some_and(|t| !t.is_finished()) {
            return false;
        }
        self.0 = std::thread::Builder::new()
            .name("pods radio".into())
            .spawn(move || {
                base::win::com();
                let (state, watch) = radio(&to).unwrap_or((Radio::Unknown, None));
                let _ = to.send(Heard::RadioIs(state, watch).into());
            })
            .ok();
        self.0.is_some()
    }
}
fn radio<T: From<Heard> + Send + 'static>(to: &Sender<T>) -> Result<(Radio, Option<RadioWatch>)> {
    for r in Radios::Radio::GetRadiosAsync()?.join()? {
        if r.Kind()? != RadioKind::Bluetooth {
            continue;
        }
        let tx = to.clone();
        let token = r.StateChanged(&TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Heard::RadioChanged.into());
            Ok(())
        }))?;
        let on = r.State()? == RadioState::On;
        // Old adapters know only the old kind of Bluetooth.
        let hears = !on || BluetoothAdapter::GetDefaultAsync().and_then(|a| a.join()).and_then(|a| a.IsLowEnergySupported()).unwrap_or(true);
        return Ok((if !hears { Radio::Missing } else if on { Radio::On } else { Radio::Off }, Some(RadioWatch { radio: r, token })));
    }
    Ok((Radio::Missing, None))
}

/// Tells when an adapter is plugged in or pulled out.
pub struct AdapterWatch {
    handle: HCMNOTIFICATION,
    call: *mut Box<dyn Fn() + Send + Sync>,
}
unsafe impl Send for AdapterWatch {}
impl AdapterWatch {
    pub fn start(f: impl Fn() + Send + Sync + 'static) -> Option<AdapterWatch> {
        unsafe extern "system" fn note(_: HCMNOTIFICATION, context: *const core::ffi::c_void, _: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
            (*(context as *const Box<dyn Fn() + Send + Sync>))();
            0
        }
        let call: *mut Box<dyn Fn() + Send + Sync> = Box::into_raw(Box::new(Box::new(f)));
        let mut filter = CM_NOTIFY_FILTER { cbSize: size_of::<CM_NOTIFY_FILTER>() as u32, FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, ..Default::default() };
        filter.u.DeviceInterface.ClassGuid = GUID_BTHPORT_DEVICE_INTERFACE;
        let mut handle = HCMNOTIFICATION::default();
        let r = unsafe { CM_Register_Notification(&filter, Some(call as *const _), Some(note), &mut handle) };
        if r != CR_SUCCESS {
            base::say!("pods", "Windows won't tell about adapters: {}", r.0);
            drop(unsafe { Box::from_raw(call) });
            return None;
        }
        Some(AdapterWatch { handle, call })
    }
}
impl Drop for AdapterWatch {
    fn drop(&mut self) {
        // Waits until no call is running any more.
        unsafe {
            let _ = CM_Unregister_Notification(self.handle);
            drop(Box::from_raw(self.call));
        }
    }
}
