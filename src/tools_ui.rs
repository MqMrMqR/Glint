use crate::{
    graphics::{Align::*, Canvas, Font::*, GRAY, WHITE},
    model::*,
    motion::Frame,
    tools::*,
};
use windows::core::Result;
const MINT: u32 = 0x50e499;
const GOLD: u32 = 0xffab3e;
const SKY: u32 = 0x66b5ff;
const TINT: [u32; 3] = [MINT, GOLD, SKY];
fn button(c: &mut Canvas, b: [f32; 4], text: &str, color: u32, over: bool) -> Result<()> {
    c.fill(b, b[3] / 2., if over { 0x34343c } else { 0x202024 });
    c.text(text, b, 13., Bold, color, Middle)
}
fn power_color(p: Power, cfg: Config) -> u32 {
    if p.charging {
        MINT
    } else if p.percent.is_some_and(|n| n <= cfg.low) {
        0xff504c
    } else if p.saver {
        GOLD
    } else {
        MINT
    }
}
fn battery(c: &mut Canvas, x: f32, y: f32, w: f32, p: Power, tint: u32) -> Result<()> {
    let unit = w / 40.;
    let h = 20. * unit;
    let t = y - h / 2.;
    c.border([x, t, w - 4. * unit, h], 5. * unit, WHITE, 0.56, 1.5 * unit);
    c.fill(
        [x + w - 2. * unit, y - 3. * unit, 2. * unit, 6. * unit],
        unit,
        0xa0a0a6,
    );
    if let Some(level) = p.percent {
        let charge = (w - 9. * unit) * level as f32 / 100.;
        if charge > 0. {
            c.fill(
                [
                    x + 2.5 * unit,
                    t + 2.5 * unit,
                    charge.max(2. * unit),
                    15. * unit,
                ],
                3. * unit,
                tint,
            );
        }
    }
    if p.charging || p.percent.is_none() {
        let s = if p.charging { "\u{e945}" } else { "\u{e83e}" };
        c.text(
            s,
            [x, t - 2. * unit, w - 4. * unit, h + 4. * unit],
            13. * unit,
            Symbol,
            if p.percent.unwrap_or(0) > 65 {
                0x103a23
            } else {
                WHITE
            },
            Middle,
        )?;
    }
    Ok(())
}
fn ring(c: &Canvas, x: f32, y: f32, r: f32, k: f32, tint: u32) {
    let weight = (r * 0.115).max(2.);
    c.circle(x, y, r, 0x303034, 1.);
    c.circle(x, y, r - weight, 0, 1.);
    let steps = (r * 4.5) as usize;
    for i in 0..(steps as f32 * k.clamp(0., 1.)).round() as usize {
        let a = std::f32::consts::TAU * i as f32 / steps as f32;
        c.circle(
            x + a.sin() * (r - weight / 2.),
            y - a.cos() * (r - weight / 2.),
            weight / 2. + 0.2,
            tint,
            1.,
        );
    }
}
fn progress(m: &Model, f: Frame) -> f32 {
    let timer = &m.tools.timer;
    if timer.total == 0 {
        1.
    } else {
        timer.left(m.prefs.options.tools, f.now).as_secs_f32() / timer.total as f32
    }
}
pub fn compact(c: &mut Canvas, m: &Model, f: Frame, id: usize, w: f32, h: f32) -> Result<()> {
    let cfg = m.prefs.options.tools;
    let small = w < 55.;
    let t = &m.tools.timer;
    let cy = h / 2.;
    let cx = if small { w / 2. } else { 22. };
    let (label, tint, start) = match id {
        BAT => {
            let p = m.tools.power;
            let tint = power_color(p, cfg);
            battery(c, cx - 12., cy, 25., p, tint)?;
            (p.level(), tint, 42.)
        }
        FOCUS => {
            let tint = if t.rest { MINT } else { GOLD };
            ring(c, cx, cy, 10., progress(m, f), tint);
            if t.paused.is_some() {
                for dx in [-2., 2.] {
                    c.fill([cx + dx - 0.8, cy - 3., 1.6, 6.], 0.7, tint);
                }
            }
            let mut s = clock(t.seconds(cfg, f.now));
            if t.finished {
                s = "Done".into()
            } else if w > 150. {
                s = format!("{}  {s}", t.label())
            }
            (s, tint, 38.)
        }
        _ => {
            crate::shelf_view::stack(c, &m.tools.shelf, cx, cy)?;
            let n = m.tools.shelf.files.len();
            (
                match n {
                    0 => "Drop files".into(),
                    1 => "1 item".into(),
                    _ => format!("{n} items"),
                },
                SKY,
                41.,
            )
        }
    };
    if !small {
        c.text(
            &label,
            [start, 0., w - start - 13., h],
            14.,
            Bold,
            tint,
            End,
        )?;
    }
    Ok(())
}
pub fn settings_hit(x: f32, y: f32) -> Action {
    if (60. ..103.).contains(&y) {
        return Action::Tool(Op::Section(((x - 17.) / 115.).clamp(0., 2.) as usize));
    }
    if (115. ..325.).contains(&y) {
        return Action::Tool(Op::Setting(
            ((y - 115.) / 42.) as usize,
            if (188. ..237.).contains(&x) { -1 } else { 1 },
        ));
    }
    if (363. ..407.).contains(&y) {
        return Action::Tool(Op::Open(3));
    }
    Action::None
}
pub fn settings(c: &mut Canvas, m: &Model, hot: Action) -> Result<()> {
    let i = m.tools.section;
    let tint = TINT[i];
    let cfg = m.prefs.options.tools;
    c.fill([17., 60., 346., 40.], 20., 0x18181d);
    for (j, label) in LABELS.iter().enumerate() {
        let b = [20. + 114. * j as f32, 63., 112., 34.];
        if i == j {
            c.fill(b, 17., 0x35353a);
        }
        c.text(
            label,
            b,
            13.,
            Bold,
            if i == j { tint } else { GRAY },
            Middle,
        )?;
    }
    let flag = |v| if v { "On".to_string() } else { "Off".into() };
    let mut rows = vec![(
        "Side island",
        m.prefs.options.layouts[BAT + i].title().to_string(),
    )];
    let (hint, open) = match i {
        0 => {
            rows.extend([
                (
                    "Battery Island",
                    ["Off", "Events", "Pinned"][cfg.power as usize].into(),
                ),
                ("Low battery", format!("{}%", cfg.low)),
                ("Power alerts", flag(cfg.alerts)),
            ]);
            (
                "Events show when charging or power changes.",
                "View battery",
            )
        }
        1 => {
            rows.extend([
                ("Focus length", format!("{} min", cfg.work)),
                ("Break length", format!("{} min", cfg.rest)),
                ("Auto start next", flag(cfg.automatic)),
                ("Completion sound", flag(cfg.sound)),
            ]);
            ("New lengths apply to the next session.", "Open Focus Timer")
        }
        _ => {
            rows.extend([
                (
                    "Shelf capacity",
                    if cfg.limit == 0 {
                        "Off".into()
                    } else {
                        format!("{} items", cfg.limit)
                    },
                ),
                ("Clear after drag", flag(cfg.release)),
            ]);
            (
                "Closing Glint clears the shelf. Files stay in place.",
                "Open Drop Shelf",
            )
        }
    };
    c.fill([17., 115., 346., 42. * rows.len() as f32], 17., 0x19191d);
    for (j, (label, value)) in rows.iter().enumerate() {
        let y = 115. + 42. * j as f32;
        if j > 0 {
            c.fill([32., y, 314., 0.6], 0., 0x333336);
        }
        c.text(label, [32., y, 167., 42.], 13.5, Medium, WHITE, Start)?;
        if matches!(value.as_str(), "On" | "Off")
            && j > 0
            && ((i == 0 && j == 3) || (i == 1 && j >= 3) || (i == 2 && j == 2))
        {
            let on = value == "On";
            c.fill(
                [304., y + 9., 44., 24.],
                12.,
                if on { 0x30d158 } else { 0x3b3b41 },
            );
            c.circle(if on { 336. } else { 316. }, y + 21., 9.5, WHITE, 1.);
            continue;
        }
        for (x, n, s) in [(214., -1, "−"), (338., 1, "+")] {
            c.circle(
                x,
                y + 21.,
                12.,
                WHITE,
                if hot == Action::Tool(Op::Setting(j, n)) {
                    0.22
                } else {
                    0.09
                },
            );
            c.text(s, [x - 13., y, 26., 40.], 17., Medium, WHITE, Middle)?;
        }
        c.text(value, [229., y, 94., 42.], 13., Bold, tint, Middle)?;
    }
    c.text(hint, [12., 329., 356., 28.], 12., Medium, GRAY, Middle)?;
    button(
        c,
        [28., 363., 324., 42.],
        open,
        tint,
        hot == Action::Tool(Op::Open(3)),
    )
}
pub fn hit(m: &Model, x: f32, y: f32) -> Action {
    if y < 46. && x >= 323. {
        return Action::Close;
    }
    if y < 46. && x >= 276. {
        return Action::Tab(6);
    }
    match m.page {
        Page::Battery if y >= 126. => Action::Tab(6),
        Page::Focus if (118. ..163.).contains(&y) => Action::Tool(Op::Timer(match x as i32 {
            0..=85 => 1,
            86..=207 => 0,
            208..=270 => 3,
            _ => 2,
        })),
        Page::Shelf => crate::shelf_view::hit(&m.tools.shelf, x, y),
        _ => Action::None,
    }
}
pub fn page(c: &mut Canvas, m: &Model, f: Frame, page: Page, hot: Action) -> Result<()> {
    let cfg = m.prefs.options.tools;
    let (title, tint) = match page {
        Page::Battery => ("Battery Island", power_color(m.tools.power, cfg)),
        Page::Focus => ("Focus Timer", if m.tools.timer.rest { MINT } else { GOLD }),
        _ => ("Drop Shelf", SKY),
    };
    c.text(title, [24., 12., 189., 33.], 18., Bold, WHITE, Start)?;
    c.text(
        "\u{e713}",
        [280., 12., 37., 33.],
        16.,
        Symbol,
        if hot == Action::Tab(6) { WHITE } else { GRAY },
        Middle,
    )?;
    match page {
        Page::Battery => {
            let p = m.tools.power;
            battery(c, 27., 87., 101., p, tint)?;
            c.text(
                &format!("{}  {}", p.level(), p.label(cfg.low)),
                [143., 50., 214., 35.],
                18.,
                Bold,
                tint,
                Start,
            )?;
            let sub = if cfg.power == 0 {
                "Battery Island is off".into()
            } else if let Some(time) = p.remaining {
                format!("{}h {}m remaining", time / 3600, (time / 60) % 60)
            } else if p.percent.is_none() {
                "No battery detected".into()
            } else if p.saver {
                "Energy saver is on".into()
            } else {
                format!("Low battery at {}%", cfg.low)
            };
            c.text(&sub, [143., 83., 209., 27.], 13., Medium, GRAY, Start)?;
            button(
                c,
                [24., 127., 328., 34.],
                "Battery settings",
                tint,
                hot == Action::Tab(6),
            )?;
        }
        Page::Focus => {
            let t = &m.tools.timer;
            ring(c, 56., 81., 31., progress(m, f), tint);
            c.text(
                &clock(t.seconds(cfg, f.now)),
                [100., 41., 149., 47.],
                33.,
                Bold,
                tint,
                Start,
            )?;
            c.text(
                &format!("{}   ·   {} completed", t.label(), t.rounds),
                [101., 86., 258., 25.],
                13.,
                Medium,
                GRAY,
                Start,
            )?;
            let start = if t.running.is_some() {
                "Pause"
            } else if t.paused.is_some() {
                "Resume"
            } else if t.rest {
                "Start break"
            } else {
                "Start focus"
            };
            for (x, w, label, n, color) in [
                (19., 63., "Reset", 1, WHITE),
                (88., 116., start, 0, tint),
                (210., 55., "+5", 3, WHITE),
                (271., 87., if t.rest { "Focus" } else { "Break" }, 2, WHITE),
            ] {
                button(
                    c,
                    [x, 123., w, 38.],
                    label,
                    color,
                    hot == Action::Tool(Op::Timer(n)),
                )?;
            }
        }
        _ => {
            let s = &m.tools.shelf;
            if s.hovering || s.files.is_empty() || cfg.limit == 0 {
                let (top, bottom) = if s.hovering {
                    (0x173f63, 0x0d2039)
                } else {
                    (0x1c2028, 0x121316)
                };
                c.tile([22., 51., 332., 108.], 19., top, bottom)?;
                c.border(
                    [22., 51., 332., 108.],
                    19.,
                    SKY,
                    if s.hovering { 0.8 } else { 0.18 },
                    1.,
                );
                c.circle(188., 75., 16., SKY, if s.hovering { 0.24 } else { 0.12 });
                c.text(
                    if s.hovering { "\u{e896}" } else { "\u{e8da}" },
                    [0., 58., 376., 34.],
                    18.,
                    Symbol,
                    SKY,
                    Middle,
                )?;
                c.text(
                    if cfg.limit == 0 {
                        "Drop Shelf is off"
                    } else if s.hovering {
                        "Release to add files"
                    } else {
                        "Drop files here"
                    },
                    [0., 92., 376., 27.],
                    16.,
                    Bold,
                    WHITE,
                    Middle,
                )?;
                c.text(
                    if !s.message.is_empty() {
                        s.message
                    } else if cfg.limit == 0 {
                        "Choose a capacity in Tools."
                    } else {
                        "Drag them out to another app later."
                    },
                    [15., 121., 346., 21.],
                    12.5,
                    Medium,
                    GRAY,
                    Middle,
                )?;
            } else {
                crate::shelf_view::draw(c, s, hot)?;
            }
        }
    }
    Ok(())
}
