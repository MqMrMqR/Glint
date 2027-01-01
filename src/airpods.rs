//! Optional passive fallback when one connected pair has no Windows percentage.
//! Public proximity reports are estimates. Never treat their radio address as
//! the paired device's identity or persist it after this listener closes.
use crate::{
    batteries::{Device, Kind},
    tools::Power,
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    Devices::Bluetooth::Advertisement::*, Foundation::TypedEventHandler,
    Storage::Streams::DataReader, core::Result,
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Report {
    model: u8,
    parts: [Option<Power>; 3],
}
impl Report {
    // Manufacturer data excludes Apple's two-byte company identifier.
    // See https://github.com/fischejo/airpods-notify/blob/master/doc/proximity_protocol.md
    fn read(data: &[u8]) -> Option<Self> {
        let [7, 25, 1, model, 0x20, status, buds, flags, ..] = *data else {
            return None;
        };
        if data.len() != 27
            || !matches!(
                model,
                0x02 | 0x0a | 0x0e | 0x0f | 0x13 | 0x14 | 0x19 | 0x1b | 0x1f | 0x24 | 0x27
            )
        {
            return None;
        }
        let charge = |n: u8, mask: u8| {
            (n <= 10).then(|| Power {
                percent: Some(n * 10),
                charging: flags & mask != 0,
                ..Default::default()
            })
        };
        let a = charge(buds & 15, 0x10);
        let b = charge(buds >> 4, 0x20);
        let case = charge(flags & 15, 0x40);
        let parts = if matches!(model, 0x0a | 0x1f) {
            [a.or(b), None, None]
        } else if status & 0x20 != 0 {
            [a, b, case]
        } else {
            [b, a, case]
        };
        parts
            .iter()
            .any(Option::is_some)
            .then_some(Self { model, parts })
    }
    fn matches(self, name: &str) -> bool {
        let name = name.to_lowercase();
        if name.contains("max") {
            return matches!(self.model, 0x0a | 0x1f);
        }
        if matches!(self.model, 0x0a | 0x1f) {
            return false;
        }
        if name.contains("pro 3") || name.contains("3 pro") {
            return self.model == 0x27;
        }
        if name.contains("pro 2") || name.contains("2 pro") {
            return matches!(self.model, 0x14 | 0x24);
        }
        if name.contains("pro") {
            return matches!(self.model, 0x0e | 0x14 | 0x24 | 0x27);
        }
        if name.contains("airpods 4") {
            return matches!(self.model, 0x19 | 0x1b);
        }
        if name.contains("airpods 3") {
            return self.model == 0x13;
        }
        true
    }
    fn append(self, id: u128, items: &mut Vec<Device>) {
        for (i, power) in self.parts.into_iter().enumerate() {
            let Some(power) = power else { continue };
            let (name, kind) = if matches!(self.model, 0x0a | 0x1f) {
                ("AirPods Max", Kind::Headphones)
            } else {
                [
                    ("AirPods · Left", Kind::Earbuds),
                    ("AirPods · Right", Kind::Earbuds),
                    ("AirPods · Case", Kind::Case),
                ][i]
            };
            items.push(Device {
                id: (id, (i + 1) as u8),
                name: name.into(),
                kind,
                power,
                nearby: true,
            });
        }
    }
}

#[derive(Default)]
struct Nearby(Vec<(u64, Instant, Report)>);
impl Nearby {
    fn fresh(&mut self, now: Instant) {
        self.0
            .retain(|(_, t, _)| now.saturating_duration_since(*t) < Duration::from_secs(30));
    }
    fn record(&mut self, address: u64, now: Instant, report: Report) {
        self.fresh(now);
        self.0.retain(|(other, _, _)| *other != address);
        if self.0.len() < 8 {
            self.0.push((address, now, report));
        }
    }
    fn reading(&mut self, now: Instant, name: &str) -> Option<Report> {
        self.fresh(now);
        // A pair can broadcast from both buds. Compare decoded left/right/case
        // values, not device addresses or the order of the raw nibbles.
        let mut candidates = self.0.iter().rev().filter(|(_, _, r)| r.matches(name));
        let &(_, latest, mut agreed) = candidates.next()?;
        for &(_, time, other) in candidates {
            // Give a bud a short window to report a change. Once it stops
            // broadcasting, its old value must not mask the active one.
            if latest.saturating_duration_since(time) > Duration::from_secs(8) {
                continue;
            }
            if other.model != agreed.model {
                return None;
            }
            for (part, peer) in agreed.parts.iter_mut().zip(other.parts) {
                if *part != peer {
                    *part = None;
                }
            }
        }
        agreed.parts.iter().any(Option::is_some).then_some(agreed)
    }
}

struct Listener {
    watcher: BluetoothLEAdvertisementWatcher,
    token: i64,
    latest: Arc<Mutex<Nearby>>,
    id: u128,
}
impl Listener {
    fn start(id: u128) -> Result<Self> {
        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;
        let latest = Arc::new(Mutex::new(Nearby::default()));
        let cache = latest.clone();
        let token = watcher.Received(&TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            BluetoothLEAdvertisementReceivedEventArgs,
        >::new(move |_, args| {
            if let Some(event) = args.as_ref() {
                let _ = receive(event, &cache);
            }
            Ok(())
        }))?;
        let listener = Self {
            watcher,
            token,
            latest,
            id,
        };
        listener.watcher.Start()?;
        Ok(listener)
    }
}
// Some Windows Bluetooth adapters return positive RSSI samples at close
// range. Keep a proximity limit and exclude sentinel readings.
fn close_enough(rssi: i16) -> bool {
    (-72..=72).contains(&rssi)
}

fn receive(event: &BluetoothLEAdvertisementReceivedEventArgs, cache: &Mutex<Nearby>) -> Result<()> {
    if !close_enough(event.RawSignalStrengthInDBm()?) {
        return Ok(());
    }
    for entry in event
        .Advertisement()?
        .GetManufacturerDataByCompanyId(0x004c)?
    {
        let data = entry.Data()?;
        if data.Length()? != 27 {
            continue;
        }
        let mut packet = [0u8; 27];
        DataReader::FromBuffer(&data)?.ReadBytes(&mut packet)?;
        if let Some(report) = Report::read(&packet)
            && let Ok(mut seen) = cache.lock()
        {
            seen.record(event.BluetoothAddress()?, Instant::now(), report);
        }
    }
    Ok(())
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.watcher.RemoveReceived(self.token);
        let _ = self.watcher.Stop();
    }
}
#[derive(Default)]
pub struct AirPods(Option<Listener>);
impl AirPods {
    pub fn update(&mut self, connected: Option<(u128, &str)>, items: &mut Vec<Device>) {
        let Some((id, name)) = connected else {
            self.0 = None;
            return;
        };
        if self.0.as_ref().is_none_or(|l| {
            l.id != id
                || l.watcher.Status().ok() != Some(BluetoothLEAdvertisementWatcherStatus::Started)
        }) {
            self.0 = Listener::start(id).ok();
        }
        if let Some(listener) = &self.0
            && let Ok(mut seen) = listener.latest.lock()
            && let Some(r) = seen.reading(Instant::now(), name)
        {
            r.append(id, items);
        }
    }
}

