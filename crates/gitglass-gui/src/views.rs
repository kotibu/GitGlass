use super::*;
fn color(s: &str) -> Color32 {
    match s.trim() {
        "??" => Color32::LIGHT_BLUE,
        "!!" => Color32::GRAY,
        "D" => Color32::LIGHT_RED,
        "A" => MINT,
        "UU" | "AA" | "DD" | "AU" | "UA" | "UD" | "DU" => Color32::RED,
        _ => Color32::GOLD,
    }
}
impl App {
    fn menu(&mut self, ui: &mut Ui, context: &str) {
        for a in self
            .actions
            .clone()
            .into_iter()
            .filter(|a| a.context == context)
        {
            self.action(ui, a)
        }
    }
    fn tree(&mut self, ui: &mut Ui, dir: PathBuf) {
        let state = self
            .tree
            .entry(dir.clone())
            .or_insert_with(|| Directory::load(dir));
        state.poll();
        let entries = match state {
            Directory::Ready(entries) => entries.clone(),
            Directory::Loading(_) => {
                ui.spinner();
                return;
            }
            Directory::Failed(e) => {
                ui.colored_label(Color32::LIGHT_RED, e.as_str());
                return;
            }
        };
        for entry in entries.iter() {
            let p = &entry.path;
            let name = p.file_name().unwrap().to_string_lossy();
            let rel = p
                .strip_prefix(&self.r.root)
                .unwrap_or(p)
                .display()
                .to_string();
            if entry.directory {
                let nested = entry.repository;
                let res = CollapsingHeader::new(format!(
                    "{}{}",
                    if nested { "[git] " } else { "" },
                    name
                ))
                .id_salt(p)
                .show(ui, |ui| self.tree(ui, p.clone()));
                res.header_response.context_menu(|ui| {
                    self.path = rel;
                    if nested && ui.button("Open repository").clicked() {
                        self.open(p.clone());
                        ui.close_menu()
                    }
                    self.menu(ui, "path")
                });
            } else if rel.contains(&self.search) {
                let r = ui.selectable_label(self.path == rel, name.as_ref());
                if r.clicked() || r.secondary_clicked() {
                    self.path = rel
                }
                r.context_menu(|ui| self.menu(ui, "path"));
            }
        }
    }
    pub fn explorer(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("WORKING TREE").small().strong());
        ui.monospace(&self.path);
        ui.horizontal_wrapped(|ui| self.menu(ui, "path"));
        if !self.search.is_empty() {
            ui.label(format!("{} matching files", self.matches.len()));
            ScrollArea::vertical().show_rows(ui, 23., self.matches.len(), |ui, range| {
                for i in range {
                    let Some(path) = self.matches.get(i).and_then(|n| self.r.files.get(*n)) else {
                        continue;
                    };
                    let r = ui.selectable_label(&self.path == path, path);
                    if r.clicked() || r.secondary_clicked() {
                        self.path = path.clone()
                    }
                    r.context_menu(|ui| self.menu(ui, "path"));
                }
            });
            return;
        }
        ScrollArea::both().show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
            for panel in self
                .actions
                .iter()
                .map(|a| a.panel.clone())
                .filter(|p| !p.is_empty())
                .collect::<std::collections::BTreeSet<_>>()
            {
                ui.collapsing(&panel, |ui| {
                    for a in self
                        .actions
                        .clone()
                        .into_iter()
                        .filter(|a| a.panel == panel)
                    {
                        self.action(ui, a)
                    }
                });
            }
            CollapsingHeader::new("Changes")
                .default_open(true)
                .show(ui, |ui| {
                    for i in 0..self.r.changes.len() {
                        let c = &self.r.changes[i];
                        if !c.path.contains(&self.search) {
                            continue;
                        }
                        let response = ui.selectable_label(
                            self.path == c.path,
                            RichText::new(format!("{}  {}", c.xy, c.path))
                                .monospace()
                                .color(color(&c.xy)),
                        );
                        if response.clicked() || response.secondary_clicked() {
                            self.path = c.path.clone()
                        }
                        response.context_menu(|ui| self.menu(ui, "path"));
                    }
                });
            CollapsingHeader::new("Files")
                .default_open(true)
                .show(ui, |ui| self.tree(ui, self.r.root.clone()));
        });
    }
    pub fn graph(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("History");
            if ui.button("HEAD").clicked() {
                self.jump = true;
                self.search.clear();
                self.author.clear();
                self.branch.clear();
                self.date.clear()
            }
            for (v, h) in [
                (&mut self.author, "Author"),
                (&mut self.branch, "Branch / ref"),
                (&mut self.date, "Since YYYY-MM-DD"),
            ] {
                ui.add(TextEdit::singleline(v).hint_text(h).desired_width(115.));
            }
            ui.add(Slider::new(&mut self.zoom, 0.75..=2.).show_value(false));
            if self.selected.len() == 2 && ui.button("Compare").clicked() {
                self.cmd = Some(draft(vec![vec![
                    "diff".into(),
                    self.selected[0].clone(),
                    self.selected[1].clone(),
                ]]))
            }
        });
        ui.separator();
        let key = (
            format!(
                "{:?}",
                (&self.search, &self.author, &self.branch, &self.date)
            ),
            self.r.generation,
        );
        if key != self.filter_key {
            self.filter_key = key;
            self.filtered.clear();
            let mut ancestors = std::collections::HashSet::new();
            let q = self.search.to_lowercase();
            for (i, c) in self.r.graph.iter().enumerate() {
                if !self.branch.is_empty() {
                    if !c.refs.contains(&self.branch) && !ancestors.contains(c.hash.as_str()) {
                        continue;
                    }
                    ancestors.extend(c.parents.split_whitespace())
                }
                if c.date >= self.date
                    && c.author.contains(&self.author)
                    && (q.is_empty()
                        || [&c.hash, &c.title, &c.refs, &c.body]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&q)))
                {
                    self.filtered.push(i)
                }
            }
        }
        let h = 24. * self.zoom;
        let mut scroll = ScrollArea::both();
        if self.jump {
            self.jump = false;
            if let Some(i) = self.r.graph.iter().position(|c| c.refs.contains("HEAD")) {
                scroll = scroll.vertical_scroll_offset(i as f32 * (h + ui.spacing().item_spacing.y))
            }
        }
        let colors = [
            MINT,
            Color32::LIGHT_BLUE,
            Color32::from_rgb(193, 152, 255),
            Color32::GOLD,
        ];
        scroll.show_rows(ui, h, self.filtered.len(), |ui, range| {
            for i in range {
                let idx = self.filtered[i];
                let c = &self.r.graph[idx];
                let hash = c.hash.clone();
                let w = ui.available_width().max(850.);
                let (rect, r) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                let p = ui.painter_at(rect.expand2(vec2(0., 2.)));
                if self.selected.contains(&hash) || r.hovered() {
                    p.rect_filled(rect, 2., ui.visuals().selection.bg_fill);
                }
                let y = rect.center().y;
                let x = |lane: usize| rect.left() + 10. + lane as f32 * 13. * self.zoom;
                let step = h + ui.spacing().item_spacing.y;
                if idx > 0 && i > 0 && self.filtered[i - 1] + 1 == idx {
                    for &(a, b) in &self.r.graph[idx - 1].edges {
                        p.line_segment(
                            [pos2(x(a), y - step), pos2(x(b), y)],
                            Stroke::new(1.7_f32, colors[a % 4]),
                        );
                    }
                }
                if self.filtered.get(i + 1) == Some(&(idx + 1)) {
                    for &(a, b) in &c.edges {
                        p.line_segment(
                            [pos2(x(a), y), pos2(x(b), y + step)],
                            Stroke::new(1.7_f32, colors[a % 4]),
                        );
                    }
                }
                p.circle_filled(pos2(x(c.lane), y), 4.5 * self.zoom, colors[c.lane % 4]);
                let left = x(c
                    .lane
                    .max(c.edges.iter().map(|e| e.0.max(e.1)).max().unwrap_or(0))
                    + 2)
                .max(rect.left() + 88.);
                p.text(
                    pos2(left, y),
                    Align2::LEFT_CENTER,
                    &hash[..7],
                    FontId::monospace(12.),
                    MINT,
                );
                p.with_clip_rect(Rect::from_min_max(
                    rect.min,
                    pos2(rect.right() - 200., rect.bottom()),
                ))
                .text(
                    pos2(left + 66., y),
                    Align2::LEFT_CENTER,
                    format!("{}  {}", c.refs, c.title),
                    FontId::proportional(14.),
                    ui.visuals().text_color(),
                );
                p.text(
                    pos2(rect.right() - 6., y),
                    Align2::RIGHT_CENTER,
                    format!(
                        "{}   {}",
                        c.author.chars().take(14).collect::<String>(),
                        c.date
                    ),
                    FontId::proportional(12.),
                    Color32::GRAY,
                );
                let r = r.on_hover_text(format!(
                    "{}\n{}\n{}   {}\n{}\nParents: {}",
                    c.title, c.body, c.author, c.date, hash, c.parents
                ));
                if r.clicked() || r.secondary_clicked() {
                    if !ui.input(|i| i.modifiers.command) {
                        self.selected.clear()
                    }
                    self.selected.push(hash.clone())
                }
                if r.double_clicked() {
                    self.cmd = Some(draft(vec![vec!["show".into(), hash]]))
                }
                r.context_menu(|ui| self.menu(ui, "hash"));
            }
        });
    }
}
