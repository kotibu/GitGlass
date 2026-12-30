use eframe::egui::*;
use gitglass_core::*;
use gitglass_terminal::Terminal;
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};
mod actions;
mod directory;
use directory::Directory;
mod console;
mod views;
const MINT: Color32 = Color32::from_rgb(90, 214, 177);
struct App {
    r: Repo,
    inactive: HashMap<PathBuf, (Repo, Vec<Terminal>)>,
    settings: Settings,
    location: String,
    path: String,
    selected: Vec<String>,
    search: String,
    author: String,
    date: String,
    branch: String,
    zoom: f32,
    actions: Vec<Action>,
    edit: Option<Action>,
    cmd: Option<String>,
    message: String,
    source: String,
    saved: String,
    check: Instant,
    palette: bool,
    query: String,
    prefs: bool,
    matches: Vec<usize>,
    side: bool,
    bottom: bool,
    tab: usize,
    terms: Vec<Terminal>,
    active: usize,
    tree: HashMap<PathBuf, Directory>,
    filtered: Vec<usize>,
    filter_key: (String, u64),
    jump: bool,
}
pub fn run(root: PathBuf) -> eframe::Result {
    eframe::run_native(
        "GitGlass",
        eframe::NativeOptions {
            viewport: ViewportBuilder::default().with_inner_size([1250., 810.]),
            ..Default::default()
        },
        Box::new(move |cc| {
            let settings = Settings::load();
            let source = config();
            let actions = parse(&source).unwrap_or_else(|_| parse(DEFAULT).unwrap());
            let mut app = App {
                r: Repo::open(root),
                inactive: HashMap::new(),
                side: !settings.hide_side,
                bottom: !settings.hide_console,
                settings,
                location: String::new(),
                path: String::new(),
                selected: vec![],
                search: String::new(),
                author: String::new(),
                date: String::new(),
                branch: String::new(),
                zoom: 1.,
                actions,
                edit: None,
                cmd: None,
                message: parse(&source).err().unwrap_or_default(),
                saved: source.clone(),
                source,
                check: Instant::now(),
                palette: false,
                query: String::new(),
                prefs: false,
                matches: vec![],

                tab: 0,
                terms: vec![],
                active: 0,
                tree: HashMap::new(),
                filtered: vec![],
                filter_key: Default::default(),
                jump: false,
            };
            app.remember();
            app.theme(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}
impl App {
    fn remember(&mut self) {
        self.location = self.r.root.display().to_string();
        if !self.settings.repos.contains(&self.r.root) {
            self.settings.repos.push(self.r.root.clone());
        }
        if let Err(e) = self.settings.save() {
            self.message = e.to_string()
        }
    }
    fn open(&mut self, p: PathBuf) {
        if !p.is_dir() {
            self.message = "Directory unavailable".into();
            return;
        }
        let p = Repo::discover(p);
        if p == self.r.root {
            return;
        }
        self.matches.clear();
        let (next, shells) = self
            .inactive
            .remove(&p)
            .unwrap_or_else(|| (Repo::open(p), vec![]));
        let old = std::mem::replace(&mut self.r, next);
        let terms = std::mem::replace(&mut self.terms, shells);
        self.inactive.insert(old.root.clone(), (old, terms));
        self.active = 0;
        self.r.refresh();
        self.path.clear();
        self.selected.clear();
        self.cmd = None;
        self.edit = None;
        self.tree.clear();

        self.tab = 0;
        self.filtered.clear();
        self.filter_key = Default::default();
        self.remember()
    }
    fn theme(&self, ctx: &Context) {
        let mut v = if self.settings.light {
            Visuals::light()
        } else {
            let mut v = Visuals::dark();
            v.panel_fill = Color32::from_rgb(26, 30, 37);
            v.window_fill = v.panel_fill;
            v.extreme_bg_color = Color32::from_rgb(17, 21, 27);
            v
        };
        v.selection.bg_fill = Color32::from_rgb(36, 88, 97);
        v.widgets.hovered.bg_fill = Color32::from_rgb(49, 92, 102);
        if let Some([r, g, b]) = self.settings.panel_rgb {
            v.panel_fill = Color32::from_rgb(r, g, b);
            v.window_fill = v.panel_fill
        }
        if let Some([r, g, b]) = self.settings.selection_rgb {
            v.selection.bg_fill = Color32::from_rgb(r, g, b)
        }
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.button_padding = vec2(9., 4.);
            s.spacing.item_spacing = vec2(6., 4.);
            s.spacing.interact_size.y = 23.;
        });
    }
}
impl eframe::App for App {
    fn save(&mut self, _: &mut dyn eframe::Storage) {
        self.settings.hide_side = !self.side;
        self.settings.hide_console = !self.bottom;
        if let Err(e) = self.settings.save() {
            self.message = e.to_string()
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(if self.tab == 2 { 32 } else { 120 }));
        let old = self.r.generation;
        self.r.poll();
        if old != self.r.generation {
            self.tree.clear()
        }
        if self.check.elapsed() > Duration::from_secs(1) {
            self.check = Instant::now();
            let s = config();
            if s != self.saved {
                self.saved = s.clone();
                self.source = s.clone();
                match parse(&s) {
                    Ok(a) => self.actions = a,
                    Err(e) => self.message = e,
                }
            }
        }
        if self.tab != 2 && !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::P)) {
                self.palette = true
            }
            for a in self.actions.clone() {
                let pressed = ctx.input(|i| {
                    i.events.iter().any(|e| {
                        let Event::Key {
                            key,
                            modifiers,
                            pressed: true,
                            repeat: false,
                            ..
                        } = e
                        else {
                            return false;
                        };
                        let ctrl = if modifiers.command { "Ctrl+" } else { "" };
                        let alt = if modifiers.alt { "Alt+" } else { "" };
                        let shift = if modifiers.shift { "Shift+" } else { "" };
                        format!("{ctrl}{alt}{shift}{}", key.name())
                            .eq_ignore_ascii_case(&a.shortcut)
                    })
                });
                if pressed && self.r.enabled(&a) {
                    self.begin(a)
                }
            }
        }
        TopBottomPanel::top("bar").show(ctx, |ui| {
            ui.add_space(5.);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(20., 22.), Sense::hover());
                let p = ui.painter();
                let a = rect.min + vec2(4., 4.);
                let b = rect.min + vec2(4., 18.);
                let c = rect.min + vec2(16., 5.);
                p.line_segment([a, b], (2., MINT));
                p.line_segment([b, c], (2., MINT));
                for at in [a, b, c] {
                    p.circle_filled(at, 3., MINT);
                }
                ui.label(RichText::new("GitGlass").strong().size(19.).color(MINT));
                ui.separator();
                ui.toggle_value(&mut self.side, "Explorer");
                ui.toggle_value(&mut self.bottom, "Console");
                ui.text_edit_singleline(&mut self.location);
                if ui.button("Open").clicked() {
                    self.open(self.location.clone().into())
                }
                ui.add(
                    TextEdit::singleline(&mut self.search).hint_text("Search files and history"),
                )
                .on_hover_text("Search files, hashes, refs and commits");
                if ui.button("Settings").clicked() {
                    self.prefs = true
                }
            });
            ui.horizontal_wrapped(|ui| {
                for p in self.settings.repos.clone() {
                    if ui
                        .selectable_label(
                            p == self.r.root,
                            p.file_name().unwrap_or_default().to_string_lossy(),
                        )
                        .on_hover_text(p.display().to_string())
                        .clicked()
                    {
                        self.open(p)
                    }
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                for a in self
                    .actions
                    .clone()
                    .into_iter()
                    .filter(|a| a.panel.is_empty())
                    .take(6)
                {
                    self.action(ui, a)
                }
                if ui.button("All actions   Ctrl+P").clicked() {
                    self.palette = true
                }
                if ui.button("Refresh").clicked() {
                    self.r.refresh()
                }
                if self.r.busy {
                    ui.spinner();
                    if ui.button("Cancel").clicked() {
                        self.r.cancel()
                    }
                }
            });
            ui.add_space(4.);
        });
        TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(MINT, &self.r.branch);
                ui.separator();
                ui.label(format!(
                    "{} changes   {} commits",
                    self.r.changes.iter().filter(|c| c.xy != "!!").count(),
                    self.r.graph.len()
                ));
                if !self.message.is_empty() && ui.button(&self.message).clicked() {
                    self.message.clear()
                }
            });
        });
        if self.bottom {
            TopBottomPanel::bottom("console")
                .resizable(true)
                .min_height(88.)
                .default_height(195.)
                .show(ctx, |ui| {
                    ui.set_min_height(ui.available_height());
                    self.console(ui)
                });
        }
        if self.filter_key
            != (
                format!(
                    "{:?}",
                    (&self.search, &self.author, &self.branch, &self.date)
                ),
                self.r.generation,
            )
        {
            self.matches.clear();
            if !self.search.is_empty() {
                let q = self.search.to_lowercase();
                self.matches.extend(
                    self.r
                        .files
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.to_lowercase().contains(&q))
                        .map(|(i, _)| i),
                );
            }
        }
        if self.side {
            SidePanel::left("explorer")
                .resizable(true)
                .default_width(260.)
                .show(ctx, |ui| self.explorer(ui));
        }
        CentralPanel::default().show(ctx, |ui| self.graph(ui));
        self.dialogs(ctx);
    }
}
