use super::*;
use gitglass_terminal::Color;
fn ansi(c: Color, default: Color32) -> Color32 {
    match c {
        Color::Default => default,
        Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        Color::Idx(i) => match i {
            0..=15 => {
                let b = if i >= 8 { 255 } else { 185 };
                let k = if i >= 8 { 95 } else { 30 };
                Color32::from_rgb(
                    if i & 1 != 0 { b } else { k },
                    if i & 2 != 0 { b } else { k },
                    if i & 4 != 0 { b } else { k },
                )
            }
            16..=231 => {
                let i = i - 16;
                Color32::from_rgb(i / 36 * 51, i / 6 % 6 * 51, i % 6 * 51)
            }
            _ => Color32::from_gray(8 + (i - 232) * 10),
        },
    }
}
impl App {
    pub fn console(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.tab, 0, "Output");
            ui.selectable_value(&mut self.tab, 1, "Command history");
            for i in 0..self.terms.len() {
                if ui
                    .selectable_label(
                        self.tab == 2 && self.active == i,
                        format!("Shell {}", i + 1),
                    )
                    .clicked()
                {
                    self.active = i;
                    self.tab = 2
                }
            }
            if ui.button("+ Terminal").clicked() {
                match Terminal::open(&self.r.root, &self.settings.shell) {
                    Ok(t) => {
                        self.active = self.terms.len();
                        self.terms.push(t);
                        self.tab = 2
                    }
                    Err(e) => self.message = e.to_string(),
                }
            }
            if self.tab == 2 && ui.button("Close shell").clicked() {
                self.terms.remove(self.active);
                self.tab = 0
            }
        });
        ui.separator();
        if self.tab == 0 {
            if self.r.output.is_empty() {
                if let Some(r) = self.r.history.front() {
                    ui.monospace(format!(
                        "{}   git {:?}   exit {:?}   {} ms",
                        r.cwd, r.args, r.code, r.ms
                    ));
                }
                ui.weak("Select a command in history to inspect its output. Double-click a commit to review git show.");
            }
            ScrollArea::both().show(ui, |ui| {
                ui.add(Label::new(RichText::new(&self.r.output).monospace()).selectable(true));
            });
            return;
        }
        if self.tab == 1 {
            ScrollArea::vertical().show(ui, |ui| {
                for (i, r) in self.r.history.iter().enumerate() {
                    if ui
                        .button(format!(
                            "{i}   git {:?}    {:?}    {} ms",
                            r.args, r.code, r.ms
                        ))
                        .clicked()
                    {
                        self.r.output = describe(r);
                        self.tab = 0
                    }
                }
            });
            return;
        }
        let term = &mut self.terms[self.active];
        let font = FontId::monospace(14.);
        let w = ui.fonts(|f| f.glyph_width(&font, 'M'));
        let h = 17.;
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        if response.clicked() {
            response.request_focus()
        }
        let rows = (rect.height() / h).max(1.) as u16;
        let cols = (rect.width() / w).max(2.) as u16;
        term.resize(rows, cols);
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0., Color32::from_rgb(15, 18, 23));
        if response.has_focus() {
            for e in ui.input(|i| i.events.clone()) {
                let s = match e {
                    Event::Text(s) | Event::Paste(s) => s,
                    Event::Copy => {
                        ui.ctx()
                            .copy_text(term.parser.lock().unwrap().screen().contents());
                        continue;
                    }
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => match key {
                        Key::Enter => "\r",
                        Key::Backspace => "\x7f",
                        Key::Tab => "\t",
                        Key::Escape => "\x1b",
                        Key::ArrowUp => "\x1b[A",
                        Key::ArrowDown => "\x1b[B",
                        Key::ArrowLeft => "\x1b[D",
                        Key::ArrowRight => "\x1b[C",
                        _ if modifiers.ctrl && key.name().len() == 1 => {
                            let _ =
                                term.send(&((key.name().as_bytes()[0] & 31) as char).to_string());
                            continue;
                        }
                        _ => continue,
                    }
                    .into(),
                    _ => continue,
                };
                if let Err(e) = term.send(&s) {
                    self.message = e.to_string()
                }
            }
        }
        let parser = term.parser.lock().unwrap();
        let screen = parser.screen();
        for y in 0..rows {
            for x in 0..cols {
                if let Some(c) = screen.cell(y, x) {
                    let at = rect.min + vec2(w * x as f32, h * y as f32);
                    let bg = ansi(c.bgcolor(), Color32::TRANSPARENT);
                    if bg != Color32::TRANSPARENT {
                        p.rect_filled(Rect::from_min_size(at, vec2(w, h)), 0., bg);
                    }
                    if c.has_contents() {
                        p.text(
                            at,
                            Align2::LEFT_TOP,
                            c.contents(),
                            font.clone(),
                            ansi(c.fgcolor(), Color32::LIGHT_GRAY),
                        );
                    }
                    if (y, x) == screen.cursor_position() && !screen.hide_cursor() {
                        p.rect_filled(
                            Rect::from_min_size(at, vec2(w, 2.)),
                            0.,
                            if response.has_focus() {
                                MINT
                            } else {
                                Color32::GRAY
                            },
                        );
                    }
                }
            }
        }
    }
}
