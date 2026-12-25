//! Controls for one parameter: knobs, number cells, switches and draggable dots.

use dexide_core::{
    Shared,
    params::{Kind, params},
};
use egui::{Align2, Color32, CursorIcon, Id, Pos2, Rect, Response, Sense, Ui, Vec2, pos2, vec2};

use crate::theme::*;

/// What every control needs: the window, the synth, and the parameter last touched.
pub struct Cx<'a> {
    pub ui: &'a mut Ui,
    pub c: Canvas,
    pub shared: &'a Shared,
    pub touched: &'a mut Option<(usize, f64)>,
    /// False while something is open on top of the panel.
    pub live: bool,
}

impl Cx<'_> {
    pub fn sense(&self) -> Sense {
        if self.live { Sense::click_and_drag() } else { Sense::hover() }
    }

    pub fn touch(&mut self, i: usize) {
        *self.touched = Some((i, self.ui.input(|i| i.time)));
    }

    /// A small choice that belongs to no parameter.
    pub fn pick(&mut self, r: Rect, key: impl std::hash::Hash + std::fmt::Debug, on: bool, label: &str, size: f32) -> bool {
        let sense = if self.live { Sense::click() } else { Sense::hover() };
        let resp = self.ui.interact(r, Id::unique(("pick", key)), sense);
        let hover = self.live && resp.hovered();
        if on || hover {
            self.c.fill(r.shrink(2.0 * self.c.s), 4.0, if on { NEUTRAL } else { PLATE_EDGE });
        }
        self.c.text(r.center(), Align2::CENTER_CENTER, size, true, if on { DARK_INK } else { INK }, label);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
        resp.clicked()
    }

    /// A flat button with a word on it.
    pub fn button(&mut self, r: Rect, label: &str, color: Color32, size: f32) -> Response {
        let sense = if self.live { Sense::click() } else { Sense::hover() };
        let resp = self.ui.interact(r, Id::unique(("button", label, r.min.x as i32, r.min.y as i32)), sense);
        self.c.membrane(r, color, self.live && resp.hovered(), resp.is_pointer_button_down_on());
        self.c.text(r.center(), Align2::CENTER_CENTER, size, true, DARK_INK, label);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        resp
    }

    /// Makes a parameter follow the mouse. `along` turns movement in panel units into steps.
    fn drag(&mut self, resp: &Response, i: usize, along: impl Fn(Vec2) -> f32) {
        let id = resp.id.with(("drag", i));
        if resp.drag_started() {
            self.shared.begin(i);
            self.ui.data_mut(|d| d.insert_temp(id, self.shared.value(i)));
        }
        if resp.dragged() {
            let fine = self.ui.input(|i| i.modifiers.shift);
            let step = along(resp.drag_delta() / self.c.s) * if fine { 0.1 } else { 1.0 };
            let v = self.ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(self.shared.value(i));
            let p = &params()[i];
            let v = (v + step).clamp(p.min, p.max);
            self.ui.data_mut(|d| d.insert_temp(id, v));
            self.shared.set(i, v);
            self.touch(i);
        }
        if resp.drag_stopped() {
            self.shared.end(i);
        }
    }

    /// Mouse wheel, double click and the right-click menu, which all controls share.
    fn common(&mut self, resp: &Response, i: usize) {
        let p = &params()[i];
        if !self.live {
            return;
        }
        if resp.hovered() {
            self.touch(i);
            let (scroll, fine) = self.ui.input(|i| (i.smooth_scroll_delta.y, i.modifiers.shift));
            if scroll != 0.0 {
                let id = resp.id.with("wheel");
                let step = if p.is_stepped() { 12.0 } else { 1.2 };
                let sum = self.ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0) + scroll / step;
                let whole = if p.is_stepped() { sum.trunc() } else { sum };
                self.ui.data_mut(|d| d.insert_temp(id, sum - whole));
                let unit = if p.is_stepped() { 1.0 } else { 0.01 * if fine { 0.1 } else { 1.0 } };
                if whole != 0.0 {
                    self.shared.set_once(i, self.shared.value(i) + whole * unit);
                }
            }
        }
        if resp.double_clicked() {
            self.shared.set_once(i, self.shared.saved_value(i));
        }
        let shared = self.shared;
        let font = self.c.font(15.0, false);
        resp.context_menu(|ui| {
            ui.style_mut().override_font_id = Some(font);
            ui.set_min_width(230.0 * self.c.s);
            ui.label(format!("{}: {}", p.name, p.show(shared.value(i))));
            ui.horizontal(|ui| {
                ui.label("Type a value:");
                let id = ui.scope_id().with("typed");
                let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
                let edit = ui.add(egui::TextEdit::singleline(&mut text).desired_width(70.0 * self.c.s));
                if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if let Some(v) = p.read(&text) {
                        shared.set_once(i, v);
                    }
                    text.clear();
                    ui.close();
                }
                ui.data_mut(|d| d.insert_temp(id, text));
            });
            if ui.button("Back to the saved value").clicked() {
                shared.set_once(i, shared.saved_value(i));
                ui.close();
            }
            ui.separator();
            match shared.mapped_cc(i) {
                Some(cc) => {
                    if ui.button(format!("Let go of MIDI controller {cc}")).clicked() {
                        shared.map_cc(cc, None);
                        ui.close();
                    }
                }
                None => {
                    if ui.button("Learn a MIDI controller").clicked() {
                        shared.learn(Some(i));
                        ui.close();
                    }
                }
            }
        });
    }

    /// Steps per panel unit, so that small ranges do not feel twitchy.
    fn speed(&self, i: usize) -> f32 {
        let p = &params()[i];
        let range = p.max - p.min;
        if p.is_stepped() { (range / 160.0).max(1.0 / 14.0).min(1.0 / 1.4) } else { range / 200.0 }
    }

    /// A round knob with its value in the middle and its name below. `x, y` is the top left of a
    /// box 58 wide and 74 high.
    pub fn knob(&mut self, x: f32, y: f32, i: usize, name: &str, color: Color32) {
        let r = self.c.rect(x, y, 58.0, 74.0);
        let resp = self.ui.interact(r, Id::unique(("knob", i)), self.sense());
        let speed = self.speed(i);
        self.drag(&resp, i, |d| (d.x - d.y) * speed);
        self.common(&resp, i);
        let hot = self.live && (resp.hovered() || resp.dragged());

        let p = &params()[i];
        let v = self.shared.value(i);
        let centre = self.c.pos(x + 29.0, y + 28.0);
        let radius = 23.0 * self.c.s;
        let arc = |a: f32, b: f32| -> Vec<Pos2> {
            let n = ((b - a).abs() * 30.0) as usize + 2;
            (0..n)
                .map(|k| {
                    let t = (0.75 + 1.5 * (a + (b - a) * k as f32 / (n - 1) as f32)) * std::f32::consts::PI;
                    centre + vec2(t.cos(), t.sin()) * radius
                })
                .collect()
        };
        self.c.p.circle_filled(centre, 27.5 * self.c.s, GROOVE);
        self.c.p.circle_filled(centre, 18.5 * self.c.s, if hot { PLATE_EDGE } else { PLATE });
        self.c.line(&arc(0.0, 1.0), 4.5, mix(GROOVE, PLATE_EDGE, 0.55));
        // Knobs that can go below zero fill from the middle.
        let from = if p.min < 0.0 { p.normalize(0.0) } else { 0.0 };
        let n = p.normalize(v);
        if (n - from).abs() > 0.001 {
            self.c.line(&arc(from, n), 4.5, color);
        }
        let tip = arc(n, n)[0];
        self.c.p.circle_filled(tip, 4.2 * self.c.s, INK);
        let text = p.show(v);
        let text = text.trim_end_matches(" cent");
        let size = if text.len() > 3 { 13.5 } else { 16.0 };
        self.c.text(centre, Align2::CENTER_CENTER, size, true, INK, text);
        self.c.text(self.c.pos(x + 29.0, y + 66.0), Align2::CENTER_CENTER, 13.0, false, SOFT, name);
        self.describe(&resp, i);
    }

    /// For screen readers.
    fn describe(&self, resp: &Response, i: usize) {
        let p = &params()[i];
        let v = self.shared.value(i);
        resp.widget_info(|| egui::WidgetInfo::slider(true, v as f64, &p.name));
        if resp.hovered() && self.live {
            self.ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
    }

    /// A name and a number side by side; drag up or down.
    pub fn number(&mut self, r: Rect, i: usize, name: &str) {
        let resp = self.ui.interact(r, Id::unique(("number", i)), self.sense());
        let speed = self.speed(i);
        self.drag(&resp, i, |d| (d.x - d.y) * speed);
        self.common(&resp, i);
        if self.live && (resp.hovered() || resp.dragged()) {
            self.c.fill(r, 5.0, PLATE_EDGE);
        }
        let pad = 9.0 * self.c.s;
        self.c.text(r.left_center() + vec2(pad, 0.0), Align2::LEFT_CENTER, 13.5, false, SOFT, name);
        let v = params()[i].show(self.shared.value(i));
        self.c.text(r.right_center() - vec2(pad, 0.0), Align2::RIGHT_CENTER, 17.0, true, INK, v);
        self.describe(&resp, i);
    }

    /// An on/off button with a lamp.
    pub fn toggle(&mut self, r: Rect, i: usize, name: &str) {
        let resp = self.ui.interact(r, Id::unique(("toggle", i)), self.sense());
        self.common_menu_only(&resp, i);
        if resp.clicked() {
            self.shared.set_once(i, if self.shared.is_on(i) { 0.0 } else { 1.0 });
            self.touch(i);
        }
        let on = self.shared.is_on(i);
        let hover = self.live && resp.hovered();
        self.c.fill(r, 5.0, if hover { PLATE_EDGE } else { GROOVE });
        self.c.lamp(r.left_center() + vec2(12.0 * self.c.s, 0.0), on);
        let at = r.left_center() + vec2(22.0 * self.c.s, 0.0);
        self.c.text(at, Align2::LEFT_CENTER, 13.5, on, if on { INK } else { SOFT }, name);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    }

    fn common_menu_only(&mut self, resp: &Response, i: usize) {
        // A double click on a switch is two clicks, not a reset.
        if !resp.double_clicked() {
            self.common(resp, i);
        }
    }

    /// A row of choices with words on them. Each gets room for its own word.
    pub fn words(&mut self, r: Rect, i: usize) {
        let Kind::Choice(names) = params()[i].kind else { return };
        let long: f32 = names.iter().map(|n| n.chars().count() as f32 + 2.4).sum();
        self.c.fill(r, 5.0, GROOVE);
        let mut x = r.left();
        for (n, name) in names.iter().enumerate() {
            let w = r.width() * (name.chars().count() as f32 + 2.4) / long;
            let cell = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()));
            x += w;
            self.option(cell, i, n, name, NEUTRAL);
        }
    }

    /// One of the values of a choice, as a button of its own.
    pub fn option(&mut self, cell: Rect, i: usize, n: usize, name: &str, color: Color32) {
        let sense = if self.live { Sense::click() } else { Sense::hover() };
        let resp = self.ui.interact(cell, Id::unique(("choice", i, n)), sense);
        let hover = self.live && resp.hovered();
        if hover {
            self.touch(i);
        }
        if resp.clicked() {
            self.shared.set_once(i, n as f32);
        }
        let on = self.shared.value(i) as usize == n;
        if on || hover {
            self.c.fill(cell.shrink(2.0 * self.c.s), 4.0, if on { color } else { PLATE_EDGE });
        }
        let ink = if on { DARK_INK } else { INK };
        self.c.text(cell.center(), Align2::CENTER_CENTER, 14.0, true, ink, name);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    }

    /// A sliding switch, 44 by 24.
    pub fn slider_switch(&mut self, x: f32, y: f32, i: usize, color: Color32) {
        let r = self.c.rect(x, y, 44.0, 24.0);
        let resp = self.ui.interact(r.expand(4.0 * self.c.s), Id::unique(("slide", i)), self.sense());
        self.common_menu_only(&resp, i);
        let on = self.shared.is_on(i);
        if resp.clicked() {
            self.shared.set_once(i, if on { 0.0 } else { 1.0 });
            self.touch(i);
        }
        self.c.fill(r, 12.0, if on { color } else { GROOVE });
        let side = vec2(12.0 * self.c.s, 0.0);
        let at = if on { r.right_center() - side } else { r.left_center() + side };
        self.c.p.circle_filled(at, 8.5 * self.c.s, if on { DARK_INK } else { LINE });
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &params()[i].name));
    }

    /// A row of choices; the chosen one is lit.
    pub fn choice(&mut self, r: Rect, i: usize, draw: impl Fn(&Canvas, Rect, usize, Color32)) {
        let Kind::Choice(names) = params()[i].kind else { return };
        let w = r.width() / names.len() as f32;
        self.c.fill(r, 5.0, GROOVE);
        for (n, name) in names.iter().enumerate() {
            let cell = Rect::from_min_size(pos2(r.left() + w * n as f32, r.top()), vec2(w, r.height()));
            let sense = if self.live { Sense::click() } else { Sense::hover() };
            let resp = self.ui.interact(cell, Id::unique(("choice", i, n)), sense);
            if self.live && resp.hovered() {
                self.touch(i);
            }
            if resp.clicked() {
                self.shared.set_once(i, n as f32);
            }
            let on = self.shared.value(i) as usize == n;
            if on {
                self.c.fill(cell.shrink(1.5 * self.c.s), 4.0, NEUTRAL);
            } else if self.live && resp.hovered() {
                self.c.fill(cell.shrink(1.5 * self.c.s), 4.0, PLATE_EDGE);
            }
            draw(&self.c, cell, n, if on { DARK_INK } else { SOFT });
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, *name));
        }
    }

    /// A dot in a graph that changes one parameter sideways and another up and down. The numbers
    /// are steps per panel unit.
    pub fn dot(&mut self, at: Pos2, x: Option<(usize, f32)>, y: Option<(usize, f32)>, lit: bool) {
        let key = x.or(y).map_or(0, |a| a.0);
        let r = Rect::from_center_size(at, Vec2::splat(26.0 * self.c.s));
        let resp = self.ui.interact(r, Id::unique(("dot", key)), self.sense());
        if let Some((i, k)) = x {
            self.drag(&resp, i, |d| d.x * k);
        }
        if let Some((i, k)) = y {
            self.drag(&resp, i, |d| -d.y * k);
        }
        let hot = self.live && (resp.hovered() || resp.dragged());
        if hot {
            self.ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        self.c.p.circle_filled(at, if hot { 9.0 } else { 7.0 } * self.c.s, GROOVE);
        self.c.p.circle_filled(at, if hot { 7.5 } else { 5.5 } * self.c.s, if lit { LED } else { INK });
    }
}
