//! A localized pull on the outline. Text, images and layout do not stretch.
use crate::{
    model::{Model, Page, Shape},
    motion::Frame,
};
use std::time::Instant;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Pull {
    // Keep the contact point on the moving outline as the panel shrinks.
    u: f32,
    v: f32,
    pub dx: f32,
    pub dy: f32,
}
impl Pull {
    fn target((x, y): (f32, f32), shape: Shape, strength: f32, exit: f32) -> Self {
        let (w, h) = (shape.w, shape.h);
        let r = if y < h * 0.5 {
            shape.radius() * (1. - shape.wing)
        } else {
            shape.bottom_radius()
        }
        .min(w * 0.5);
        let x0 = x.clamp(r, w - r);
        let y0 = y.clamp(r, h - r);
        let (vx, vy) = (x - x0, y - y0);
        let len = vx.hypot(vy);
        let dist = len - r;
        if dist < 0.3 || (dist >= 59. && exit == 0.) {
            return Self::default();
        }
        // A fast flick can cross the whole proximity band between frames.
        // Only a real departure gets a short, distance-independent tail.
        let k = (1. - dist / 59.).max(0.);
        let gain = (k * k * (3. - 2. * k)).max(0.66 * exit);
        let amount = ((dist * 0.78).min(18.) * gain * strength)
            .min(dist * 0.9)
            .min(21.);
        Self {
            u: (x0 + vx * r / len) / w,
            v: (y0 + vy * r / len) / h,
            dx: vx * amount / len,
            dy: vy * amount / len,
        }
    }
    pub fn active(self) -> bool {
        self.dx.abs() + self.dy.abs() > 0.025
    }
    pub fn warp(self, x: f32, y: f32, shape: Shape) -> (f32, f32) {
        let d2 = (x - self.u * shape.w).powi(2) + (y - self.v * shape.h).powi(2);
        let t = (-d2 / 356.).exp() * (1. - shape.wing * (1. - y / 12.).clamp(0., 1.));
        (x + t * self.dx, y + t * self.dy)
    }
    fn step(&mut self, to: Self, dt: f32) -> bool {
        let was = *self;
        if !self.active() {
            self.u = to.u;
            self.v = to.v;
        }
        let t = 1. - (-dt * 28.).exp();
        if to.active() {
            self.u += (to.u - self.u) * t;
            self.v += (to.v - self.v) * t;
        }
        self.dx += (to.dx - self.dx) * t;
        self.dy += (to.dy - self.dy) * t;
        if !self.active() {
            *self = Self::default()
        }
        *self != was
    }
}
impl Model {
    pub fn begin_pull_exit(&mut self, now: Instant) {
        if self.prefs.options.magnet && !self.is_quiet() && self.pull_page() {
            self.pull_exit = Some(now);
        }
    }

    fn pull_page(&self) -> bool {
        self.page.inline()
            || self.page == Page::Inbox
            || (self.page == Page::Banner && self.origin.is_some())
    }

    pub fn tracks_magnet(&self) -> bool {
        self.prefs.options.magnet
            && !self.reduced_motion
            && !self.is_quiet()
            && (self.page == Page::Compact || (self.pull_exit.is_some() && self.pull_page()))
    }

