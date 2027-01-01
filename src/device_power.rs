//! Local battery properties from Windows. Only the worker thread calls DevQuery.
use crate::{
    airpods::AirPods,
    batteries::{Device, Kind},
    tools::Power,
};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use std::{collections::BTreeMap, ptr, slice};
use windows::{
    Win32::{
        Devices::{DeviceQuery::*, Properties::*},
        Foundation::DEVPROPKEY,
    },
    core::{GUID, Result},
};

const fn key(guid: u128, pid: u32) -> DEVPROPKEY {
    DEVPROPKEY {
        fmtid: GUID::from_u128(guid),
        pid,
    }
}

// System.Devices.BatteryLife / ChargingState and the Bluetooth driver property.
const LEVEL: DEVPROPKEY = key(0x49cd1f76_5626_4b17_a4e8_18b4aa1a2213, 10);
const CHARGING: DEVPROPKEY = key(0x49cd1f76_5626_4b17_a4e8_18b4aa1a2213, 11);
const BT_LEVEL: DEVPROPKEY = key(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5, 2);
struct Objects(*mut DEV_OBJECT, u32);
impl Objects {
    fn rows(&self) -> &[DEV_OBJECT] {
        if self.0.is_null() {
            return &[];
        }
        // DevGetObjects owns the array and its nested property buffers until DevFreeObjects.
        unsafe { slice::from_raw_parts(self.0, self.1 as usize) }
    }
}
impl Drop for Objects {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DevFreeObjects(self.rows()) };
        }
    }
}

struct Properties<'a>(&'a [DEVPROPERTY]);
impl Properties<'_> {
    fn find(&self, key: DEVPROPKEY) -> Option<&DEVPROPERTY> {
        self.0
            .iter()
            .find(|p| p.CompKey.Key == key && !p.Buffer.is_null())
    }
    fn number(&self, key: DEVPROPKEY) -> Option<u8> {
        let p = self.find(key)?;
        // Check both the type and size. Driver values may be wider than a byte.
        match (p.Type, p.BufferSize) {
            (DEVPROP_TYPE_BYTE | DEVPROP_TYPE_BOOLEAN, 1) => {
                Some(unsafe { p.Buffer.cast::<u8>().read() })
            }
            (DEVPROP_TYPE_UINT32, 4) => {
                u8::try_from(unsafe { p.Buffer.cast::<u32>().read_unaligned() }).ok()
            }
            _ => None,
        }
    }
    fn flag(&self, key: DEVPROPKEY) -> Option<bool> {
        self.number(key).map(|v| v != 0)
    }
    fn guid(&self, key: DEVPROPKEY) -> Option<u128> {
        let p = self.find(key)?;
        (p.Type == DEVPROP_TYPE_GUID && p.BufferSize == 16)
            .then(|| unsafe { p.Buffer.cast::<GUID>().read_unaligned() }.to_u128())
            .filter(|&id| id != 0)
    }
    fn text(&self, key: DEVPROPKEY) -> Option<String> {
        let p = self.find(key)?;
        if !matches!(p.Type, DEVPROP_TYPE_STRING | DEVPROP_TYPE_STRING_LIST) {
            return None;
        }
        let bytes = unsafe { slice::from_raw_parts(p.Buffer.cast::<u8>(), p.BufferSize as usize) };
        let words = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect::<Vec<_>>();
        let value = String::from_utf16_lossy(&words)
            .trim_end_matches('\0')
            .replace('\0', " ");
        (!value.trim().is_empty()).then_some(value)
    }
    fn level(&self) -> Option<u8> {
        [BT_LEVEL, LEVEL]
            .into_iter()
            .find_map(|k| self.number(k).filter(|&v| v <= 100))
    }
}

