//! Layout, hit testing and drawing share the same channel geometry.
use crate::{
    audio::{Device, Mixer, Volume},
    graphics::{Align::*, Canvas, Font::*, GRAY, WHITE},
    model::*,
    motion::Frame,
};
use windows::core::Result;

const ROW: f32 = 56.;
const FIRST: f32 = 42.;
const LIMIT: usize = 3;

impl Mixer {
    pub fn channels(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|d| d.selected)
    }
    pub fn rows(&self) -> usize {
        self.channels().count().clamp(1, LIMIT)
    }
    pub fn compact_width(&self) -> f32 {
        match self.rows() {
            1 => 158.,
            2 => 222.,
            _ => 300.,
        }
    }
    pub fn dimensions(&self) -> (f32, f32) {
        let extra = (self.rows() - 1) as f32;
        (308. + 34. * extra, 120. + extra * ROW)
    }
    pub fn start(&self) -> usize {
        self.channels()
            .position(|d| d.id == self.active)
            .unwrap_or_default()
            / LIMIT
            * LIMIT
    }
    pub fn channel(&self, row: usize) -> Option<&Device> {
        self.channels().nth(self.start() + row)
    }
}

pub fn glyph(input: bool, v: Volume) -> &'static str {
    match (input, v.muted, v.level) {
        (true, true, _) => "\u{ec54}",
        (true, _, _) => "\u{e720}",
        (_, true, _) => "\u{e74f}",
        (_, _, 0) => "\u{e992}",
        (_, _, 1..=33) => "\u{e993}",
        (_, _, 34..=66) => "\u{e994}",
        _ => "\u{e995}",
    }
}
pub fn slider(width: f32) -> (f32, f32) {
    (62., width - 86.)
}
pub fn hit(m: &Model, x: f32, y: f32) -> Action {
    let mixer = &m.devices;
    let w = mixer.dimensions().0;
    if !(0. ..=w).contains(&x) {
        return Action::None;
    }
    if y < FIRST {
        if x >= w - 49. {
            return Action::Close;
        }
        if mixer.channels().count() > LIMIT {
            if (w - 180. ..w - 145.).contains(&x) {
                return Action::Cycle(-1);
            }
            if (w - 119. ..w - 86.).contains(&x) {
                return Action::Cycle(1);
            }
        }
        return Action::Tab(4);
    }
    let row = ((y - FIRST) / ROW) as usize;
    if row >= mixer.rows() {
        return Action::None;
    }
    if mixer.channel(row).is_none() {
        return Action::Tab(4);
    }
    if x < 57. {
        Action::ChannelMute(row)
    } else if y - FIRST - row as f32 * ROW < 23. {
        Action::Channel(row)
    } else {
        Action::ChannelLevel(row)
    }
}

pub fn compact(c: &mut Canvas, m: &Model, f: Frame, w: f32, h: f32) -> Result<()> {
    let mixer = &m.devices;
    if mixer.channels().next().is_none() {
        return c.text(
            "Choose devices",
            [10., 0., w - 20., h],
            13.,
            Bold,
            GRAY,
            Middle,
        );
    }
    let count = mixer.channels().skip(mixer.start()).take(LIMIT).count();
    let span = (w - 16.) / count as f32;
    for (row, d) in mixer.channels().skip(mixer.start()).take(LIMIT).enumerate() {
        let x = 8. + row as f32 * span;
        let tint = if d.volume.muted {
            GRAY
        } else if d.input {
            0xffb658
        } else {
            0x83c4ff
        };
        let v = if d.id == mixer.active {
            f.volume
        } else {
            f32::from(d.volume.level) / 100.
        };
        let width = span - 63.;
        c.text(
            glyph(d.input, d.volume),
            [x, 0., 23., h],
            14.,
            Symbol,
            tint,
            Middle,
        )?;
        c.fill([x + 26., h * 0.5 - 2.5, width, 5.], 2.5, 0x37373a);
        if v > 0.001 {
            c.fill(
                [x + 26., h * 0.5 - 2.5, width * v, 5.],
                2.5_f32.min(width * v * 0.5),
                tint,
            );
        }
        let value = format!("{}%", d.volume.level);
        c.text(
            &value,
            [x + span - 37., 0., 34., h],
            11.,
            Bold,
            if d.volume.muted { GRAY } else { WHITE },
            End,
        )?;
    }
    Ok(())
}

