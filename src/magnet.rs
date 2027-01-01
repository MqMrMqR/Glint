//! A localized pull on the outline. Text, images and layout do not stretch.
use crate::model::{Model, Page};
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Pull {
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
}
impl Pull {
    fn target((x, y): (f32, f32), w: f32, h: f32, strength: f32) -> Self {
        let r = (h / 2.).min(w / 2.);
        let x0 = x.clamp(r, w - r);
        let y0 = y.clamp(r, h - r);
        let (vx, vy) = (x - x0, y - y0);
        let len = vx.hypot(vy);
        let dist = len - r;
        if !(0.3..59.).contains(&dist) {
            return Self::default();
        }
        let k = 1. - dist / 59.;
        let amount = ((dist * 0.78).min(18.) * k * k * (3. - 2. * k) * strength)
            .min(dist * 0.9)
            .min(21.);
        Self {
            x: x0 + vx * r / len,
            y: y0 + vy * r / len,
            dx: vx * amount / len,
            dy: vy * amount / len,
        }
    }
    pub fn active(self) -> bool {
        self.dx.abs() + self.dy.abs() > 0.025
    }
    pub fn warp(self, x: f32, y: f32, wing: f32) -> (f32, f32) {
        let d2 = (x - self.x).powi(2) + (y - self.y).powi(2);
        let t = (-d2 / 356.).exp() * (1. - wing * (1. - y / 12.).clamp(0., 1.));
        (x + t * self.dx, y + t * self.dy)
    }
    fn step(&mut self, to: Self, dt: f32) -> bool {
        let was = *self;
        if !self.active() {
            self.x = to.x;
            self.y = to.y;
        }
        let t = 1. - (-dt * 28.).exp();
        if to.active() {
            self.x += (to.x - self.x) * t;
            self.y += (to.y - self.y) * t;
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
    pub fn magnet(&mut self, point: Option<(f32, f32)>, dt: f32) -> bool {
        let mut goals = [Pull::default(); 3];
        if let Some((x, y)) = point
            && self.prefs.options.magnet
            && self.page == Page::Compact
            && !self.is_quiet()
        {
            let strength = self.prefs.options.pull_strength as f32 / 100.;
            let s = self.shape();
            let gap = crate::islands::gap(s.wing);
            let local = x - s.left();
            let top = y - s.y;
            goals[0] = Pull::target((local, top), s.w, s.h, strength);
            for (i, side) in self.sides().iter().enumerate() {
                if side.width >= 1. {
                    let x = if i == 0 {
                        local + gap + side.extra + side.width
                    } else {
                        local - gap - side.extra - s.w
                    };
                    goals[1 + i] = Pull::target((x, top), side.width, s.h, strength);
                }
            }
        }
        let mut changed = false;
        for (p, goal) in self.pulls.iter_mut().zip(goals) {
            changed |= p.step(goal, dt.min(0.04))
        }
        changed
    }
}
#[test]
fn local_pull_and_release() {
    let mut p = Pull::default();
    let t = Pull::target((218., 20.), 196., 40., 1.);
    p.step(t, 0.08);
    assert!(p.warp(196., 20., 0.).0 > 206.);
    assert_eq!(p.warp(0., 20., 0.), (0., 20.));
    assert_eq!(p.warp(196., 0., 1.), (196., 0.));
    assert!(!Pull::target((180., 10.), 196., 40., 1.).active());
    p.step(Pull::default(), 0.5);
    assert!(!p.active());
}
#[test]
fn gradient_stays_clear_of_pointer() {
    for distance in 1..59 {
        let low = Pull::target((196. + distance as f32, 20.), 196., 40., 0.1);
        let high = Pull::target((196. + distance as f32, 20.), 196., 40., 1.6);
        assert!(low.dx < high.dx && high.dx < distance as f32);
    }
}
