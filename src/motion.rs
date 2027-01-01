use crate::model::{Model, Page, Shape};
use std::time::Instant;

use crate::islands::{Side, gap};
#[derive(Clone, Copy)]
pub struct Origin {
    pub center: f32,
    pub slot: Option<usize>,
    pub shape: Shape,
    pub sides: [Side; 2],
}
impl Origin {
    pub fn capture(m: &Model, id: Option<usize>) -> Option<Self> {
        if m.page != Page::Compact || m.is_quiet() {
            return None;
        }
        let shape = m.shape();
        let sides = m.sides();
        let slot = id.and_then(|k| sides.iter().position(|s| s.width > 0. && s.id == k));
        let center = m.group_shift(sides, shape.wing)
            + slot.map_or(0., |i| {
                (if i == 0 { -1. } else { 1. })
                    * ((shape.w + sides[i].width) * 0.5 + gap(shape.wing) + sides[i].extra)
            });
        Some(Self {
            center,
            slot,
            shape,
            sides,
        })
    }
    pub fn target_x(self, zoom: f32) -> f32 {
        let bound = (crate::model::WIDTH * 0.5 / zoom - 224.).max(0.);
        self.center.clamp(-bound, bound)
    }
}
pub fn center(m: &Model) -> f32 {
    if !matches!(m.page, Page::Settings | Page::Compact | Page::Hud)
        && let Some(o) = m.origin
    {
        return o.target_x(m.zoom());
    }
    m.group_shift(m.sides(), m.shape().wing)
}
#[derive(Clone, Copy)]
pub struct Frame {
    pub shape: Shape,
    pub shift: f32,
    pub launch: Option<(Origin, f32)>,
    pub visibility: f32,
    pub content: f32,
    pub now: Instant,
    pub previous: Option<Page>,
    pub volume: f32,
    pub zoom: f32,
    pub sides: [crate::islands::Side; 2],
}
impl Frame {
    pub fn target(model: &Model, now: Instant, _phase: f32) -> Self {
        let mut shape = model.shape();
        let hidden = model.is_quiet();
        if hidden
            && model.prefs.idle == crate::idle::Idle::Hide
            && !model.prefs.hide
            && !model.fullscreen
        {
            // Travel beyond the top edge at full height instead of pinching
            // the resting pill into a short strip.
            shape.y = -shape.h - 4.;
        } else if hidden {
            shape.w = 74.;
            shape.h = 10.;
            shape.y = -10.;
        }
        Self {
            shape,
            shift: center(model),
            launch: None,
            visibility: if hidden { 0. } else { 1. },
            content: 1.,
            zoom: model.zoom(),
            sides: model.sides(),
            now,
            previous: None,
            volume: model.volume.map(|v| v.level as f32 / 100.).unwrap_or(0.),
        }
    }
}

// Closed-form underdamped oscillator. Each property retains its displacement
// and velocity when the pointer changes direction in the middle of a transition.
#[derive(Clone, Copy, Default)]
struct Spring {
    x: f32,
    v: f32,
}
impl Spring {
    fn step(&mut self, to: f32, dt: f32, speed: f32, damping: f32) -> bool {
        let d = self.x - to;
        let decay = speed * damping;
        let omega = speed * (1. - damping * damping).sqrt();
        let (sin, cos) = (omega * dt).sin_cos();
        let envelope = (-decay * dt).exp();
        let velocity = self.v;
        self.x = to + envelope * (d * cos + ((velocity + decay * d) / omega) * sin);
        self.v = envelope * (velocity * cos - (speed * speed * d + decay * velocity) * sin / omega);
        if (self.x - to).abs() < 0.001 && self.v.abs() < 0.05 {
            self.x = to;
            self.v = 0.;
            false
        } else {
            true
        }
    }
}

