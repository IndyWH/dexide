//! Colours, fonts and drawing helpers.
//!
//! The look takes its cue from the 1983 DX7: a dark brown metal panel, flat turquoise membrane
//! buttons, a red two-digit LED display and a grey-green LCD.

use egui::{
    Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};

pub const PANEL: Color32 = Color32::from_rgb(0x2b, 0x24, 0x20);
pub const PLATE: Color32 = Color32::from_rgb(0x38, 0x2f, 0x2a);
pub const PLATE_EDGE: Color32 = Color32::from_rgb(0x4a, 0x3f, 0x38);
pub const GROOVE: Color32 = Color32::from_rgb(0x19, 0x14, 0x11);
pub const INK: Color32 = Color32::from_rgb(0xf4, 0xec, 0xe0);
pub const SOFT: Color32 = Color32::from_rgb(0xcb, 0xbf, 0xb1);
pub const LINE: Color32 = Color32::from_rgb(0x8b, 0x7d, 0x70);
/// An operator you hear.
pub const HEARD: Color32 = Color32::from_rgb(0xff, 0x8f, 0x5e);
/// An operator that shapes another.
pub const SHAPES: Color32 = Color32::from_rgb(0x5f, 0xd0, 0xc5);
pub const NEUTRAL: Color32 = Color32::from_rgb(0xe9, 0xd9, 0xb8);
pub const TEAL: Color32 = Color32::from_rgb(0x46, 0xa8, 0x9f);
pub const PLUM: Color32 = Color32::from_rgb(0xc0, 0x86, 0xa6);
pub const DARK_INK: Color32 = Color32::from_rgb(0x14, 0x10, 0x0d);
pub const LED: Color32 = Color32::from_rgb(0xff, 0x45, 0x36);
pub const LCD: Color32 = Color32::from_rgb(0x9d, 0xb3, 0x84);
pub const LCD_INK: Color32 = Color32::from_rgb(0x1c, 0x27, 0x18);

