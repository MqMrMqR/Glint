//! Horizontal placement at the top edge of the primary display.
use crate::{
    islands::{Side, gap},
    model::*,
    motion::Frame,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    // Fraction of the display in ten-thousandths. Works across DPI changes.
    pub anchor: u16,
    // Zero means automatic. Sign is the side and magnitude is extra space + 1.
    pub slots: [i16; 11],
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            anchor: 5000,
            slots: [0; 11],
        }
    }
}
impl Placement {
    pub fn load(&mut self, text: &str) {
        let mut it = text.split(',');
        let Some(anchor) = it.next().and_then(|v| v.parse::<u16>().ok()) else {
            return;
        };
        let mut slots = [0; 11];
        for dest in &mut slots {
            let Some(v) = it.next().and_then(|v| v.parse::<i16>().ok()) else {
                return;
            };
            *dest = v.clamp(-161, 161);
        }
        self.anchor = anchor.min(10000);
        self.slots = slots;
    }
    pub fn encode(self) -> String {
        format!(
            "placement={},{}\n",
            self.anchor,
            self.slots.map(|v| v.to_string()).join(",")
        )
    }
    pub fn arrange(self, sides: &mut [Side; 2], width: f32, wing: f32, zoom: f32) {
        let pref = |s: Side| {
            if s.width > 0. {
                self.slots.get(s.id).copied().unwrap_or(0)
            } else {
                0
            }
        };
        let a = pref(sides[0]);
        let b = pref(sides[1]);
        if (a > 0 && b <= 0) || (b < 0 && a >= 0) {
            sides.swap(0, 1);
        }
        let mut space = WIDTH / zoom - width - 108.;
        let mut requested = 0.;
        for side in sides.iter_mut().filter(|s| s.width > 0.) {
            space -= side.width + gap(wing);
            side.extra = f32::from((pref(*side).abs() - 1).max(0));
            requested += side.extra;
        }
        if requested > space && requested > 0. {
            for s in sides {
                s.extra *= space.max(0.) / requested;
            }
        }
    }
    pub fn anchor_px(self, screen: f32, scale: f32, f: Frame) -> f32 {
        let unit = scale * f.zoom;
        let reach = |slot: usize| {
            let s = f.sides[slot];
            if s.width <= 0. {
                0.
            } else {
                s.width + gap(f.shape.wing) + s.extra
            }
        };
        let left = (f.shape.w * 0.5 + reach(0) - f.shift + 20.) * unit;
        let right = (f.shape.w * 0.5 + reach(1) + f.shift + 40.) * unit;
        let target = screen * f32::from(self.anchor) / 10000.;
        if left + right > screen {
            screen * 0.5
        } else {
            target.clamp(left, screen - right)
        }
    }
}

// Snap precisely within the inner band, then ease out to unmodified movement.
fn align(raw: f32, target: f32, unit: f32) -> f32 {
    let d = raw - target;
    let t = ((d.abs() / unit - 9.) / 14.).clamp(0., 1.);
    target + d * t * t * (3. - 2. * t)
}