    pub fn magnet(&mut self, point: Option<(f32, f32)>, frame: Frame, dt: f32) -> bool {
        let mut goals = [Pull::default(); 3];
        if let Some((x, y)) = point
            && self.tracks_magnet()
        {
            // Fade through the hover grace period and the start of collapse.
            let exit = self.pull_exit.map_or(0., |since| {
                let age = frame.now.saturating_duration_since(since).as_secs_f32();
                let t = ((0.46 - age) / 0.40).clamp(0., 1.);
                t * t * (3. - 2. * t)
            });
            if exit == 0. {
                self.pull_exit = None;
            }
            let strength = self.prefs.options.pull_strength as f32 / 100.;
            let s = frame.shape;
            let gap = crate::islands::gap(s.wing);
            let local = x - s.left();
            let top = y - s.y;
            goals[0] = Pull::target((local, top), s, strength, exit);
            if self.page == Page::Compact {
                for (i, side) in frame.sides.iter().enumerate() {
                    if side.width >= 2. {
                        let x = if i == 0 {
                            local + gap + side.extra + side.width
                        } else {
                            local - gap - side.extra - s.w
                        };
                        let shape = Shape {
                            w: side.width,
                            h: (40. - 3. * s.wing).min(s.h),
                            wing: if side.width < 50. { 0. } else { s.wing },
                            ..s
                        };
                        goals[1 + i] = Pull::target((x, top), shape, strength, 0.);
                    }
                }
            }
        } else {
            self.pull_exit = None;
        }
        let mut changed = false;
        for (p, goal) in self.pulls.iter_mut().zip(goals) {
            changed |= p.step(goal, dt.min(0.04))
        }
        changed
    }
}
#[cfg(test)]
const PILL: Shape = Shape {
    w: 196.,
    h: 40.,
    y: 10.,
    wing: 0.,
};
#[test]
fn local_pull_and_release() {
    let mut p = Pull::default();
    let t = Pull::target((218., 20.), PILL, 1., 0.);
    p.step(t, 0.08);
    assert!(p.warp(196., 20., PILL).0 > 206.);
    assert_eq!(p.warp(0., 20., PILL), (0., 20.));
    assert_eq!(p.warp(196., 0., Shape { wing: 1., ..PILL }), (196., 0.));
    assert!(!Pull::target((180., 10.), PILL, 1., 0.).active());
    p.step(Pull::default(), 0.5);
    assert!(!p.active());
}
#[test]
fn gradient_stays_clear_of_pointer() {
    for distance in 1..59 {
        let low = Pull::target((196. + distance as f32, 20.), PILL, 0.1, 0.);
        let high = Pull::target((196. + distance as f32, 20.), PILL, 1.6, 0.);
        assert!(low.dx < high.dx && high.dx < distance as f32);
    }
}
#[test]
fn expanded_edges_and_corners_pull_outward() {
    use crate::model::{Preferences, Style};
    for style in [Style::Island, Style::Notch] {
        let m = Model::new(Preferences {
            style,
            ..Default::default()
        });
        let s = m.base_shape(Page::Player);
        let left = Pull::target((-20., 40.), s, 0.5, 1.);
        assert!(left.dx < -4. && left.dy.abs() < 0.01);
        let right = Pull::target((s.w + 20., 40.), s, 0.5, 1.);
        assert!(right.dx > 4. && right.dy.abs() < 0.01);
        let corner = Pull::target((s.w + 8., s.h + 8.), s, 0.5, 1.);
        assert!(corner.dx > 0. && corner.dy > 0.);
        assert!(!Pull::target((s.w - 10., 40.), s, 0.5, 1.).active());
    }
}

#[test]
fn fast_exit_follows_the_collapsing_panel_and_releases() {
    use crate::{
        model::*,
        motion::Motion,
        options::{LYRICS, Mode},
    };
    use std::time::Duration;
    for style in [Style::Island, Style::Notch] {
        for satellite in [true, false] {
            let mut m = Model::new(Preferences {
                style,
                ..Default::default()
            });
            m.media = Some(crate::fixtures::sample());
            m.prefs.options.layouts[LYRICS] = Mode::Full;
            let mut motion = Motion::new(&m);
            let t = Instant::now();
            if satellite {
                m.peek(LYRICS);
            } else {
                m.expand();
            }
            motion.retarget_at(m.page, t);
            let start = t + Duration::from_secs(1);
            let open = motion.sample(&m, start);
            let point = Some((WIDTH * 0.5, open.shape.y + open.shape.h + 180.));
            assert!(!m.magnet(point, open, 0.016));
            m.begin_pull_exit(start);
            for i in 0..80 {
                let now = start + Duration::from_millis(i * 10);
                if i == 29 {
                    m.close();
                    motion.retarget_at(m.page, now);
                }
                let frame = motion.sample(&m, now);
                m.magnet(point, frame, 0.010);
                let s = frame.shape;
                let bottom = m.pulls[0].warp(s.w * 0.5, s.h, s).1;
                if i == 9 {
                    assert!(bottom > s.h + 4.);
                }
                if i == 34 {
                    assert!(s.h < open.shape.h && s.h > m.shape().h);
                    assert!(bottom > s.h + 1.);
                }
                assert!(!m.pulls[1].active() && !m.pulls[2].active());
            }
            assert!(m.pull_exit.is_none() && !m.pulls[0].active());
        }
    }
}

#[test]
fn reentry_and_disabled_magnets_cancel_the_exit() {
    use crate::model::Preferences;
    let mut m = Model::new(Preferences::default());
    m.page = Page::Inbox;
    let now = Instant::now();
    let frame = Frame::target(&m, now, 1.);
    let point = Some((frame.shape.left() - 100., 100.));
    m.begin_pull_exit(now);
    assert!(m.magnet(point, frame, 0.03));
    let peak = m.pulls[0].dx.abs();
    m.magnet(None, frame, 0.015);
    assert!(m.pulls[0].dx.abs() < peak && m.pull_exit.is_none());
    for _ in 0..20 {
        m.magnet(point, frame, 0.016);
    }
    assert!(!m.pulls[0].active());
    m.prefs.options.magnet = false;
    m.begin_pull_exit(now);
    assert!(!m.magnet(point, frame, 0.03));
    m.prefs.options.magnet = true;
    m.page = Page::Settings;
    m.begin_pull_exit(now);
    assert!(!m.tracks_magnet());
    m.page = Page::Player;
    m.fullscreen = true;
    m.begin_pull_exit(now);
    assert!(!m.tracks_magnet());
}
