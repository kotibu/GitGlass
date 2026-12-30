use super::*;
impl App {
    pub fn begin(&mut self, mut a: Action) {
        self.palette = false;
        for f in &mut a.fields {
            if f.name == "message" && f.value.is_empty() {
                f.value = self.settings.template.clone()
            }
        }
        if a.fields.is_empty() {
            match a.expand(&self.path, self.selected.last().map_or("", String::as_str)) {
                Ok(v) => self.cmd = Some(draft(v)),
                Err(e) => self.message = e,
            }
        } else {
            self.edit = Some(a)
        }
    }
    pub fn action(&mut self, ui: &mut Ui, a: Action) {
        let hash = self.selected.last().map_or("", String::as_str);
        let enabled = self.r.enabled(&a)
            && match a.context.as_str() {
                "path" => !self.path.is_empty(),
                "hash" => !hash.is_empty(),
                _ => true,
            };
        let commands = a
            .expand(&self.path, hash)
            .unwrap_or_else(|_| a.steps.iter().map(|v| v[1..].to_vec()).collect());
        let hover = format!(
            "{} {}   {}\n{}\n{}\n{}\nRuns in order, then refreshes status, files and graph.",
            a.icon,
            a.label,
            a.shortcut,
            explain(&commands),
            self.r.root.display(),
            ENV
        );
        if ui
            .add_enabled(enabled, Button::new(&a.label))
            .on_hover_text(hover)
            .clicked()
        {
            self.begin(a)
        }
    }
    pub fn dialogs(&mut self, ctx: &Context) {
        let mut open = self.palette;
        Window::new("Command palette")
            .open(&mut open)
            .show(ctx, |ui| {
                ui.text_edit_singleline(&mut self.query);
                ScrollArea::vertical().show(ui, |ui| {
                    for a in self.actions.clone() {
                        if a.label.to_lowercase().contains(&self.query.to_lowercase()) {
                            ui.horizontal(|ui| {
                                self.action(ui, a.clone());
                                ui.weak(format!("{:?}", a.steps));
                            });
                        }
                    }
                });
            });
        self.palette &= open;
        let mut open = self.prefs;
        Window::new("Preferences")
            .open(&mut open)
            .default_width(620.)
            .show(ctx, |ui| {
                if ui
                    .checkbox(&mut self.settings.light, "Light theme")
                    .changed()
                {
                    self.theme(ctx)
                }
                ui.label("Shell executable (empty = system default)");
                ui.text_edit_singleline(&mut self.settings.shell);
                ui.label("Commit template");
                ui.text_edit_multiline(&mut self.settings.template);
                ui.label(file("actions.gul").display().to_string());
                let local=self.r.root.join(".gitglass/actions.gul");
                if local.is_file(){
                    if ui.button("Review repository GUL").clicked(){
                        match std::fs::read_to_string(local){Ok(text)=>self.source=text,Err(e)=>self.message=e.to_string()}
                    }
                    ui.colored_label(Color32::GOLD,"Review all steps before trusting. Saving replaces global actions for all repositories.");
                }
                ScrollArea::both().max_height(340.).show(ui, |ui| {
                    ui.add(TextEdit::multiline(&mut self.source).code_editor())
                });
                if ui.button("Trust, validate and save globally").clicked() {
                    match parse(&self.source).and_then(|_| {
                        self.settings
                            .save()
                            .and_then(|_| std::fs::write(file("actions.gul"), &self.source))
                            .map_err(|e| e.to_string())
                    }) {
                        Ok(_) => self.message = "Saved".into(),
                        Err(e) => self.message = e,
                    }
                }
            });
        self.prefs = open;
        if let Some(mut a) = self.edit.take() {
            let mut keep = true;
            let mut done = false;
            Window::new(&a.label).open(&mut keep).show(ctx, |ui| {
                for f in &mut a.fields {
                    ui.label(&f.name);
                    match f.kind.as_str() {
                        "select" => {
                            ComboBox::from_id_salt(&f.name)
                                .selected_text(&f.value)
                                .show_ui(ui, |ui| {
                                    for opt in &f.options {
                                        ui.selectable_value(&mut f.value, opt.clone(), opt);
                                    }
                                });
                        }
                        "toggle" => {
                            let mut b = f.value == "true";
                            ui.checkbox(&mut b, &f.name);
                            f.value = b.to_string()
                        }
                        _ => {
                            ui.text_edit_multiline(&mut f.value);
                        }
                    }
                }
                if ui.button("Review arguments").clicked() {
                    match a.expand(&self.path, self.selected.last().map_or("", String::as_str)) {
                        Ok(v) => {
                            self.cmd = Some(draft(v));
                            done = true
                        }
                        Err(e) => self.message = e,
                    }
                }
            });
            if keep && !done {
                self.edit = Some(a)
            }
        }
        if let Some(mut s) = self.cmd.take() {
            let mut keep = true;
            let mut done = false;
            Window::new("Command X-Ray   /   git").open(&mut keep).default_width(550.).show(ctx,|ui|{
                ui.monospace(self.r.root.display().to_string());
                ui.weak(ENV);
                ui.separator();
                ui.monospace(preview(&s));
                ui.label("One JSON array per git invocation, in order");
                ui.add(TextEdit::multiline(&mut s).code_editor().desired_width(f32::INFINITY));
                ui.colored_label(Color32::GOLD,"Check arguments. Commands can overwrite files, rewrite history or publish changes. No automatic rollback.");
                if ui.add_enabled(!self.r.busy,Button::new("Confirm and run")).clicked(){
                    match self.r.execute(&s){
                        Ok(())=>{self.tab=0;self.bottom=true;done=true}
                        Err(e)=>self.message=e
                    }
                }
            });
            if keep && !done {
                self.cmd = Some(s)
            }
        }
    }
}
