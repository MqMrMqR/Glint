use crate::{
    graphics::{Align::*, Canvas, Font::*, GRAY, WHITE},
    model::*,
    motion::Frame,
    options::*,
    panels,
};
use windows::core::Result;
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Side {
    pub id: usize,
    pub width: f32,
    pub extra: f32,
}
impl Side {
    fn new(id: usize, mode: Mode) -> Self {
        let width = if mode == Mode::Badge {
            40.
        } else {
            [
                160., 234., 186., 194., 139., 116., 116., 144., 112., 132., 138.,
            ][id]
        };
        Self {
            id,
            width,
            extra: 0.,
        }
    }
}
impl Model {
    pub fn live_base(&self) -> bool {
        self.has_activity() || (!self.prefs.hide && self.prefs.idle != Idle::Hide)
    }
    pub fn group_shift(&self, sides: [Side; 2], wing: f32) -> f32 {
        if self.prefs.idle == Idle::Home {
            0.
        } else {
            offset(sides, wing)
        }
    }
    pub fn event_only(&self) -> Option<f32> {
        if let Some((id, _)) = self.flash
            && (!self.live_base() || self.prefs.options.layouts[id] == Mode::Merge)
        {
            return Some(Side::new(id, Mode::Full).width);
        }
        if !self.live_base()
            && self.volume_flash.is_some()
            && self.prefs.options.layouts[SOUND].split()
        {
            return Some(141.);
        }
        None
    }
    pub fn sides(&self) -> [Side; 2] {
        let mut result = [Side::default(); 2];
        if self.page != Page::Compact || self.event_only().is_some() {
            // A banner, HUD, or expanded activity owns the main surface.
            // Keep its layout and controls independent of the local label.
            if self.page != Page::Settings
                && let Some(mut side) = self.local_side(0)
            {
                let shift = self.origin.map_or(0., |o| o.target_x(self.zoom()));
                let shape = self.shape();
                let room =
                    (WIDTH / self.zoom() - shape.w) * 0.5 + shift.abs() - gap(shape.wing) - 42.;
                side.width = side.width.min(room.max(0.));
                result[usize::from(shift <= 0.)] = side;
            }
            return result;
        }
        if !self.live_base() {
            return result;
        }
        let a = self.compact_activity();
        let home = self.prefs.idle == Idle::Home;
        let mut modes = self.prefs.options.layouts;
        // Home sends the primary activities to the sides without changing
        // saved split preferences. Hidden pages remain hidden.
        if home {
            for id in [
                MUSIC,
                CALL,
                crate::tools::BAT,
                crate::tools::FOCUS,
                crate::tools::FILES,
            ] {
                if !modes[id].split() {
                    modes[id] = Mode::Full;
                }
            }
            if (self.selection == Some(Page::Lyrics) || !self.prefs.options.visible[MUSIC])
                && !modes[LYRICS].split()
            {
                modes[LYRICS] = Mode::Full;
            }
        }
        let pins = [
            (
                LYRICS,
                a != Page::Lyrics && self.playing() && self.pages().contains(&Page::Lyrics),
            ),
            (
                MUSIC,
                a != Page::Player && self.playing() && self.prefs.options.visible[MUSIC],
            ),
            (
                CALL,
                a != Page::Discord
                    && self.voice.since.is_some()
                    && self.prefs.options.visible[CALL],
            ),
        ];
        let mut pinned = self
            .live_tools()
            .filter(|&id| crate::tools::TOOL_PAGES[id - 8] != a)
            .map(|id| (id, true))
            .chain(pins)
            .filter(|(id, yes)| *yes && modes[*id].split())
            .map(|(id, _)| Side::new(id, modes[id]));
        let events = [
            self.flash.map(|v| v.0),
            self.active.as_ref().map(|_| ALERT),
            self.volume_flash
                .filter(|_| a != Page::Volume)
                .map(|_| SOUND),
        ];
        let live = events
            .into_iter()
            .flatten()
            .filter(|&id| modes[id].split())
            .map(|id| Side::new(id, modes[id]));
        // Keep system events ahead of local labels. Reserve the first
        // activity for an empty center and bridge the rest in arrival order.
        let first = usize::from(self.local_center().is_some());
        let mut sides = live.chain((first..first + 2).filter_map(|i| self.local_side(i)));
        result[1] = sides.next().unwrap_or_default();
        result[0] = sides.next().or_else(|| pinned.next()).unwrap_or_default();
        if result[1].width == 0. {
            result[1] = pinned.next().unwrap_or_default();
        }
        let shape = self.shape();
        self.prefs
            .options
            .placement
            .arrange(&mut result, shape.w, shape.wing, self.zoom());
        if home {
            let limit = (WIDTH / self.zoom() - shape.w) * 0.5 - gap(shape.wing) - 42.;
            for side in &mut result {
                side.extra = side.extra.min((limit - side.width).max(0.));
            }
        }
        result
    }
    pub fn side_at(&self, x: f32, y: f32) -> Option<usize> {
        let s = self.shape();
        if y < s.y || y > s.y + s.h {
            return None;
        }
        let sides = self.sides();
        for (i, side) in sides.iter().enumerate() {
            if side.width <= 0. {
                continue;
            }
            let left = if i == 0 {
                s.left() - gap(s.wing) - side.extra - side.width
            } else {
                s.left() + s.w + gap(s.wing) + side.extra
            };
            if (left..left + side.width).contains(&x) {
                return Some(side.id);
            }
        }
        None
    }
}
pub fn gap(wing: f32) -> f32 {
    8. + 16. * wing
}
fn span(s: Side, wing: f32) -> f32 {
    s.width + (gap(wing) + s.extra) * (s.width / 36.).clamp(0., 1.)
}
pub fn offset(sides: [Side; 2], wing: f32) -> f32 {
    (span(sides[0], wing) - span(sides[1], wing)) * 0.5
}
// Keep the other islands at their actual positions, then tuck them behind
// the selected surface. The reverse uses the same geometry on mouse leave.
pub fn depart(c: &mut Canvas, m: &Model, f: Frame) -> Result<()> {
    let Some((o, k)) = f.launch else {
        return Ok(());
    };
    let t = (k * 1.55).min(1.);
    if t >= 1. {
        return Ok(());
    }
    let b = o.shape;
    let scale = 1. - t * 0.36;
    let mid = m.group_shift(o.sides, b.wing);
    for slot in [None, Some(0), Some(1)] {
        if slot == o.slot
            || slot.is_some_and(|i| {
                let id = o.sides[i].id;
                id >= crate::activity::FIRST
                    && (m.local.get(id - crate::activity::FIRST).is_none()
                        || f.sides.iter().any(|s| s.id == id && s.width > 0.)
                        || (id == crate::activity::FIRST && m.local_center().is_some()))
            })
        {
            continue;
        }
        let w = slot.map_or(b.w, |i| o.sides[i].width);
        if w <= 1. {
            continue;
        }
        let x = mid
            + slot.map_or(0., |i| {
                (if i == 0 { -1. } else { 1. }) * ((b.w + w) * 0.5 + gap(b.wing) + o.sides[i].extra)
            });
        c.position(
            WIDTH / 2. + (x - f.shift) * (1. - t) - w * scale / 2.,
            b.y + b.h * (1. - scale) * (1. - b.wing) * 0.5,
            scale,
        );
        c.opacity = (1. - t) * f.visibility;
        c.surface(
            Shape {
                w,
                wing: if w < 50. { 0. } else { b.wing },
                ..b
            },
            Default::default(),
        )?;
        if let Some(i) = slot {
            item(c, m, f, o.sides[i].id, w, b.h)?;
        } else if m.compact_activity() == Page::Player {
            if let Some(img) = m.media.as_ref().and_then(|p| p.track.art.as_ref()) {
                c.artwork(img, [10., (b.h - 24.) / 2., 24., 24.], 6.)?;
            }
            for (j, l) in m.levels.iter().enumerate() {
                let h = 2.5 + l * 14.;
                c.fill(
                    [w - 35. + 4. * j as f32, (b.h - h) / 2., 2.6, h],
                    1.3,
                    0xe5ac99,
                );
            }
        } else {
            panels::compact(c, m, f, b, "")?;
        }
    }
    Ok(())
}
pub fn draw(c: &mut Canvas, m: &Model, f: Frame) -> Result<()> {
    let shape = f.shape;
    let selected = m.sides();
    let compact_h = (40. - 3. * shape.wing).min(shape.h);
    for (i, side) in f.sides.iter().enumerate() {
        if side.width < 2. {
            continue;
        }
        let target = selected[i];
        let goal = if target.width > 0. {
            target.width
        } else {
            if side.id >= crate::activity::FIRST {
                continue;
            }
            Side::new(side.id, m.prefs.options.layouts[side.id]).width
        };
        let t = (side.width / goal).clamp(0., 1.);
        let reveal = (side.width / 40.).min(1.);
        let w = side.width.max(9.);
        let h = compact_h * (0.58 + 0.42 * reveal);
        let d = (gap(shape.wing) + side.extra) * t - 20. * (1. - t);
        let x = if i == 0 {
            shape.left() - d - w
        } else {
            shape.left() + shape.w + d
        };
        let y = shape.y + (compact_h - h) * (1. - shape.wing) / 2.;
        c.opacity = f.visibility * reveal;
        c.position(x, y, 1.);
        c.surface(
            Shape {
                w,
                h,
                y,
                wing: if goal < 50. { 0. } else { shape.wing * t },
            },
            m.pulls[i + 1],
        )?;
        if t > 0.3 {
            let k = (w / goal).min(1.);
            c.opacity *= ((t - 0.3) / 0.7).min(1.);
            c.position(x + (w - goal * k) / 2., y + (h - compact_h * k) / 2., k);
            c.clip([2., 1., goal - 4., compact_h - 2.]);
            item(c, m, f, side.id, goal, compact_h)?;
            c.unclip();
        }
    }
    Ok(())
}
/// In the same local coordinates as the animated island surface. The outer
/// indicator clears both the detached activity and the pointer deformation.
pub fn dot_origin(m: &Model, f: Frame) -> Option<(f32, f32)> {
    if !m.privacy.contains(&true) || (m.fullscreen && m.page != Page::Settings) {
        return None;
    }
    let shape = f.shape;
    let side = span(f.sides[1], shape.wing);
    let edge = (shape.w + side + m.pulls[2].dx.max(0.)).max(shape.w + m.pulls[0].dx.max(0.));
    let x = f.launch.map_or(edge, |(o, k)| {
        let end =
            o.shape.w / 2. + m.group_shift(o.sides, o.shape.wing) + span(o.sides[1], o.shape.wing);
        edge.max(shape.w / 2. + (end - f.shift) * (1. - k))
    }) + 13.;
    let y = (shape.y + shape.h.min(40.) * 0.5).max(if m.prefs.style == Style::Notch {
        18.5
    } else {
        25.
    });
    Some((shape.left() + x, y))
}
pub fn privacy(c: &mut Canvas, m: &Model, f: Frame) {
    let Some((x, y)) = dot_origin(m, f) else {
        return;
    };
    c.position(x, y, 1.);
    let level = f32::from(m.prefs.options.brightness) / 100.;
    c.opacity = level;
    let mut next = 0.;
    for (active, color) in m.privacy.into_iter().zip([0xffae20, 0x32d966]) {
        if active {
            // A hairline shadow keeps the color readable on light windows.
            c.circle(next, 0., 4.3, 0x101016, 0.24);
            c.circle(next, 0., 3.6, color, 1.);
            next += 12.;
        }
    }
    c.opacity = f.visibility;
}
pub fn item(c: &mut Canvas, m: &Model, f: Frame, id: usize, w: f32, h: f32) -> Result<()> {
    if id >= crate::activity::FIRST {
        if let Some(item) = m.local.get(id - crate::activity::FIRST) {
            item.draw(c, m, f, w, h)?;
        }
        return Ok(());
    }
    if id >= 8 {
        return crate::tools_ui::compact(c, m, f, id, w, h);
    }
    let badge = w < 55.;
    let (icon, tint) = match id {
        COPY => ("\u{e8c8}", 0x6fbdff),
        PASTE => ("\u{e77f}", 0x67e6b0),
        SHOT => ("\u{e722}", 0xb49cff),
        SOUND => (panels::speaker(m), WHITE),
        CALL => ("\u{e717}", 0x51df93),
        ALERT => ("\u{ea8f}", 0x8abfff),
        _ => (
            "\u{e8d6}",
            m.media.as_ref().map_or(WHITE, |p| p.track.color),
        ),
    };
    if id == LYRICS && !badge {
        return panels::lyric_lines(c, m, f, w, h, 0.);
    }
    let cx = if badge { w / 2. } else { 23. };
    if id == MUSIC
        && let Some(img) = m.media.as_ref().and_then(|p| p.track.art.as_ref())
    {
        c.artwork(img, [cx - 11., h / 2. - 11., 22., 22.], 5.)?;
    } else if id == ALERT
        && let Some(notice) = &m.active
    {
        crate::view::app_icon(c, m, notice, cx - 12., h / 2. - 12., 24.)?;
    } else if id == CALL
        && let Some(face) = panels::active_face(m).or_else(|| m.faces.first())
    {
        panels::portrait(c, face, cx, h * 0.5, 11.)?;
    } else {
        c.text(icon, [cx - 14., 0., 28., h], 16., Symbol, tint, Middle)?;
    }
    if badge {
        return Ok(());
    }
    if id == ALERT
        && let Some(n) = &m.active
    {
        let base = c.opacity;
        for (notice, dy, mix) in crate::view::notice_layers(m, n, f.now) {
            if mix < 0.002 {
                continue;
            }
            c.opacity = base * mix;
            c.text(
                &notice.title,
                [41., dy, w - 53., h],
                13.,
                Bold,
                WHITE,
                Start,
            )?;
        }
        c.opacity = base;
        return Ok(());
    }
    let text = match id {
        COPY => "Copied",
        PASTE => "Pasted",
        SHOT => "Image copied",
        SOUND => {
            let v = m.volume.unwrap_or_default();
            c.fill([42., h / 2. - 2., 42., 4.], 2., 0x424245);
            c.fill(
                [42., h / 2. - 2., 42. * f.volume, 4.],
                2.,
                if v.muted { GRAY } else { WHITE },
            );
            return c.text(
                &format!("{}%", v.level),
                [86., 0., 40., h],
                12.,
                Bold,
                WHITE,
                End,
            );
        }
        MUSIC => m.media.as_ref().map_or("Music", |p| p.track.title.as_str()),
        CALL => panels::active_face(m)
            .map(|f| &f.person.name)
            .or(m.voice.speakers.first())
            .or(m.voice.room.as_ref())
            .map_or("Discord", String::as_str),
        ALERT => m
            .active
            .as_ref()
            .map_or("Notification", |n| n.title.as_str()),
        _ => "",
    };
    let left = if id == CALL { 46. } else { 41. };
    c.text(text, [left, 0., w - left - 12., h], 13., Bold, WHITE, Start)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    #[test]
    fn maintain_pin_as_badge_arrives() {
        let mut m = Model::new(Preferences::default());
        m.media = Some(crate::fixtures::sample());
        m.prefs.options.layouts[LYRICS] = Mode::Full;
        let before = m.sides();
        assert_eq!(before[0].id, LYRICS);
        m.flash = Some((COPY, Instant::now()));
        assert_eq!(m.sides()[0], before[0]);
        assert_eq!(m.sides()[1].id, COPY);
        for style in [Style::Island, Style::Notch] {
            m.prefs.style = style;
            for size in [75, 100, 140] {
                m.prefs.size = size;
                let shape = m.shape();
                let shift = offset(m.sides(), shape.wing);
                let local = shape.left() - gap(shape.wing) - 20.;
                let (x, y) = m.point(
                    WIDTH / 2. + (local + shift - WIDTH / 2.) * m.zoom(),
                    (shape.y + 14.) * m.zoom(),
                );
                assert_eq!(m.hit(x, y), Action::Side(LYRICS));
            }
        }
        m.fullscreen = true;
        assert!(m.is_quiet());
        m.fullscreen = false;
        m.prefs.options.layouts[COPY] = Mode::Merge;
        assert!(m.event_only().is_some());
        m.flash = None;
        m.prefs.options.layouts[ALERT] = Mode::Full;
        m.receive(Notice::example("09:41".into()));
        assert_eq!(m.page, Page::Compact);
        assert_eq!(m.sides()[1].id, ALERT);
        m.advance(LIFETIME, false);
        assert_eq!(m.sides(), before);
    }
}
#[test]
fn dots_clear_secondary_pills_at_maximum_zoom() {
    let mut m = Model::new(Preferences {
        size: MAX_SIZE,
        ..Default::default()
    });
    m.media = Some(crate::fixtures::sample());
    m.privacy = [true, true];
    m.prefs.options.layouts[LYRICS] = Mode::Full;
    m.prefs.options.layouts[ALERT] = Mode::Full;
    m.receive(Notice::example("09:41".into()));
    m.pulls[2].dx = 21.;
    for style in [Style::Island, Style::Notch] {
        m.prefs.style = style;
        for mode in [Mode::Badge, Mode::Full] {
            m.prefs.options.layouts[ALERT] = mode;
            let f = Frame::target(&m, std::time::Instant::now(), 0.);
            assert!(f.sides[1].width > 0.);
            let (x, _) = dot_origin(&m, f).unwrap();
            let s = f.shape;
            let end = s.left() + s.w + gap(s.wing) + f.sides[1].width + 21.;
            assert!(x - 5. > end);
            let screen = (x + offset(f.sides, s.wing) + 17. - WIDTH / 2.) * f.zoom + WIDTH / 2.;
            assert!(screen < WIDTH);
        }
    }
    m.fullscreen = true;
    assert!(dot_origin(&m, Frame::target(&m, std::time::Instant::now(), 0.)).is_none());
}
