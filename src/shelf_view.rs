use crate::{
    drop_shelf::Shelf,
    graphics::{Align::*, Canvas, Font::*, GRAY, WHITE},
    model::*,
    previews::{Kind, kind},
    tools::Op,
};
use windows::core::Result;
const BLUE: u32 = 0x7fc4ff;

fn tile(n: usize, i: usize) -> (f32, f32) {
    let width = match n {
        1 => 296.,
        2 => 132.,
        _ => 94.,
    };
    let step = width + 10.;
    (
        (PLAYER - (step * n as f32 - 10.)) * 0.5 + i as f32 * step,
        width,
    )
}

pub fn hit(s: &Shelf, x: f32, y: f32) -> Action {
    if s.hovering || s.files.is_empty() {
        return Action::None;
    }
    if (12. ..46.).contains(&y) && (214. ..275.).contains(&x) {
        return Action::Tool(Op::Clear);
    }
    if !(49. ..165.).contains(&y) {
        return Action::None;
    }
    let start = s.page * 3;
    if x < 34. && start > 0 {
        return Action::Tool(Op::Browse(-1));
    }
    if x > 342. && start + 3 < s.files.len() {
        return Action::Tool(Op::Browse(1));
    }
    let n = s.files.len().saturating_sub(start).min(3);
    for i in 0..n {
        let (left, w) = tile(n, i);
        if (left..left + w).contains(&x) {
            return Action::Tool(if x > left + w - 27. && y < 76. {
                Op::Forget(start + i)
            } else {
                Op::File(start + i)
            });
        }
    }
    Action::None
}

fn glyph(kind: Kind) -> (&'static str, u32, u32) {
    match kind {
        Kind::Photo => ("\u{eb9f}", 0x88d7ff, 0x16385b),
        Kind::Video => ("\u{e714}", 0xd2aeff, 0x422b68),
        Kind::Audio => ("\u{e8d6}", 0xff97bb, 0x681c40),
        Kind::Pdf => ("\u{ea90}", 0xff8f7e, 0x61262a),
        Kind::Archive => ("\u{e8b7}", 0xffc265, 0x593910),
        Kind::Other => ("\u{e8a5}", 0x91beff, 0x173764),
    }
}
pub fn stack(c: &mut Canvas, s: &Shelf, cx: f32, cy: f32) -> Result<()> {
    let mut images = s
        .files
        .iter()
        .rev()
        .filter_map(|p| s.previews.get(p)?.as_ref());
    if let Some(img) = images.next() {
        if let Some(back) = images.next() {
            c.cover_image(back, [cx - 8., cy - 12., 22., 22.], 6.)?;
        }
        c.cover_image(img, [cx - 12., cy - 10., 22., 22.], 6.)?;
    } else {
        c.text(
            "\u{e8da}",
            [cx - 12., cy - 12., 24., 24.],
            16.,
            Symbol,
            BLUE,
            Middle,
        )?;
    }
    Ok(())
}
pub fn draw(c: &mut Canvas, s: &Shelf, hot: Action) -> Result<()> {
    let start = s.page * 3;
    let count = s.files.len();
    let n = count.saturating_sub(start).min(3);
    let status = if !s.message.is_empty() {
        s.message.into()
    } else if count > 3 {
        format!("{} of {}", s.page + 1, count.div_ceil(3))
    } else if count == 1 {
        "1 item".into()
    } else {
        format!("{count} items")
    };
    c.text(&status, [125., 13., 90., 32.], 12., Medium, GRAY, Start)?;
    let clear = [218., 16., 55., 25.];
    let over = hot == Action::Tool(Op::Clear);
    c.fill(clear, 12.5, if over { 0x472329 } else { 0x202026 });
    c.text(
        "Clear",
        clear,
        12.,
        Bold,
        if over { 0xff8484 } else { WHITE },
        Middle,
    )?;
    for (visible, x, icon) in [
        (start > 0, 4., "\u{e76b}"),
        (start + 3 < count, 344., "\u{e76c}"),
    ] {
        if visible {
            c.text(icon, [x, 84., 28., 36.], 15., Symbol, WHITE, Middle)?;
        }
    }
    for (i, path) in s.files.iter().enumerate().skip(start).take(3) {
        let (x, w) = tile(n, i - start);
        let (icon, tint, shade) = glyph(kind(path));
        let name = path
            .file_name()
            .unwrap_or_else(|| path.as_os_str())
            .to_string_lossy();
        let over = hot == Action::Tool(Op::File(i));
        let y = if over { 49. } else { 52. };
        let (b, r) = if n == 1 {
            c.tile([x, y, w, 106.], 21., 0x252529, 0x17171b)?;
            c.text(
                &name,
                [x + 112., y + 20., w - 146., 26.],
                15.,
                Bold,
                WHITE,
                Start,
            )?;
            c.text(
                "Drag to copy",
                [x + 112., y + 50., w - 123., 24.],
                13.,
                Medium,
                BLUE,
                Start,
            )?;
            ([x + 9., y + 9., 88., 88.], 14.)
        } else {
            c.text(&name, [x, y + 84., w, 23.], 12., Medium, WHITE, Middle)?;
            ([x, y, w, 81.], 16.)
        };
        let [l, t, _, h] = b;
        if let Some(Some(image)) = s.previews.get(path) {
            c.cover_image(image, b, r)?;
            if matches!(kind(path), Kind::Audio | Kind::Video) {
                c.circle(l + 16., t + h - 16., 10., 0, 0.65);
                c.text(
                    if kind(path) == Kind::Audio {
                        icon
                    } else {
                        "\u{e768}"
                    },
                    [l + 6., t + h - 26., 20., 20.],
                    11.,
                    Symbol,
                    WHITE,
                    Middle,
                )?;
            }
        } else {
            c.tile(b, r, shade, 0x15151a)?;
            c.text(icon, b, 31., Symbol, tint, Middle)?;
        }
        c.border(
            b,
            r,
            if over { BLUE } else { WHITE },
            if over { 0.97 } else { 0.1 },
            if over { 1.65 } else { 0.65 },
        );
        let remove = hot == Action::Tool(Op::Forget(i));
        let close = x + w - 14.;
        c.circle(
            close,
            y + 13.,
            9.5,
            if remove { 0xd43a39 } else { 0x08080b },
            if remove { 1. } else { 0.67 },
        );
        c.text(
            "\u{e711}",
            [close - 10., y + 3., 20., 20.],
            9.,
            Symbol,
            WHITE,
            Middle,
        )?;
    }
    Ok(())
}

#[test]
fn every_card_has_a_drag_and_remove_target() {
    for count in 1..=7 {
        let mut s = Shelf::default();
        s.add(
            (0..count).map(|i| format!("image{i}.jpg").into()).collect(),
            12,
        );
        let start = s.page * 3;
        for i in start..count {
            let (x, w) = tile(count - start, i - start);
            assert_eq!(hit(&s, x + w / 2., 88.), Action::Tool(Op::File(i)));
            assert_eq!(hit(&s, x + w - 14., 66.), Action::Tool(Op::Forget(i)));
        }
    }
}