fn visit(
    kind: DEV_OBJECT_TYPE,
    keys: &[DEVPROPKEY],
    filters: &[DEVPROP_FILTER_EXPRESSION],
    mut f: impl FnMut(&str, Properties<'_>),
) -> Result<()> {
    let requested = keys
        .iter()
        .map(|&k| DEVPROPCOMPKEY {
            Key: k,
            ..Default::default()
        })
        .collect::<Vec<_>>();
    #[cfg(test)]
    let started = std::time::Instant::now();
    let mut objects = Objects(ptr::null_mut(), 0);
    unsafe {
        DevGetObjects(
            kind,
            DevQueryFlagLocalize.0 as u32,
            Some(&requested),
            (!filters.is_empty()).then_some(filters),
            &mut objects.1,
            &mut objects.0,
        )?;
    }
    #[cfg(test)]
    println!(
        "Query {:?}: {} entries in {:?}",
        kind,
        objects.1,
        started.elapsed()
    );
    for row in objects.rows() {
        if row.pszObjectId.is_null() || row.pProperties.is_null() || row.cPropertyCount == 0 {
            continue;
        }
        // Windows supplies a terminated object ID and a counted array per row.
        let id = unsafe { row.pszObjectId.to_string() }.unwrap_or_default();
        let props = unsafe { slice::from_raw_parts(row.pProperties, row.cPropertyCount as usize) };
        f(&id, Properties(props));
    }
    Ok(())
}

#[derive(Default, Debug)]
pub struct Reading {
    pub name: String,
    pub category: String,
    pub level: Option<u8>,
    pub charging: bool,
    connected: Option<bool>,
    bluetooth: Option<bool>,
    le_connected: bool,
    local: bool,
}
impl Reading {
    fn merge(&mut self, props: &Properties<'_>) {
        self.level = self.level.or_else(|| props.level());
        self.charging |= props.number(CHARGING) == Some(1);
        if self.name.is_empty() {
            self.name = [
                DEVPKEY_DeviceContainer_FriendlyName,
                DEVPKEY_Device_FriendlyName,
                DEVPKEY_Device_BusReportedDeviceDesc,
                DEVPKEY_NAME,
                DEVPKEY_Device_DeviceDesc,
            ]
            .into_iter()
            .find_map(|k| props.text(k))
            .unwrap_or_default();
        }
    }
    fn online(&self) -> bool {
        !self.local && self.bluetooth.or(self.connected) == Some(true)
    }
}
fn scan() -> Result<BTreeMap<u128, Reading>> {
    let mut map = BTreeMap::<u128, Reading>::new();
    visit(
        DevObjectTypeDeviceContainer,
        &[
            DEVPKEY_DeviceContainer_FriendlyName,
            DEVPKEY_NAME,
            DEVPKEY_DeviceContainer_IsConnected,
            DEVPKEY_DeviceContainer_IsLocalMachine,
            DEVPKEY_DeviceContainer_Category,
            LEVEL,
            BT_LEVEL,
            CHARGING,
        ],
        &[],
        |id, p| {
            let Ok(id) = u128::from_str_radix(&id.replace(['{', '}', '-'], ""), 16) else {
                return;
            };
            let device = map.entry(id).or_default();
            device.local = p.flag(DEVPKEY_DeviceContainer_IsLocalMachine) == Some(true);
            device.connected = p.flag(DEVPKEY_DeviceContainer_IsConnected);
            device.category = p.text(DEVPKEY_DeviceContainer_Category).unwrap_or_default();
            device.merge(&p);
        },
    )?;

    // Device nodes often have a Bluetooth battery reading that their parent lacks.
    let exists = |key| DEVPROP_FILTER_EXPRESSION {
        Operator: DEVPROP_OPERATOR_EXISTS,
        Property: DEVPROPERTY {
            CompKey: DEVPROPCOMPKEY {
                Key: key,
                ..Default::default()
            },
            ..Default::default()
        },
    };
    let group = |op| DEVPROP_FILTER_EXPRESSION {
        Operator: op,
        ..Default::default()
    };
    visit(
        DevObjectTypeDevice,
        &[
            DEVPKEY_Device_ContainerId,
            DEVPKEY_Device_IsPresent,
            DEVPKEY_Device_FriendlyName,
            DEVPKEY_Device_BusReportedDeviceDesc,
            DEVPKEY_Device_DeviceDesc,
            LEVEL,
            BT_LEVEL,
            CHARGING,
        ],
        &[
            group(DEVPROP_OPERATOR_OR_OPEN),
            exists(BT_LEVEL),
            exists(LEVEL),
            group(DEVPROP_OPERATOR_OR_CLOSE),
        ],
        |_, p| {
            if p.flag(DEVPKEY_Device_IsPresent) == Some(false) {
                return;
            }
            if let Some(id) = p.guid(DEVPKEY_Device_ContainerId) {
                map.entry(id).or_default().merge(&p);
            }
        },
    )?;

    // A paired Bluetooth device can remain "present" after disconnection.
    for (le, filter) in [
        (
            false,
            windows::Devices::Bluetooth::BluetoothDevice::GetDeviceSelectorFromPairingState(true),
        ),
        (
            true,
            windows::Devices::Bluetooth::BluetoothLEDevice::GetDeviceSelectorFromPairingState(true),
        ),
    ] {
        let Ok(filter) = filter else { continue };
        let _ = bluetooth(&filter, le, &mut map);
    }
    Ok(map)
}
fn bluetooth(
    filter: &windows::core::HSTRING,
    le: bool,
    map: &mut BTreeMap<u128, Reading>,
) -> Result<()> {
    use windows::{
        Devices::Enumeration::{DeviceInformation, DeviceInformationKind},
        Foundation::IPropertyValue,
        core::{HSTRING, Interface},
    };
    let fields = [
        "System.Devices.Aep.ContainerId",
        "System.Devices.Aep.IsConnected",
        "System.Devices.BatteryLife",
        "System.Devices.ChargingState",
    ];
    let keys = fields.map(HSTRING::from);
    let wanted = windows_collections::IIterable::<HSTRING>::from(keys.to_vec());
    let endpoints = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        filter,
        &wanted,
        DeviceInformationKind::AssociationEndpoint,
    )?
    .join()?;
    #[cfg(test)]
    println!("Found {} paired endpoints", endpoints.Size()?);
    for ep in endpoints {
        let Ok(values) = ep.Properties() else {
            continue;
        };
        let value = |i: usize| values.Lookup(&keys[i]).ok()?.cast::<IPropertyValue>().ok();
        let Some(id) = value(0)
            .and_then(|p| p.GetGuid().ok())
            .map(|id| id.to_u128())
            .filter(|&id| id != 0)
        else {
            continue;
        };
        let Some(online) = value(1).and_then(|p| p.GetBoolean().ok()) else {
            continue;
        };
        let device = map.entry(id).or_default();
        device.bluetooth = Some(device.bluetooth.unwrap_or(false) || online);
        if online {
            device.le_connected |= le;
            if device.name.is_empty() {
                device.name = ep.Name().unwrap_or_default().to_string();
            }
            device.level = device
                .level
                .or_else(|| value(2)?.GetUInt8().ok().filter(|&v| v <= 100));
            device.charging |= value(3).and_then(|p| p.GetUInt8().ok()) == Some(1);
        }
    }
    Ok(())
}
#[test]
#[ignore = "read connected Windows battery properties"]
fn live_accessories() {
    use windows::Win32::System::WinRT::*;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
    }
    let start = std::time::Instant::now();
    let mut readings = scan().unwrap();
    GattCache::default().update(&mut readings, Instant::now());
    println!(
        "Scanned {} containers in {:?}, {} connected, {} paired BT",
        readings.len(),
        start.elapsed(),
        readings.values().filter(|p| p.online()).count(),
        readings.values().filter(|p| p.bluetooth.is_some()).count()
    );
    for d in readings
        .values()
        .filter(|d| d.name.to_lowercase().contains("airpods") || d.level.is_some())
    {
        println!(
            "battery={:?}, connected={:?}, BT={:?}, category={}",
            d.level, d.connected, d.bluetooth, d.category
        );
    }
    let items = devices(readings, false, &mut AirPods::default());
    println!(
        "{} connected accessories reporting charge",
        items.iter().filter(|d| d.power.percent.is_some()).count()
    );
    unsafe { RoUninitialize() };
}