pub struct Drag {
    start: f32,
    anchor: f32,
    screen: f32,
    unit: f32,
    side: Option<usize>,
    side_center: f32,
    pub before: Placement,
    pub moved: bool,
}
impl Drag {
    pub fn begin(
        m: &Model,
        hit: Action,
        y: f32,
        x: f32,
        surface: &crate::window::Surface,
    ) -> Option<Self> {
        let shape = m.shape();
        if m.tools.shelf.hovering || m.page == Page::Settings || m.page == Page::Hud {
            return None;
        }
        let side = if m.page == Page::Compact {
            match hit {
                Action::Side(id) => Some(id),
                Action::Open => None,
                _ => return None,
            }
        } else if (0. ..13.).contains(&(y - shape.y)) {
            m.origin.and_then(|o| o.slot.map(|i| o.sides[i].id))
        } else {
            return None;
        };
        // Keep the point under the pointer fixed even when grabbing a wide
        // side by its outside edge. The switch threshold stays at the anchor.
        if side.is_some_and(|id| id >= crate::activity::FIRST) {
            return None;
        }
        let side_center = if let Some(id) = side {
            let compact = m.origin.map_or_else(|| m.sides(), |o| o.sides);
            let bounds = m.origin.map_or(shape, |o| o.shape);
            let i = compact.iter().position(|s| s.width > 0. && s.id == id)?;
            let mid = m.group_shift(compact, bounds.wing);
            let slot = compact[i];
            mid + (if i == 0 { -1. } else { 1. })
                * ((bounds.w + slot.width) * 0.5 + gap(bounds.wing) + slot.extra)
        } else {
            0.
        };
        Some(Self {
            side_center,
            start: x,
            anchor: surface.center_px(),
            screen: surface.screen,
            unit: surface.scale * m.zoom(),
            side,
            before: m.prefs.options.placement,
            moved: false,
        })
    }
    pub fn update(&mut self, m: &mut Model, x: f32) -> bool {
        let dx = x - self.start;
        if !self.moved && dx.abs() < 5. * self.unit {
            return false;
        }
        let first = !self.moved;
        self.moved = true;
        if self.side.is_none() {
            let centre = self.screen * 0.5;
            let raw = self.anchor + dx;
            let snapped = align(raw, centre, self.unit);
            m.prefs.options.placement.anchor =
                (snapped / self.screen * 10000.).round().clamp(0., 10000.) as u16;
            return first;
        }
        let id = self.side.unwrap();
        if first && m.page != Page::Compact {
            m.page = Page::Compact;
            m.origin = None;
        }
        let sides = m.sides();
        let Some(i) = sides.iter().position(|s| s.id == id && s.width > 0.) else {
            return first;
        };
        let shape = m.shape();
        let local = self.side_center + dx / self.unit;
        let target = if local < -10. {
            0
        } else if local > 10. {
            1
        } else {
            i
        };
        let sign = if target == 0 { -1. } else { 1. };
        let other = sides[1 - i];
        // Moving one side increases the total width symmetrically around the anchor.
        let far = if other.width > 0. {
            other.width + gap(shape.wing) + other.extra
        } else {
            0.
        };
        let (natural, factor) = if m.prefs.idle == Idle::Home {
            ((shape.w + sides[i].width) * 0.5 + gap(shape.wing), 1.)
        } else {
            ((shape.w + gap(shape.wing) + far) * 0.5, 2.)
        };
        let extra = (factor * (align(local * sign, natural, 1.) - natural))
            .round()
            .clamp(0., 160.);
        let slots = &mut m.prefs.options.placement.slots;
        if other.width > 0. && other.id < slots.len() {
            slots[other.id] = -(sign as i16) * (slots[other.id].abs().max(1));
        }
        slots[id] = sign as i16 * (1 + extra as i16);
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::*;
    #[test]
    fn gentle_snap_has_a_free_outer_range() {
        for unit in [0.75, 1., 1.4, 2.] {
            for sign in [-1., 1.] {
                assert_eq!(align(700. + sign * 8. * unit, 700., unit), 700.);
                let d = (align(700. + sign * 16. * unit, 700., unit) - 700.).abs();
                assert!(d > 0. && d < 16. * unit);
                assert_eq!(
                    align(700. + sign * 27. * unit, 700., unit),
                    700. + sign * 27. * unit
                );
            }
        }
    }
    #[test]
    fn anchors_snap_save_and_keep_controls_on_screen() {
        let mut m = Model::new(Preferences {
            hide: false,
            ..Default::default()
        });
        let mut drag = Drag {
            start: 800.,
            anchor: 800.,
            screen: 1600.,
            unit: 1.,
            side: None,
            side_center: 0.,
            before: Placement::default(),
            moved: false,
        };
        assert!(!drag.update(&mut m, 802.));
        assert!(drag.update(&mut m, 20.));
        let frame = Frame::target(&m, std::time::Instant::now(), 0.);
        assert!(m.prefs.options.placement.anchor_px(1600., 1., frame) > frame.shape.w / 2.);
        drag.update(&mut m, 808.);
        assert_eq!(m.prefs.options.placement.anchor, 5000);
        drag.update(&mut m, 1300.);
        assert_eq!(m.prefs.options.placement.anchor, 8125);
        m.media = Some(crate::fixtures::sample());
        m.prefs.options.layouts[LYRICS] = Mode::Full;
        m.flash = Some((COPY, std::time::Instant::now()));
        drag.side = Some(LYRICS);
        drag.update(&mut m, 1000.);
        let sides = m.sides();
        assert_eq!(sides[1].id, LYRICS);
        assert_eq!(sides[0].id, COPY);
        assert!(sides[1].extra > 10.);
        let s = m.shape();
        let x = s.left() + s.w + gap(s.wing) + sides[1].extra + 5.;
        assert_eq!(m.hit(x, s.y + 14.), Action::Side(LYRICS));
        let mut saved = Options::default();
        for line in m.prefs.options.save().lines() {
            saved.load(line);
        }
        assert_eq!(saved.placement, m.prefs.options.placement);
        m.prefs.size = MAX_SIZE;
        let f = Frame::target(&m, std::time::Instant::now(), 0.);
        let centre = saved.placement.anchor_px(1600., 1., f);
        assert!(
            centre
                + (f.shift
                    + f.shape.w / 2.
                    + f.sides[1].width
                    + gap(f.shape.wing)
                    + f.sides[1].extra)
                    * f.zoom
                < 1600.
        );
    }
}
