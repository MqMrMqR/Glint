use crate::{
    graphics::{Align::*, Canvas, Font::*, GRAY, WHITE},
    model::*,
    motion::Frame,
};
use windows::core::Result;

pub fn speaker(m: &Model) -> &'static str {
    crate::channels::glyph(
        m.devices.current().is_some_and(|d| d.input),
        m.volume.unwrap_or_default(),
    )
}
pub fn hud(c: &mut Canvas, m: &Model, hot: Action, f: Frame) -> Result<()> {
    let value = m.volume.unwrap_or_default();
    let label = m
        .volume
        .map_or_else(|| "—".into(), |v| format!("{}%", v.level));
    let color = if value.muted {
        GRAY
    } else if m.devices.current().is_some_and(|d| d.input) {
        0xffb658
    } else {
        WHITE
    };
    c.text(&label, [207., 10., 42., 27.], 12., Bold, color, End)?;
    if hot == Action::Mute {
        c.circle(30., 24., 18., WHITE, 0.13);
    }
    c.text(speaker(m), [14., 9., 32., 30.], 17., Symbol, color, Middle)?;
    c.fill([56., 21., 146., 6.], 3., 0x303034);
    let level = f.volume * 146.;
    if level > 0. {
        c.fill([56., 21., level, 6.], 3_f32.min(level / 2.), color);
    }
    Ok(())
}
fn elapsed_call(m: &Model, f: Frame) -> String {
    let Some(time) = m.voice.elapsed(f.now) else {
        return String::new();
    };
    let s = time.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}