pub struct Motion {
    springs: [Spring; 10],
    ids: [usize; 2],
    dock: Option<Origin>,
    growth: Spring,
    previous: Option<Page>,
    page: Page,
    time: Instant,
    start: Instant,
    pub moving: bool,
}
impl Motion {
    pub fn new(m: &Model) -> Self {
        let now = Instant::now();
        let f = Frame::target(m, now, 0.);
        let values = [
            f.shape.w,
            f.shape.h,
            f.shape.y,
            f.shape.wing,
            f.visibility,
            1.,
            f.volume,
            f.zoom,
            f.sides[0].width,
            f.sides[1].width,
        ];
        Self {
            springs: values.map(|x| Spring { x, v: 0. }),
            page: m.page,
            previous: None,
            dock: None,
            growth: Spring::default(),
            ids: f.sides.map(|s| s.id),
            time: now,
            start: now,
            moving: false,
        }
    }
    pub fn retarget(&mut self, page: Page) {
        self.retarget_at(page, Instant::now());
    }
    pub fn retarget_at(&mut self, page: Page, now: Instant) {
        if self.page != page
            && !matches!(
                (self.page, page),
                (Page::Player, Page::Compact) | (Page::Compact, Page::Player)
            )
        {
            self.previous = Some(self.page);
            self.springs[5] = Spring::default();
        }
        if !self.moving {
            self.time = now;
        }
        self.page = page;
        self.moving = true;
    }
    pub fn sample(&mut self, m: &Model, now: Instant) -> Frame {
        if m.reduced_motion {
            self.moving = false;
            return Frame::target(m, now, 1.);
        }
        let dt = now.saturating_duration_since(self.time).as_secs_f32();
        self.time = now;
        let mut f = Frame::target(m, now, now.duration_since(self.start).as_secs_f32());
        let dest = [
            f.shape.w,
            f.shape.h,
            f.shape.y,
            f.shape.wing,
            f.visibility,
            1.,
            f.volume,
            f.zoom,
            f.sides[0].width,
            f.sides[1].width,
        ];
        self.moving = false;
        for (i, (s, target)) in self.springs.iter_mut().zip(dest).enumerate() {
            let (speed, damping) = match i {
                0 => (28., 0.84),
                1 => (29., 0.9),
                5 => (24., 0.94),
                6 => (38., 0.98),
                _ => (32., 0.96),
            };
            self.moving |= s.step(target, dt, speed, damping);
        }
        let [w, h, y, wing, opacity, content, volume, zoom, left, right] =
            self.springs.map(|s| s.x);
        for (i, width) in [left, right].into_iter().enumerate() {
            if f.sides[i].width > 0. {
                self.ids[i] = f.sides[i].id;
            }
            f.sides[i].id = self.ids[i];
            f.sides[i].width = width.max(0.);
        }
        f.shape = Shape {
            w: w.max(20.),
            h: h.max(4.),
            y,
            wing: wing.clamp(0., 1.),
        };
        if content >= 0.997 {
            self.previous = None;
        }
        f.previous = self.previous;
        f.zoom = zoom.clamp(0.75, 1.4);
        f.volume = volume.clamp(0., 1.);
        f.visibility = opacity.clamp(0., 1.);
        f.content = content.clamp(0., 1.);
        let expanding = !matches!(m.page, Page::Compact | Page::Settings | Page::Hud);
        if expanding && let Some(o) = m.origin {
            self.dock = Some(o);
        }
        if expanding && m.origin.is_none() {
            self.dock = None;
            self.growth = Spring::default();
        }
        if let Some(o) = self.dock {
            self.moving |= self
                .growth
                .step(if expanding { 1. } else { 0. }, dt, 28., 0.90);
            let k = self.growth.x.clamp(0., 1.);
            if !expanding && (k < 0.002 || m.page != Page::Compact) {
                self.dock = None;
                self.growth = Spring::default();
            } else {
                f.shift = o.center + (o.target_x(f.zoom) - o.center) * k;
                if let Some(i) = o.slot {
                    let source = o.sides[i];
                    let dest = if expanding {
                        m.shape().w
                    } else if source.id == crate::options::SOUND {
                        m.devices.dimensions().0
                    } else {
                        crate::model::PLAYER
                    };
                    f.shape.w = source.width + (dest - source.width) * k;
                    for side in &mut f.sides {
                        if side.id < crate::activity::FIRST || !expanding {
                            *side = Side::default();
                        }
                    }
                    if source.width <= 42. {
                        f.shape.wing *= k;
                    }
                    if k < 0.999 {
                        f.launch = Some((o, k));
                    }
                }
            }
        }
        if self.dock.is_none() {
            f.shift = m.group_shift(f.sides, f.shape.wing)
        }
        f
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_independent_springs_and_reversal() {
        let mut a = Spring::default();
        let mut b = a;
        for _ in 0..12 {
            a.step(300., 1. / 60., 28., 0.84);
        }
        for _ in 0..48 {
            b.step(300., 1. / 240., 28., 0.84);
        }
        assert!((a.x - b.x).abs() < 0.01);
        let mut spring = Spring::default();
        spring.step(200., 0.045, 28., 0.84);
        let before = spring.x;
        spring.step(0., 0.001, 28., 0.84);
        assert!(spring.x > before);
        assert!(!spring.step(0., 1., 28., 0.84));
    }
}
#[test]
fn satellite_expands_in_place_and_returns() {
    use crate::{model::*, options::*};
    for style in [Style::Island, Style::Notch] {
        for mode in [Mode::Badge, Mode::Full] {
            let mut m = Model::new(Preferences {
                style,
                ..Default::default()
            });
            m.media = Some(crate::fixtures::sample());
            m.reveal(Instant::now());
            m.prefs.options.layouts[LYRICS] = mode;
            let sides = m.sides();
            let mut motion = Motion::new(&m);
            let start = Instant::now();
            let compact = center(&m);
            m.peek(LYRICS);
            motion.retarget_at(m.page, start);
            let opened = motion.sample(&m, start);
            let expected = compact
                - (m.base_shape(Page::Compact).w + sides[0].width) / 2.
                - gap(m.shape().wing);
            assert!((opened.shift - expected).abs() < 0.2);
            assert!((opened.shape.w - sides[0].width).abs() < 0.2);
            let mid = motion.sample(&m, start + std::time::Duration::from_millis(80));
            assert!(mid.shift < 0. && mid.shape.w > opened.shape.w && mid.shape.w < PLAYER);
            let full = motion.sample(&m, start + std::time::Duration::from_secs(1));
            assert!(full.shift < 0. && (full.shift - center(&m)).abs() < 0.01);
            let (x, y) = m.point(
                WIDTH / 2. + (full.shift + 158.) * m.zoom(),
                (full.shape.y + 26.) * m.zoom(),
            );
            assert_eq!(m.hit(x, y), Action::Close);
            m.close();
            motion.retarget_at(m.page, start + std::time::Duration::from_secs(1));
            let closed = motion.sample(&m, start + std::time::Duration::from_secs(2));
            assert_eq!(closed.sides, m.sides());
            assert_eq!(closed.shift, compact);
        }
    }
}
#[test]
fn home_anchor_survives_peek_and_hide_slides_past_edge() {
    use crate::{model::*, options::*};
    use std::time::Duration;
    for style in [Style::Island, Style::Notch] {
        let mut m = Model::new(Preferences {
            style,
            idle: Idle::Home,
            ..Default::default()
        });
        m.media = Some(crate::fixtures::sample());
        assert_eq!(m.compact_activity(), Page::Compact);
        let sides = m.sides();
        assert_eq!(sides[0].id, MUSIC);
        assert!(sides[0].width > 0.);
        assert_eq!(center(&m), 0.);
        let mut motion = Motion::new(&m);
        let t = Instant::now();
        let side_x = m.shape().left() - gap(m.shape().wing) - sides[0].width * 0.5;
        assert_eq!(m.hit(side_x, m.shape().y + 16.), Action::Side(MUSIC));
        m.peek(MUSIC);
        motion.retarget_at(m.page, t);
        assert_eq!(m.page, Page::Player);
        assert_eq!(motion.sample(&m, t).shift, side_x - WIDTH * 0.5);
        motion.sample(&m, t + Duration::from_secs(1));
        m.close();
        motion.retarget_at(m.page, t + Duration::from_secs(1));
        let back = motion.sample(&m, t + Duration::from_secs(2));
        assert_eq!(back.shift, 0.);
        assert_eq!(back.sides, sides);
        m.prefs.idle = Idle::Hide;
        m.media = None;
        motion.retarget_at(m.page, t + Duration::from_secs(2));
        let mid = motion.sample(&m, t + Duration::from_millis(2050));
        assert!(mid.shape.y < back.shape.y && mid.visibility > 0. && mid.visibility < 1.);
        let closed = motion.sample(&m, t + Duration::from_secs(3));
        assert!(closed.shape.y + closed.shape.h <= 0.);
        assert_eq!(closed.visibility, 0.);
    }
}
