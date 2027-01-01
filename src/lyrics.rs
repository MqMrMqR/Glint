use crate::{http, media::Playback};
use std::{fs, path::PathBuf, sync::mpsc};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};
pub const UPDATE: u32 = WM_APP + 7;

#[derive(Default, Clone)]
pub struct Lyrics {
    pub lines: Vec<(u64, String)>,
    pub timings: Vec<Vec<(usize, u64)>>,
    pub status: &'static str,
}
#[derive(Debug, Clone, Copy)]
pub struct Accent {
    pub start: u32,
    pub len: u32,
    pub beat: f32,
    pub previous: Option<(u32, u32)>,
    pub tint: u32,
    pub style: u8,
}
// A pale cover must never make the sung word disappear into the white line.
fn word_color(tint: u32) -> u32 {
    let [_, r, g, b] = tint.to_be_bytes();
    let contrast = u32::from(r) * 21 + u32::from(g) * 72 + u32::from(b) * 7;
    if !(9000..21000).contains(&contrast) || r.min(g).min(b) > 190 {
        0x62b1ff
    } else {
        tint
    }
}
impl Lyrics {
    pub fn accent(
        &self,
        index: usize,
        elapsed: f64,
        duration: f64,
        style: u8,
        tint: u32,
    ) -> Option<Accent> {
        if style == 0 {
            return None;
        }
        let (start, text) = self.lines.get(index)?;
        let start = *start;
        let end = self
            .lines
            .get(index + 1)
            .map_or((duration * 1000.) as u64, |l| l.0)
            .min(start + 12000);
        let now = (elapsed * 1000.) as u64;
        if now < start || now >= end || text.is_empty() {
            return None;
        }
        let mut marks = Vec::new();
        let mut last = 0usize;
        let mut weight = 0usize;
        for word in text.split_whitespace() {
            let from = last + text[last..].find(word)?;
            last = from + word.len();
            marks.push((from, last, weight));
            weight += word.chars().count().clamp(2, 9) + 1;
        }
        let recorded = self.timings.get(index);
        let time = |i: usize| {
            let (begin, _, w) = marks[i];
            if let Some(points) = recorded
                && let Some((_, stamp)) = points.iter().find(|(offset, _)| *offset == begin)
            {
                return *stamp;
            }
            start + (end - start) * w as u64 / weight.max(1) as u64
        };
        let idx = (0..marks.len()).rev().find(|&i| time(i) <= now)?;
        let range = |i: usize| {
            let (a, b, _) = marks[i];
            (
                text[..a].encode_utf16().count() as u32,
                text[a..b].encode_utf16().count() as u32,
            )
        };
        let (a, n) = range(idx);
        let beat = ((now - time(idx)) as f32 / 145.).min(1.);
        Some(Accent {
            start: a,
            len: n,
            beat,
            previous: idx.checked_sub(1).map(range),
            tint: word_color(tint),
            style,
        })
    }

    pub fn current(&self, secs: f64) -> Option<usize> {
        self.lines
            .partition_point(|(t, _)| *t <= (secs * 1000.) as u64)
            .checked_sub(1)
    }
}
fn timestamp(tag: &str) -> Option<i64> {
    let (m, s) = tag.split_once(':')?;
    let secs = s.parse::<f64>().ok()?;
    let minutes = m.parse::<u16>().ok()?;
    if !(0.0..60.).contains(&secs) {
        return None;
    }
    Some(minutes as i64 * 60000 + (secs * 1000.).round() as i64)
}
fn words(line: &str, offset: i64) -> (String, Vec<(usize, u64)>) {
    let mut display = String::new();
    let mut times = Vec::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('<') {
        display.push_str(before);
        if let Some((tag, tail)) = after.split_once('>')
            && let Some(t) = timestamp(tag)
        {
            rest = tail.trim_start();
            display.push_str(&tail[..tail.len() - rest.len()]);
            times.push((display.len(), (t - offset).max(0) as u64));
        } else {
            display.push('<');
            rest = after;
        }
    }
    display.push_str(rest);
    (display, times)
}
fn parse(text: &str) -> Lyrics {
    let mut entries = Vec::new();
    let mut offset = 0i64;
    for line in text.trim_start_matches('\u{feff}').lines().take(5000) {
        let mut line = line.trim();
        let mut times = Vec::new();
        while let Some((tag, rest)) = line.strip_prefix('[').and_then(|r| r.split_once(']')) {
            line = rest;
            if let Some(val) = tag.strip_prefix("offset:") {
                offset = val.parse::<i64>().unwrap_or(0).clamp(-60000, 60000);
            } else if let Some(t) = timestamp(tag) {
                times.push(t);
            }
        }
        for t in times.into_iter().take(16) {
            entries.push((t, line.trim().chars().take(250).collect::<String>()));
        }
    }
    entries.sort_by_key(|(t, _)| *t);
    let (lines, timings) = entries
        .into_iter()
        .map(|(t, s)| {
            let (display, times) = words(&s, offset);
            (((t - offset).max(0) as u64, display), times)
        })
        .unzip();
    Lyrics {
        lines,
        timings,
        status: "No synced lyrics found",
    }
}