pub fn portrait(c: &mut Canvas, face: &crate::discord::Face, x: f32, y: f32, r: f32) -> Result<()> {
    let glow = face.intensity.clamp(0., 1.);
    let base = c.opacity;
    let r = r * (0.94 + 0.06 * glow);
    c.circle(x, y, r + 5., 0x35ed87, 0.15 * glow);
    c.circle(x, y, r + 2.7, 0x40dd81, glow);
    c.circle(x, y, r + 0.9, 0x080909, 1.);
    c.opacity = base * (0.46 + 0.54 * glow);
    if let Some(img) = &face.person.avatar {
        c.artwork(img, [x - r, y - r, 2. * r, 2. * r], r)?;
    } else {
        let color = [0x5864d8, 0xbd665d, 0x278a83, 0xa865b8, 0x3f8ac2]
            [face.person.name.bytes().map(|v| v as usize).sum::<usize>() % 5];
        c.circle(x, y, r, color, 1.);
        let initial = face
            .person
            .name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        c.text(
            &initial,
            [x - r, y - r, 2. * r, 2. * r],
            r * 0.93,
            Bold,
            WHITE,
            Middle,
        )?;
    }
    c.opacity = base;
    Ok(())
}
pub(crate) fn visible_faces(m: &Model) -> Vec<&crate::discord::Face> {
    let mut show: Vec<_> = m.faces.iter().take(7).collect();
    for face in m.faces.iter().skip(7).filter(|f| f.person.active) {
        if let Some(i) = show.iter().rposition(|f| !f.person.active) {
            show[i] = face;
        }
    }
    show
}
pub fn discord(c: &mut Canvas, m: &Model, f: Frame, hot: Action) -> Result<()> {
    let v = &m.voice;
    let active = v.since.is_some();
    let title = v.room.as_deref().unwrap_or(if active {
        "Discord audio"
    } else {
        "Discord voice"
    });
    let tint = if active { 0x55df92 } else { 0xa3a3ff };
    c.circle(31., 31., 10., tint, 0.16);
    c.circle(31., 31., 5., tint, 1.);
    c.text(title, [49., 14., 166., 31.], 18., Bold, WHITE, Start)?;
    if active {
        c.fill(
            [219., 15., 105., 28.],
            14.,
            if hot == Action::Tab(7) {
                0x204631
            } else {
                0x10271c
            },
        );
    }
    c.text(
        &elapsed_call(m, f),
        [221., 15., 89., 28.],
        14.,
        Bold,
        tint,
        End,
    )?;
    let detail = if v.room.is_some() && v.members > 0 {
        format!(
            "{} in voice  ·  {}",
            v.members,
            if v.synced {
                "Synced timer"
            } else {
                "Tracked time  ·  Tap timer to sync"
            }
        )
    } else if !m.prefs.discord {
        "Show the room, speaker and call timer".into()
    } else if v.status.is_empty() || v.connected && v.room.is_none() {
        "Join a voice channel in Discord".into()
    } else {
        v.status.into()
    };
    c.text(&detail, [24., 49., 328., 25.], 14., Medium, 0xb5b5bd, Start)?;
    if !v.connected {
        c.text(
            "Approve voice access in Discord desktop",
            [24., 72., 328., 20.],
            12.,
            Medium,
            GRAY,
            Start,
        )?;
        c.fill(
            [22., 105., 332., 42.],
            21.,
            if hot == Action::Connect {
                0x6975ff
            } else {
                0x525ee4
            },
        );
        c.text(
            if m.prefs.discord {
                "Manage connection"
            } else {
                "Connect Discord"
            },
            [22., 105., 332., 41.],
            14.,
            Bold,
            WHITE,
            Middle,
        )?;
    } else if !m.faces.is_empty() {
        let show = visible_faces(m);
        let count = show.len();
        let step = (317. / count as f32).min(62.);
        for (i, face) in show.into_iter().enumerate() {
            let x = PLAYER / 2. + (i as f32 - (count - 1) as f32 / 2.) * step;
            portrait(c, face, x, 104., (step * 0.40).min(21.))?;
            c.text(
                &face.person.name,
                [x - step / 2., 127., step, 18.],
                11.,
                Medium,
                if face.person.active { 0x60ee9c } else { GRAY },
                Middle,
            )?;
        }
        let label = if v.speakers.is_empty() {
            "Listening".into()
        } else {
            format!("Speaking   {}", v.speakers.join(", "))
        };
        c.text(
            &label,
            [18., 146., 340., 22.],
            12.5,
            Bold,
            if v.speakers.is_empty() {
                GRAY
            } else {
                0x60ee9c
            },
            Middle,
        )?;
    } else {
        let live = !v.speakers.is_empty();
        let label = if live {
            v.speakers.join(", ")
        } else if v.members > 0 {
            "No one speaking".into()
        } else if v.room.is_some() {
            "Speaker list unavailable".into()
        } else if active {
            "Waiting for room details".into()
        } else {
            "No active call".into()
        };
        c.fill(
            [20., 85., 336., 66.],
            21.,
            if live { 0x10251c } else { 0x19191c },
        );
        c.circle(53., 118., 20., tint, 0.12);
        c.text(
            "\u{e720}",
            [36., 102., 34., 32.],
            17.,
            Symbol,
            if live { tint } else { GRAY },
            Middle,
        )?;
        c.text(
            if live {
                "Speaking now"
            } else {
                "Voice activity"
            },
            [85., 96., 250., 20.],
            12.,
            Medium,
            if live { tint } else { GRAY },
            Start,
        )?;
        c.text(&label, [85., 114., 250., 26.], 16., Bold, WHITE, Start)?;
    }
    Ok(())
}

pub(crate) fn active_face(m: &Model) -> Option<&crate::discord::Face> {
    let first = m.voice.speakers.first();
    m.faces
        .iter()
        .filter(|f| f.person.active)
        .max_by_key(|f| (Some(&f.person.name) == first, (f.intensity * 100.) as u8))
}

fn voice_columns(width: f32, timer: f32) -> (f32, f32, f32) {
    // Keep the avatar, glow and name in separate columns even as names change.
    let label = 43.;
    let timer_start = width - 15. - timer;
    (label, (timer_start - label - 9.).max(1.), timer_start)
}

