//! Synthetic artwork and metadata. No user media is played or saved.
use crate::{
    media::{Playback, Track},
    model::Logo,
};
use std::{sync::Arc, time::Instant};

pub fn faces() -> Vec<crate::discord::Face> {
    ["Sam", "Kai", "Alex", "Jo"]
        .into_iter()
        .map(|name| crate::discord::Face {
            intensity: if name == "Sam" { 1. } else { 0. },
            person: crate::discord::Participant {
                id: name.into(),
                path: None,
                name: name.into(),
                active: name == "Sam",
                avatar: None,
            },
        })
        .collect()
}
pub fn sample() -> Playback {
    let mut bgra = Vec::new();
    for y in 0..160 {
        for x in 0..160 {
            let (x, y) = (x as f32 / 160., y as f32 / 160.);
            let sun = ((x - 0.61).powi(2) + (y - 0.41).powi(2)).sqrt();
            let mut c = if sun < 0.21 {
                [255., 225., 162.]
            } else {
                [120. + y * 215., 55. + y * 106., 160. - y * 98.]
            };
            for i in 0..7 {
                let k = i as f32;
                if y > 0.48
                    + k * 0.077
                    + 0.083 * (x * 5.8 + k * 0.8).sin()
                    + 0.026 * (x * 15. + k * 0.7).sin()
                {
                    c = [241. - 36. * k, 101. - 15. * k, 90. - 7. * k];
                }
            }
            bgra.extend([c[2] as u8, c[1] as u8, c[0] as u8, 255]);
        }
    }
    Playback {
        track: Arc::new(Track {
            source: "Spotify",
            album: String::new(),
            title: "Afterglow".into(),
            artist: "Sunset Studies".into(),
            art: Some(Arc::new(Logo {
                width: 160,
                height: 160,
                bgra,
            })),
            color: 0xff8866,
        }),
        playing: true,
        toggle: true,
        previous: true,
        next: true,
        seek: true,
        duration: 224.,
        position: 83.,
        sampled: Instant::now(),
        rate: 1.,
        start: 0,
    }
}

#[test]
fn interaction() {
    use crate::{media::Command, model::*};
    let mut m = Model::new(Preferences {
        hide: true,
        style: Style::Notch,
        ..Default::default()
    });
    m.prefs.options.layouts[crate::options::ALERT] = crate::options::Mode::Merge;
    assert!(m.is_quiet());
    m.media = Some(sample());
    m.reveal(Instant::now());
    assert!(!m.is_quiet());
    m.expand();
    assert_eq!(m.page, Page::Player);
    assert_eq!(m.hit(WIDTH / 2., 131.), Action::Transport(Command::Toggle));
    assert_eq!(
        m.hit(WIDTH / 2., 92.),
        Action::Transport(Command::Seek(5000))
    );
    assert_eq!(m.seek_at(-100.), 0);
    assert_eq!(m.seek_at(1000.), 10000);
    m.media.as_mut().unwrap().next = false;
    assert_eq!(m.hit(WIDTH / 2. + 71., 131.), Action::None);
    m.receive(Notice::example("09:41".into()));
    assert_eq!(m.page, Page::Player);
    m.close();
    assert_eq!(m.page, Page::Banner);
    m.close();
    m.media.as_mut().unwrap().playing = false;
    m.expire_reveal(Instant::now() + LIFETIME);
    assert!(m.is_quiet());
    m.expand();
    assert_eq!(m.page, Page::Player);
}