// Read only already-connected, authorized Bluetooth LE battery services.
// Do not open a radio connection or request access for a paired, offline device.
#[derive(Default)]
struct GattCache(BTreeMap<u128, (Instant, Option<u8>)>);
impl GattCache {
    fn update(&mut self, map: &mut BTreeMap<u128, Reading>, now: Instant) {
        let needs = |d: &Reading| d.le_connected && d.online() && d.level.is_none();
        self.0.retain(|id, _| map.get(id).is_some_and(needs));
        let mut missing = Vec::new();
        for (&id, d) in map.iter_mut().filter(|(_, d)| needs(d)) {
            if let Some(&(until, level)) = self.0.get(&id)
                && now < until
            {
                d.level = level;
            } else {
                missing.push(id)
            }
        }
        if missing.is_empty() {
            return;
        }
        let _ = read_services(&missing, map);
        for id in missing {
            self.0
                .insert(id, (now + Duration::from_secs(60), map[&id].level));
        }
    }
}
fn read_services(ids: &[u128], map: &mut BTreeMap<u128, Reading>) -> Result<()> {
    use windows::{
        Devices::{Bluetooth::GenericAttributeProfile::*, Enumeration::*},
        Foundation::IPropertyValue,
        core::{HSTRING, Interface},
    };
    let filter = GattDeviceService::GetDeviceSelectorFromUuid(GattServiceUuids::Battery()?)?;
    let key = HSTRING::from("System.Devices.ContainerId");
    let fields = windows_collections::IIterable::<HSTRING>::from(vec![key.clone()]);
    let services =
        DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&filter, &fields)?
            .join()?;
    for s in services {
        let Some(id) = s
            .Properties()
            .and_then(|v| v.Lookup(&key))
            .and_then(|v| v.cast::<IPropertyValue>())
            .and_then(|v| v.GetGuid())
            .ok()
            .map(|v| v.to_u128())
        else {
            continue;
        };
        if !ids.contains(&id) || map[&id].level.is_some() {
            continue;
        }
        let Ok(path) = s.Id() else { continue };
        let access = DeviceAccessInformation::CreateFromId(&path).and_then(|a| a.CurrentStatus());
        if access.ok() != Some(DeviceAccessStatus::Allowed) {
            continue;
        }
        let Ok(service) = GattDeviceService::FromIdAsync(&path).and_then(|op| op.join()) else {
            continue;
        };
        let level = read_characteristic(&service);
        let _ = service.Close();
        if let Some(d) = map.get_mut(&id) {
            d.level = level;
        }
    }
    Ok(())
}
fn read_characteristic(
    service: &windows::Devices::Bluetooth::GenericAttributeProfile::GattDeviceService,
) -> Option<u8> {
    use windows::{
        Devices::Bluetooth::{BluetoothCacheMode, GenericAttributeProfile::*},
        Storage::Streams::DataReader,
    };
    let list = service
        .GetCharacteristicsForUuidAsync(GattCharacteristicUuids::BatteryLevel().ok()?)
        .ok()?
        .join()
        .ok()?;
    if list.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let ch = list.Characteristics().ok()?.GetAt(0).ok()?;
    let read = ch
        .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
        .ok()?
        .join()
        .ok()?;
    if read.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let buffer = read.Value().ok()?;
    if buffer.Length().ok()? != 1 {
        return None;
    }
    DataReader::FromBuffer(&buffer)
        .ok()?
        .ReadByte()
        .ok()
        .filter(|&n| n <= 100)
}

