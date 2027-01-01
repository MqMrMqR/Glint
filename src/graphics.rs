use crate::model::{HEIGHT, Logo, Shape, WIDTH};
use std::{collections::HashMap, ptr::null, sync::Arc};
use unicode_bidi::{BidiClass, bidi_class};
use windows::{
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    },
    core::{Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

pub type Bounds = [f32; 4];
pub const WHITE: u32 = 0xfafafa;
pub const GRAY: u32 = 0xa5a5ae;
pub const BLUE: u32 = 0x0a84ff;
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub enum Font {
    Regular,
    Medium,
    Bold,
    Symbol,
}
#[derive(Copy, Clone)]
pub enum Align {
    Start,
    Middle,
    End,
}

pub struct Canvas {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    target: ID2D1RenderTarget,
    bitmap: IWICBitmap,
    paint: ID2D1SolidColorBrush,
    formats: HashMap<(Font, u32), IDWriteTextFormat>,
    cover: Vec<(Arc<Logo>, ID2D1BitmapBrush)>,
    pub width: u32,
    pub height: u32,
    pub opacity: f32,
    zoom: f32,
    pub shift: f32,
    pub accent: Option<crate::lyrics::Accent>,
}

fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn rect([x, y, w, h]: Bounds) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn rgb(c: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((c >> 16) & 255) as f32 / 255.,
        g: ((c >> 8) & 255) as f32 / 255.,
        b: (c & 255) as f32 / 255.,
        a,
    }
}
fn rounded(b: Bounds, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: rect(b),
        radiusX: r,
        radiusY: r,
    }
}
fn pixel_format() -> D2D1_PIXEL_FORMAT {
    D2D1_PIXEL_FORMAT {
        format: DXGI_FORMAT_B8G8R8A8_UNORM,
        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
    }
}

