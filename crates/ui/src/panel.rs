//! The front panel.

use std::sync::atomic::Ordering::Relaxed;

use dexide_core::{
    engine::{env::Env, note::scale_level, rate::RateTables},
    params::{index as ix, index::op as o, key_name, params},
};
use egui::{Align2, Color32, Id, Pos2, Rect, Sense, Shape, Stroke, pos2, vec2};

use crate::{
    Gui, Overlay, Page,
    algorithm::{Layout, layout},
    theme::*,
    widgets::Cx,
};

pub const WIDTH: f32 = 1200.0;
pub const HEIGHT: f32 = 890.0;
/// The height of the row of tabs. Everything below it was laid out without it.
const TABS: f32 = 42.0;

pub(crate) const EDGE: f32 = 18.0;
pub(crate) const INNER: f32 = WIDTH - 2.0 * EDGE;

fn color(l: &Layout, op: usize) -> Color32 {
    if l.heard[op - 1] { HEARD } else { SHAPES }
}

impl Gui {
    pub(crate) fn panel(&mut self, cx: &mut Cx) {
        cx.c.p.rect_filled(cx.c.p.clip_rect(), 0.0, PANEL);
        self.header(cx);
        self.tabs(cx);
        let top = cx.c.origin;
        cx.c.origin.y += TABS * cx.c.s;
        match self.page {
            Page::Synth => {
                let l = layout(self.shared.value(ix::ALGORITHM) as usize - 1);
                self.algorithm(cx, l);
                self.operator_cards(cx, l);
                self.operator(cx, l);
                self.lfo(cx);
                self.pitch_envelope(cx);
                self.sound(cx);
            }
            Page::Arp => self.arp(cx),
            Page::Chords => self.chords(cx),
        }
        self.bank(cx);
        cx.c.origin = top;
    }