fn devices(map: BTreeMap<u128, Reading>, nearby: bool, pods: &mut AirPods) -> Vec<Device> {
    let mut candidates = map
        .iter()
        .filter(|(_, d)| d.bluetooth == Some(true) && d.name.to_lowercase().contains("airpods"));
    let pair = candidates
        .next()
        .filter(|(_, d)| nearby && d.level.is_none() && candidates.next().is_none())
        .map(|(&id, d)| (id, d.name.as_str()));
    let mut result = vec![];
    pods.update(pair, &mut result);
    for (id, d) in map {
        if !d.online() || id == 0 {
            continue;
        }
        let kind = Kind::detect(&d.name, &d.category);
        if d.level.is_none()
            && !(d.bluetooth == Some(true)
                && d.name.to_lowercase().contains("airpods")
                && !result.iter().any(|item| item.id.0 == id))
        {
            continue;
        }
        let name = if d.name.is_empty() {
            "Accessory".into()
        } else {
            d.name
        };
        result.push(Device {
            id: (id, 0),
            name,
            kind,
            power: Power {
                percent: d.level,
                charging: d.charging,
                ..Default::default()
            },
            nearby: false,
        });
    }
    result.sort_by_cached_key(|d| {
        (
            if d.nearby {
                "airpods".into()
            } else {
                d.name.to_lowercase()
            },
            d.id,
        )
    });
    result
}