pub fn draw(c: &mut Canvas, m: &Model, f: Frame, hot: Action) -> Result<()> {
    let mixer = &m.devices;
    let w = mixer.dimensions().0;
    let total = mixer.channels().count();
    c.text("Sound", [23., 8., 133., 34.], 17., Bold, WHITE, Start)?;
    if total > LIMIT {
        for (x, sign, icon) in [(w - 163., -1, "\u{e76b}"), (w - 102., 1, "\u{e76c}")] {
            if hot == Action::Cycle(sign) {
                c.circle(x, 25., 13., WHITE, 0.12);
            }
            c.text(icon, [x - 13., 11., 26., 28.], 12., Symbol, WHITE, Middle)?;
        }
        c.text(
            &format!("{}/{}", mixer.start() / LIMIT + 1, total.div_ceil(LIMIT)),
            [w - 150., 11., 35., 28.],
            11.,
            Bold,
            GRAY,
            Middle,
        )?;
    }
    let over = hot == Action::Tab(4);
    c.circle(w - 63., 25., 13., WHITE, if over { 0.22 } else { 0.10 });
    c.text(
        "\u{e713}",
        [w - 76., 12., 26., 26.],
        14.,
        Symbol,
        if over { WHITE } else { GRAY },
        Middle,
    )?;
    if total == 0 {
        c.fill([18., 48., w - 36., 40.], 17., 0x19191e);
        c.text(
            "Choose audio devices",
            [18., 48., w - 36., 40.],
            14.,
            Bold,
            0x80bdff,
            Middle,
        )?;
        return Ok(());
    }
    for (row, d) in mixer.channels().skip(mixer.start()).take(LIMIT).enumerate() {
        let y = FIRST + row as f32 * ROW;
        let active = d.id == mixer.active;
        let v = d.volume;
        let tint = if d.input { 0xffb658 } else { 0x83c4ff };
        let ink = if v.muted { GRAY } else { tint };
        let over = hot == Action::ChannelMute(row);
        let slide = hot == Action::ChannelLevel(row);
        let (left, width) = slider(w);
        c.circle(35., y + 23., 17., ink, if over { 0.32 } else { 0.14 });
        c.text(
            glyph(d.input, v),
            [18., y + 6., 34., 34.],
            16.,
            Symbol,
            ink,
            Middle,
        )?;
        let label = if v.muted {
            "Muted".into()
        } else {
            format!("{}%", v.level)
        };
        let key = if active && total > 1 {
            c.circle(left + 3., y + 12., 2.75, tint, 1.);
            12.
        } else {
            0.
        };
        c.text(
            &d.name,
            [left + key, y, width - 50. - key, 23.],
            13.,
            Bold,
            if hot == Action::Channel(row) {
                tint
            } else {
                WHITE
            },
            Start,
        )?;
        c.text(
            &label,
            [w - 72., y, 49., 23.],
            12.5,
            Medium,
            if v.muted { GRAY } else { ink },
            End,
        )?;
        let h = if slide { 12. } else { 8. };
        let center = y + 33.;
        let fraction = if active {
            f.volume
        } else {
            f32::from(v.level) / 100.
        };
        let filled = width * fraction.clamp(0., 1.);
        c.fill([left, center - h / 2., width, h], h / 2., 0x303035);
        if filled > 0. {
            c.fill(
                [left, center - h / 2., filled, h],
                h.min(filled) / 2.,
                if v.muted {
                    0x717179
                } else if slide {
                    WHITE
                } else {
                    ink
                },
            );
        }
        if slide {
            c.circle(left + filled, center, 6.5, WHITE, 1.);
        }
    }
    Ok(())
}

#[test]
fn channels_resize_and_route_hits_independently() {
    let mut m = Model::new(Preferences::default());
    m.page = Page::Volume;
    let mut prev = 0.;
    for i in 0..7 {
        m.devices.devices.push(Device {
            id: i.to_string(),
            selected: true,
            input: i % 2 > 0,
            ..Default::default()
        });
        m.devices.active = i.to_string();
        let s = m.shape();
        if i < 3 {
            assert!(s.h > prev);
        } else {
            assert_eq!(s.h, prev);
        }
        prev = s.h;
        assert!((s.h + 80. + 9.) * 1.4 < HEIGHT);
        let row = i % 3;
        let y = s.y + FIRST + row as f32 * ROW;
        assert_eq!(m.hit(s.left() + 36., y + 20.), Action::ChannelMute(row));
        assert_eq!(m.hit(s.left() + 120., y + 33.), Action::ChannelLevel(row));
        assert_eq!(m.devices.channel(row).unwrap().id, i.to_string());
        assert_eq!(m.hit(s.left() + s.w - 28., s.y + 25.), Action::Close);
        let (left, w) = slider(s.w);
        assert_eq!(m.volume_at(s.left() + left + w / 2.), 50);
    }
}