pub fn install_fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    let mut add = |name: &str, data: &'static [u8]| {
        f.font_data.insert(name.into(), FontData::from_static(data).into());
    };
    add("regular", include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf"));
    add("bold", include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-Bold.ttf"));
    // The flat and the sharp sign, which the typeface does not have.
    add("signs", include_bytes!("../../../assets/fonts/DexideSigns-Regular.ttf"));
    add("bold signs", include_bytes!("../../../assets/fonts/DexideSigns-Bold.ttf"));
    f.families.insert(FontFamily::Proportional, vec!["regular".into(), "signs".into()]);
    f.families.insert(FontFamily::Monospace, vec!["regular".into(), "signs".into()]);
    f.families.insert(bold_family(), vec!["bold".into(), "bold signs".into()]);
    ctx.set_fonts(f);
}

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// A drawing surface in panel units, whatever the size of the window.
#[derive(Clone)]
pub struct Canvas {
    pub p: Painter,
    pub origin: Pos2,
    pub s: f32,
}

impl Canvas {
    pub fn pos(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.s
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pos(x, y), vec2(w, h) * self.s)
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color32) {
        self.p.rect_filled(r, self.radius(radius), c);
    }

    fn radius(&self, r: f32) -> CornerRadius {
        CornerRadius::same((r * self.s).round().min(255.0) as u8)
    }

    pub fn outline(&self, r: Rect, radius: f32, width: f32, c: Color32) {
        self.p.rect_stroke(r, self.radius(radius), Stroke::new(width * self.s, c), StrokeKind::Inside);
    }

    pub fn font(&self, size: f32, bold: bool) -> FontId {
        FontId::new(size * self.s, if bold { bold_family() } else { FontFamily::Proportional })
    }

    pub fn text(&self, at: Pos2, align: Align2, size: f32, bold: bool, c: Color32, text: impl ToString) -> Rect {
        self.p.text(at, align, text, self.font(size, bold), c)
    }

    pub fn line(&self, points: &[Pos2], width: f32, c: Color32) {
        self.p.add(Shape::line(points.to_vec(), Stroke::new(width * self.s, c)));
    }

    /// A raised metal plate that groups controls.
    pub fn plate(&self, r: Rect) {
        self.fill(r.translate(vec2(0.0, 1.5 * self.s)), 8.0, GROOVE);
        self.fill(r, 8.0, PLATE);
        self.line(
            &[r.left_top() + vec2(8.0, 0.8) * self.s, r.right_top() + vec2(-8.0, 0.8) * self.s],
            1.2,
            PLATE_EDGE,
        );
    }

    /// A flat membrane button, as on the DX7.
    pub fn membrane(&self, r: Rect, c: Color32, hover: bool, down: bool) {
        let c = if down { mix(c, GROOVE, 0.25) } else if hover { mix(c, INK, 0.22) } else { c };
        self.fill(r.expand(1.5 * self.s), 5.0, GROOVE);
        self.fill(r, 4.0, c);
        self.line(
            &[r.left_top() + vec2(3.0, 1.0) * self.s, r.right_top() + vec2(-3.0, 1.0) * self.s],
            1.5,
            mix(c, INK, 0.35),
        );
    }

    /// A small red lamp.
    pub fn lamp(&self, at: Pos2, on: bool) {
        let r = 4.0 * self.s;
        if on {
            self.p.circle_filled(at, r * 2.0, LED.gamma_multiply(0.22));
        }
        self.p.circle_filled(at, r, if on { LED } else { mix(GROOVE, LED, 0.22) });
    }

    /// One digit of the LED display, in seven segments.
    pub fn led_digit(&self, r: Rect, digit: usize) {
        const SEGMENTS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
        let on = SEGMENTS[digit % 10];
        let (w, h) = (r.width(), r.height());
        let slant = |x: f32, y: f32| pos2(r.left() + x + (h - y) * 0.08, r.top() + y);
        let (l, rt, t, m, b) = (w * 0.12, w * 0.78, h * 0.05, h * 0.5, h * 0.95);
        let g = h * 0.045;
        let segments = [
            [slant(l + g, t), slant(rt - g, t)],
            [slant(rt, t + g), slant(rt, m - g)],
            [slant(rt, m + g), slant(rt, b - g)],
            [slant(l + g, b), slant(rt - g, b)],
            [slant(l, m + g), slant(l, b - g)],
            [slant(l, t + g), slant(l, m - g)],
            [slant(l + g, m), slant(rt - g, m)],
        ];
        for (i, s) in segments.iter().enumerate() {
            let lit = on >> i & 1 != 0;
            let width = h * 0.105;
            if lit {
                self.p.line_segment(*s, Stroke::new(width * 2.0, LED.gamma_multiply(0.18)));
            }
            self.p.line_segment(*s, Stroke::new(width, if lit { LED } else { mix(GROOVE, LED, 0.12) }));
        }
    }

    /// A line of the LCD: 5 by 7 dots for each character, all cells faintly visible.
    pub fn lcd_line(&self, at: Pos2, dot: f32, columns: usize, text: &str) {
        let dot = dot * self.s;
        let cell = Vec2::splat(dot * 0.86);
        let mut chars = text.chars();
        let ghost = mix(LCD, LCD_INK, 0.07);
        for c in 0..columns {
            let glyph = glyph(chars.next().unwrap_or(' '));
            let x = at.x + c as f32 * dot * 6.0;
            self.p.rect_filled(
                Rect::from_min_size(pos2(x, at.y), vec2(dot * 5.0, dot * 8.0)),
                CornerRadius::ZERO,
                ghost,
            );
            for (i, column) in glyph.iter().enumerate() {
                for row in (0..8).filter(|row| column >> row & 1 != 0) {
                    let p = pos2(x + i as f32 * dot, at.y + row as f32 * dot);
                    self.p.rect_filled(Rect::from_min_size(p, cell), CornerRadius::ZERO, LCD_INK);
                }
            }
        }
    }
}