/// One long-lived worker. Never queue another query behind a slow driver.
/// Dropping the request sender also stops the optional radio listener.
#[derive(Default)]
pub struct Monitor {
    pending: Option<(mpsc::Sender<bool>, mpsc::Receiver<Vec<Device>>)>,
    next: Option<Instant>,
    sent: Option<Instant>,
    nearby: bool,
    open: bool,
}
impl Monitor {
    pub fn poll(
        &mut self,
        now: Instant,
        enabled: bool,
        nearby: bool,
        open: bool,
    ) -> Option<Vec<Device>> {
        if !enabled || self.nearby != nearby {
            *self = Self {
                nearby,
                ..Default::default()
            };
            if !enabled {
                return None;
            }
        }
        if open && !self.open {
            self.next = None;
        }
        self.open = open;
        if self.pending.is_none() {
            let (ask, requests) = mpsc::channel::<bool>();
            let (send, results) = mpsc::channel();
            std::thread::Builder::new()
                .name("Battery Island".into())
                .spawn(move || {
                    use windows::Win32::System::WinRT::*;
                    let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
                    let mut pods = AirPods::default();
                    let mut gatt = GattCache::default();
                    while let Ok(nearby) = requests.recv() {
                        let mut snapshot = scan().unwrap_or_default();
                        gatt.update(&mut snapshot, Instant::now());
                        let list = devices(snapshot, nearby && initialized, &mut pods);
                        if send.send(list).is_err() {
                            break;
                        }
                    }
                    drop(pods);
                    if initialized {
                        unsafe { RoUninitialize() }
                    }
                })
                .ok()?;
            self.pending = Some((ask, results));
        }
        let (ask, results) = self.pending.as_ref()?;
        if let Some(sent) = self.sent {
            match results.try_recv() {
                Ok(items) => {
                    self.sent = None;
                    let delay = if open {
                        2
                    } else if items.is_empty() {
                        10
                    } else {
                        5
                    };
                    self.next = Some(now + Duration::from_secs(delay));
                    return Some(items);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.sent = None;
                }
                Err(mpsc::TryRecvError::Empty)
                    if now.duration_since(sent) > Duration::from_secs(30) =>
                {
                    self.sent = Some(now);
                    return Some(Vec::new());
                }
                _ => {}
            }
        } else if self.next.is_none_or(|t| now >= t) && ask.send(nearby).is_ok() {
            self.sent = Some(now);
        }
        None
    }
}
#[test]
fn excludes_offline_remembered_and_local_devices() {
    let reading = |connected, bluetooth, level| Reading {
        connected: Some(connected),
        bluetooth,
        level,
        name: "Keyboard".into(),
        ..Default::default()
    };
    let items = devices(
        BTreeMap::from([
            (1, reading(true, Some(false), Some(85))),
            (2, reading(true, None, Some(0))),
            (3, reading(false, None, Some(90))),
            (4, reading(true, None, None)),
            (
                5,
                Reading {
                    local: true,
                    ..reading(true, None, Some(75))
                },
            ),
            (6, reading(false, Some(true), Some(30))),
        ]),
        false,
        &mut AirPods::default(),
    );
    assert_eq!(items.iter().map(|d| d.id.0).collect::<Vec<_>>(), [2, 6]);
    assert_eq!(items[0].kind, Kind::Keyboard);
    assert_eq!(items[0].level(), "0%");
}
#[test]
fn invalid_values_and_duplicate_nodes() {
    let mut raw = [255u8, 49, 67];
    let node = |key, n: &mut u8| DEVPROPERTY {
        CompKey: DEVPROPCOMPKEY {
            Key: key,
            ..Default::default()
        },
        Type: DEVPROP_TYPE_BYTE,
        BufferSize: 1,
        Buffer: ptr::from_mut(n).cast(),
    };
    let mut d = Reading::default();
    d.merge(&Properties(&[node(BT_LEVEL, &mut raw[0])]));
    assert_eq!(d.level, None);
    d.merge(&Properties(&[node(BT_LEVEL, &mut raw[1])]));
    d.merge(&Properties(&[node(LEVEL, &mut raw[2])]));
    assert_eq!(d.level, Some(49));
}
#[test]
fn gatt_disconnect_expires_cache() {
    let now = Instant::now();
    let mut cache = GattCache(BTreeMap::from([(
        5,
        (now + Duration::from_secs(20), Some(78)),
    )]));
    let mut readings = BTreeMap::from([(
        5,
        Reading {
            le_connected: true,
            bluetooth: Some(true),
            ..Default::default()
        },
    )]);
    cache.update(&mut readings, now);
    assert_eq!(readings[&5].level, Some(78));
    readings.clear();
    cache.update(&mut readings, now);
    assert!(cache.0.is_empty());
}
#[test]
#[ignore = "needs connected AirPods transmitting live battery reports"]
fn live_battery_island() {
    let start = Instant::now();
    let mut worker = Monitor::default();
    let mut state = crate::batteries::Batteries::default();
    let mut seen = false;
    while start.elapsed() < Duration::from_secs(10) {
        if let Some(items) = worker.poll(Instant::now(), true, true, true) {
            state.refresh(Power::default(), items, Default::default());
            let parts: Vec<_> = state
                .items
                .iter()
                .filter(|d| d.nearby)
                .map(|d| (d.id.1, d.level()))
                .collect();
            println!("At {:?} displayed parts {parts:?}", start.elapsed());
            if !parts.is_empty() && !seen {
                crate::view::preview_airpods(
                    state.items.iter().filter(|d| d.nearby).cloned().collect(),
                )
                .unwrap();
                seen = true;
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(seen, "No fresh nearby reading");
}