pub fn compact(c: &mut Canvas, m: &Model, f: Frame, target: Shape, time: &str) -> Result<()> {
    let (w, h) = (target.w, target.h);
    let cy = h * 0.5;
    if let Some(item) = m.local_center() {
        return item.draw(c, m, f, w, h);
    }
    match m.compact_activity() {
        Page::Compact if m.prefs.idle != Idle::Clock => {}
        page @ (Page::Battery | Page::Focus | Page::Shelf) => crate::tools_ui::compact(
            c,
            m,
            f,
            crate::tools::BAT
                + crate::tools::TOOL_PAGES
                    .iter()
                    .position(|v| *v == page)
                    .unwrap(),
            w,
            h,
        )?,
        Page::Lyrics => compact_lyrics(c, m, f, w, h)?,
        Page::Volume => crate::channels::compact(c, m, f, w, h)?,
        Page::Discord => {
            let v = &m.voice;
            let face = active_face(m);
            let title = face
                .map(|f| &f.person.name)
                .or(v.speakers.first())
                .or(v.room.as_ref())
                .map(String::as_str)
                .unwrap_or("Discord");
            let tint = if v.since.is_some() {
                0x56e093
            } else {
                0xa4abff
            };
            if let Some(face) = face {
                portrait(c, face, 21., cy, 10.)?;
            } else {
                c.circle(19., cy, 4., tint, 1.);
                if !v.speakers.is_empty() {
                    c.circle(19., cy, 8., tint, 0.25);
                }
            }
            let clock = elapsed_call(m, f);
            let timer = if clock.is_empty() {
                0.
            } else {
                let reserve = if clock.len() <= 5 { 39. } else { 62. };
                c.text_width(&clock, 12.5, Bold)?.max(reserve).min(96.)
            };
            let (left, space, right) = voice_columns(w, timer);
            c.clip([left, 0., space, h]);
            c.text(title, [left, 0., space, h], 13.5, Bold, WHITE, Start)?;
            c.unclip();
            if timer > 0. {
                c.text(&clock, [right, 0., timer, h], 12.5, Bold, tint, End)?;
            }
        }
        Page::Inbox if m.selection.is_some() => {
            c.text("\u{ea8f}", [9., 0., 30., h], 15., Symbol, 0x8dbfff, Middle)?;
            c.text(
                m.recent.front().map_or("All caught up", |n| n.app.as_str()),
                [43., 0., 107., h],
                13.,
                Bold,
                WHITE,
                Start,
            )?;
            if !m.recent.is_empty() {
                c.circle(w - 23., cy, 10., 0x2884ff, 1.);
                c.text(
                    &m.recent.len().to_string(),
                    [w - 33., 0., 20., h],
                    12.,
                    Bold,
                    WHITE,
                    Middle,
                )?;
            }
        }
        _ => c.text(time, [0., -0.5, w, h], 14., Bold, WHITE, Middle)?,
    }
    Ok(())
}

fn compact_lyrics(c: &mut Canvas, m: &Model, f: Frame, w: f32, h: f32) -> Result<()> {
    lyric_lines(c, m, f, w, h, 0.)
}

pub fn lyrics(c: &mut Canvas, m: &Model, f: Frame) -> Result<()> {
    lyric_lines(c, m, f, PLAYER, ACTIVITY_HEIGHT, 1.)
}

