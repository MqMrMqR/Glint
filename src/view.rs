use crate::{
    graphics::{Align::*, BLUE, Canvas, Font::*, GRAY, WHITE},
    media::{Command, Playback},
    model::*,
    motion::Frame,
    panels,
};
use windows::core::Result;

fn blend(a: u32, b: u32, t: f32) -> u32 {
    let channel = |bits: u32| {
        let x = ((a >> bits) & 255) as f32;
        let y = ((b >> bits) & 255) as f32;
        ((x + (y - x) * t).round() as u32) << bits
    };
    channel(16) | channel(8) | channel(0)
}

fn track_progress(m: &Model, f: Frame) -> f32 {
    m.change.as_ref().map_or(1., |sw| {
        (f.now.saturating_duration_since(sw.started).as_secs_f32() / 0.39).clamp(0., 1.)
    })
}

fn album_color(m: &Model, p: &Playback, incoming: f32) -> u32 {
    m.change.as_ref().map_or(p.track.color, |sw| {
        blend(sw.old.color, p.track.color, incoming)
    })
}

pub fn render(
    c: &mut Canvas,
    m: &Model,
    f: Frame,
    hot: Action,
    time: &str,
    pixels: &mut [u8],
) -> Result<()> {
    c.shift = f.shift;
    c.begin(f.zoom);
    let shape = f.shape;
    crate::islands::privacy(c, m, f);
    if f.visibility < 0.002 {
        return c.finish(pixels);
    }
    if f.launch.is_some() {
        crate::islands::depart(c, m, f)?;
    }
    crate::islands::draw(c, m, f)?;
    c.position(shape.left(), shape.y, 1.);
    c.opacity = f.visibility;
    let wash = if let Some(p) = m.media.as_ref()
        && (m.page == Page::Player
            || f.previous == Some(Page::Player)
            || (m.page == Page::Compact && m.compact_activity() == Page::Player))
    {
        let progress = track_progress(m, f);
        let color = album_color(m, p, smooth((progress - 0.09) / 0.52));
        let open = smooth((shape.h - 40.) / (ACTIVITY_HEIGHT - 40.));
        let strength = if f.previous == Some(Page::Player) {
            1. - f.content
        } else if m.page == Page::Player {
            f.content
        } else {
            open
        };
        blend(0, color, 0.19 * strength * open)
    } else {
        0
    };
    c.tinted_surface(shape, m.pulls[0], wash)?;
    if let Some((o, k)) = f.launch
        && k < 0.45
        && let Some(i) = o.slot
    {
        let side = o.sides[i];
        c.opacity = f.visibility * (1. - k / 0.45);
        c.position((WIDTH - side.width) * 0.5, shape.y, 1.);
        crate::islands::item(c, m, f, side.id, side.width, o.shape.h)?;
        c.opacity = f.visibility;
    }
    if m.page == Page::Compact && m.event_only().is_some() {
        crate::islands::item(
            c,
            m,
            f,
            m.flash.map_or(crate::options::SOUND, |v| v.0),
            shape.w,
            shape.h,
        )?;
        return c.finish(pixels);
    }
    if m.compact_activity() == Page::Lyrics
        && matches!(
            (f.previous, m.page),
            (Some(Page::Compact), Page::Lyrics) | (Some(Page::Lyrics), Page::Compact)
        )
    {
        let h = m.base_shape(Page::Compact).h;
        let open = ((shape.h - h) / (ACTIVITY_HEIGHT - h)).clamp(0., 1.);
        panels::lyric_lines(c, m, f, shape.w, shape.h.min(ACTIVITY_HEIGHT), open)?;
        if open > 0.95 && m.page == Page::Lyrics {
            c.opacity = f.visibility * ((open - 0.95) / 0.05).min(1.);
            close(c, shape.w - 30., 29., hot == Action::Close);
            panels::dots(c, m, f);
        }
        return c.finish(pixels);
    }
    let moving = f.previous.is_some_and(|p| p.inline() || p == Page::Inbox)
        && (m.page.inline() || m.page == Page::Inbox)
        && m.direction != 0.;
    let fade = f.content;
    if moving {
        c.clip([6., 3., shape.w - 12., shape.h - 7.]);
    }
    let slide = if moving { m.direction * PLAYER } else { 0. };
    if let Some(old) = f.previous
        && old != m.page
        && fade < 0.999
    {
        let mut prev = f;
        prev.content = if moving {
            1. - smooth(fade)
        } else {
            1. - smooth(fade / 0.58)
        };
        draw_page(c, m, old, prev, Action::None, time, -slide * fade)?;
    }
    let mut next = f;
    if f.previous.is_some() && !moving {
        next.content = smooth((fade - 0.23) / 0.77);
    }
    draw_page(c, m, m.page, next, hot, time, slide * (1. - fade))?;
    if moving {
        c.unclip();
    }
    if m.page.inline() || m.page == Page::Inbox {
        c.position(shape.left(), shape.y, 1.);
        c.opacity = f.visibility
            * ((shape.h / m.base_shape(m.page).h - 0.95) / 0.05).clamp(0., 1.)
            * if moving { 1. } else { fade };
        panels::dots(c, m, f);
        if hot == Action::Grip {
            c.fill([shape.w / 2. - 16., 5., 32., 3.], 1.5, 0x6a6a70);
        }
    }
    c.finish(pixels)
}

