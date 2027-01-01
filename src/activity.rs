//! Text-only, leased activities. The receiver alone decides placement.
use crate::{
    graphics::{Align::*, Canvas, Font::*, WHITE},
    islands::Side,
    model::{Model, Page},
    motion::Frame,
};
use std::time::{Duration, Instant};
use windows::core::Result;

// Local slots never index the user's built-in page or layout tables.
pub const FIRST: usize = crate::options::KEYS.len();
const FADE: Duration = Duration::from_millis(160);

#[derive(Debug)]
pub struct Spec {
    pub ttl: Duration,
    pub hint: String,
    pub hint_for: Duration,
}
struct Hint {
    label: String,
    body: String,
    until: Instant,
}
pub struct Activity {
    key: String,
    title: String,
    until: Instant,
    hint: Option<Hint>,
    reveal_until: Option<Instant>,
}

#[derive(Default)]
pub struct Activities(Vec<Activity>);
impl Activities {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn revealing(&self) -> bool {
        self.0.iter().any(|a| a.reveal_until.is_some())
    }
    pub fn get(&self, index: usize) -> Option<&Activity> {
        self.0.get(index)
    }
    pub fn remove(&mut self, key: &str) -> bool {
        let count = self.0.len();
        self.0.retain(|a| a.key != key);
        count != self.0.len()
    }
    pub fn update(
        &mut self,
        key: String,
        title: String,
        body: String,
        spec: Spec,
        now: Instant,
        reveal: bool,
    ) -> bool {
        let until = now + spec.ttl;
        let hint = (!spec.hint_for.is_zero()).then(|| Hint {
            label: spec.hint,
            body,
            until: now + spec.hint_for,
        });
        let reveal_until = reveal.then(|| now + Duration::from_millis(2800));
        if let Some(item) = self.0.iter_mut().find(|a| a.key == key) {
            if now < item.until && item.title == title && hint.is_none() {
                // A heartbeat cannot restart or cut short the current hint.
                item.until = until;
                return false;
            }
            *item = Activity {
                key,
                title,
                until,
                hint,
                reveal_until,
            };
        } else {
            // The transport rate and maximum TTL bound the live set. Older
            // senders keep their slot even if a newer one renews more often.
            self.0.push(Activity {
                key,
                title,
                until,
                hint,
                reveal_until,
            });
        }
        true
    }
    pub fn expire(&mut self, now: Instant) -> bool {
        let count = self.0.len();
        self.0.retain(|a| a.until > now);
        let mut changed = count != self.0.len();
        for a in &mut self.0 {
            if a.reveal_until.is_some_and(|end| end <= now) {
                a.reveal_until = None;
                changed = true;
            }
            if a.hint.as_ref().is_some_and(|h| h.until <= now) {
                a.hint = None;
                changed = true;
            }
        }
        changed
    }
    pub fn fading(&self, now: Instant) -> bool {
        self.0.iter().take(3).any(|a| {
            a.hint
                .as_ref()
                .is_some_and(|h| h.until.saturating_duration_since(now) <= FADE)
        })
    }
}

impl Model {
    pub fn local_center(&self) -> Option<&Activity> {
        let first = self.local.get(0)?;
        (self.page == Page::Compact
            && self.compact_activity() == Page::Compact
            && self.event_only().is_none())
        .then_some(first)
    }
    pub fn local_side(&self, index: usize) -> Option<Side> {
        let item = self.local.get(index)?;
        Some(Side {
            id: FIRST + index,
            width: item.width().min(224.),
            extra: 0.,
        })
    }
}

impl Activity {
    pub fn width(&self) -> f32 {
        // Estimate the compact footprint without allocating a DirectWrite
        // layout in the input, placement or spring paths. Draw measures text.
        let estimate = |text: &str| {
            text.chars()
                .take(40)
                .map(|ch| match ch {
                    'i' | 'l' | 'I' | ' ' | '.' => 4.,
                    'W' | 'M' | 'm' | 'w' => 11.,
                    c if c.is_ascii() => 8.,
                    _ => 14.,
                })
                .sum::<f32>()
        };
        let extra = self.hint.as_ref().map_or(0., |h| {
            let label = if h.label.is_empty() {
                0.
            } else {
                20. + estimate(&h.label)
            };
            let key = if h.body.is_empty() {
                0.
            } else {
                20. + estimate(&h.body).max(12.)
            };
            label + key
        });
        (52. + estimate(&self.title) + extra).clamp(116., 300.)
    }

    pub fn draw(&self, c: &mut Canvas, m: &Model, frame: Frame, w: f32, h: f32) -> Result<()> {
        if m.fullscreen {
            return Ok(());
        }
        let hint = self.hint.as_ref().filter(|v| v.until > frame.now);
        let label = hint.map_or("", |v| v.label.as_str());
        let key = hint.map_or("", |v| v.body.as_str());
        let key_w = if key.is_empty() {
            0.
        } else {
            (c.text_width(key, 11.5, Bold)? + 12.).clamp(22., (w * 0.30).max(22.))
        };
        let gap = if key_w > 0. { 8. } else { 0. };
        let room = (w - 43. - key_w - gap).max(1.);
        let label_w = if label.is_empty() {
            0.
        } else {
            (c.text_width(label, 12.5, Regular)? + 18.).min(room * 0.51)
        };
        let title_w = c.text_width(&self.title, 13.5, Bold)?.min(room - label_w);
        let x = (w - (17. + title_w + label_w + gap + key_w)) * 0.5;
        let cy = h * 0.5;
        // A consistent local indicator independent of any sender identity.
        c.circle(x + 4., cy, 5.5, 0x73d9ff, 0.25);
        c.circle(x + 4., cy, 3., 0x87e2ff, 1.);
        c.text(
            &self.title,
            [x + 17., 0., title_w, h],
            13.5,
            Bold,
            WHITE,
            Start,
        )?;
        if let Some(hint) = hint {
            let alpha = c.opacity;
            if !m.reduced_motion {
                let t = (hint
                    .until
                    .saturating_duration_since(frame.now)
                    .as_secs_f32()
                    / FADE.as_secs_f32())
                .min(1.);
                c.opacity *= t * t * (3. - 2. * t);
            }
            let x = x + 17. + title_w;
            if label_w > 18. {
                c.fill([x + 8., cy - 6., 1., 12.], 0.5, 0x424248);
                c.text(
                    label,
                    [x + 18., 0., label_w - 18., h],
                    12.5,
                    Regular,
                    0xc8c8ce,
                    Start,
                )?;
            }
            if key_w > 0. {
                let k = x + label_w + gap;
                c.fill([k, cy - 10., key_w, 20.], 6., 0x24343e);
                c.text(
                    key,
                    [k + 3., 0., key_w - 6., h],
                    11.5,
                    Bold,
                    0x9ae2ff,
                    Middle,
                )?;
            }
            c.opacity = alpha;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