impl Canvas {
    pub fn new(scale: f32) -> Result<Self> {
        let (width, height) = (
            (WIDTH * scale).ceil() as u32,
            (HEIGHT * scale).ceil() as u32,
        );
        unsafe {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = wic.CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateWicBitmapRenderTarget(
                &bitmap,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: pixel_format(),
                    dpiX: 96. * scale,
                    dpiY: 96. * scale,
                    ..Default::default()
                },
            )?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let paint = target.CreateSolidColorBrush(&rgb(WHITE, 1.), None)?;
            let write = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self {
                factory,
                write,
                target,
                bitmap,
                paint,
                width,
                height,
                opacity: 1.,
                zoom: 1.,
                shift: 0.,
                accent: None,
                formats: HashMap::new(),
                cover: Vec::new(),
            })
        }
    }
    pub fn begin(&mut self, zoom: f32) {
        self.accent = None;
        self.zoom = zoom;
        self.opacity = 1.;
        self.position(0., 0., 1.);
        unsafe {
            self.target.BeginDraw();
            self.target.Clear(Some(&rgb(0, 0.)));
        }
    }
    pub fn finish(&self, pixels: &mut [u8]) -> Result<()> {
        unsafe {
            self.target.EndDraw(None, None)?;
            self.bitmap.CopyPixels(null(), self.width * 4, pixels)
        }
    }
    pub fn position(&self, x: f32, y: f32, scale: f32) {
        unsafe {
            self.target.SetTransform(&Matrix3x2 {
                M11: scale * self.zoom,
                M22: scale * self.zoom,
                M31: WIDTH / 2. + (x + self.shift - WIDTH / 2.) * self.zoom,
                M32: y * self.zoom,
                ..Default::default()
            });
        }
    }
    fn brush(&self, c: u32, a: f32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.paint.SetColor(&rgb(c, a * self.opacity));
        }
        &self.paint
    }
    pub fn fill(&self, b: Bounds, r: f32, c: u32) {
        unsafe {
            self.target
                .FillRoundedRectangle(&rounded(b, r), self.brush(c, 1.));
        }
    }
    pub fn border(&self, b: Bounds, r: f32, c: u32, a: f32, weight: f32) {
        unsafe {
            self.target
                .DrawRoundedRectangle(&rounded(b, r), self.brush(c, a), weight, None);
        }
    }
    pub fn circle(&self, x: f32, y: f32, r: f32, c: u32, a: f32) {
        let e = D2D1_ELLIPSE {
            point: point(x, y),
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.target.FillEllipse(&e, self.brush(c, a));
        }
    }
    pub fn line(&self, [x, y, x2, y2]: Bounds, thickness: f32, c: u32) {
        unsafe {
            self.target.DrawLine(
                point(x, y),
                point(x2, y2),
                self.brush(c, 1.),
                thickness,
                None,
            );
        }
        self.circle(x, y, thickness / 2., c, 1.);
        self.circle(x2, y2, thickness / 2., c, 1.);
    }
    fn gradient(&self, [x, y, x2, y2]: Bounds, a: u32, b: u32) -> Result<ID2D1LinearGradientBrush> {
        unsafe {
            let stops = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: rgb(a, self.opacity),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: rgb(b, self.opacity),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: point(x, y),
                    endPoint: point(x2, y2),
                },
                None,
                &stops,
            )
        }
    }
    pub fn tile(&self, b: Bounds, r: f32, a: u32, z: u32) -> Result<()> {
        let [x, y, w, h] = b;
        let brush = self.gradient([x, y, x + w * 0.35, y + h], a, z)?;
        unsafe {
            self.target.FillRoundedRectangle(&rounded(b, r), &brush);
        }
        Ok(())
    }
    // A continuous path morphs between concave upper corners attached to
    // the top edge and the convex corners of the free-floating island.
    pub fn surface(&self, shape: Shape, pull: crate::magnet::Pull) -> Result<()> {
        self.tinted_surface(shape, pull, 0)
    }
    pub fn tinted_surface(&self, shape: Shape, pull: crate::magnet::Pull, tint: u32) -> Result<()> {
        let (w, h, k) = (shape.w, shape.h, shape.wing);
        let radius = (h / 2.).min(38. - 10. * k);
        let r = radius - (h * 0.12).min(3.) * k;
        let top = radius * (1. - k);
        let ear = (h * 0.31).min(13.) * k;
        let cy = top + ear;
        let u = top - ear;
        let path = unsafe { self.factory.CreatePathGeometry()? };
        let sink = unsafe { path.Open()? };
        let t = 0.57;
        let mut from = (u, 0.);
        let warp = |x, y| {
            let (x, y) = pull.warp(x, y, k);
            point(x, y)
        };
        unsafe {
            sink.BeginFigure(warp(u, 0.), D2D1_FIGURE_BEGIN_FILLED);
            let mut segment = |a: f32, b: f32, c: f32, d: f32, x: f32, y: f32| {
                let (x0, y0) = from;
                let line = (a, b) == from && (c, d) == (x, y);
                if pull.active() {
                    let samples = (((x - x0).hypot(y - y0) / 1.6).ceil() as u32).max(4);
                    for i in 1..=samples {
                        let p = i as f32 / samples as f32;
                        let q = 1. - p;
                        let interp = |v0, v1, v2, v3| {
                            if line {
                                q * v0 + p * v3
                            } else {
                                q * q * q * v0
                                    + 3. * q * q * p * v1
                                    + 3. * q * p * p * v2
                                    + p * p * p * v3
                            }
                        };
                        sink.AddLine(warp(interp(x0, a, c, x), interp(y0, b, d, y)));
                    }
                } else if line {
                    sink.AddLine(point(x, y));
                } else {
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: point(a, b),
                        point2: point(c, d),
                        point3: point(x, y),
                    });
                }
                from = (x, y);
            };
            segment(u, 0., w - u, 0., w - u, 0.);
            segment(w - u + t * u, 0., w, cy - t * cy, w, cy);
            segment(w, cy, w, h - r, w, h - r);
            segment(w, h - r + t * r, w - r + t * r, h, w - r, h);
            segment(w - r, h, r, h, r, h);
            segment(r - t * r, h, 0., h - r + t * r, 0., h - r);
            segment(0., h - r, 0., cy, 0., cy);
            segment(0., cy - t * cy, u - t * u, 0., u, 0.);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            if tint == 0 {
                self.target.FillGeometry(&path, self.brush(0, 1.), None);
            } else {
                // Keep the album wash inside the same animated outline as the hit area.
                let gradient = self.gradient([0., 0., w * 0.36, h * 0.72], tint, 0)?;
                self.target.FillGeometry(&path, &gradient, None);
            }
            self.target
                .DrawGeometry(&path, self.brush(0xffffff, 0.105), 0.75, None);
        }
        Ok(())
    }
    pub fn artwork(&mut self, img: &Arc<Logo>, b: Bounds, r: f32) -> Result<()> {
        self.draw_image(img, b, r, false)
    }
    pub fn cover_image(&mut self, img: &Arc<Logo>, b: Bounds, r: f32) -> Result<()> {
        self.draw_image(img, b, r, true)
    }
    fn draw_image(
        &mut self,
        img: &Arc<Logo>,
        [x, y, w, h]: Bounds,
        r: f32,
        crop: bool,
    ) -> Result<()> {
        unsafe {
            let index = if let Some(i) = self.cover.iter().position(|(a, _)| Arc::ptr_eq(a, img)) {
                i
            } else {
                let bitmap = self.target.CreateBitmap(
                    D2D_SIZE_U {
                        width: img.width,
                        height: img.height,
                    },
                    Some(img.bgra.as_ptr().cast()),
                    img.width * 4,
                    &D2D1_BITMAP_PROPERTIES {
                        pixelFormat: pixel_format(),
                        dpiX: 96.,
                        dpiY: 96.,
                    },
                )?;
                if self.cover.len() >= 24 {
                    self.cover.remove(0);
                }
                self.cover.push((
                    img.clone(),
                    self.target.CreateBitmapBrush(&bitmap, None, None)?,
                ));
                self.cover.len() - 1
            };
            let brush = &self.cover[index].1;
            brush.SetOpacity(self.opacity);
            let (sx, sy) = (w / img.width as f32, h / img.height as f32);
            let (sx, sy) = if crop {
                (sx.max(sy), sx.max(sy))
            } else {
                (sx, sy)
            };
            brush.SetTransform(&Matrix3x2 {
                M11: sx,
                M22: sy,
                M31: x + (w - sx * img.width as f32) / 2.,
                M32: y + (h - sy * img.height as f32) / 2.,
                ..Default::default()
            });
            self.target
                .FillRoundedRectangle(&rounded([x, y, w, h], r), brush);
        }
        self.border([x, y, w, h], r, 0xffffff, 0.13, 0.7);
        Ok(())
    }
    pub fn clip(&self, b: Bounds) {
        unsafe {
            self.target
                .PushAxisAlignedClip(&rect(b), D2D1_ANTIALIAS_MODE_ALIASED);
        }
    }
    pub fn unclip(&self) {
        unsafe {
            self.target.PopAxisAlignedClip();
        }
    }
    pub fn triangle(&self, x: f32, y: f32, w: f32, h: f32, color: u32) -> Result<()> {
        let path = unsafe { self.factory.CreatePathGeometry()? };
        let sink = unsafe { path.Open()? };
        let p = |u: f32, v: f32| point(x + w * u, y + h * v);
        let quad = |a, b, c, d| unsafe {
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: p(a, b),
                point2: p(c, d),
            })
        };
        unsafe {
            sink.BeginFigure(p(0., -0.36), D2D1_FIGURE_BEGIN_FILLED);
            quad(0., -0.56, 0.18, -0.47);
            sink.AddLine(p(0.91, -0.09));
            quad(1.08, 0., 0.91, 0.09);
            sink.AddLine(p(0.18, 0.47));
            quad(0., 0.56, 0., 0.36);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            self.target.FillGeometry(&path, self.brush(color, 1.), None);
        }
        Ok(())
    }
    fn format(&mut self, size: f32, font: Font) -> Result<IDWriteTextFormat> {
        unsafe {
            let size = (size * 4.).round() / 4.;
            let key = (font, size.to_bits());
            if let std::collections::hash_map::Entry::Vacant(e) = self.formats.entry(key) {
                let weight = match font {
                    Font::Bold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    Font::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
                    _ => DWRITE_FONT_WEIGHT_NORMAL,
                };
                let family = if font == Font::Symbol {
                    w!("Segoe MDL2 Assets")
                } else {
                    w!("Segoe UI")
                };
                let format = self.write.CreateTextFormat(
                    family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-US"),
                )?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let dots = self.write.CreateEllipsisTrimmingSign(&format)?;
                format.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &dots,
                )?;
                e.insert(format);
            }
            Ok(self.formats[&key].clone())
        }
    }
    pub fn text_width(&mut self, s: &str, size: f32, font: Font) -> Result<f32> {
        let format = self.format(size, font)?;
        let utf16 = s.encode_utf16().collect::<Vec<_>>();
        unsafe {
            let layout = self.write.CreateTextLayout(&utf16, &format, 16000., 80.)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(metrics.width.ceil() + 2.)
        }
    }
    pub fn text(
        &mut self,
        s: &str,
        b: Bounds,
        size: f32,
        font: Font,
        c: u32,
        align: Align,
    ) -> Result<()> {
        if s.is_empty() {
            return Ok(());
        }
        let [x, y, w, h] = b;
        let rtl = s
            .chars()
            .find_map(|v| match bidi_class(v) {
                BidiClass::L => Some(false),
                BidiClass::R | BidiClass::AL => Some(true),
                _ => None,
            })
            .unwrap_or(false);
        unsafe {
            let format = self.format(size, font)?;
            let utf16 = s.encode_utf16().collect::<Vec<_>>();
            let layout = self.write.CreateTextLayout(&utf16, &format, w, h)?;
            if rtl {
                layout.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            layout.SetTextAlignment(match align {
                Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Middle => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            if let Some(a) = self.accent.take() {
                let t = a.beat * a.beat * (3. - 2. * a.beat);
                let brush = |t: f32| {
                    let v = |shift: u32| {
                        let from = ((WHITE >> shift) & 255) as f32;
                        let to = ((a.tint >> shift) & 255) as f32;
                        ((from + (to - from) * t).round() as u32) << shift
                    };
                    self.target
                        .CreateSolidColorBrush(&rgb(v(0) | v(8) | v(16), self.opacity), None)
                };
                let current = DWRITE_TEXT_RANGE {
                    startPosition: a.start,
                    length: a.len,
                };
                let color = brush(0.64 + 0.36 * t)?;
                layout.SetDrawingEffect(&color, current)?;
                if let Some((start, len)) = a.previous
                    && t < 1.
                {
                    layout.SetDrawingEffect(
                        &brush(1. - t)?,
                        DWRITE_TEXT_RANGE {
                            startPosition: start,
                            length: len,
                        },
                    )?;
                }
                if a.style == 2 {
                    let mut pos = 0.;
                    let mut end = 0.;
                    let mut yy = 0.;
                    let mut metrics = DWRITE_HIT_TEST_METRICS::default();
                    layout.HitTestTextPosition(a.start, false, &mut pos, &mut yy, &mut metrics)?;
                    layout.HitTestTextPosition(
                        a.start + a.len - 1,
                        true,
                        &mut end,
                        &mut yy,
                        &mut metrics,
                    )?;
                    let pulse = (std::f32::consts::PI * a.beat).sin();
                    let base = self.opacity;
                    self.opacity *= 0.16 + 0.18 * pulse;
                    self.fill(
                        [
                            x + pos.min(end) - 2.,
                            y + (h - size) / 2. - 2. - pulse,
                            (end - pos).abs() + 4.,
                            size + 4. + 2. * pulse,
                        ],
                        5.,
                        a.tint,
                    );
                    self.opacity = base;
                } else if a.style == 3 {
                    layout.SetUnderline(true, current)?;
                }
            }
            self.target.DrawTextLayout(
                point(x, y),
                &layout,
                self.brush(c, 1.),
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }
}