// Both ends of the transition use the same line, timestamp and text layout.
// The surrounding lines move out with the shell while the current one remains.
pub fn lyric_lines(c: &mut Canvas, m: &Model, f: Frame, w: f32, h: f32, open: f32) -> Result<()> {
    let Some(p) = &m.media else { return Ok(()) };
    let alpha = c.opacity;
    if open < 0.55 {
        c.opacity = alpha * (1. - open / 0.55);
        c.text(
            "\u{e8d6}",
            [9., 0., 30., h],
            15.,
            Symbol,
            p.track.color,
            Middle,
        )?;
    }
    if open > 0.82 {
        c.opacity = alpha * ((open - 0.82) / 0.18).min(1.);
        c.text(
            &p.track.title,
            [26., 13., w - 89., 29.],
            15.,
            Bold,
            p.track.color,
            Start,
        )?;
    }
    c.opacity = alpha;
    let left = 42. - 18. * open;
    let width = w - left - 18. - 6. * open;
    let lyrics = &m.lyrics;
    let lines = &lyrics.lines;
    if lines.is_empty() {
        let status = if lyrics.status.is_empty() {
            "No synced lyrics"
        } else {
            lyrics.status
        };
        c.text(
            status,
            [left, (h - 30.) / 2. - 21. * open, width, 30.],
            13. + 4. * open,
            Bold,
            WHITE,
            Middle,
        )?;
        if open > 0.9 {
            c.opacity = alpha * ((open - 0.9) * 10.).min(1.);
            c.text(
                "Lyrics settings",
                [16., 99., 344., 26.],
                14.,
                Medium,
                0x76b8ff,
                Middle,
            )?;
            c.opacity = alpha;
        }
        return Ok(());
    }
    let elapsed = p.elapsed(f.now);
    let index = lyrics.current(elapsed);
    let current = index.map_or(-1, |i| i as i32);
    let slide = index.map_or(0., |i| {
        (1. - ((elapsed - lines[i].0 as f64 / 1000.) / 0.32).clamp(0., 1.) as f32).powi(3)
    });
    let top = 3. + 38. * open;
    c.clip([left, top, width, (h - top - 3. - 24. * open).max(1.)]);
    for delta in -1..=1 {
        let i = current + delta;
        let emphasis = match delta {
            0 => 1. - slide,
            -1 => slide,
            _ => 0.,
        };
        let weight = emphasis + (1. - emphasis) * 0.45 * open;
        if weight < 0.003 {
            continue;
        }
        let (begin, line, end) = if i < 0 && delta == 0 {
            (0., "•••", 1.)
        } else if let Some((start, text)) = lines.get(i as usize) {
            (
                *start as f64 / 1000.,
                if text.is_empty() {
                    "•••"
                } else {
                    text.as_str()
                },
                lines
                    .get(i as usize + 1)
                    .map_or(p.duration, |next| next.0 as f64 / 1000.),
            )
        } else {
            continue;
        };
        let expanded = if line.chars().count() > 35 { 13. } else { 15. };
        let size = 14. + (expanded + 3. * emphasis - 14.) * open;
        let natural = c.text_width(line, size, Bold)?;
        let pan = ((elapsed - begin - 0.42) / (end - begin - 0.82).max(0.6)).clamp(0., 1.) as f32;
        let pan = pan * pan * (3. - 2. * pan);
        let x =
            left + (width - natural).max(0.) * 0.5 * (1. - open) - (natural - width).max(0.) * pan;
        let center = h * 0.5 + 4. * open + (delta as f32 + slide) * (25. + 12. * open);
        c.opacity = alpha * weight;
        if delta == 0 && i >= 0 {
            c.accent = lyrics.accent(
                i as usize,
                elapsed,
                p.duration,
                m.prefs.options.words,
                p.track.color,
            );
        }
        c.text(
            line,
            [x, center - 17., natural, 34.],
            size,
            Bold,
            WHITE,
            Start,
        )?;
    }
    c.unclip();
    c.opacity = alpha;
    Ok(())
}
pub fn dots(c: &Canvas, m: &Model, f: Frame) {
    let pages = m.pages();
    let Some(index) = pages.iter().position(|p| *p == m.page) else {
        return;
    };
    if pages.len() < 2 {
        return;
    }
    let spacing = 13.;
    let first = f.shape.w / 2. - (pages.len() - 1) as f32 * spacing * 0.5;
    let y = m.base_shape(m.page).h.min(f.shape.h) - 14.;
    for i in 0..pages.len() {
        c.circle(first + spacing * i as f32, y, 2., 0x434348, 1.);
    }
    let old = f
        .previous
        .and_then(|p| pages.iter().position(|v| *v == p))
        .unwrap_or(index) as f32;
    let pos = old + (index as f32 - old) * f.content;
    let width = 10. + 5. * (1. - (2. * f.content - 1.).abs());
    c.fill(
        [first + pos * spacing - width / 2., y - 2., width, 4.],
        2.5,
        0xe1e1e5,
    );
}
#[test]
fn name_stays_clear_of_speaking_ring_and_timer() {
    for timer in [0., 39., 62., 96.] {
        let (left, space, right) = voice_columns(216., timer);
        assert!(left >= 21. + 10. + 5. + 7.);
        assert!(left + space + 9. <= right && right + timer <= 201.);
    }
    let mut m = Model::new(Preferences::default());
    m.faces = crate::fixtures::faces();
    m.faces[1].person.active = true;
    m.voice.speakers = vec!["Kai".into(), "Sam".into()];
    assert_eq!(active_face(&m).unwrap().person.name, "Kai");
}
