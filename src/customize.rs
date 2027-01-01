//! Settings pages for the activity order, hardware and Discord.
use crate::{
    graphics::{Align::*, Canvas, Font::*, GRAY, WHITE},
    model::*,
    options::*,
};
use windows::core::Result;
const BLUE: u32 = 0x83bdff;
pub fn hit(tab: u8, x: f32, y: f32) -> Action {
    if !(17.0..363.).contains(&x) {
        return Action::None;
    }
    match tab {
        6 => crate::tools_ui::settings_hit(x, y),
        7 => crate::voice_clock::hit(x, y),
        3 if (102.0..366.).contains(&y) => {
            let i = ((y - 102.) / 33.) as usize;
            match x as i32 {
                202..=242 => Action::PageEdit(i, -1),
                243..=285 => Action::PageEdit(i, 1),
                286..=360 | 18..=201 => Action::PageEdit(i, 0),
                _ => Action::None,
            }
        }
        3 if (368.0..410.).contains(&y) => Action::ResetPages,
        4 if (96.0..346.).contains(&y) => Action::Device(((y - 96.) / 50.) as usize),
        4 if (359.0..403.).contains(&y) => {
            if x < 74. {
                Action::AudioList(-1)
            } else if x > 304. {
                Action::AudioList(1)
            } else {
                Action::DefaultAudio
            }
        }
        5 if (189.0..235.).contains(&y) && x >= 252. => Action::PasteId,
        5 if (252.0..298.).contains(&y) => {
            if x > 269. {
                Action::Link(false)
            } else {
                Action::Link(true)
            }
        }
        5 if (340.0..384.).contains(&y) => {
            if x < 190. {
                Action::Portal
            } else {
                Action::Guide
            }
        }
        _ => Action::None,
    }
}
pub fn open(portal: bool) {
    let guide = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|root| root.join("DISCORD.md")))
        .filter(|p| p.is_file());
    let url = if portal {
        "https://discord.com/developers/applications".to_owned()
    } else {
        guide
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "https://docs.discord.com/developers/topics/rpc".into())
    };
    let target: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::core::w!("open"),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        );
    }
}
fn button(c: &mut Canvas, b: [f32; 4], text: &str, active: bool, tint: u32) -> Result<()> {
    c.fill(b, b[3] * 0.5, if active { 0x344760 } else { 0x1c2430 });
    c.text(text, b, 12.5, Bold, tint, Middle)
}
pub fn draw(c: &mut Canvas, m: &Model, hot: Action) -> Result<()> {
    if m.tab == 6 {
        return crate::tools_ui::settings(c, m, hot);
    }
    if m.tab == 7 {
        return crate::voice_clock::draw(c, m, hot);
    }
    let prefs = m.prefs.options;
    let label = match m.tab {
        3 => "Pages",
        4 => "Audio devices",
        _ => "Discord voice",
    };
    c.text(label, [24., 51., 230., 31.], 19., Bold, WHITE, Start)?;
    match m.tab {
        3 => {
            c.text(
                match hot {
                    Action::PageEdit(i, 0) if i < 8 => match prefs.order[i] {
                        CALL => "Auto shows Discord during a voice call.",
                        5 => "Auto shows battery alerts and pinned status.",
                        6 => "Auto shows a timer once you start it in Tools.",
                        7 => "Auto shows the shelf when it holds files.",
                        LYRICS => "Lyrics are available with Spotify playback.",
                        _ => "Click to show or hide this page.",
                    },
                    _ => "Auto shows a page only while it’s active.",
                },
                [24., 79., 333., 21.],
                12.,
                Medium,
                GRAY,
                Start,
            )?;
            c.fill([17., 102., 346., 264.], 18., 0x19191c);
            for (i, id) in prefs.order.into_iter().enumerate() {
                let y = 102. + i as f32 * 33.;
                if i > 0 {
                    c.fill([58., y, 289., 0.5], 0., 0x313134);
                }
                let on = prefs.visible[id];
                let color = if on { WHITE } else { GRAY };
                let (symbol, accent) = [
                    ("\u{e8d6}", 0xff7095),
                    ("\u{e8fd}", 0xc69cff),
                    ("\u{e720}", 0x919eff),
                    ("\u{ea8f}", 0xff805c),
                    ("\u{e767}", 0x7acbff),
                    ("\u{e83f}", 0x62e89d),
                    ("\u{e916}", 0xffbb5a),
                    ("\u{e8da}", 0x69b5ff),
                ][id];
                let tile = [28., y + 5.5, 22., 22.];
                let opacity = c.opacity;
                c.opacity *= if on { 0.15 } else { 0.045 };
                c.fill(tile, 6.5, accent);
                c.opacity = opacity;
                c.text(
                    symbol,
                    tile,
                    13.,
                    Symbol,
                    if on { accent } else { GRAY },
                    Middle,
                )?;
                c.text(
                    if id < 5 {
                        TITLES[id]
                    } else {
                        crate::tools::LABELS[id - 5]
                    },
                    [60., y, 140., 33.],
                    14.,
                    Bold,
                    color,
                    Start,
                )?;
                for (x, icon, step) in [(222., "\u{e70e}", -1), (264., "\u{e70d}", 1)] {
                    let valid = (i != 0 || step > 0) && (i != 7 || step < 0);
                    if hot == Action::PageEdit(i, step) && valid {
                        c.circle(x, y + 16.5, 15., WHITE, 0.09)
                    }
                    c.text(
                        icon,
                        [x - 16., y, 32., 33.],
                        13.,
                        Symbol,
                        if valid { BLUE } else { 0x505055 },
                        Middle,
                    )?;
                }
                let (mode, ink, background) = if !on {
                    ("Off", GRAY, 0x2b2b2e)
                } else if prefs.automatic[id] {
                    ("Auto", 0x84bdff, 0x1a304b)
                } else {
                    ("On", 0x75e6a4, 0x19362b)
                };
                let button = [290., y + 5.5, 61., 22.];
                c.fill(button, 11., background);
                if hot == Action::PageEdit(i, 0) {
                    c.border(button, 11., ink, 0.62, 1.);
                }
                c.text(mode, button, 12., Bold, ink, Middle)?;
            }
            button(
                c,
                [95., 372., 190., 34.],
                "Restore defaults",
                hot == Action::ResetPages,
                BLUE,
            )?;
        }
        4 => {
            let mixer = &m.devices;
            let start = m.device_start;
            let count = mixer.devices.len();
            c.text(
                &format!("{} / {}", 1 + start / 5, count.div_ceil(5).max(1)),
                [264., 50., 86., 32.],
                13.,
                Bold,
                GRAY,
                End,
            )?;
            c.text(
                "Select devices to control on the Volume page.",
                [24., 73., 337., 22.],
                12.,
                Medium,
                GRAY,
                Start,
            )?;
            if count == 0 {
                c.text(
                    "No active devices",
                    [20., 157., 340., 30.],
                    14.,
                    Medium,
                    GRAY,
                    Middle,
                )?
            }
            for (i, d) in mixer.devices.iter().skip(start).take(5).enumerate() {
                let y = 96. + i as f32 * 50.;
                c.fill(
                    [17., y + 1., 346., 47.],
                    14.,
                    if hot == Action::Device(i) {
                        0x252737
                    } else if d.selected {
                        0x152235
                    } else {
                        0x19191c
                    },
                );
                let tint = if d.selected { BLUE } else { GRAY };
                c.text(
                    if d.input { "\u{e720}" } else { "\u{e995}" },
                    [25., y, 29., 49.],
                    16.,
                    Symbol,
                    tint,
                    Middle,
                )?;
                c.text(&d.name, [59., y + 2., 252., 25.], 13.5, Bold, WHITE, Start)?;
                let sub = format!(
                    "{}{}   ·   {}",
                    if d.input { "Input" } else { "Output" },
                    if d.default { "   ·   Default" } else { "" },
                    if d.volume.muted {
                        "Muted".into()
                    } else {
                        format!("{}%", d.volume.level)
                    }
                );
                c.text(&sub, [59., y + 23., 250., 21.], 11.5, Medium, tint, Start)?;
                c.circle(334., y + 24., 10., tint, if d.selected { 1. } else { 0.28 });
                if d.selected {
                    c.text(
                        "\u{e73e}",
                        [322., y, 24., 48.],
                        11.,
                        Symbol,
                        0x0d1b2a,
                        Middle,
                    )?
                }
            }
            for (x, icon, dir) in [(20., "\u{e76b}", -1), (308., "\u{e76c}", 1)] {
                let valid = if dir < 0 {
                    start > 0
                } else {
                    start + 5 < count
                };
                c.text(
                    icon,
                    [x, 358., 52., 40.],
                    15.,
                    Symbol,
                    if valid { BLUE } else { 0x46464a },
                    Middle,
                )?;
            }
            button(
                c,
                [79., 360., 222., 36.],
                if mixer.follow {
                    "Following default output"
                } else {
                    "Use default output"
                },
                hot == Action::DefaultAudio,
                BLUE,
            )?;
        }
        _ => {
            let enabled = m.prefs.discord;
            let configured = prefs.client_id != 0;
            let status = if !m.setup_message.is_empty() {
                m.setup_message
            } else if !configured {
                "Application ID required"
            } else if !enabled {
                "Ready to connect"
            } else {
                m.voice.status
            };
            let tint = if m.voice.connected {
                0x4ade85
            } else {
                0xffbd62
            };
            c.circle(31., 96., 4., tint, 1.);
            c.text(status, [44., 83., 309., 26.], 13., Bold, tint, Start)?;
            c.fill([17., 117., 346., 121.], 18., 0x19191c);

            let connected = enabled && m.voice.connected;
            if connected {
                let v = &m.voice;
                c.text(
                    v.room.as_deref().unwrap_or("Ready for a call"),
                    [33., 125., 312., 26.],
                    16.,
                    Bold,
                    WHITE,
                    Start,
                )?;
                if v.room.is_some() {
                    let detail = if v.speakers.is_empty() {
                        format!("{} in voice  ·  Listening", v.members)
                    } else {
                        format!(
                            "{} in voice  ·  Speaking  {}",
                            v.members,
                            v.speakers.join(", ")
                        )
                    };
                    c.text(
                        &detail,
                        [33., 151., 311., 21.],
                        12.5,
                        Medium,
                        if v.speakers.is_empty() {
                            GRAY
                        } else {
                            0x60ee9c
                        },
                        Start,
                    )?;
                    for (i, face) in crate::panels::visible_faces(m).into_iter().enumerate() {
                        crate::panels::portrait(c, face, 52. + i as f32 * 46., 202., 17.5)?;
                    }
                } else {
                    c.text(
                        "Join a voice channel in Discord.",
                        [33., 156., 310., 24.],
                        13.,
                        Medium,
                        GRAY,
                        Start,
                    )?;
                    c.text(
                        "Participants will appear here.",
                        [33., 181., 310., 24.],
                        13.,
                        Medium,
                        GRAY,
                        Start,
                    )?;
                }
            } else {
                c.text(
                    if configured {
                        "1   Open Discord desktop and sign in."
                    } else {
                        "1   Copy your app ID from the portal."
                    },
                    [30., 122., 325., 29.],
                    13.,
                    Medium,
                    WHITE,
                    Start,
                )?;
                c.text(
                    if configured {
                        "2   Approve access in Discord."
                    } else {
                        "2   Paste it here, then connect."
                    },
                    [30., 148., 325., 29.],
                    13.,
                    Medium,
                    WHITE,
                    Start,
                )?;
                c.fill([30., 182., 320., 0.7], 0., 0x37373e);
                let id = if configured {
                    prefs.client_id.to_string()
                } else {
                    "Application ID".into()
                };
                c.text(
                    &id,
                    [30., 190., 216., 39.],
                    13.,
                    Medium,
                    if configured { WHITE } else { GRAY },
                    Start,
                )?;
                if !enabled {
                    button(
                        c,
                        [255., 194., 95., 31.],
                        "Paste ID",
                        hot == Action::PasteId,
                        BLUE,
                    )?;
                }
            }
            button(
                c,
                [18., 253., if enabled { 244. } else { 344. }, 41.],
                if connected {
                    "View voice activity"
                } else if enabled {
                    "Reconnect"
                } else {
                    "Connect Discord"
                },
                hot == Action::Link(true) || hot == Action::Side(CALL),
                if configured { BLUE } else { GRAY },
            )?;
            if enabled {
                button(
                    c,
                    [268., 253., 94., 41.],
                    "Disconnect",
                    hot == Action::Link(false),
                    0xff928b,
                )?;
            }
            c.text(
                if connected {
                    "Disconnecting keeps your call running."
                } else {
                    "RPC access requires an eligible app or tester."
                },
                [17., 303., 346., 24.],
                12.,
                Medium,
                GRAY,
                Middle,
            )?;
            button(
                c,
                [18., 341., 167., 36.],
                "Developer Portal",
                hot == Action::Portal,
                BLUE,
            )?;
            button(
                c,
                [195., 341., 167., 36.],
                "Setup guide",
                hot == Action::Guide,
                BLUE,
            )?;
            c.text(
                "Never paste an account token or a client secret.",
                [14., 385., 352., 25.],
                11.8,
                Medium,
                GRAY,
                Middle,
            )?;
        }
    }
    Ok(())
}
