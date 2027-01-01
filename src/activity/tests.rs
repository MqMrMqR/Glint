use super::*;
use crate::{
    bridge::parse,
    model::{Idle, Notice, Preferences, Style},
    motion::Motion,
    options::{ALERT, MUSIC, Mode},
};
use serde_json::json;

fn mode(title: &str) -> serde_json::Value {
    json!({"v":1,"type":"activity","app":"Studio","id":"mode",
           "layout":"adaptive","ttlMs":15000,"title":title})
}
fn shortcut() -> serde_json::Value {
    let mut data = mode("Drawing");
    data["hint"] = "Eraser".into();
    data["body"] = "E".into();
    data["hintMs"] = 1850.into();
    data
}
fn send(m: &mut Model, data: serde_json::Value, now: Instant) -> bool {
    let mut e = parse(data.to_string().as_bytes()).unwrap();
    e.accepted = now;
    m.external(e)
}

#[test]
fn one_lease_survives_three_silent_renewals_then_expires() {
    let mut m = Model::new(Preferences::default());
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(m.local.is_empty());
    assert!(send(&mut m, mode("Drawing"), start));
    assert!(send(&mut m, shortcut(), start));
    assert!(!send(&mut m, mode("Drawing"), at(500)));
    assert!(!m.local.expire(at(1849)));
    assert!(m.local.fading(at(1849)));
    assert!(m.local.expire(at(1850)));
    for i in 1..=3 {
        assert!(!send(&mut m, mode("Drawing"), at(i * 5000)));
        let item = m.local_center().unwrap();
        assert_eq!(item.title, "Drawing");
        assert!(item.hint.is_none());
        assert_eq!(m.local.0.len(), 1);
        assert!(m.active.is_none() && m.recent.is_empty() && m.pending.is_empty());
    }
    assert!(!m.local.expire(at(29999)));
    assert!(m.local.expire(at(30000)));
    assert!(m.local.is_empty() && !m.has_activity());
}

#[test]
fn rapid_shortcuts_replace_in_place_and_keys_span_event_types() {
    let now = Instant::now();
    let mut m = Model::new(Default::default());
    let mut other = mode("Recording");
    other["app"] = "Recorder".into();
    send(&mut m, other, now);
    for i in 0..12 {
        let mut key = shortcut();
        key["body"] = format!("F{i}").into();
        send(&mut m, key, now);
    }
    assert_eq!(m.local_center().unwrap().title, "Recording");
    assert_eq!(m.local.0.len(), 2);
    assert_eq!(m.local.0[1].hint.as_ref().unwrap().body, "F11");
    let mut body_only = mode("Free mode");
    body_only["body"] = "Button 5".into();
    send(&mut m, body_only, now);
    let hint = m.local.0[1].hint.as_ref().unwrap();
    assert!(hint.label.is_empty() && hint.body == "Button 5");
    send(&mut m, mode("Drawing"), now);
    assert!(m.local.0[1].hint.is_none());
    assert_eq!(m.sides()[1].id, FIRST + 1);
    let dismiss = json!({"v":1,"type":"dismiss","app":"Studio","id":"mode"});
    send(&mut m, dismiss.clone(), now);
    assert_eq!(m.local.0.len(), 1);
    let command = json!({"v":1,"type":"notify","app":"Studio","id":"mode","title":"Saved"});
    send(&mut m, command.clone(), now);
    assert_eq!(m.active.as_ref().unwrap().title, "Saved");
    send(&mut m, mode("Editing"), now);
    assert!(m.active.is_none() && m.recent.is_empty() && m.leaving.is_none());
    assert_eq!(m.local.0.len(), 2);
    send(&mut m, command, now);
    assert_eq!(m.local.0.len(), 1);
    send(&mut m, dismiss, now);
    assert!(m.active.is_none() && m.recent.is_empty());
    assert_eq!(m.local_center().unwrap().title, "Recording");
}

#[test]
fn placement_follows_existing_and_new_sessions_without_changing_preferences() {
    for style in [Style::Island, Style::Notch] {
        for already_playing in [false, true] {
            let mut m = Model::new(Preferences {
                style,
                idle: Idle::Hide,
                ..Default::default()
            });
            m.prefs.options.layouts[ALERT] = Mode::Merge;
            let prefs = m.prefs.options;
            let now = Instant::now();
            if already_playing {
                m.media = Some(crate::fixtures::sample());
            }
            send(&mut m, shortcut(), now);
            if !already_playing {
                assert_eq!(m.local_center().unwrap().title, "Drawing");
                assert!(!m.is_quiet());
                assert!(m.sides().iter().all(|s| s.width == 0.));
                m.media = Some(crate::fixtures::sample());
            }
            assert!(m.local_center().is_none());
            assert_eq!(m.compact_activity(), Page::Player);
            assert_eq!(m.sides()[1].id, FIRST);
            m.expand();
            assert_eq!(m.page, Page::Player);
            assert_eq!(m.sides()[1].id, FIRST);
            m.close();
            m.media.as_mut().unwrap().playing = false;
            assert!(m.local_center().is_some());
            m.voice.since = Some(now);
            assert!(m.local_center().is_none());
            assert_eq!(m.sides()[1].id, FIRST);
            m.voice.since = None;
            m.receive(Notice::example("09:41".into()));
            assert_eq!(m.page, Page::Banner);
            assert_eq!(m.sides()[1].id, FIRST);
            assert!(m.revoke_events());
            assert!(m.local.is_empty() && m.active.is_some());
            assert_eq!(m.prefs.options, prefs);
            m.dismiss();
            assert!(m.is_quiet());
        }
    }
}

#[test]
fn visibility_and_motion_do_not_depend_on_heartbeats() {
    let mut m = Model::new(Preferences {
        hide: true,
        ..Default::default()
    });
    let start = Instant::now();
    let mut motion = Motion::new(&m);
    m.reduced_motion = true;
    assert!(m.is_quiet());
    send(&mut m, shortcut(), start);
    motion.retarget_at(m.page, start);
    let frame = motion.sample(&m, start);
    assert!(!motion.moving && frame.visibility == 1. && frame.shape.w == m.shape().w);
    m.fullscreen = true;
    assert_eq!(Frame::target(&m, start, 1.).visibility, 0.);
    m.fullscreen = false;
    m.local.expire(start + Duration::from_millis(2800));
    assert!(m.is_quiet());
    assert!(!send(
        &mut m,
        mode("Drawing"),
        start + Duration::from_secs(5)
    ));
    assert!(m.is_quiet());
    m.prefs.hide = false;
    m.prefs.idle = Idle::Home;
    m.media = Some(crate::fixtures::sample());
    assert!(m.local_center().is_some());
    assert!(m.sides().iter().any(|s| s.id == MUSIC && s.width > 0.));
    m.prefs.options.visible[MUSIC] = false;
    assert!(!m.sides().iter().any(|s| s.id == MUSIC && s.width > 0.));
    assert!(Model::new(m.prefs).local.is_empty());
}