#[cfg(test)]
pub fn sample() -> Vec<Device> {
    let mut data = [0; 27];
    data[..8].copy_from_slice(&[7, 25, 1, 0x14, 0x20, 0x20, 0x78, 0x45]);
    let mut items = vec![];
    Report::read(&data).unwrap().append(1, &mut items);
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adapter_rssi_and_pro3() {
        for rssi in [-65, -43, 0, 30, 54] {
            assert!(close_enough(rssi));
        }
        for rssi in [-127, -90, 90, 127, i16::MIN] {
            assert!(!close_enough(rssi));
        }
        let mut data = [0; 27];
        data[..8].copy_from_slice(&[7, 25, 1, 0x27, 0x20, 0x20, 0x88, 0x09]);
        let report = Report::read(&data).unwrap();
        assert!(report.matches("AirPods 3 Pro"));
        assert_eq!(
            report.parts.map(|p| p.and_then(|v| v.percent)),
            [Some(80), Some(80), Some(90)]
        );
    }
    #[test]
    fn public_report_orientation_unknown_and_case() {
        let mut data = [0; 27];
        data[..8].copy_from_slice(&[7, 25, 1, 0x14, 0x20, 0x20, 0x78, 0x59]);
        let r = Report::read(&data).unwrap();
        assert_eq!(
            r.parts.map(|p| p.map(|p| (p.percent.unwrap(), p.charging))),
            [Some((80, true)), Some((70, false)), Some((90, true))]
        );
        assert!(!r.matches("AirPods Pro 3"));
        assert!(r.matches("AirPods Pro"));
        data[5] = 0;
        data[6] = 0xf0;
        data[7] = 0x0f;
        let mut list = vec![];
        Report::read(&data).unwrap().append(42, &mut list);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "AirPods · Right");
        assert_eq!(list[0].level(), "≈0%");
        data[6] = 0xff;
        assert!(Report::read(&data).is_none());
        assert!(Report::read(&data[..7]).is_none());
    }
    #[test]
    fn duplicate_pro3_broadcasts_are_one_pair() {
        let mut cache = Nearby::default();
        let now = Instant::now();
        let mut data = [0; 27];
        data[..8].copy_from_slice(&[7, 25, 1, 0x27, 0x20, 0x75, 0x78, 0x39]);
        let a = Report::read(&data).unwrap();
        cache.record(10, now, a);
        data[5] = 0x15;
        data[6] = 0x87;
        let b = Report::read(&data).unwrap();
        cache.record(11, now, b);
        assert_eq!(a, b);
        assert_eq!(cache.reading(now, "AirPods 3 Pro"), Some(a));
        assert!(cache.reading(now, "AirPods Pro 2").is_none());
        let mut items = vec![];
        cache
            .reading(now, "AirPods 3 Pro")
            .unwrap()
            .append(12, &mut items);
        assert_eq!(
            items.iter().map(|d| d.level()).collect::<Vec<_>>(),
            ["≈80%", "≈70%", "≈90%"]
        );
        assert!(
            cache
                .reading(now + Duration::from_secs(30), "AirPods")
                .is_none()
        );
    }
    #[test]
    fn differing_readings_and_unrelated_models() {
        let mut cache = Nearby::default();
        let now = Instant::now();
        let mut data = [0; 27];
        data[..8].copy_from_slice(&[7, 25, 1, 0x27, 0x20, 0x75, 0x88, 0x39]);
        let a = Report::read(&data).unwrap();
        cache.record(10, now, a);
        cache.record(11, now, Report { model: 0x14, ..a });
        assert!(cache.reading(now, "AirPods").is_none());
        let name = "AirPods Pro 3";
        assert_eq!(cache.reading(now, name), Some(a));
        data[6] = 0x78;
        cache.record(12, now, Report::read(&data).unwrap());
        assert_eq!(
            cache.reading(now, name).unwrap().parts,
            [a.parts[0], None, a.parts[2]]
        );
        data[6] = 0x26;
        data[7] = 0x33;
        let updated = Report::read(&data).unwrap();
        cache.record(12, now + Duration::from_secs(4), updated);
        assert!(cache.reading(now + Duration::from_secs(4), name).is_none());
        cache.record(12, now + Duration::from_secs(9), updated);
        assert_eq!(
            cache.reading(now + Duration::from_secs(9), name),
            Some(updated)
        );
    }
}