    /// The pages of the panel. The lamp on a tab is a button: it switches that part on and off.
    fn tabs(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let mut x = EDGE;
        for (page, name, switch, w) in [
            (Page::Synth, "Synth", None, 88.0),
            (Page::Arp, "Arp", Some(ix::ARP + ix::arp::ON), 104.0),
            (Page::Chords, "Chords", Some(ix::CHORDS + ix::chords::ON), 130.0),
        ] {
            let here = self.page == page;
            // The open tab reaches down to the plate below it.
            let r = c.rect(x, 90.0, w, if here { 52.0 } else { 40.0 });
            let sense = if cx.live { Sense::click() } else { Sense::hover() };
            let resp = cx.ui.interact(r, Id::unique(("tab", name)), sense);
            if resp.clicked() {
                self.page = page;
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, here, name));
            // The page that is open is the bright one.
            let color = if here { SHAPES } else { PLATE };
            c.membrane(r, color, !here && cx.live && resp.hovered(), !here && resp.is_pointer_button_down_on());
            let ink = if here { DARK_INK } else { INK };
            c.text(c.pos(x + 20.0, 110.0), Align2::LEFT_CENTER, 17.0, true, ink, name);
            if let Some(i) = switch {
                let at = c.pos(x + w - 25.0, 110.0);
                let on = self.shared.is_on(i);
                let hit = Rect::from_center_size(at, vec2(32.0, 32.0) * c.s);
                let resp = cx.ui.interact(hit, Id::unique(("power", name)), sense);
                if resp.clicked() {
                    self.shared.set_once(i, if on { 0.0 } else { 1.0 });
                    cx.touch(i);
                }
                let is = if name == "Chords" { "are" } else { "is" };
                let label = format!("{name} {is} {}. Click to switch it {}.", if on { "on" } else { "off" }, if on { "off" } else { "on" });
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &label));
                c.p.circle_filled(at, 14.0 * c.s, if cx.live && resp.hovered() { PLATE_EDGE } else { GROOVE });
                if on {
                    c.p.circle_filled(at, 11.0 * c.s, LED.gamma_multiply(0.25));
                }
                c.p.circle_filled(at, 7.0 * c.s, if on { LED } else { mix(GROOVE, LED, 0.25) });
                resp.on_hover_text(label);
            }
            x += w + 7.0;
        }

        // The tempo: the music program's own if it gives one, else ours.
        let theirs = self.shared.meters.tempo.load(Relaxed);
        if theirs > 0 {
            let text = format!("Tempo {} from your music program", theirs as f32 / 100.0);
            c.text(c.pos(WIDTH - EDGE, 110.0), Align2::RIGHT_CENTER, 14.0, false, SOFT, text);
        } else {
            let r = c.rect(WIDTH - EDGE - 118.0, 95.0, 118.0, 30.0);
            c.fill(r, 5.0, GROOVE);
            cx.number(r, ix::ARP + ix::arp::TEMPO, "Tempo");
            if self.standalone {
                self.play_button(cx);
            }
        }
    }

    fn header(&mut self, cx: &mut Cx) {
        let y = 14.0;
        let c = cx.c.clone();
        c.text(c.pos(EDGE, y + 25.0), Align2::LEFT_CENTER, 34.0, true, INK, "Dexide");
        c.text(c.pos(EDGE + 1.0, y + 52.0), Align2::LEFT_CENTER, 12.5, false, SHAPES, "six-operator FM synthesizer");

        // The red two-digit display.
        let slot = self.shared.slot() + 1;
        let led = c.rect(192.0, y, 82.0, 66.0);
        c.fill(led, 5.0, DARK_INK);
        c.outline(led, 5.0, 1.5, GROOVE);
        c.led_digit(c.rect(202.0, y + 11.0, 28.0, 44.0), slot / 10);
        c.led_digit(c.rect(236.0, y + 11.0, 28.0, 44.0), slot % 10);

        // The LCD: the sound on top, what is being changed below.
        let lcd = c.rect(286.0, y, 326.0, 66.0);
        c.fill(lcd, 5.0, GROOVE);
        c.fill(lcd.shrink(4.0 * c.s), 3.0, LCD);
        let now = cx.ui.input(|i| i.time);
        let edited = self.edited(now);
        let top = format!("{:<10}{}", self.shared.voice_name(), if edited { "  EDIT" } else { "" });
        let below = if let Some(i) = self.shared.learning() {
            format!("MOVE A KNOB: {}", params()[i].name)
        } else if let Some((i, _)) = cx.touched.filter(|(_, t)| now - t < 2.5) {
            let p = &params()[i];
            let v = p.show(self.shared.value(i));
            let room = 24usize.saturating_sub(v.chars().count() + 1);
            format!("{:<room$} {v}", p.name.chars().take(room).collect::<String>())
        } else {
            self.shared.bank().name.clone()
        };
        c.lcd_line(c.pos(298.0, y + 13.0), 2.55, 19, &top);
        c.lcd_line(c.pos(298.0, y + 41.0), 2.02, 25, &below);

        // Buttons.
        let mut x = 626.0;
        for (label, w, col, what) in [
            ("‹", 40.0, TEAL, 0),
            ("›", 40.0, TEAL, 1),
            ("Sounds", 84.0, TEAL, 2),
            ("Save", 66.0, PLUM, 3),
            ("Init", 58.0, PLUM, 4),
            ("Settings", 88.0, NEUTRAL, 5),
        ] {
            let r = c.rect(x, y + 11.0, w, 44.0);
            x += w + 9.0;
            let size = if w < 45.0 { 24.0 } else { 15.5 };
            if cx.button(r, label, col, size).clicked() {
                match what {
                    0 => self.step_sound(-1),
                    1 => self.step_sound(1),
                    2 => self.open_sounds(),
                    3 => self.open_save(),
                    4 => self.shared.load_program(&dexide_core::engine::Program::init_voice()),
                    _ => self.overlay = Overlay::Settings,
                }
            }
        }

        // The level meter, in LED steps of about 2.5 dB.
        let vu = f32::from_bits(self.shared.meters.vu.load(Relaxed));
        let db = 20.0 * vu.max(1e-5).log10();
        let voices = self.shared.meters.voices.load(Relaxed);
        let left = 1080.0;
        c.text(c.pos(left, y + 14.0), Align2::LEFT_CENTER, 13.0, false, SOFT, "Level");
        let notes = if voices == 1 { "1 note".into() } else { format!("{voices} notes") };
        c.text(c.pos(WIDTH - EDGE, y + 14.0), Align2::RIGHT_CENTER, 13.0, false, SOFT, notes);
        for i in 0..16 {
            let on = db > -40.0 + i as f32 * 2.6;
            let col = if i < 12 { SHAPES } else if i < 15 { HEARD } else { LED };
            let r = c.rect(left + i as f32 * 6.4, y + 30.0, 4.6, 22.0);
            c.fill(r, 1.0, if on { col } else { mix(GROOVE, col, 0.18) });
        }
    }

    fn algorithm(&mut self, cx: &mut Cx, l: &Layout) {
        let (x, y, w, h) = (EDGE, 94.0, 286.0, 232.0);
        let c = cx.c.clone();
        c.plate(c.rect(x, y, w, h));
        let n = self.shared.value(ix::ALGORITHM);
        let head = c.rect(x + 8.0, y + 7.0, 158.0, 30.0);
        if cx.button(head, &format!("Algorithm {n}"), TEAL, 15.5).clicked() {
            self.overlay = Overlay::Algorithms;
        }
        cx.number(c.rect(x + 172.0, y + 7.0, 108.0, 30.0), ix::FEEDBACK, "Feedback");
        let area = c.rect(x + 14.0, y + 48.0, w - 28.0, h - 74.0);
        self.draw_algorithm(cx, l, area, 1.15, true);
        c.text(c.pos(x + w / 2.0, y + h - 13.0), Align2::CENTER_CENTER, 13.0, false, SOFT, "to your ears");
    }

    /// Draws an algorithm in the box given. With `pick`, a click on an operator selects it.
    pub(crate) fn draw_algorithm(&mut self, cx: &mut Cx, l: &Layout, area: Rect, size: f32, pick: bool) {
        let c = cx.c.clone();
        let cols = l.columns.max(1) as f32;
        let box_w = (area.width() / (cols + 0.35)).min(50.0 * size * c.s) * 0.78;
        let row_h = (area.height() / l.rows as f32).min(62.0 * size * c.s);
        let box_h = (row_h * 0.62).min(box_w * 0.86);
        let col_w = (area.width() * 0.92 / cols).min(box_w * 1.9);
        let left = area.center().x - col_w * (cols - 1.0) / 2.0;
        let bottom = area.bottom() - box_h / 2.0 - 9.0 * size * c.s;
        let at = |op: usize| {
            let (col, row) = l.at[op - 1];
            pos2(left + col * col_w, bottom - row as f32 * row_h)
        };
        let on = |op: usize| self.shared.is_on(ix::operator(op, o::SWITCH));
        let wire = 2.6 * size.max(0.65);

        // The line to the output.
        let heard: Vec<usize> = (1..=6).filter(|op| l.heard[op - 1]).collect();
        let base = bottom + box_h / 2.0 + 7.0 * size * c.s;
        for op in &heard {
            c.line(&[at(*op) + vec2(0.0, box_h / 2.0), pos2(at(*op).x, base)], wire, HEARD);
        }
        let xs: Vec<f32> = heard.iter().map(|op| at(*op).x).collect();
        let (lo, hi) = (xs.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max));
        c.line(&[pos2(lo - box_w * 0.5, base), pos2(hi + box_w * 0.5, base)], wire, HEARD);

        for (from, to) in &l.links {
            let (a, b) = (at(*from) + vec2(0.0, box_h / 2.0), at(*to) - vec2(0.0, box_h / 2.0));
            let mid = b.y - (row_h - box_h) / 2.0;
            c.line(&[a, pos2(a.x, mid), pos2(b.x, mid), b], wire, LINE);
        }

        // The feedback loop, round the right-hand side of the stack.
        let (from, to) = l.feedback;
        let (a, b) = (at(from), at(to));
        let side = a.x.max(b.x) + box_w / 2.0 + 7.0 * size * c.s;
        let (gap, top) = (5.0 * size * c.s, b.y - box_h / 2.0);
        let low = a.y + box_h / 2.0 + gap;
        let fb = if self.shared.value(ix::FEEDBACK) > 0.0 { SHAPES } else { mix(PLATE, SHAPES, 0.4) };
        c.line(
            &[pos2(a.x, low), pos2(side, low), pos2(side, top - gap), pos2(b.x, top - gap), pos2(b.x, top)],
            wire,
            fb,
        );

        for op in 1..=6 {
            let r = Rect::from_center_size(at(op), vec2(box_w, box_h));
            let mut col = color(l, op);
            if !on(op) {
                col = mix(PLATE, col, 0.3);
            }
            c.fill(r, 5.0 * size, col);
            if pick {
                let sense = if cx.live { Sense::click() } else { Sense::hover() };
                let resp = cx.ui.interact(r.expand(4.0 * c.s), Id::unique(("algo op", op)), sense);
                if resp.clicked() {
                    self.selected = op;
                }
                if self.selected == op {
                    c.outline(r.expand(4.0 * c.s), 8.0, 2.4, INK);
                } else if cx.live && resp.hovered() {
                    c.outline(r.expand(4.0 * c.s), 8.0, 1.6, SOFT);
                }
            }
            c.text(r.center(), Align2::CENTER_CENTER, (box_h / c.s * 0.66).min(20.0), true, DARK_INK, op);
        }
    }

    fn operator_cards(&mut self, cx: &mut Cx, l: &Layout) {
        let c = cx.c.clone();
        let (x0, y, h) = (EDGE + 296.0, 94.0, 232.0);
        let gap = 8.0;
        let w = (INNER - 296.0 - 5.0 * gap) / 6.0;
        for op in 1..=6 {
            let x = x0 + (op - 1) as f32 * (w + gap);
            let r = c.rect(x, y, w, h);
            c.plate(r);
            let col = color(l, op);
            let switch = ix::operator(op, o::SWITCH);
            let on = self.shared.is_on(switch);
            let ink = if on { col } else { mix(PLATE, col, 0.45) };
            let sense = if cx.live { Sense::click() } else { Sense::hover() };
            let resp = cx.ui.interact(r, Id::unique(("card", op)), sense);
            if resp.clicked() {
                self.selected = op;
            }
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, op == self.selected, format!("Operator {op}"))
            });
            if self.selected == op {
                c.outline(r, 8.0, 2.6, INK);
            } else if cx.live && resp.hovered() {
                c.outline(r, 8.0, 1.6, LINE);
            }

            c.text(c.pos(x + 12.0, y + 22.0), Align2::LEFT_CENTER, 28.0, true, ink, op);
            // The on/off switch.
            let sw = c.rect(x + w - 50.0, y + 11.0, 40.0, 22.0);
            let sresp = cx.ui.interact(sw.expand(5.0 * c.s), Id::unique(("switch", op)), sense);
            if sresp.clicked() {
                self.shared.set_once(switch, if on { 0.0 } else { 1.0 });
                cx.touch(switch);
            }
            sresp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, format!("Operator {op} on"))
            });
            c.fill(sw, 11.0, if on { col } else { GROOVE });
            let knob = if on { sw.right_center() - vec2(11.0 * c.s, 0.0) } else { sw.left_center() + vec2(11.0 * c.s, 0.0) };
            c.p.circle_filled(knob, 8.0 * c.s, if on { DARK_INK } else { LINE });

            let role = if l.heard[op - 1] {
                "You hear it".to_string()
            } else {
                let t: Vec<String> = l.targets(op).map(|t| t.to_string()).collect();
                format!("Shapes {}", t.join(", "))
            };
            c.text(c.pos(x + 12.0, y + 49.0), Align2::LEFT_CENTER, 13.5, false, SOFT, role);

            let area = c.rect(x + 10.0, y + 63.0, w - 20.0, 62.0);
            c.fill(area, 4.0, GROOVE);
            let inner = area.shrink2(vec2(3.0, 5.0) * c.s);
            let env = envelope(&|i| self.shared.value(ix::operator(op, i)));
            draw_envelope(&c, inner, &env, ink, 2.0);

            let row = |n: f32| c.pos(x + 12.0, y + 143.0 + n * 23.0);
            let right = |n: f32| c.pos(x + w - 12.0, y + 143.0 + n * 23.0);
            c.text(row(0.0), Align2::LEFT_CENTER, 13.5, false, SOFT, "Pitch");
            c.text(right(0.0), Align2::RIGHT_CENTER, 16.0, true, INK, self.pitch_text(op));
            c.text(row(1.0), Align2::LEFT_CENTER, 13.5, false, SOFT, "Level");
            let level = self.shared.value(ix::operator(op, o::OUT_LEVEL));
            c.text(right(1.0), Align2::RIGHT_CENTER, 16.0, true, INK, level);

            // The bar shows the level set; the bright part is how loud the operator is right now.
            let bar = c.rect(x + 12.0, y + 184.0, w - 24.0, 8.0);
            c.fill(bar, 4.0, GROOVE);
            let mut part = bar;
            part.set_width(bar.width() * level / 99.0);
            c.fill(part, 4.0, mix(GROOVE, ink, 0.45));
            let live = self.shared.meters.op[6 - op].load(Relaxed) as f32 / (1 << 24) as f32;
            let db = 20.0 * live.max(1e-5).log10();
            let n = ((db + 60.0) / 66.0).clamp(0.0, 1.0);
            if n > 0.0 && on {
                part.set_width(bar.width() * n);
                c.fill(part, 4.0, ink);
            }

            // The number key that selects this operator.
            let hint = if self.standalone { format!("key {op}") } else { "click to edit".into() };
            let (text, col) = if self.selected == op { ("editing below".to_string(), INK) } else { (hint, LINE) };
            c.text(c.pos(x + w / 2.0, y + 213.0), Align2::CENTER_CENTER, 13.0, false, mix(col, SOFT, 0.35), text);
        }
    }

    fn pitch_text(&self, op: usize) -> String {
        let v = |i| self.shared.value(ix::operator(op, i));
        let (coarse, fine) = (v(o::COARSE), v(o::FINE));
        if v(o::FIXED) > 0.5 {
            let hz = 10f32.powf((coarse as i32 & 3) as f32 + fine / 100.0);
            if hz >= 1000.0 { format!("{:.2} kHz", hz / 1000.0) } else { format!("{hz:.1} Hz") }
        } else {
            let ratio = if coarse == 0.0 { 0.5 } else { coarse } * (1.0 + fine / 100.0);
            format!("× {ratio:.2}")
        }
    }

    fn operator(&mut self, cx: &mut Cx, l: &Layout) {
        let op = self.selected;
        let col = color(l, op);
        let c = cx.c.clone();
        let (x, y, h) = (EDGE, 336.0, 242.0);
        c.plate(c.rect(x, y, INNER, h));
        let p = |what: usize| ix::operator(op, what);

        // The envelope.
        let title = format!("Operator {op}: loudness over time");
        c.text(c.pos(x + 16.0, y + 20.0), Align2::LEFT_CENTER, 17.0, true, col, title);
        c.text(c.pos(x + 486.0, y + 20.0), Align2::RIGHT_CENTER, 13.5, false, SOFT, "drag the dots");
        let area = c.rect(x + 14.0, y + 36.0, 474.0, 114.0);
        c.fill(area, 5.0, GROOVE);
        let inner = c.rect(x + 22.0, y + 47.0, 458.0, 94.0);
        let env = envelope(&|i| self.shared.value(p(i)));
        let points = draw_envelope(&c, inner, &env, col, 3.0);
        let key_up = inner.left() + inner.width() * KEY_UP;
        dashed(&c, pos2(key_up, area.top() + 4.0 * c.s), pos2(key_up, area.bottom() - 4.0 * c.s));
        c.text(pos2(key_up + 6.0 * c.s, area.top() + 10.0 * c.s), Align2::LEFT_CENTER, 12.5, false, SOFT, "key let go");
        let playing = self.shared.meters.stage[6 - op].load(Relaxed);
        for (i, point) in points.iter().enumerate() {
            let k = -99.0 / (STAGE_WIDTH[i] * inner.width() / c.s);
            let level = 99.0 / (inner.height() / c.s);
            cx.dot(*point, Some((p(o::RATE + i), k)), Some((p(o::LEVEL + i), level)), playing == i as u8);
        }
        let times = self.stage_times(op);
        for i in 0..4 {
            let cell_x = x + 14.0 + i as f32 * 120.0;
            let r = c.rect(cell_x, y + 172.0, 114.0, 60.0);
            c.fill(r, 5.0, GROOVE);
            cx.number(c.rect(cell_x + 2.0, y + 174.0, 110.0, 27.0), p(o::RATE + i), "Speed");
            cx.number(c.rect(cell_x + 2.0, y + 203.0, 110.0, 27.0), p(o::LEVEL + i), "Level");
            // How long the stage really takes.
            let t = &times[i];
            let what = ["rises in", "then", "then", "fades in"][i];
            let t = if t == "at once" || t.starts_with("over") { t.clone() } else { format!("{what} {t}") };
            c.text(c.pos(cell_x + 57.0, y + 161.0), Align2::CENTER_CENTER, 13.0, false, SOFT, t);
        }

        // Pitch and sensitivity.
        let kx = x + 508.0;
        c.text(c.pos(kx + 4.0, y + 20.0), Align2::LEFT_CENTER, 17.0, true, INK, "Pitch");
        let text = self.pitch_text(op);
        c.text(c.pos(kx + 58.0, y + 20.0), Align2::LEFT_CENTER, 17.0, true, col, text);
        cx.toggle(c.rect(kx + 160.0, y + 8.0, 112.0, 25.0), p(o::FIXED), "Fixed pitch");
        for (n, (what, name)) in [(o::COARSE, "Coarse"), (o::FINE, "Fine"), (o::DETUNE, "Detune"), (o::OUT_LEVEL, "Level")]
            .iter()
            .enumerate()
        {
            cx.knob(kx + n as f32 * 71.0, y + 40.0, p(*what), name, col);
        }
        c.text(c.pos(kx + 4.0, y + 137.0), Align2::LEFT_CENTER, 17.0, true, INK, "Reacts to");
        for (n, (what, name)) in
            [(o::VELOCITY, "Velocity"), (o::AMP_SENS, "Tremolo"), (o::RATE_SCALING, "Key speed")].iter().enumerate()
        {
            cx.knob(kx + n as f32 * 71.0, y + 157.0, p(*what), name, col);
        }
        if cx.button(c.rect(kx + 217.0, y + 162.0, 58.0, 30.0), "Copy", NEUTRAL, 14.0).clicked() {
            self.clipboard = Some(std::array::from_fn(|i| self.shared.value(ix::operator(op, i))));
        }
        let can = self.clipboard.is_some();
        let paste = cx.button(
            c.rect(kx + 217.0, y + 200.0, 58.0, 30.0),
            "Paste",
            if can { NEUTRAL } else { mix(PLATE, NEUTRAL, 0.35) },
            14.0,
        );
        if let (true, Some(values)) = (paste.clicked(), self.clipboard) {
            for (i, v) in values.iter().enumerate() {
                self.shared.set_once(ix::operator(op, i), *v);
            }
        }

        self.key_scaling(cx, op, col, x + 806.0, y);
    }

    /// How an operator's level changes across the keyboard.
    fn key_scaling(&mut self, cx: &mut Cx, op: usize, col: Color32, x: f32, y: f32) {
        let c = cx.c.clone();
        let p = |what: usize| ix::operator(op, what);
        let v = |what: usize| self.shared.value(p(what)) as i32;
        c.text(c.pos(x, y + 20.0), Align2::LEFT_CENTER, 17.0, true, INK, "Level across the keyboard");
        let w = 342.0;
        let area = c.rect(x, y + 38.0, w, 126.0);
        c.fill(area, 5.0, GROOVE);
        let inner = area.shrink2(vec2(10.0, 16.0) * c.s);
        let (bp, depth, curve) = (
            v(o::BREAK_POINT),
            (v(o::LEFT_DEPTH), v(o::RIGHT_DEPTH)),
            (v(o::LEFT_CURVE), v(o::RIGHT_CURVE)),
        );
        // The break point covers MIDI notes 17 to 116.
        let key_x = |k: f32| inner.left() + k / 99.0 * inner.width();
        let mid = inner.center().y;
        let y_at = |k: i32| {
            let d = scale_level(k + 17, bp, depth, curve) as f32;
            (mid - d / 99.0 * inner.height() / 2.0).clamp(inner.top(), inner.bottom())
        };
        c.line(&[pos2(inner.left(), mid), pos2(inner.right(), mid)], 1.2, PLATE_EDGE);
        let curve_points: Vec<Pos2> = (0..=99).map(|k| pos2(key_x(k as f32), y_at(k))).collect();
        let mut fill = vec![pos2(inner.left(), mid)];
        fill.extend(&curve_points);
        fill.push(pos2(inner.right(), mid));
        for pair in curve_points.windows(2) {
            let quad = vec![pos2(pair[0].x, mid), pair[0], pair[1], pos2(pair[1].x, mid)];
            c.p.add(Shape::convex_polygon(quad, col.gamma_multiply(0.2), Stroke::NONE));
        }
        c.line(&curve_points, 3.0, col);
        for octave in 0..9 {
            // The Cs.
            let k = octave * 12 + 7;
            if k <= 99 {
                let at = pos2(key_x(k as f32), area.bottom() - 8.0 * c.s);
                c.text(at, Align2::CENTER_CENTER, 11.5, false, LINE, key_name_midi(k + 17));
            }
        }
        let steps = 99.0 / (inner.width() / c.s);
        cx.dot(pos2(key_x(bp as f32), mid), Some((p(o::BREAK_POINT), steps)), None, false);
        let at = pos2(key_x(bp as f32).clamp(area.left() + 60.0 * c.s, area.right() - 60.0 * c.s), area.top() + 10.0 * c.s);
        c.text(at, Align2::CENTER_CENTER, 12.5, false, SOFT, format!("break point {}", key_name(bp)));

        for (n, (name, curve, depth)) in
            [("Left", o::LEFT_CURVE, o::LEFT_DEPTH), ("Right", o::RIGHT_CURVE, o::RIGHT_DEPTH)].iter().enumerate()
        {
            let cx0 = x + n as f32 * 174.0;
            let r = c.rect(cx0, y + 172.0, 168.0, 60.0);
            c.fill(r, 5.0, GROOVE);
            cx.number(c.rect(cx0 + 2.0, y + 203.0, 164.0, 27.0), p(*depth), &format!("{name} depth"));
            // Four small curves to choose from: down or up, straight or bent.
            cx.choice(c.rect(cx0 + 2.0, y + 174.0, 164.0, 28.0), p(*curve), |c, r, i, ink| {
                let r = r.shrink2(vec2(12.0, 7.0) * c.s);
                let points: Vec<Pos2> = (0..=10)
                    .map(|k| {
                        let t = k as f32 / 10.0;
                        let bend = if i == 1 || i == 2 { t.powf(2.6) } else { t };
                        let up = if i >= 2 { 1.0 - bend } else { bend };
                        let x = if *name == "Left" { 1.0 - t } else { t };
                        pos2(r.left() + x * r.width(), r.top() + up * r.height())
                    })
                    .collect();
                c.line(&points, 2.0, ink);
            });
        }
    }

    /// The time each envelope stage takes for a key in the middle of the keyboard, worked out by
    /// running the engine's own envelope.
    fn stage_times(&mut self, op: usize) -> [String; 4] {
        let bytes: [i32; 9] = std::array::from_fn(|i| {
            let what = if i < 8 { i } else { o::OUT_LEVEL };
            self.shared.value(ix::operator(op, what)) as i32
        });
        let (key, times) = &mut self.time_cache[op - 1];
        if *key != Some(bytes) {
            *key = Some(bytes);
            *times = measure(bytes);
        }
        times.clone()
    }

    fn lfo(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y, h) = (EDGE, 588.0, 124.0);
        c.plate(c.rect(x, y, 452.0, h));
        c.text(c.pos(x + 14.0, y + 20.0), Align2::LEFT_CENTER, 17.0, true, INK, "LFO");
        cx.choice(c.rect(x + 58.0, y + 7.0, 224.0, 27.0), ix::LFO_WAVE, |c, r, i, ink| {
            let r = r.shrink2(vec2(8.0, 7.5) * c.s);
            let shape: Vec<(f32, f32)> = match i {
                0 => vec![(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)],
                1 => vec![(0.0, 1.0), (0.0, 0.0), (1.0, 1.0), (1.0, 0.0)],
                2 => vec![(0.0, 1.0), (1.0, 0.0), (1.0, 1.0)],
                3 => vec![(0.0, 1.0), (0.0, 0.0), (0.5, 0.0), (0.5, 1.0), (1.0, 1.0), (1.0, 0.0)],
                4 => (0..=16).map(|k| (k as f32 / 16.0, 0.5 - 0.5 * (k as f32 / 16.0 * std::f32::consts::TAU).sin())).collect(),
                _ => vec![(0.0, 0.7), (0.25, 0.7), (0.25, 0.1), (0.5, 0.1), (0.5, 1.0), (0.75, 1.0), (0.75, 0.4), (1.0, 0.4)],
            };
            let points: Vec<Pos2> =
                shape.iter().map(|(px, py)| pos2(r.left() + px * r.width(), r.top() + py * r.height())).collect();
            c.line(&points, 1.8, ink);
        });
        cx.toggle(c.rect(x + 292.0, y + 7.0, 150.0, 27.0), ix::LFO_SYNC, "Restart per note");
        for (n, (i, name)) in [
            (ix::LFO_RATE, "Speed"),
            (ix::LFO_DELAY, "Delay"),
            (ix::LFO_PITCH, "Vibrato"),
            (ix::PITCH_MOD_SENS, "Vibrato range"),
            (ix::LFO_AMP, "Tremolo"),
        ]
        .iter()
        .enumerate()
        {
            cx.knob(x + 22.0 + n as f32 * 87.0, y + 43.0, *i, name, NEUTRAL);
        }
    }

    fn pitch_envelope(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y, h) = (EDGE + 462.0, 588.0, 124.0);
        c.plate(c.rect(x, y, 330.0, h));
        c.text(c.pos(x + 14.0, y + 20.0), Align2::LEFT_CENTER, 17.0, true, INK, "Pitch over time");
        let area = c.rect(x + 12.0, y + 36.0, 146.0, 78.0);
        c.fill(area, 5.0, GROOVE);
        let inner = area.shrink2(vec2(9.0, 10.0) * c.s);
        let v = |i: usize| self.shared.value(i);
        let y_at = |level: f32| inner.bottom() - level / 99.0 * inner.height();
        c.line(&[pos2(inner.left(), y_at(50.0)), pos2(inner.right(), y_at(50.0))], 1.2, PLATE_EDGE);
        let quarter = inner.width() / 4.0;
        let mut points = vec![pos2(inner.left(), y_at(v(ix::PITCH_LEVEL + 3)))];
        for i in 0..4 {
            points.push(pos2(inner.left() + quarter * (i + 1) as f32, y_at(v(ix::PITCH_LEVEL + i))));
        }
        c.line(&points, 2.5, NEUTRAL);
        let stage = self.shared.meters.pitch_stage.load(Relaxed);
        let level = 99.0 / (inner.height() / c.s);
        for i in 0..4 {
            cx.dot(points[i + 1], None, Some((ix::PITCH_LEVEL + i, level)), stage == i as u8);
        }
        for i in 0..4 {
            let r = c.rect(x + 166.0, y + 10.0 + i as f32 * 26.5, 154.0, 24.0);
            c.fill(r, 4.0, GROOVE);
            let half = r.width() / 2.0;
            let left = Rect::from_min_size(r.min, vec2(half, r.height()));
            let right = left.translate(vec2(half, 0.0));
            cx.number(left, ix::PITCH_RATE + i, "Spd");
            cx.number(right, ix::PITCH_LEVEL + i, "Lvl");
        }
    }

    fn sound(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y, h) = (EDGE + 802.0, 588.0, 124.0);
        c.plate(c.rect(x, y, INNER - 802.0, h));
        c.text(c.pos(x + 14.0, y + 20.0), Align2::LEFT_CENTER, 17.0, true, INK, "Sound");
        cx.toggle(c.rect(x + 82.0, y + 7.0, 72.0, 27.0), ix::MONO, "Mono");
        cx.toggle(c.rect(x + 162.0, y + 7.0, 190.0, 27.0), ix::OSC_SYNC, "Restart wave per note");
        for (n, (i, name)) in [
            (ix::CUTOFF, "Cutoff"),
            (ix::RESONANCE, "Reso"),
            (ix::TRANSPOSE, "Transpose"),
            (ix::TUNE, "Tune"),
            (ix::OUTPUT, "Volume"),
        ]
        .iter()
        .enumerate()
        {
            cx.knob(x + 11.0 + n as f32 * 70.0, y + 43.0, *i, name, NEUTRAL);
        }
    }

    /// The bank's 32 sounds, one button each, as on the DX7.
    fn bank(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let y = 724.0;
        let gap = 6.0;
        let (w, h) = ((INNER - 7.0 * gap) / 8.0, 23.0);
        let names: Vec<String> = {
            let bank = self.shared.bank();
            (0..32).map(|i| bank.cartridge.name(i)).collect()
        };
        let slot = self.shared.slot();
        for (i, name) in names.iter().enumerate() {
            let (col, row) = (i % 8, i / 8);
            let r = c.rect(EDGE + col as f32 * (w + gap), y + row as f32 * (h + gap), w, h);
            let sense = if cx.live { Sense::click() } else { Sense::hover() };
            let resp = cx.ui.interact(r, Id::unique(("sound", i)), sense);
            if resp.clicked() {
                self.shared.select(i);
            }
            let on = i == slot;
            c.membrane(r, if on { INK } else { TEAL }, cx.live && resp.hovered(), resp.is_pointer_button_down_on());
            c.text(r.left_center() + vec2(22.0 * c.s, 0.0), Align2::RIGHT_CENTER, 12.5, false, DARK_INK, i + 1);
            c.text(r.left_center() + vec2(30.0 * c.s, 0.0), Align2::LEFT_CENTER, 14.5, true, DARK_INK, name.trim_end());
            if on {
                c.lamp(r.right_center() - vec2(10.0 * c.s, 0.0), true);
            }
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, format!("{} {name}", i + 1))
            });
        }
    }
}