/// Column bitmaps of a plain 5 by 7 character set, lowest bit at the top.
fn glyph(c: char) -> [u8; 5] {
    const G: [[u8; 5]; 95] = [
        [0x00, 0x00, 0x00, 0x00, 0x00], [0x00, 0x00, 0x5f, 0x00, 0x00], [0x00, 0x07, 0x00, 0x07, 0x00],
        [0x14, 0x7f, 0x14, 0x7f, 0x14], [0x24, 0x2a, 0x7f, 0x2a, 0x12], [0x23, 0x13, 0x08, 0x64, 0x62],
        [0x36, 0x49, 0x56, 0x20, 0x50], [0x00, 0x00, 0x07, 0x00, 0x00], [0x00, 0x1c, 0x22, 0x41, 0x00],
        [0x00, 0x41, 0x22, 0x1c, 0x00], [0x2a, 0x1c, 0x7f, 0x1c, 0x2a], [0x08, 0x08, 0x3e, 0x08, 0x08],
        [0x00, 0x80, 0x70, 0x30, 0x00], [0x08, 0x08, 0x08, 0x08, 0x08], [0x00, 0x00, 0x60, 0x60, 0x00],
        [0x20, 0x10, 0x08, 0x04, 0x02], [0x3e, 0x51, 0x49, 0x45, 0x3e], [0x00, 0x42, 0x7f, 0x40, 0x00],
        [0x72, 0x49, 0x49, 0x49, 0x46], [0x21, 0x41, 0x49, 0x4d, 0x33], [0x18, 0x14, 0x12, 0x7f, 0x10],
        [0x27, 0x45, 0x45, 0x45, 0x39], [0x3c, 0x4a, 0x49, 0x49, 0x31], [0x41, 0x21, 0x11, 0x09, 0x07],
        [0x36, 0x49, 0x49, 0x49, 0x36], [0x46, 0x49, 0x49, 0x29, 0x1e], [0x00, 0x00, 0x14, 0x00, 0x00],
        [0x00, 0x40, 0x34, 0x00, 0x00], [0x00, 0x08, 0x14, 0x22, 0x41], [0x14, 0x14, 0x14, 0x14, 0x14],
        [0x00, 0x41, 0x22, 0x14, 0x08], [0x02, 0x01, 0x59, 0x09, 0x06], [0x3e, 0x41, 0x5d, 0x59, 0x4e],
        [0x7c, 0x12, 0x11, 0x12, 0x7c], [0x7f, 0x49, 0x49, 0x49, 0x36], [0x3e, 0x41, 0x41, 0x41, 0x22],
        [0x7f, 0x41, 0x41, 0x41, 0x3e], [0x7f, 0x49, 0x49, 0x49, 0x41], [0x7f, 0x09, 0x09, 0x09, 0x01],
        [0x3e, 0x41, 0x41, 0x51, 0x73], [0x7f, 0x08, 0x08, 0x08, 0x7f], [0x00, 0x41, 0x7f, 0x41, 0x00],
        [0x20, 0x40, 0x41, 0x3f, 0x01], [0x7f, 0x08, 0x14, 0x22, 0x41], [0x7f, 0x40, 0x40, 0x40, 0x40],
        [0x7f, 0x02, 0x1c, 0x02, 0x7f], [0x7f, 0x04, 0x08, 0x10, 0x7f], [0x3e, 0x41, 0x41, 0x41, 0x3e],
        [0x7f, 0x09, 0x09, 0x09, 0x06], [0x3e, 0x41, 0x51, 0x21, 0x5e], [0x7f, 0x09, 0x19, 0x29, 0x46],
        [0x26, 0x49, 0x49, 0x49, 0x32], [0x01, 0x01, 0x7f, 0x01, 0x01], [0x3f, 0x40, 0x40, 0x40, 0x3f],
        [0x1f, 0x20, 0x40, 0x20, 0x1f], [0x3f, 0x40, 0x38, 0x40, 0x3f], [0x63, 0x14, 0x08, 0x14, 0x63],
        [0x03, 0x04, 0x78, 0x04, 0x03], [0x61, 0x51, 0x49, 0x45, 0x43], [0x00, 0x7f, 0x41, 0x41, 0x00],
        [0x02, 0x04, 0x08, 0x10, 0x20], [0x00, 0x41, 0x41, 0x7f, 0x00], [0x04, 0x02, 0x01, 0x02, 0x04],
        [0x40, 0x40, 0x40, 0x40, 0x40], [0x00, 0x01, 0x02, 0x04, 0x00], [0x20, 0x54, 0x54, 0x54, 0x78],
        [0x7f, 0x48, 0x44, 0x44, 0x38], [0x38, 0x44, 0x44, 0x44, 0x20], [0x38, 0x44, 0x44, 0x48, 0x7f],
        [0x38, 0x54, 0x54, 0x54, 0x18], [0x08, 0x7e, 0x09, 0x01, 0x02], [0x18, 0xa4, 0xa4, 0xa4, 0x7c],
        [0x7f, 0x08, 0x04, 0x04, 0x78], [0x00, 0x44, 0x7d, 0x40, 0x00], [0x40, 0x80, 0x84, 0x7d, 0x00],
        [0x7f, 0x10, 0x28, 0x44, 0x00], [0x00, 0x41, 0x7f, 0x40, 0x00], [0x7c, 0x04, 0x18, 0x04, 0x78],
        [0x7c, 0x08, 0x04, 0x04, 0x78], [0x38, 0x44, 0x44, 0x44, 0x38], [0xfc, 0x24, 0x24, 0x24, 0x18],
        [0x18, 0x24, 0x24, 0x18, 0xfc], [0x7c, 0x08, 0x04, 0x04, 0x08], [0x48, 0x54, 0x54, 0x54, 0x20],
        [0x04, 0x3f, 0x44, 0x40, 0x20], [0x3c, 0x40, 0x40, 0x20, 0x7c], [0x1c, 0x20, 0x40, 0x20, 0x1c],
        [0x3c, 0x40, 0x30, 0x40, 0x3c], [0x44, 0x28, 0x10, 0x28, 0x44], [0x1c, 0xa0, 0xa0, 0xa0, 0x7c],
        [0x44, 0x64, 0x54, 0x4c, 0x44], [0x00, 0x08, 0x36, 0x41, 0x00], [0x00, 0x00, 0x7f, 0x00, 0x00],
        [0x00, 0x41, 0x36, 0x08, 0x00], [0x08, 0x04, 0x08, 0x10, 0x08],
    ];
    let c = if c == '−' { '-' } else { c };
    G.get((c as usize).wrapping_sub(32)).copied().unwrap_or([0; 5])
}