fn draw_page(
    c: &mut Canvas,
    m: &Model,
    page: Page,
    mut f: Frame,
    hot: Action,
    time: &str,
    shift: f32,
) -> Result<()> {
    let target = m.base_shape(page);
    let shape = f.shape;
    let alpha = f.content * f.visibility;
    if alpha < 0.005 {
        return Ok(());
    }
    let scale = (shape.w / target.w).min(shape.h / target.h).min(1.);
    let x = (WIDTH - target.w * scale) / 2. + shift;
    let y = shape.y
        + if page.inline() {
            0.
        } else {
            (shape.h - target.h * scale) * 0.5
        };
    c.position(x, y, scale);
    c.opacity = alpha * scale;
    match page {
        Page::Compact if f.launch.is_some() => {}
        Page::Compact if m.compact_activity() != Page::Player => {
            panels::compact(c, m, f, target, time)?;
        }
        Page::Player | Page::Compact if m.media.is_some() => {
            if page == Page::Player && shape.h > target.h {
                f.shape.h = target.h;
            }
            if page == Page::Compact
                && f.previous.is_some()
                && m.page != Page::Player
                && m.page != Page::Compact
            {
                f.shape.h = shape.h.min(38.);
            }
            c.position(f.shape.left() + shift, f.shape.y, 1.);
            c.opacity = alpha;
            player(c, m.media.as_ref().unwrap(), m, f, hot, shift)?;
        }
        Page::Player => {
            c.text(
                "\u{e8d6}",
                [0., 35., PLAYER, 40.],
                27.,
                Symbol,
                GRAY,
                Middle,
            )?;
            c.text(
                "Nothing playing",
                [0., 86., PLAYER, 28.],
                18.,
                Bold,
                WHITE,
                Middle,
            )?;
            c.text(
                "Start playback in a media app.",
                [0., 115., PLAYER, 20.],
                13.,
                Regular,
                GRAY,
                Middle,
            )?;
        }
        Page::Compact => {}
        Page::Banner => {
            if let Some(n) = m.active.as_ref().or(m.leaving.as_ref()) {
                let base = c.opacity;
                for (notice, dy, mix) in notice_layers(m, n, f.now) {
                    if mix < 0.002 {
                        continue;
                    }
                    c.opacity = base * mix;
                    c.position(x, y + 6. * (1. - f.content) + dy * scale, scale);
                    banner(c, m, notice, hot)?;
                }
            }
        }
        Page::Settings => settings(c, m, hot)?,
        Page::Inbox => inbox(c, m, hot)?,
        Page::Volume => crate::channels::draw(c, m, f, hot)?,
        Page::Hud => panels::hud(c, m, hot, f)?,
        Page::Lyrics => panels::lyrics(c, m, f)?,
        Page::Discord => panels::discord(c, m, f, hot)?,
        Page::Focus | Page::Shelf | Page::Battery => crate::tools_ui::page(c, m, f, page, hot)?,
    }
    if page.inline() {
        c.position(x, y, scale);
        c.opacity = alpha * ((scale - 0.82) / 0.18).clamp(0., 1.);
        if page != Page::Player {
            if page == Page::Volume {
                close(c, target.w - 29., 25., hot == Action::Close);
            } else {
                close(c, 346., 29., hot == Action::Close);
            }
        }
        if m.page == page
            && let Some(n) = m.active.as_ref().or(m.leaving.as_ref())
        {
            let reveal = ((shape.h - target.h) / 80.).clamp(0., 1.);
            if reveal > 0.02 {
                c.opacity = alpha * reveal;
                let x = (WIDTH - PLAYER) * 0.5 + shift;
                c.position(x, y + target.h - 7., 1.);
                c.clip([2., 0., PLAYER - 4., (80. * reveal - 2.).max(0.)]);
                c.fill([24., 1., PLAYER - 48., 1.], 0.5, 0x272729);
                for (n, dy, mix) in notice_layers(m, n, f.now) {
                    if mix < 0.002 {
                        continue;
                    }
                    c.opacity = alpha * reveal * mix;
                    c.position(x, y + target.h - 7. + dy, 1.);
                    app_icon(c, m, n, 22., 20., 38.)?;
                    c.text(&n.title, [73., 13., 218., 23.], 15., Bold, WHITE, Start)?;
                    c.text(
                        &n.body,
                        [73., 36., 273., 21.],
                        13.5,
                        Regular,
                        0xbcbcc2,
                        Start,
                    )?;
                    c.text(&n.time, [295., 14., 53., 20.], 11., Medium, GRAY, End)?;
                }
                c.unclip();
            }
        }
    }
    Ok(())
}