#[test]
#[ignore = "creates a temporary silent Windows media session"]
fn windows_media_round_trip() -> windows::core::Result<()> {
    use crate::media::{Command, Player};
    use std::{
        ptr::{null, null_mut},
        sync::mpsc,
        time::Duration,
    };
    use windows::{
        Foundation::{TimeSpan, TypedEventHandler},
        Media::{
            MediaPlaybackStatus, MediaPlaybackType, Playback::MediaPlayer,
            PlaybackPositionChangeRequestedEventArgs as Seeked,
            SystemMediaTransportControls as Controls, SystemMediaTransportControlsButton as Button,
            SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
            SystemMediaTransportControlsTimelineProperties as Timeline,
        },
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference},
        Win32::System::WinRT::*,
    };
    use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            w!("STATIC"),
            w!("Glint media test"),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        )
    };
    let bridge = Player::start(hwnd);
    let player = MediaPlayer::new()?;
    player.CommandManager()?.SetIsEnabled(false)?;
    let controls = player.SystemMediaTransportControls()?;
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    let (tx, rx) = mpsc::channel();
    let buttons = controls.ButtonPressed(&TypedEventHandler::<Controls, Pressed>::new(
        move |_, args| {
            if let Some(a) = args.as_ref() {
                let _ = tx.send(a.Button()?);
            }
            Ok(())
        },
    ))?;
    let (tx, seek_rx) = mpsc::channel();
    let positions = controls.PlaybackPositionChangeRequested(&TypedEventHandler::<
        Controls,
        Seeked,
    >::new(move |_, args| {
        if let Some(a) = args.as_ref() {
            let _ = tx.send(a.RequestedPlaybackPosition()?.Duration);
        }
        Ok(())
    }))?;
    let display = controls.DisplayUpdater()?;
    display.SetType(MediaPlaybackType::Music)?;
    let sample = sample();
    let original = sample.track.art.as_ref().unwrap();
    let mut data = original.bgra.clone();
    for b in data.as_chunks_mut::<4>().0 {
        b.swap(0, 2);
    }
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 160, 160);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&data)
            .unwrap();
    }
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(&png)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let img = RandomAccessStreamReference::CreateFromStream(&stream)?;
    display.SetThumbnail(&img)?;
    let title = format!("Glint test {}", std::process::id());
    let music = display.MusicProperties()?;
    music.SetTitle(&title.clone().into())?;
    music.SetArtist(&"Glint test artist".into())?;
    display.Update()?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    let timeline = Timeline::new()?;
    let secs = |s: i64| TimeSpan {
        Duration: s * 10_000_000,
    };
    timeline.SetStartTime(secs(0))?;
    timeline.SetMinSeekTime(secs(0))?;
    timeline.SetEndTime(secs(224))?;
    timeline.SetMaxSeekTime(secs(224))?;
    timeline.SetPosition(secs(83))?;
    controls.UpdateTimelineProperties(&timeline)?;
    let start = Instant::now();
    let mut ready = None;
    while start.elapsed() < Duration::from_secs(8) {
        if let Some(Some(p)) = bridge.latest()
            && p.track.title == title
            && p.playing
        {
            println!(
                "Test session found, artwork {}, duration {}, seek {}",
                p.track.art.is_some(),
                p.duration,
                p.seek
            );
            if p.track.art.is_some() && p.duration > 0. && p.toggle && p.next && p.previous {
                ready = Some(p);
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let p = ready.expect("No active test session with metadata");
    assert_eq!(p.track.artist, "Glint test artist");
    assert_eq!(p.duration, 224.);
    assert_eq!(p.track.art.as_ref().unwrap().width, 160);
    for (cmd, expected) in [
        (Command::Previous, Button::Previous),
        (Command::Next, Button::Next),
        (Command::Toggle, Button::Pause),
    ] {
        bridge.command(&p, cmd);
        let button = rx
            .recv_timeout(Duration::from_secs(3))
            .expect("No button received");
        assert_eq!(button, expected);
    }
    if p.seek {
        bridge.command(&p, Command::Seek(5000));
        assert_eq!(
            seek_rx.recv_timeout(Duration::from_secs(3)).unwrap(),
            secs(112).Duration
        );
    }
    controls.SetPlaybackStatus(MediaPlaybackStatus::Paused)?;
    controls.RemoveButtonPressed(buttons)?;
    controls.RemovePlaybackPositionChangeRequested(positions)?;
    controls.SetIsEnabled(false)?;
    player.Close()?;
    drop(bridge);
    unsafe {
        DestroyWindow(hwnd);
    }
    Ok(())
}

#[test]
#[ignore = "run with --release on a Windows desktop while Glint is closed"]
fn measure_overlay_frames() -> windows::core::Result<()> {
    use crate::{model::*, motion::Motion, window};
    use std::{ptr::null_mut, time::Duration};
    use windows::Win32::System::WinRT::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    let hwnd = window::create(false)?.expect("Exit Glint before measuring it");
    let mut surface = window::Surface::new(hwnd)?;
    let pacer = window::Pacer::new();
    let mut m = Model::new(Preferences {
        style: Style::Island,
        hide: false,
        ..Default::default()
    });
    m.media = Some(sample());
    let mut motion = Motion::new(&m);
    surface.draw(
        hwnd,
        &m,
        motion.sample(&m, Instant::now()),
        Action::None,
        "09:41",
    )?;
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    for dest in [Page::Player, Page::Compact, Page::Player, Page::Compact] {
        m.page = dest;
        motion.retarget(dest);
        let start = Instant::now();
        let mut next = start;
        let mut last = start;
        let mut renders = vec![];
        let mut gaps = vec![];
        while start.elapsed() < Duration::from_millis(480) {
            let mut msg = MSG::default();
            unsafe {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            let now = Instant::now();
            if now < next {
                pacer.wait(next - now);
                continue;
            }
            surface.draw(hwnd, &m, motion.sample(&m, now), Action::None, "09:41")?;
            renders.push(now.elapsed().as_micros());
            if last != start {
                gaps.push(now.duration_since(last).as_micros());
            }
            last = now;
            if now.duration_since(next) < pacer.interval / 2 {
                next += pacer.interval;
            } else {
                next = now + pacer.interval;
            }
        }
        renders.sort_unstable();
        gaps.sort_unstable();
        println!(
            "{dest:?}: frame target {:?}, draws {}, render p50 {}us p95 {}us, frame interval p50 {}us p95 {}us",
            pacer.interval,
            renders.len(),
            renders[renders.len() / 2],
            renders[95 * renders.len() / 100],
            gaps[gaps.len() / 2],
            gaps[95 * gaps.len() / 100]
        );
    }
    unsafe {
        DestroyWindow(hwnd);
    }
    Ok(())
}

#[test]
fn carousel_and_adaptive_notifications() {
    use crate::model::*;
    let mut m = Model::new(Preferences::default());
    m.prefs.options.automatic = [false; 8];
    m.prefs.options.layouts[crate::options::ALERT] = crate::options::Mode::Merge;
    m.media = Some(sample());
    m.expand();
    let origin = m.shape();
    m.receive(Notice::example("09:41".into()));
    assert_eq!(m.page, Page::Player);
    assert_eq!(m.shape().w, origin.w);
    assert_eq!(m.shape().h, origin.h + 80.);
    m.advance(std::time::Duration::from_secs(6), false);
    assert_eq!(m.page, Page::Player);
    assert_eq!(m.shape().h, origin.h);
    for p in [
        Page::Lyrics,
        Page::Volume,
        Page::Discord,
        Page::Inbox,
        Page::Battery,
        Page::Focus,
        Page::Shelf,
        Page::Player,
    ] {
        m.scroll(1);
        assert_eq!(m.page, p);
        if p == Page::Volume {
            assert!(m.shape().w < origin.w && m.shape().h < origin.h);
        } else {
            assert_eq!((m.shape().w, m.shape().h), (origin.w, origin.h));
        }
    }
    m.scroll(-1);
    assert_eq!(m.page, Page::Shelf);
    m.page = Page::Volume;
    assert_eq!(m.volume_at(m.shape().left() + 173.), 50);
    assert_eq!(m.volume_at(0.), 0);
    assert_eq!(m.volume_at(WIDTH), 100);
}

/// Capture only synthetic, off-screen UI frames, with no audio or system input.
#[test]
#[ignore = "optional silent preview using ffmpeg on PATH"]
fn transport_preview() -> windows::core::Result<()> {
    render_video(false)
}
#[test]
#[ignore = "optional silent preview using ffmpeg on PATH"]
fn activities_preview() -> windows::core::Result<()> {
    render_video(true)
}
fn render_video(activities: bool) -> windows::core::Result<()> {
    use crate::{graphics::Canvas, media::Command, model::*, motion::Frame, view};
    use std::{
        io::Write,
        process::{Command as Exec, Stdio},
        time::Duration,
    };
    use windows::Win32::System::WinRT::*;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let mut canvas = Canvas::new(2.)?;
    let height = 432;
    let mut pixels = vec![0; (canvas.width * canvas.height * 4) as usize];
    let mut m = Model::new(Preferences {
        style: Style::Island,
        hide: false,
        ..Default::default()
    });
    m.devices.devices = vec![crate::audio::Device {
        id: "speakers".into(),
        name: "Studio speakers".into(),
        selected: true,
        volume: crate::audio::Volume {
            level: 64,
            muted: false,
        },
        ..Default::default()
    }];
    m.devices.active = "speakers".into();
    let first = sample();
    let mut art = first.track.art.as_ref().unwrap().as_ref().clone();
    for px in art.bgra.as_chunks_mut::<4>().0 {
        let [b, g, r, _] = *px;
        *px = [r, (g as u16 + b as u16 / 3).min(255) as u8, b / 2, 255];
    }
    let second = Playback {
        track: Arc::new(Track {
            title: "Blue Hour".into(),
            artist: "Evening Studies".into(),
            source: "Spotify",
            album: String::new(),
            art: Some(Arc::new(art)),
            color: 0x60bbee,
        }),
        position: 0.,
        duration: 192.,
        ..first.clone()
    };
    m.volume = Some(crate::audio::Volume {
        level: 64,
        muted: false,
    });
    m.media = Some(first.clone());
    m.page = Page::Player;
    let mut animation = crate::motion::Motion::new(&m);
    if activities {
        m.lyrics.lines = vec![
            (0, "One line at a time".into()),
            (82000, "This is the current line".into()),
            (85700, "Follow along in the island".into()),
            (88000, "Back to the expanded view".into()),
        ];
        m.prefs.discord = true;
        m.faces = faces();
        m.voice = crate::discord::Voice {
            room: Some("Studio".into()),
            speakers: vec!["Sam".into()],
            members: 4,
            since: Some(Instant::now() - Duration::from_secs(740)),
            connected: true,
            ..Default::default()
        };
    }
    let mut encoder = Exec::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "-s",
            if activities { "1408x432" } else { "896x432" },
            "-r",
            "60",
            "-i",
            "pipe:0",
            "-an",
            "-c:v",
            "libx264",
            "-threads",
            "3",
            "-preset",
            "fast",
            "-crf",
            "14",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            "-y",
            if activities {
                "target/Activities.mp4"
            } else {
                "target/Track-switch.mp4"
            },
        ])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let result = (|| -> windows::core::Result<()> {
        let mut input = encoder.stdin.take().unwrap();
        let start = Instant::now();
        m.media.as_mut().unwrap().sampled = start;
        for i in 0..if activities { 1000 } else { 210 } {
            let now = start + Duration::from_secs_f64(i as f64 / 60.);
            if activities {
                let was = m.page;
                match i {
                    40 | 249 | 292 => {
                        m.scroll(1);
                        m.direction = 1.;
                    }
                    102 | 360 => {
                        m.close();
                        m.direction = 0.;
                    }
                    202 => {
                        m.expand();
                        m.direction = 0.;
                    }
                    299 => {
                        m.voice.speakers = vec!["Kai".into()];
                        m.faces[0].person.active = false;
                        m.faces[1].person.active = true;
                    }
                    364 => {
                        m.selection = Some(Page::Player);
                        m.privacy = [true, true];
                    }
                    397 => {
                        m.prefs.options.layouts[crate::options::LYRICS] =
                            crate::options::Mode::Full;
                    }
                    432 => {
                        m.flash = Some((crate::options::COPY, now));
                    }
                    476 => {
                        m.flash = None;
                    }
                    495 => {
                        m.prefs.options.layouts[crate::options::LYRICS] = crate::options::Mode::Off;
                        m.privacy = [false; 2];
                    }
                    521 => {
                        m.receive(Notice::example("09:41".into()));
                    }
                    615 => {
                        m.close();
                        m.tools.timer.action(0, m.prefs.options.tools, now);
                        m.prefs.options.layouts[crate::tools::FOCUS] = crate::options::Mode::Full;
                    }
                    655 => m.peek(crate::tools::FOCUS),
                    727 => m.close(),
                    760 => {
                        m.tools.power = crate::tools::Power {
                            ac: Some(true),
                            charging: true,
                            percent: Some(72),
                            ..Default::default()
                        };
                        m.tools.alert_until = Some(now + Duration::from_secs(4));
                        m.tools.timer = Default::default();
                    }
                    795 => m.peek(crate::tools::BAT),
                    862 => m.close(),
                    885 => {
                        m.tools.alert_until = None;
                        m.tools
                            .shelf
                            .add(vec!["Sunset.png".into(), "Notes.pdf".into()], 6);
                        m.tools
                            .shelf
                            .previews
                            .insert("Sunset.png".into(), first.track.art.clone());
                    }
                    919 => m.peek(crate::tools::FILES),
                    978 => m.close(),
                    559 => {
                        m.receive(Notice {
                            title: "Second notification".into(),
                            body: "The latest alert appears immediately.".into(),
                            ..Notice::example("09:41".into())
                        });
                        if let Some((_, when)) = &mut m.replaced {
                            *when = now;
                        }
                    }
                    _ => {}
                }
                for face in &mut m.faces {
                    let target = if face.person.active { 1. } else { 0. };
                    face.intensity += (target - face.intensity) * 0.21;
                }
                if m.page != was || [364, 397, 432, 476, 495, 615, 760, 885].contains(&i) {
                    animation.retarget_at(m.page, now);
                }
            }
            if !activities && (i == 42 || i == 126) {
                m.press = Some((
                    if i == 42 {
                        Command::Next
                    } else {
                        Command::Previous
                    },
                    now,
                ));
            }
            if !activities && (i == 47 || i == 131) {
                let mut next = if i == 47 {
                    second.clone()
                } else {
                    first.clone()
                };
                next.sampled = now;
                next.position = 0.;
                let old = m.media.replace(next).unwrap();
                m.change = Some(TrackChange {
                    old: old.track,
                    direction: if i == 47 { 1. } else { -1. },
                    started: now,
                });
            }
            if m.change
                .as_ref()
                .is_some_and(|sw| now.duration_since(sw.started).as_secs_f32() > 0.43)
            {
                m.change = None;
            }
            if m.press
                .is_some_and(|(_, t)| now.duration_since(t).as_secs_f32() > 0.32)
            {
                m.press = None;
            }
            let hot = if activities {
                Action::None
            } else if (38..62).contains(&i) {
                Action::Transport(Command::Next)
            } else if (122..146).contains(&i) {
                Action::Transport(Command::Previous)
            } else {
                Action::None
            };
            if activities && (366..397).contains(&i) {
                let d = (i as f32 - 381.).abs() * 3. + 19.;
                let shape = m.shape();
                m.magnet(
                    Some((shape.left() + shape.w + d, shape.y + shape.h * 0.5)),
                    1. / 60.,
                );
            } else if activities {
                m.magnet(None, 1. / 60.);
            }
            let mut frame = if activities {
                animation.sample(&m, now)
            } else {
                Frame::target(&m, now, 0.)
            };
            frame.shape.y = 15.;
            view::render(&mut canvas, &m, frame, hot, "09:41", &mut pixels)?;
            let row = canvas.width as usize * 4;
            let width = if activities { 1408 } else { 896 };
            let inset = (row - width * 4) / 2;
            let mut visible = Vec::with_capacity(height * width * 4);
            for scanline in pixels.chunks_exact(row).take(height) {
                visible.extend_from_slice(&scanline[inset..inset + width * 4]);
            }
            for px in visible.as_chunks_mut::<4>().0 {
                let a = 255 - px[3];
                for (channel, bg) in px[..3].iter_mut().zip([237u16, 225, 217]) {
                    *channel = channel.saturating_add((bg * a as u16 / 255) as u8);
                }
                px[3] = 255;
            }
            input.write_all(&visible)?;
        }
        Ok(())
    })();
    let status = encoder.wait().unwrap();
    result?;
    assert!(status.success());
    Ok(())
}
#[test]
fn returns_to_chosen_activity_after_interruptions() {
    use crate::model::*;
    for style in [Style::Notch, Style::Island] {
        let mut m = Model::new(Preferences {
            style,
            ..Default::default()
        });
        m.prefs.options.automatic = [false; 8];
        m.media = Some(sample());
        m.expand();
        m.scroll(1);
        assert_eq!(m.page, Page::Lyrics);
        m.close();
        assert_eq!(m.activity(), Page::Lyrics);
        assert_eq!(m.shape().w, 302.);
        m.receive(Notice::example("09:41".into()));
        m.advance(LIFETIME, false);
        assert_eq!(m.page, Page::Compact);
        assert_eq!(m.activity(), Page::Lyrics);
        m.page = Page::Hud;
        m.close();
        m.expand();
        assert_eq!(m.page, Page::Lyrics);
        for page in [
            Page::Volume,
            Page::Discord,
            Page::Inbox,
            Page::Battery,
            Page::Focus,
            Page::Shelf,
            Page::Player,
        ] {
            m.scroll(1);
            assert_eq!(m.page, page);
            m.close();
            assert_eq!(m.activity(), page);
            m.expand();
            assert_eq!(m.page, page);
        }
        m.scroll(1);
        m.close();
        Arc::get_mut(&mut m.media.as_mut().unwrap().track)
            .unwrap()
            .source = "Chrome";
        assert_eq!(m.activity(), Page::Player);
    }
}

#[test]
fn zoom_keeps_tap_targets_aligned() {
    use crate::model::*;
    for size in [MIN_SIZE, 100, 122, MAX_SIZE] {
        for style in [Style::Notch, Style::Island] {
            let mut m = Model::new(Preferences {
                size,
                style,
                ..Default::default()
            });
            m.media = Some(sample());
            m.expand();
            let shape = m.shape();
            let physical_x = WIDTH / 2. + 71. * size as f32 / 100.;
            let (x, y) = m.point(physical_x, (shape.y + 137.) * size as f32 / 100.);
            assert_eq!(m.hit(x, y), Action::Transport(crate::media::Command::Next));
            m.page = Page::Settings;
            assert_eq!(m.zoom(), 1.);
            let x = m.shape().left() + SIZE_LEFT;
            assert_eq!(m.hit(x, m.shape().y + 170.), Action::Size(MIN_SIZE));
            assert_eq!(m.size_at(x + SIZE_WIDTH), MAX_SIZE);
            assert_eq!(m.hit(x + 207., m.shape().y + 348.), Action::Connect);
        }
    }
}