fn key_name_midi(note: i32) -> String {
    dexide_core::params::note_name(note)
}

/// Where the key is let go, as a part of the width.
const KEY_UP: f32 = 0.72;
/// The widest each stage can be.
const STAGE_WIDTH: [f32; 4] = [0.2, 0.24, 0.24, 0.26];

struct Envelope {
    start: f32,
    points: [(f32, f32); 4],
}

/// The envelope as points in a unit square. The width of a stage follows its speed setting, which
/// is easier to handle than true time: that runs from milliseconds to minutes.
fn envelope(v: &dyn Fn(usize) -> f32) -> Envelope {
    let level = |i: usize| v(o::LEVEL + i) / 99.0;
    let width = |i: usize| 0.008 + (1.0 - v(o::RATE + i) / 99.0) * (STAGE_WIDTH[i] - 0.008);
    let x1 = width(0);
    let x2 = x1 + width(1);
    let x3 = x2 + width(2);
    Envelope {
        start: level(3),
        points: [(x1, level(0)), (x2, level(1)), (x3, level(2)), (KEY_UP + width(3), level(3))],
    }
}

fn draw_envelope(c: &Canvas, r: Rect, e: &Envelope, col: Color32, width: f32) -> [Pos2; 4] {
    let at = |(x, y): (f32, f32)| pos2(r.left() + x * r.width(), r.bottom() - y * r.height());
    let [a, b, s, end] = e.points;
    let line: Vec<Pos2> =
        [(0.0, e.start), a, b, s, (KEY_UP, s.1), end, (1.0, end.1)].into_iter().map(at).collect();
    for pair in line.windows(2) {
        let quad = vec![pos2(pair[0].x, r.bottom()), pair[0], pair[1], pos2(pair[1].x, r.bottom())];
        c.p.add(Shape::convex_polygon(quad, col.gamma_multiply(0.22), Stroke::NONE));
    }
    c.line(&line, width, col);
    e.points.map(at)
}