#[derive(PartialEq, Eq, Clone)]
struct Song {
    artist: String,
    title: String,
    album: String,
    duration: u32,
    online: bool,
}
impl Song {
    fn local(&self) -> Option<String> {
        let name = format!("{} - {}.lrc", self.artist, self.title)
            .replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "_");
        let file = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("Glint")
            .join("Lyrics")
            .join(name);
        if fs::metadata(&file).ok()?.len() > 512 * 1024 {
            return None;
        }
        fs::read_to_string(file).ok()
    }
    fn load(&self) -> Lyrics {
        if let Some(text) = self.local() {
            return parse(&text);
        }
        if !self.online {
            return Lyrics {
                status: "Enable synced lyrics in Settings",
                ..Default::default()
            };
        }
        let mut url = format!(
            "/api/get?artist_name={}&track_name={}&duration={}",
            http::encode(&self.artist),
            http::encode(&self.title),
            self.duration
        );
        if !self.album.is_empty() {
            url.push_str("&album_name=");
            url.push_str(&http::encode(&self.album));
        }
        let Some(data) = http::request("lrclib.net", &url, None) else {
            return parse("");
        };
        if data["duration"]
            .as_f64()
            .is_some_and(|v| (v - self.duration as f64).abs() > 3.)
        {
            return parse("");
        }
        parse(data["syncedLyrics"].as_str().unwrap_or(""))
    }
}
pub struct Service {
    tx: mpsc::Sender<Song>,
    rx: mpsc::Receiver<(Song, Lyrics)>,
    last: Option<Song>,
}
impl Service {
    pub fn new(hwnd: HWND) -> Self {
        let (tx, requests) = mpsc::channel::<Song>();
        let (done, rx) = mpsc::channel();
        let window = hwnd as usize;
        std::thread::spawn(move || {
            while let Ok(song) = requests.recv() {
                let song = requests.try_iter().last().unwrap_or(song);
                let result = song.load();
                if done.send((song, result)).is_err() {
                    break;
                }
                unsafe {
                    PostMessageW(window as HWND, UPDATE, 0, 0);
                }
            }
        });
        Self { tx, rx, last: None }
    }
    pub fn change(&mut self, player: Option<&Playback>, online: bool) -> Option<Lyrics> {
        let next = player
            .filter(|p| p.track.source == "Spotify" && p.duration > 0.)
            .map(|p| Song {
                title: p.track.title.clone(),
                artist: p.track.artist.clone(),
                album: p.track.album.clone(),
                duration: p.duration.round() as u32,
                online,
            });
        if next == self.last {
            return None;
        }
        self.last = next.clone();
        let status = if let Some(song) = next {
            let _ = self.tx.send(song);
            "Looking for lyrics…"
        } else {
            "Play a song in Spotify"
        };
        Some(Lyrics {
            status,
            ..Default::default()
        })
    }
    pub fn latest(&self) -> Option<Lyrics> {
        self.rx
            .try_iter()
            .filter_map(|(song, result)| (Some(&song) == self.last.as_ref()).then_some(result))
            .last()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readable_highlights_on_neutral_covers() {
        let l = parse("[00:00.00]Hello there\n[00:02.00]Another line");
        for style in 1..=3 {
            for tint in [0xffffff, 0xefe9eb, 0xffffdf, 0x000000] {
                assert_eq!(l.accent(0, 0.45, 5., style, tint).unwrap().tint, 0x62b1ff);
            }
            assert_eq!(
                l.accent(0, 0.45, 5., style, 0xff8150).unwrap().tint,
                0xff8150
            );
        }
    }
    #[test]
    fn word_stamps_and_fallback() {
        let l = parse("[00:00.00]<00:00.00>One <00:00.80>two <00:01.00>three\n[00:03.00]New line");
        assert_eq!(l.lines[0].1, "One two three");
        assert_eq!(l.accent(0, 0.83, 8., 1, 1).unwrap().start, 4);
        assert_eq!(l.accent(0, 1.05, 8., 1, 1).unwrap().start, 8);
        assert_eq!(l.accent(1, 6., 8., 2, 1).unwrap().start, 4);
        assert!(l.accent(1, 6., 8., 0, 0).is_none());
    }
    #[test]
    fn sync_and_seek() {
        let l = parse("[ar:Test]\n[offset:100]\n[00:08.50]Second\n[00:01.200][00:14.8]First");
        assert_eq!(l.current(1.), None);
        assert_eq!(l.current(1.11), Some(0));
        assert_eq!(l.current(8.4), Some(1));
        assert_eq!(l.current(14.9), Some(2));
        assert_eq!(l.current(2.), Some(0));
        assert_eq!(http::encode("a & b"), "a%20%26%20b");
    }
}
