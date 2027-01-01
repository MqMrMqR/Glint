//! Desktop RPC has no room epoch. Keep a local, scoped clock and support an
//! explicit correction for calls that were in progress before Glint started.
use crate::{
    discord::Voice,
    graphics::{Align::*, Canvas, Font::*, GRAY, WHITE},
    model::*,
};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::core::Result;

fn path() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("Glint")
            .join("voice-clock.json"),
    )
}
fn unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn forget() {
    if let Some(file) = path() {
        let _ = fs::remove_file(file);
    }
}
pub fn persist(v: &Voice) {
    if v.clock_key == 0 {
        return;
    }
    if let (Some(file), Some(duration)) = (path(), v.elapsed(Instant::now())) {
        let start = unix().saturating_sub(duration.as_secs());
        let _ = fs::write(
            file,
            serde_json::json!([v.clock_key, start, v.synced]).to_string(),
        );
    }
}
pub fn reconcile(old: &Voice, new: &mut Voice) {
    if new.since.is_none() {
        if new.connected && new.channel_checked && (!old.channel_checked || old.since.is_some()) {
            forget()
        }
        return;
    }
    if old.since.is_some()
        && old.clock_key == new.clock_key
        && (new.clock_key != 0 || old.room == new.room)
    {
        new.since = old.since;
        new.carry = old.carry;
        new.synced = old.synced;
        return;
    }
    if let Some(file) = path()
        && let Ok(data) = fs::read(file)
        && let Ok((key, at, synced)) = serde_json::from_slice::<(u64, u64, bool)>(&data)
        && let Some(age) = restored(key, new.clock_key, at, unix())
    {
        new.carry = Duration::from_secs(age);
        new.since = Some(Instant::now());
        new.synced = synced;
    }
    persist(new);
}
fn restored(saved: u64, current: u64, at: u64, now: u64) -> Option<u64> {
    let age = now.checked_sub(at)?;
    (saved != 0 && saved == current && age < 366 * 86400).then_some(age)
}
fn seconds(input: &str) -> Option<u64> {
    if input.is_empty() || input.len() > 7 || !input.bytes().all(|v| v.is_ascii_digit()) {
        return None;
    }
    let n = input.parse::<u64>().ok()?;
    let (h, m, s) = (n / 10000, n / 100 % 100, n % 100);
    (m < 60 && s < 60).then_some(h * 3600 + m * 60 + s)
}
#[derive(Default)]
pub struct Edit {
    digits: String,
    key: u64,
}
impl Edit {
    pub fn begin(&mut self, key: u64) {
        self.digits.clear();
        self.key = key;
    }
    pub fn key(&mut self, n: u8, v: &mut Voice) -> bool {
        if self.key != v.clock_key || v.since.is_none() {
            return true;
        }
        match n {
            0..=9 if self.digits.len() < 7 => self.digits.push((b'0' + n) as char),
            10 => {
                self.digits.pop();
            }
            11 => self.digits.clear(),
            12 => {
                if let Some(age) = seconds(&self.digits) {
                    v.since = Some(Instant::now());
                    v.carry = Duration::from_secs(age);
                    v.synced = true;
                    persist(v);
                    return true;
                }
            }
            _ => {}
        }
        false
    }
}
pub fn hit(x: f32, y: f32) -> Action {
    if (160. ..344.).contains(&y) && (27. ..354.).contains(&x) {
        let i = ((y - 160.) / 46.) as usize * 3 + ((x - 27.) / 109.) as usize;
        return Action::ClockKey([1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 0, 10][i]);
    }
    if (354. ..398.).contains(&y) {
        return if x < 126. {
            Action::Side(crate::options::CALL)
        } else {
            Action::ClockKey(12)
        };
    }
    Action::None
}
pub fn draw(c: &mut Canvas, m: &Model, hot: Action) -> Result<()> {
    let digits = &m.clock_edit.digits;
    let n = digits.parse::<u64>().unwrap_or(0);
    let valid = seconds(digits).is_some();
    c.text(
        "Sync voice timer",
        [24., 51., 332., 26.],
        18.,
        Bold,
        WHITE,
        Middle,
    )?;
    c.text(
        "Enter Discord’s elapsed time in HH MM SS.",
        [16., 78., 348., 22.],
        13.,
        Medium,
        GRAY,
        Middle,
    )?;
    c.text(
        &format!("{:02}:{:02}:{:02}", n / 10000, n / 100 % 100, n % 100),
        [14., 100., 352., 50.],
        34.,
        Bold,
        if valid || digits.is_empty() {
            0x57e69b
        } else {
            0xff806f
        },
        Middle,
    )?;
    for (i, label) in [
        "1", "2", "3", "4", "5", "6", "7", "8", "9", "Clear", "0", "⌫",
    ]
    .iter()
    .enumerate()
    {
        let b = [
            29. + (i % 3) as f32 * 109.,
            161. + (i / 3) as f32 * 46.,
            104.,
            41.,
        ];
        c.fill(
            b,
            18.,
            if hot == hit(b[0] + 20., b[1] + 8.) {
                0x393940
            } else {
                0x1e1e22
            },
        );
        c.text(
            label,
            b,
            if i == 9 { 13. } else { 17. },
            Bold,
            WHITE,
            Middle,
        )?;
    }
    c.text("Cancel", [24., 354., 98., 44.], 14., Bold, GRAY, Middle)?;
    c.fill(
        [129., 354., 222., 44.],
        22.,
        if valid { 0x207aff } else { 0x202128 },
    );
    c.text(
        "Sync now",
        [129., 354., 222., 44.],
        14.,
        Bold,
        if valid { WHITE } else { GRAY },
        Middle,
    )?;
    Ok(())
}
#[test]
fn timer_validation() {
    assert_eq!(seconds("194244"), Some(19 * 3600 + 42 * 60 + 44));
    assert_eq!(seconds("6025"), None);
    assert_eq!(seconds("360"), None);
    assert_eq!(restored(2, 2, 1000, 1033), Some(33));
    assert_eq!(restored(2, 3, 1000, 1033), None);
    assert_eq!(restored(2, 2, 1000, 999), None);
}
#[test]
fn speaking_events_keep_the_corrected_clock() {
    let mut before = Voice {
        room: Some("Test".into()),
        since: Some(Instant::now()),
        ..Default::default()
    };
    let mut edit = Edit::default();
    edit.begin(0);
    for n in [1, 9, 4, 2, 4, 4] {
        assert!(!edit.key(n, &mut before));
    }
    assert!(edit.key(12, &mut before));
    let mut updated = Voice {
        room: Some("Test".into()),
        since: Some(Instant::now()),
        ..Default::default()
    };
    reconcile(&before, &mut updated);
    assert!(updated.synced);
    assert_eq!(
        updated
            .elapsed(before.since.unwrap() + Duration::from_secs(16))
            .unwrap()
            .as_secs(),
        19 * 3600 + 43 * 60
    );
}