pub fn notice_layers<'a>(
    m: &'a Model,
    n: &'a Notice,
    now: std::time::Instant,
) -> [(&'a Notice, f32, f32); 2] {
    if let Some((old, when)) = &m.replaced
        && m.active.is_some()
    {
        let t = (now.saturating_duration_since(*when).as_secs_f32() / 0.26).min(1.);
        let out = smooth(t / 0.38);
        let enter = smooth((t - 0.22) / 0.65);
        [
            (old, -9. * out, 1. - out),
            (n, 12. * (1. - t).powi(3), enter),
        ]
    } else {
        [(n, 0., 0.), (n, 0., 1.)]
    }
}
fn duration(seconds: f64) -> String {
    let n = seconds.floor().max(0.) as u64;
    if n >= 3600 {
        format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    } else {
        format!("{}:{:02}", n / 60, n % 60)
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// A skip advances the rear triangle to the leading position. A new triangle
// grows behind it, while the former leader disappears into the edge.
fn skip_glyph(c: &mut Canvas, cx: f32, cy: f32, sign: f32, time: f32, color: u32) -> Result<()> {
    let shift = smooth(time / 0.235);
    let weight = c.opacity;
    for (index, scale) in [(-1., shift), (0., 1.), (1., 1. - shift)] {
        if scale < 0.005 {
            continue;
        }
        let center = 0.5 + 11.5 * (index + shift - 0.5);
        c.opacity = weight * scale;
        c.triangle(
            cx + (center - 6.75 * scale) * sign,
            cy,
            13.5 * sign * scale,
            17. * scale,
            color,
        )?;
    }
    c.opacity = weight;
    Ok(())
}

fn player(
    c: &mut Canvas,
    p: &Playback,
    m: &Model,
    f: Frame,
    hot: Action,
    shift: f32,
) -> Result<()> {
    let w = f.shape.w;
    let h = f.shape.h;
    let compact = 40. - 3. * f.shape.wing;
    let open = ((h - compact) / (ACTIVITY_HEIGHT - compact)).clamp(0., 1.);
    let t = open * open * (3. - 2. * open);
    let base = c.opacity;
    let size = (compact - 16. + (72. - compact) * t).min((h - 4.).max(2.));
    let x = 10. + 4. * f.shape.wing + (11. - 4. * f.shape.wing) * t;
    let y = ((h.min(compact) - size.min(compact - 16.)) * 0.5) * (1. - t) + 17. * t;
    let progress = track_progress(m, f);
    let outgoing = smooth(progress / 0.50);
    let incoming = smooth((progress - 0.09) / 0.52);
    let settle = (1. - progress).powi(3);
    let direction = m.change.as_ref().map(|v| v.direction).unwrap_or(1.);
    let current = &*p.track;
    let previous = m.change.as_ref().map(|v| v.old.as_ref());
    let color = album_color(m, p, incoming);
    let layers = [
        (previous, -direction * outgoing, 1. - outgoing),
        (Some(current), direction * settle, incoming),
    ];
    for (track, offset, alpha) in layers {
        let Some(track) = track else {
            continue;
        };
        if alpha < 0.002 {
            continue;
        }
        c.opacity = base * alpha;
        let side = size * (1. - 0.29 * offset.abs());
        let left = x + (size - side) * 0.5 + offset * size * 0.37;
        let top = y + (size - side) * 0.5;
        let bounds = [left, top, side, side];
        if let Some(art) = &track.art {
            c.artwork(art, bounds, side * 0.21)?;
        } else {
            c.tile(bounds, side * 0.21, 0x48484e, 0x18181b)?;
            c.text("\u{e8d6}", bounds, side * 0.55, Symbol, 0xd6d6df, Middle)?;
        }
    }
    c.opacity = base;
    // The cover and activity indicator keep their positions relative to the
    // outer edges while the remaining controls fade into the available space.
    let center_y = (h.min(compact) * 0.5) * (1. - t) + 45. * t;
    let ax = w - (23. + 4. * f.shape.wing) * (1. - t) - 37. * t;
    if let Some(volume) = m.volume
        && m.volume_flash.is_some()
        && t > 0.9
    {
        c.text(
            &format!("{}%", volume.level),
            [308., 32., 57., 25.],
            14.,
            Bold,
            WHITE,
            Middle,
        )?;
    } else {
        for (i, &amplitude) in m.levels.iter().enumerate() {
            let k = i as f32;

            let envelope = 1. - (k - 2.5).abs() * 0.15;
            let bar = 2.1 + 0.9 * t + amplitude * (15. + 15. * t) * envelope;
            let thick = 2.1 + 0.9 * t;
            c.fill(
                [
                    ax + (k - 2.5) * (4.1 + t) - thick * 0.5,
                    center_y - bar / 2.,
                    thick,
                    bar,
                ],
                thick / 2.,
                color,
            );
        }
    }
    if open < 0.47 {
        return Ok(());
    }
    let scale = (w / PLAYER).min(h / ACTIVITY_HEIGHT).min(1.);
    c.position(
        (WIDTH - PLAYER * scale) / 2. + shift,
        f.shape.y + (h - ACTIVITY_HEIGHT * scale) * 0.5,
        scale,
    );
    c.opacity = base * ((open - 0.59) / 0.41).clamp(0., 1.);
    let text_opacity = c.opacity;
    c.clip([88., 16., 230., 54.]);
    // Give the text column to only one track at a time, even for long titles.
    let text_layers = [
        (
            previous,
            -direction * outgoing,
            1. - smooth(progress / 0.23),
        ),
        (
            Some(current),
            direction * settle,
            smooth((progress - 0.23) / 0.41),
        ),
    ];
    for (track, offset, alpha) in text_layers {
        let Some(track) = track else {
            continue;
        };
        if alpha < 0.002 {
            continue;
        }
        c.opacity = text_opacity * alpha;
        c.text(
            &track.title,
            [90. + offset * 44., 20., 220., 25.],
            18.,
            Bold,
            WHITE,
            Start,
        )?;
        c.text(
            &track.artist,
            [90. + offset * 31., 45., 220., 22.],
            14.,
            Regular,
            0xb2b2ba,
            Start,
        )?;
    }
    c.unclip();
    c.opacity = text_opacity;
    let elapsed = m
        .scrub
        .map(|v| v as f64 / 10000. * p.duration)
        .unwrap_or_else(|| p.elapsed(f.now));
    let seek_hot = m.scrub.is_some() || matches!(hot, Action::Transport(Command::Seek(_)));
    let thickness = if seek_hot { 7. } else { 4. };
    let bar = SCRUB_END - SCRUB_START;
    let center = 95.;
    if p.duration > 0. {
        let x = SCRUB_START + bar * (elapsed / p.duration) as f32;
        let label_size = if p.duration >= 3600. { 10.5 } else { 12. };
        c.text(
            &duration(elapsed),
            [7., center - 11., 49., 21.],
            label_size,
            Medium,
            GRAY,
            End,
        )?;
        c.text(
            &format!("−{}", duration(p.duration - elapsed)),
            [SCRUB_END + 8., center - 11., 53., 21.],
            label_size,
            Medium,
            GRAY,
            Start,
        )?;
        c.fill(
            [SCRUB_START, center - thickness / 2., bar, thickness],
            thickness / 2.,
            0x2b2b2e,
        );
        c.fill(
            [
                SCRUB_START,
                center - thickness / 2.,
                (x - SCRUB_START).max(thickness),
                thickness,
            ],
            thickness / 2.,
            if seek_hot {
                WHITE
            } else {
                blend(color, WHITE, 0.22)
            },
        );
        if seek_hot {
            c.circle(x, center, 5., WHITE, 1.);
        }
    } else {
        c.fill([22., center - 1., PLAYER - 44., 2.], 1., 0x252526);
    }
    let cy = 137.;
    for (cx, cmd) in [
        (117., Command::Previous),
        (188., Command::Toggle),
        (259., Command::Next),
    ] {
        let time = m
            .press
            .filter(|(button, _)| *button == cmd)
            .map(|(_, start)| f.now.saturating_duration_since(start).as_secs_f32())
            .unwrap_or(1.);
        let press = ((time * 21.).sin() * (-time * 10.).exp() * 1.8).clamp(-0.22, 1.);
        let hover = hot == Action::Transport(cmd);
        if hover {
            c.circle(cx, cy, 23. - press * 3., 0xffffff, 0.13 + press * 0.12);
        }
        let color = if p.allows(cmd) { WHITE } else { 0x47474c };
        if cmd == Command::Toggle {
            if p.playing {
                for dx in [-10., 2.] {
                    c.fill([cx + dx, cy - 12., 8., 24.], 2., color);
                }
            } else {
                c.triangle(cx - 9., cy, 22., 25., color)?;
            }
        } else {
            let sign = if cmd == Command::Next { 1. } else { -1. };
            skip_glyph(c, cx, cy, sign, time, color)?;
        }
    }
    c.text(
        "\u{ea8f}",
        [317., 120., 33., 34.],
        17.,
        Symbol,
        if hot == Action::Inbox {
            WHITE
        } else {
            0x929299
        },
        Middle,
    )?;
    c.text(
        panels::speaker(m),
        [25., 120., 34., 34.],
        17.,
        Symbol,
        if hot == Action::OpenVolume {
            WHITE
        } else {
            0x929299
        },
        Middle,
    )?;
    if !m.recent.is_empty() {
        c.circle(342., 123., 3.5, color, 1.);
    }
    Ok(())
}

fn sender<'a>(m: &'a Model, n: &Notice) -> Option<&'a std::sync::Arc<Logo>> {
    if !m.prefs.options.portraits || !m.voice.connected || !n.app.eq_ignore_ascii_case("Discord") {
        return None;
    }
    let mut matches = m
        .voice
        .people
        .iter()
        .filter(|p| p.name == n.title && !p.name.is_empty());
    let p = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    p.avatar.as_ref()
}
pub fn app_icon(c: &mut Canvas, m: &Model, n: &Notice, x: f32, y: f32, size: f32) -> Result<()> {
    if let Some(img) = sender(m, n) {
        c.artwork(img, [x, y, size, size], size * 0.5)?;
        if let Some(logo) = &n.logo {
            let d = size * 0.45;
            let (l, t) = (x + size - d * 0.87, y + size - d * 0.87);
            c.circle(l + d / 2., t + d / 2., d * 0.62, 0x0e0e11, 1.);
            c.artwork(logo, [l, t, d, d], d * 0.3)?;
        }
        return Ok(());
    }
    if let Some(logo) = &n.logo {
        let bounds = [x, y, size, size];
        c.tile(bounds, size * 0.26, 0x322f38, 0x18191f)?;
        let pad = if logo.bgra.get(3).copied().unwrap_or(0) < 32 {
            size * 0.055
        } else {
            0.
        };
        let w = size - pad * 2.;
        let aspect = logo.width as f32 / logo.height.max(1) as f32;
        let (iw, ih) = (w * aspect.min(1.), w / aspect.max(1.));
        c.artwork(
            logo,
            [x + (size - iw) * 0.5, y + (size - ih) * 0.5, iw, ih],
            size * 0.22,
        )?;
        c.border(bounds, size * 0.26, WHITE, 0.14, 0.7);
        return Ok(());
    }
    if n.key.is_none() {
        c.fill([x, y, size, size], size * 0.25, 0x27272a);
        c.text(
            "\u{ea8f}",
            [x, y, size, size],
            size * 0.52,
            Symbol,
            WHITE,
            Middle,
        )?;
    } else {
        let index = n
            .app
            .bytes()
            .fold(0usize, |a, b| a.wrapping_add(b as usize))
            % 4;
        let (from, to) = [
            (0x619bff, 0x324ac1),
            (0x9c84ff, 0x5b37b7),
            (0x27c8bb, 0x00786e),
            (0xff8d75, 0xc33a58),
        ][index];
        c.tile([x, y, size, size], size * 0.27, from, to)?;
        let initial = n
            .app
            .chars()
            .next()
            .unwrap_or('N')
            .to_uppercase()
            .to_string();
        c.text(
            &initial,
            [x, y - 1., size, size],
            size * 0.5,
            Bold,
            WHITE,
            Middle,
        )?;
    }
    Ok(())
}

fn close(c: &Canvas, x: f32, y: f32, hot: bool) {
    c.circle(x, y, 13., if hot { 0x48484c } else { 0x29292c }, 1.);
    for s in [-1., 1.] {
        c.line(
            [x - 3.8, y - 3.8 * s, x + 3.8, y + 3.8 * s],
            1.6,
            if hot { WHITE } else { 0xc0c0c5 },
        );
    }
}

fn banner(c: &mut Canvas, m: &Model, n: &Notice, hot: Action) -> Result<()> {
    app_icon(c, m, n, 20., 23., 42.)?;
    c.text(&n.app, [75., 11., 200., 18.], 12., Medium, 0xa6a6ac, Start)?;
    c.text(&n.title, [75., 29., 273., 22.], 15.5, Bold, WHITE, Start)?;
    c.text(
        &n.body,
        [75., 52., 272., 21.],
        13.5,
        Regular,
        0xccccd2,
        Start,
    )?;
    if let Some(p) = n.event.as_ref().and_then(|e| e.progress) {
        c.fill([75., 76., 265., 3.], 1.5, 0x30303a);
        if p > 0 {
            c.fill([75., 76., 2.65 * f32::from(p), 3.], 1.5, 0x98a6ff);
        }
    }
    if hot == Action::Close {
        close(c, 345., 23., true);
    } else {
        c.text(&n.time, [290., 11., 57., 18.], 12., Regular, GRAY, End)?;
    }
    Ok(())
}

fn inbox(c: &mut Canvas, m: &Model, hot: Action) -> Result<()> {
    c.text(
        "Notifications",
        [22., 10., 230., 35.],
        19.,
        Bold,
        WHITE,
        Start,
    )?;
    c.circle(
        310.,
        28.,
        14.,
        if hot == Action::Settings {
            0x48484c
        } else {
            0x29292c
        },
        1.,
    );
    c.text(
        "\u{e713}",
        [296., 14., 28., 28.],
        15.,
        Symbol,
        WHITE,
        Middle,
    )?;
    close(c, 347., 28., hot == Action::Close);
    if m.recent.is_empty() {
        let (title, subtitle) = match m.access {
            Access::Listening => (
                "All caught up",
                "New Windows notifications will appear here.",
            ),
            Access::Off => ("Notifications are off", "Open Settings to turn them on."),
            Access::Checking => ("Connecting to Windows", "Checking notification access…"),
            Access::Denied => (
                "Allow notification access",
                "Open Settings to manage access.",
            ),
            Access::Unavailable => (
                "Notifications unavailable",
                "Check notification access in Settings.",
            ),
        };
        c.text(title, [0., 61., PLAYER, 31.], 18., Bold, WHITE, Middle)?;
        c.text(subtitle, [0., 91., PLAYER, 23.], 13., Regular, GRAY, Middle)?;
        c.fill(
            [102., 130., 172., 32.],
            16.,
            if hot == Action::Preview {
                0x33425a
            } else {
                0x152337
            },
        );
        c.text(
            "Send test notification",
            [102., 129., 172., 32.],
            13.,
            Bold,
            0x75bbff,
            Middle,
        )?;
    } else {
        for (i, n) in m.recent.iter().take(3).enumerate() {
            let y = 46. + 42. * i as f32;
            if hot == Action::Show(i) {
                c.fill([15., y, 346., 41.], 12., 0x212125);
            }
            if i > 0 {
                c.fill([62., y, 285., 0.65], 0., 0x2a2a2e);
            }
            app_icon(c, m, n, 23., y + 7., 28.)?;
            c.text(&n.title, [62., y + 1., 232., 21.], 13.5, Bold, WHITE, Start)?;
            c.text(&n.time, [294., y + 2., 57., 19.], 11., Medium, GRAY, End)?;
            let body = if n.body.is_empty() {
                n.app.clone()
            } else {
                format!("{}  ·  {}", n.app, n.body)
            };
            c.text(&body, [62., y + 20., 282., 19.], 12., Regular, GRAY, Start)?;
        }
    }
    Ok(())
}

fn option(c: &mut Canvas, style: Style, selected: bool, hot: Action, zoom: f32) -> Result<()> {
    let notch = style == Style::Notch;
    let x = if notch { 18. } else { 195. };
    let area = [x, 56., 167., 77.];
    let hover = hot == Action::Select(style);
    c.fill(
        area,
        16.,
        match (selected, hover) {
            (true, true) => 0x192e47,
            (true, _) => 0x132338,
            (_, true) => 0x2d2d31,
            _ => 0x202023,
        },
    );
    c.border(
        area,
        16.,
        if selected { 0x409eff } else { 0xffffff },
        if selected { 1. } else { 0.08 },
        if selected { 1.6 } else { 1. },
    );
    let center = x + 83.5;
    c.tile([center - 43., 63., 86., 39.], 8., 0xa3d9ff, 0x3856b2)?;
    c.border([center - 43., 63., 86., 39.], 8., 0xffffff, 0.25, 1.);
    if notch {
        c.fill(
            [center - 17. * zoom, 63., 34. * zoom, 10. * zoom],
            4. * zoom,
            0x050507,
        );
        c.fill(
            [center - 17. * zoom, 63., 34. * zoom, 5. * zoom],
            0.,
            0x050507,
        );
    } else {
        c.fill(
            [center - 16. * zoom, 67., 32. * zoom, 8. * zoom],
            4. * zoom,
            0x050507,
        );
    }
    c.text(
        if notch { "Notch" } else { "Dynamic Island" },
        [x, 104., 167., 23.],
        13.,
        Bold,
        if selected { 0xaad5ff } else { WHITE },
        Middle,
    )?;
    if selected {
        c.circle(x + 149., 73., 7.5, BLUE, 1.);
        c.line([x + 145.8, 73., x + 148., 75.3], 1.4, WHITE);
        c.line([x + 148., 75.3, x + 152.4, 70.9], 1.4, WHITE);
    }
    Ok(())
}

fn settings(c: &mut Canvas, m: &Model, hot: Action) -> Result<()> {
    crate::options::settings(c, m, hot)?;
    close(c, 347., 28., hot == Action::Close);
    if m.tab != 0 {
        return Ok(());
    }
    for s in [Style::Notch, Style::Island] {
        option(c, s, m.prefs.style == s, hot, m.prefs.size as f32 / 100.)?;
    }
    let size = m.prefs.size;
    let progress = (size - MIN_SIZE) as f32 / (MAX_SIZE - MIN_SIZE) as f32;
    let fill = SIZE_WIDTH * progress;
    let active = matches!(hot, Action::Size(_));
    c.text("Size", [23., 134., 60., 38.], 14., Bold, WHITE, Start)?;
    c.text(
        &format!("{size}%"),
        [305., 134., 52., 38.],
        14.,
        Bold,
        if active { 0x78bdff } else { WHITE },
        End,
    )?;
    c.fill([SIZE_LEFT, 150., SIZE_WIDTH, 5.], 2.5, 0x39393e);
    c.fill([SIZE_LEFT, 150., fill.max(4.), 5.], 2.5, BLUE);
    c.circle(
        SIZE_LEFT + fill,
        152.5,
        if active { 11. } else { 9. },
        WHITE,
        1.,
    );
    let (description, color) = match m.access {
        Access::Off => ("Show alerts at the top of the screen", GRAY),
        Access::Checking => ("Checking access…", GRAY),
        Access::Listening => ("Show alerts at the top of the screen", GRAY),
        Access::Denied => ("Allow access in Windows Settings", 0x70b5ff),
        Access::Unavailable => ("Unavailable. Click to retry.", 0xffb35c),
    };
    c.text("Idle", [23., 171., 52., 34.], 14., Bold, WHITE, Start)?;
    c.fill([78., 172., 284., 32.], 16., 0x1c1c1f);
    for (i, mode) in Idle::ALL.into_iter().enumerate() {
        let area = [80. + 71. * i as f32, 174., 67., 28.];
        let selected = m.prefs.idle == mode;
        let hovered = hot == Action::Idle(mode);
        if selected || hovered {
            c.fill(area, 14., if selected { 0x414145 } else { 0x303033 });
        }
        c.text(
            mode.label(),
            area,
            12.5,
            Bold,
            if selected || hovered { WHITE } else { 0xb3b3b9 },
            Middle,
        )?;
    }
    let caption = match if let Action::Idle(mode) = hot {
        mode
    } else {
        m.prefs.idle
    } {
        Idle::Blank => "Show a black island when nothing is active.",
        Idle::Home => "Keep the center black and show activities beside it.",
        Idle::Hide => "Slide up when idle. Hover at the top to reveal.",
        Idle::Clock => "Show the time when nothing is active.",
    };
    c.text(caption, [16., 204., 348., 19.], 11.4, Medium, GRAY, Middle)?;
    c.fill([17., 223., 346., 156.], 18., 0x19191c);
    let options = [
        (
            "Notifications",
            description,
            Action::Toggle,
            matches!(m.access, Access::Listening | Access::Checking),
            color,
        ),
        (
            "Auto-hide",
            "Hide even during playback or calls",
            Action::AutoHide,
            m.prefs.hide,
            GRAY,
        ),
        (
            "Synced lyrics",
            "Send Spotify track details to LRCLIB",
            Action::ToggleLyrics,
            m.prefs.lyrics,
            GRAY,
        ),
        (
            "Discord voice",
            if !m.prefs.discord {
                "Link your Discord account"
            } else if m.voice.status.is_empty() {
                "Waiting for Discord"
            } else {
                m.voice.status
            },
            Action::Connect,
            m.prefs.discord,
            if m.voice.connected { 0x56d88c } else { GRAY },
        ),
    ];
    for (i, (label, detail, action, on, tint)) in options.into_iter().enumerate() {
        let y = 223. + 39. * i as f32;
        if i > 0 {
            c.fill([31., y, 316., 0.65], 0., 0x343438);
        }
        let hover = hot == action;
        if action == Action::Connect {
            let w = if on { 96. } else { 83. };
            let x = 350. - w;
            c.fill(
                [x, y + 5.5, w, 28.],
                14.,
                if hover {
                    0x454550
                } else if on {
                    0x303036
                } else {
                    0x1e304a
                },
            );
            c.text(
                if on {
                    "Manage"
                } else if m.prefs.options.client_id == 0 {
                    "Set up"
                } else {
                    "Connect"
                },
                [x, y + 5., w, 28.],
                13.,
                Bold,
                if on { WHITE } else { 0x79bbff },
                Middle,
            )?;
        } else {
            let tint = match (on, hover) {
                (true, true) => 0x55df84,
                (true, false) => 0x30d158,
                (false, true) => 0x58585c,
                _ => 0x39393d,
            };
            c.fill([307., y + 7., 43., 25.], 12.5, tint);
            c.circle(if on { 337.5 } else { 319.5 }, y + 19.5, 10., WHITE, 1.);
        }
        c.text(label, [31., y + 1., 215., 20.], 13.5, Bold, WHITE, Start)?;
        c.text(
            detail,
            [
                31.,
                y + 18.,
                if action == Action::Connect {
                    218.
                } else {
                    265.
                },
                19.,
            ],
            12.,
            Regular,
            tint,
            Start,
        )?;
    }
    for (action, label, x, w) in [
        (Action::Preview, "Send test notification", 18., 256.),
        (Action::Quit, "Quit", 284., 78.),
    ] {
        let primary = action == Action::Preview;
        let tint = if primary {
            if hot == action { 0x349cff } else { 0x0078ee }
        } else if hot == action {
            0x452324
        } else {
            0x242426
        };
        c.fill([x, 385., w, 31.], 16.5, tint);
        c.text(
            label,
            [x, 384., w, 31.],
            14.,
            Bold,
            if hot == Action::Quit && !primary {
                0xff8079
            } else {
                WHITE
            },
            Middle,
        )?;
    }
    Ok(())
}

#[cfg(test)]
fn save_preview(path: &str, c: &Canvas, pixels: &[u8], width: u32, height: u32) {
    let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), width, height);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    let mut bytes = Vec::new();
    let pad = ((c.width - width) * 2) as usize;
    for row in pixels
        .chunks_exact((c.width * 4) as usize)
        .take(height as usize)
    {
        bytes.extend_from_slice(&row[pad..pad + width as usize * 4]);
    }
    for p in bytes.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        let alpha = p[3] as u32;
        for v in &mut p[..3] {
            *v = (*v as u32 * 255).checked_div(alpha).unwrap_or(0).min(255) as u8;
        }
    }
    png.write_header()
        .unwrap()
        .write_image_data(&bytes)
        .unwrap();
}
#[cfg(test)]
pub fn preview_airpods(devices: Vec<crate::batteries::Device>) -> Result<()> {
    use windows::Win32::System::WinRT::*;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    {
        let mut c = Canvas::new(2.)?;
        let mut pixels = vec![0; (c.width * c.height * 4) as usize];
        let mut m = Model::new(Preferences::default());
        m.tools
            .batteries
            .refresh(Default::default(), devices, m.prefs.options.tools);
        m.page = Page::Battery;
        let shape = m.shape();
        let f = Frame::target(&m, std::time::Instant::now(), 1.);
        render(&mut c, &m, f, Action::None, "", &mut pixels)?;
        save_preview(
            "target/Island-AirPodsLive.png",
            &c,
            &pixels,
            896,
            ((shape.y + shape.h + 5.) * 2.) as u32,
        );
    }
    unsafe { RoUninitialize() };
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WinRT::*;
    #[test]
    fn adaptive_activity_pixels() -> Result<()> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        let mut c = Canvas::new(2.)?;
        let mut pixels = vec![0; (c.width * c.height * 4) as usize];
        for style in [Style::Island, Style::Notch] {
            let mut m = Model::new(Preferences {
                style,
                ..Default::default()
            });
            let now = std::time::Instant::now();
            for (label, title, hint, key, media) in [
                ("Activity", "Drawing", "Eraser", "E", false),
                ("Bridge", "Drawing", "Eraser", "E", true),
                ("Mode", "Free mode", "", "Button 5", true),
                ("Lease", "Editing", "", "", false),
                (
                    "Long",
                    "Design review and annotation",
                    "Toggle guidelines",
                    "Ctrl + Shift + E",
                    true,
                ),
            ] {
                let mut event = serde_json::json!({"v":1,"type":"activity","app":"Studio","id":"tool","title":title,"ttlMs":15000,"layout":"adaptive"});
                if !hint.is_empty() {
                    event["hint"] = hint.into();
                }
                if !key.is_empty() {
                    event["body"] = key.into();
                }
                m.external(crate::bridge::parse(event.to_string().as_bytes()).unwrap());
                m.media = media.then(crate::fixtures::sample);
                let f = Frame::target(&m, now, 1.);
                render(&mut c, &m, f, Action::None, "09:41", &mut pixels)?;
                let visible = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[0] > 170 && p[1] > 150 && p[3] > 210)
                    .count();
                assert!(visible > 50, "{style:?} {label}");
                if std::env::var_os("GLINT_SNAPSHOTS").is_some() {
                    save_preview(
                        &format!("target/{style:?}-{label}.png"),
                        &c,
                        &pixels,
                        if media { 1000 } else { 544 },
                        120,
                    );
                }
            }
            m.fullscreen = true;
            let f = Frame::target(&m, now, 1.);
            render(&mut c, &m, f, Action::None, "09:41", &mut pixels)?;
            assert!(pixels.iter().all(|&v| v == 0));
        }
        unsafe { RoUninitialize() };
        Ok(())
    }

    #[test]
    fn resting_island_pixels() -> Result<()> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        let mut c = Canvas::new(2.)?;
        let mut pixels = vec![0; (c.width * c.height * 4) as usize];
        let now = std::time::Instant::now();
        for style in [Style::Island, Style::Notch] {
            let mut m = Model::new(Preferences {
                style,
                ..Default::default()
            });
            m.media = Some(crate::fixtures::sample());
            for (idle, playing, label) in [
                (Idle::Blank, false, "Blank"),
                (Idle::Clock, false, "Clock"),
                (Idle::Hide, false, "Hide"),
                (Idle::Home, true, "Home"),
                (Idle::Home, true, "HomePair"),
            ] {
                m.prefs.idle = idle;
                m.media.as_mut().unwrap().playing = playing;
                if label == "HomePair" {
                    m.voice.since = Some(now);
                    m.voice.room = Some("Studio".into());
                }
                let f = Frame::target(&m, now, 1.);
                render(&mut c, &m, f, Action::None, "09:41", &mut pixels)?;
                if idle == Idle::Hide {
                    assert!(pixels.iter().all(|v| *v == 0));
                    continue;
                }
                let sx = c.width as usize / 2;
                let sy = ((f.shape.y + f.shape.h / 2.) * 2.) as usize;
                let lit = (sy - 16..sy + 16).any(|y| {
                    (sx - 65..sx + 65).any(|x| {
                        let i = (y * c.width as usize + x) * 4;
                        pixels[i..i + 3].iter().any(|&v| v > 32)
                    })
                });
                assert_eq!(lit, idle == Idle::Clock);
                assert!(pixels[(sy * c.width as usize + sx) * 4 + 3] > 250);
                if std::env::var_os("GLINT_SNAPSHOTS").is_some() {
                    save_preview(
                        &format!("target/{style:?}-Idle{label}.png"),
                        &c,
                        &pixels,
                        if playing { 1184 } else { 420 },
                        126,
                    );
                }
            }
        }
        unsafe {
            RoUninitialize();
        }
        Ok(())
    }
    #[test]
    fn draw_states_and_check_alpha() -> Result<()> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        for scale in [1., 1.25, 2.] {
            let mut c = Canvas::new(scale)?;
            let mut pixels = vec![0; (c.width * c.height * 4) as usize];
            let mut model = Model::new(Preferences {
                hide: false,
                ..Preferences::default()
            });
            model.access = Access::Listening;
            model.levels = [0.28, 0.8, 0.64, 0.93, 0.4, 0.66];
            model.volume = Some(crate::audio::Volume {
                level: 64,
                muted: false,
            });
            model.voice.status = "Sign in with Discord";
            model.lyrics.lines = vec![
                (0, "Previous line".into()),
                (80000, "Current line".into()),
                (89000, "Next line".into()),
            ];
            for style in [Style::Notch, Style::Island] {
                model.prefs.style = style;
                model.voice = Default::default();
                model.faces.clear();
                model.tools = Default::default();
                model.prefs.discord = false;
                model.selection = None;
                model.media = None;
                model.page = Page::Compact;
                model.prefs.hide = true;
                model.reveal_until = None;
                let hidden = Frame::target(&model, std::time::Instant::now(), 0.);
                render(&mut c, &model, hidden, Action::None, "09:41", &mut pixels)?;
                assert!(pixels.iter().all(|v| *v == 0));
                model.prefs.hide = false;
                let mut inline = false;
                let mut current_tab = 0;
                let mut channels = 0;
                let mut battery_scene = 0;
                for page in [
                    Page::Compact,
                    Page::Player,
                    Page::Settings,
                    Page::Settings,
                    Page::Settings,
                    Page::Settings,
                    Page::Settings,
                    Page::Settings,
                    Page::Inbox,
                    Page::Banner,
                    Page::Banner,
                    Page::Volume,
                    Page::Volume,
                    Page::Volume,
                    Page::Lyrics,
                    Page::Hud,
                    Page::Discord,
                    Page::Settings,
                    Page::Settings,
                    Page::Settings,
                    Page::Battery,
                    Page::Battery,
                    Page::Battery,
                    Page::Battery,
                    Page::Battery,
                    Page::Battery,
                    Page::Focus,
                    Page::Shelf,
                    Page::Shelf,
                    Page::Player,
                    Page::Compact,
                    Page::Compact,
                    Page::Compact,
                ] {
                    if inline && page == Page::Compact {
                        model.selection = Some(match model.selection {
                            Some(Page::Lyrics) => Page::Discord,
                            Some(Page::Discord) => Page::Volume,
                            _ => Page::Lyrics,
                        });
                    }
                    if page == Page::Discord {
                        model.prefs.discord = true;
                        model.voice.room = Some("Studio".into());
                        model.voice.status = "Connected to Discord";
                        model.voice.connected = true;
                        model.voice.since =
                            Some(std::time::Instant::now() - std::time::Duration::from_secs(4434));
                        model.voice.members = 4;
                        model.faces = crate::fixtures::faces();
                        model.faces[0].person.name = "Alexandra Summers".into();
                        model.voice.speakers = vec!["Alexandra Summers".into()];
                    }
                    model.active = if page == Page::Banner || (page == Page::Player && inline) {
                        Some(Notice::example("09:41".into()))
                    } else {
                        None
                    };
                    model.media = if matches!(page, Page::Player | Page::Compact | Page::Lyrics) {
                        Some(crate::fixtures::sample())
                    } else {
                        None
                    };
                    if page == Page::Lyrics {
                        let track = &mut model.media.as_mut().unwrap().track;
                        std::sync::Arc::get_mut(track).unwrap().color = 0xffffff;
                    }
                    let progress = page == Page::Banner && model.page == Page::Banner;
                    model.page = page;
                    if progress {
                        model.active = None;
                        model.external(crate::bridge::parse(br#"{"v":1,"type":"progress","app":"Studio","id":"export-1","title":"Rendering preview","body":"Preview.mp4","progress":65}"#).unwrap());
                        model.active.as_mut().unwrap().time = "09:41".into();
                    }
                    if page == Page::Compact {
                        model.reveal(std::time::Instant::now());
                    }
                    model.privacy = [false; 2];
                    if page == Page::Settings {
                        model.prefs.hide = false;
                        model.tab = match current_tab {
                            6 => 5,
                            7 => 6,
                            8 => 7,
                            _ => current_tab,
                        };
                        if model.tab == 6 {
                            model.tools.section = 1;
                        }
                        if current_tab == 2 {
                            model.prefs.options.privacy = true;
                            model.privacy = [true, true];
                        }
                        if current_tab == 4 {
                            model.devices.devices = [
                                "Studio speakers",
                                "USB headphones",
                                "Display audio",
                                "Desk microphone",
                                "Headset microphone",
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| crate::audio::Device {
                                name: label.into(),
                                input: i > 2,
                                default: i == 0 || i == 3,
                                selected: i == 0 || i == 4,
                                volume: crate::audio::Volume {
                                    level: [62, 75, 33, 95, 80][i],
                                    muted: false,
                                },
                                ..Default::default()
                            })
                            .collect();
                        }
                        current_tab += 1;
                    }
                    if page == Page::Volume {
                        channels += 1;
                        for (i, d) in model.devices.devices.iter_mut().enumerate() {
                            d.id = format!("test-{i}");
                            d.selected = match channels {
                                1 => i == 0,
                                2 => i == 0 || i == 3,
                                _ => matches!(i, 0 | 1 | 3),
                            };
                        }
                        model.devices.active = "test-0".into();
                        model.volume = model.devices.current().map(|d| d.volume);
                    }
                    if page == Page::Battery {
                        battery_scene += 1;
                        let mut pc = crate::tools::Power {
                            ac: Some(true),
                            ..Default::default()
                        };
                        if matches!(battery_scene, 1 | 3) {
                            pc.percent = Some(72);
                            pc.charging = true
                        }
                        let devices = match battery_scene {
                            2 | 3 => crate::batteries::sample(),
                            4 => crate::airpods::sample(),
                            5 => {
                                let mut sample = crate::batteries::sample();
                                sample.truncate(1);
                                sample
                            }
                            _ => Vec::new(),
                        };
                        model.tools.power = pc;
                        model
                            .tools
                            .batteries
                            .refresh(pc, devices, model.prefs.options.tools);
                    }
                    if page == Page::Focus {
                        model.tools.batteries = Default::default();
                        model.tools.timer.paused = Some(std::time::Duration::from_secs(943));
                        model.tools.timer.total = 1500;
                    }
                    if page == Page::Shelf && model.tools.shelf.files.is_empty() {
                        model.tools.shelf.add(vec!["Sunset.png".into()], 12);
                        model.tools.shelf.previews.insert(
                            "Sunset.png".into(),
                            crate::fixtures::sample().track.art.clone(),
                        );
                    } else if page == Page::Shelf {
                        model.tools.shelf.add(
                            vec![
                                "Sunset.png".into(),
                                "Project notes.pdf".into(),
                                "Mix 03.wav".into(),
                            ],
                            12,
                        );
                        model.tools.shelf.previews.insert(
                            "Sunset.png".into(),
                            crate::fixtures::sample().track.art.clone(),
                        );
                    }
                    let s = model.shape();
                    let f = Frame::target(&model, std::time::Instant::now(), 1.);
                    render(&mut c, &model, f, Action::None, "09:41", &mut pixels)?;
                    if page == Page::Compact && model.selection == Some(Page::Volume) {
                        let mut quiet_pixels = vec![0; pixels.len()];
                        model.reveal_until = None;
                        model.prefs.hide = true;
                        let hidden = Frame::target(&model, std::time::Instant::now(), 0.);
                        render(
                            &mut c,
                            &model,
                            hidden,
                            Action::None,
                            "09:41",
                            &mut quiet_pixels,
                        )?;
                        assert!(
                            quiet_pixels.iter().all(|v| *v == 0),
                            "Auto-hide left visible pixels"
                        );
                        model.reveal(std::time::Instant::now());
                    }
                    let alpha = |x: usize, y: usize| pixels[(y * c.width as usize + x) * 4 + 3];
                    assert_eq!(alpha(0, 0), 0);
                    assert_eq!(alpha(c.width as usize / 2, 0) > 200, style == Style::Notch);
                    assert!(alpha(c.width as usize / 2, (17. * scale) as usize) > 245);
                    assert_eq!(alpha(c.width as usize / 2, c.height as usize - 1), 0);
                    if scale == 2. && std::env::var_os("GLINT_SNAPSHOTS").is_some() {
                        let path = if page == Page::Settings
                            && model.tab == 5
                            && model.voice.connected
                        {
                            format!("target/{style:?}-Connected.png")
                        } else if page == Page::Settings && model.tab > 0 {
                            format!(
                                "target/{style:?}-{}.png",
                                [
                                    "General", "Islands", "Behavior", "Pages", "Audio", "Link",
                                    "Tools", "Sync"
                                ][model.tab as usize]
                            )
                        } else if progress {
                            format!("target/{style:?}-Progress.png")
                        } else if page == Page::Shelf && model.tools.shelf.files.len() == 1 {
                            format!("target/{style:?}-ShelfSingle.png")
                        } else if page == Page::Battery
                            && model.tools.batteries.items.iter().any(|d| d.nearby)
                        {
                            format!("target/{style:?}-AirPods.png")
                        } else if page == Page::Battery && battery_scene == 5 {
                            format!("target/{style:?}-OneBattery.png")
                        } else if page == Page::Battery && battery_scene == 6 {
                            format!("target/{style:?}-NoBatteries.png")
                        } else if page == Page::Battery && model.tools.batteries.items.len() > 3 {
                            format!("target/{style:?}-BatteriesPC.png")
                        } else if page == Page::Battery && !model.tools.batteries.items.is_empty() {
                            format!("target/{style:?}-Batteries.png")
                        } else if page == Page::Volume && channels > 1 {
                            format!("target/{style:?}-Volume{channels}.png")
                        } else if page == Page::Compact && inline {
                            format!("target/{style:?}-Mini{:?}.png", model.activity())
                        } else if page == Page::Player && inline {
                            format!("target/{style:?}-Inline.png")
                        } else {
                            format!("target/{style:?}-{page:?}.png")
                        };
                        let width = if page == Page::Compact && inline {
                            1216
                        } else {
                            896
                        };
                        let height = ((s.y + s.h + 5.) * scale) as u32;
                        super::save_preview(&path, &c, &pixels, width, height);
                    }
                    if page == Page::Player {
                        inline = true;
                    }
                }
            }
        }
        unsafe {
            RoUninitialize();
        }
        Ok(())
    }
}
#[cfg(test)]
mod alerts_and_indicators {
    use super::*;
    #[test]
    fn sender_photo_requires_a_unique_active_discord_name() {
        let mut m = Model::new(Preferences::default());
        m.voice.connected = true;
        let mut p = crate::fixtures::faces().remove(0).person;
        p.avatar = crate::fixtures::sample().track.art.clone();
        let mut n = Notice {
            title: p.name.clone(),
            app: "Discord".into(),
            ..Notice::example("09:41".into())
        };
        m.voice.people.push(p.clone());
        assert!(sender(&m, &n).is_some());
        n.app = "Mail".into();
        assert!(sender(&m, &n).is_none());
        n.app = "Discord".into();
        p.id = "second".into();
        m.voice.people.push(p);
        assert!(sender(&m, &n).is_none());
    }
    #[test]
    fn idle_privacy_pixels_are_colored() -> Result<()> {
        unsafe {
            windows::Win32::System::WinRT::RoInitialize(
                windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
            )?;
        }
        let mut m = Model::new(Preferences::default());
        let mut c = Canvas::new(1.)?;
        let mut pixels = vec![0; (c.width * c.height * 4) as usize];
        for style in [Style::Notch, Style::Island] {
            m.prefs.style = style;
            for dots in [[true, false], [false, true], [true, true], [false, false]] {
                m.privacy = dots;
                let f = Frame::target(&m, std::time::Instant::now(), 0.);
                render(&mut c, &m, f, Action::None, "09:41", &mut pixels)?;
                let px = pixels.as_chunks::<4>().0;
                let amber = px
                    .iter()
                    .any(|[b, g, r, a]| *a > 245 && *r > 230 && *g > 139 && *b < 70);
                let green = px
                    .iter()
                    .any(|[b, g, r, a]| *a > 245 && *r < 90 && *g > 190 && *b > 80);
                assert_eq!([amber, green], dots);
            }
        }
        Ok(())
    }
}