fn dashed(c: &Canvas, a: Pos2, b: Pos2) {
    c.p.extend(Shape::dashed_line(&[a, b], Stroke::new(1.2 * c.s, LINE), 4.0 * c.s, 4.0 * c.s));
}

fn measure(b: [i32; 9]) -> [String; 4] {
    const RATE: f64 = 48000.0;
    let rt = RateTables::new(RATE);
    let mut env = Env::default();
    let level = dexide_core::engine::env::scale_out_level(b[8]).min(127) << 5;
    env.init(&rt, [b[0], b[1], b[2], b[3]], [b[4], b[5], b[6], b[7]], level, 0);
    let mut blocks = [0usize; 4];
    const LONGEST: usize = 60 * 750;
    let mut n = 0;
    while env.stage() < 3 && n < LONGEST {
        blocks[env.stage() as usize] += 1;
        env.next(&rt);
        n += 1;
    }
    env.key(&rt, false);
    n = 0;
    while env.stage() < 4 && n < LONGEST {
        blocks[3] += 1;
        env.next(&rt);
        n += 1;
    }
    blocks.map(|n| {
        let s = n as f64 * 64.0 / RATE;
        if n >= LONGEST {
            "over 1 min".into()
        } else if n <= 1 {
            "at once".into()
        } else if s < 0.1 {
            format!("{:.0} ms", s * 1000.0)
        } else if s < 10.0 {
            format!("{s:.1} s")
        } else {
            format!("{s:.0} s")
        }
    })
}
