use super::*;

const SHORTCUT_FILE: &str = "shortcuts.json";

pub fn load_shortcuts() -> ShortcutConfig {
    ShortcutConfig::load(&platform::existing_config_file(SHORTCUT_FILE))
}

impl DrillApp {
    pub(super) fn shortcut_editor(&mut self, ctx: &egui::Context) {
        if !self.show_shortcut_editor {
            return;
        }
        if let Some(action) = self.recording_shortcut {
            self.record_shortcut(ctx, action);
        }

        let mut open = true;
        egui::Window::new("Keyboard Shortcuts")
            .open(&mut open)
            .default_size([theme::SHORTCUT_WINDOW_WIDTH, theme::SHORTCUT_WINDOW_HEIGHT])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Restore Defaults").clicked() {
                        self.shortcuts = ShortcutConfig::default();
                        self.recording_shortcut = None;
                        self.save_shortcuts();
                    }
                    ui.label("Click a binding, then press a shortcut. Backspace clears it.");
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("shortcut_grid")
                        .num_columns(3)
                        .striped(true)
                        .spacing([theme::GRID_FORM_X_SPACING, theme::GRID_FORM_Y_SPACING])
                        .show(ui, |ui| {
                            for action in Action::ALL {
                                self.shortcut_row(ui, action);
                            }
                        });
                });
                ui.separator();
                ui.label(&self.shortcut_status);
            });
        self.show_shortcut_editor = open;
        if !open {
            self.recording_shortcut = None;
        }
    }

    fn record_shortcut(&mut self, ctx: &egui::Context, action: Action) {
        let pressed = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, modifiers)) = pressed else {
            return;
        };
        if key == egui::Key::Escape {
            self.recording_shortcut = None;
            self.shortcut_status = "Recording cancelled".into();
            return;
        }
        if key == egui::Key::Backspace {
            self.bind_shortcut(action, Shortcut::unassigned());
            return;
        }

        let candidate = Shortcut::from_key(key, modifiers);
        if let Some(conflict) = self.shortcuts.conflict(action, &candidate) {
            self.shortcut_status = format!(
                "{} is already assigned to {}",
                candidate.display(),
                conflict.label()
            );
            return;
        }
        self.bind_shortcut(action, candidate);
    }

    fn shortcut_row(&mut self, ui: &mut egui::Ui, action: Action) {
        let binding = if self.recording_shortcut == Some(action) {
            "Press shortcut…".into()
        } else {
            self.shortcuts.display(action)
        };
        let binding_size = [theme::SHORTCUT_BINDING_WIDTH, theme::TOOL_SIZE];
        let clear_size = [theme::SHORTCUT_CLEAR_WIDTH, theme::TOOL_SIZE];

        ui.label(action.label());
        if ui
            .add_sized(binding_size, egui::Button::new(binding))
            .clicked()
        {
            self.recording_shortcut = Some(action);
            self.shortcut_status = "Press Escape to cancel or Backspace to clear".into();
        }
        if ui
            .add_sized(clear_size, egui::Button::new("Clear"))
            .clicked()
        {
            self.bind_shortcut(action, Shortcut::unassigned());
        }
        ui.end_row();
    }

    fn bind_shortcut(&mut self, action: Action, shortcut: Shortcut) {
        self.shortcuts.bindings.insert(action, shortcut);
        self.recording_shortcut = None;
        self.save_shortcuts();
    }

    fn save_shortcuts(&mut self) {
        let path = platform::config_file(SHORTCUT_FILE);
        self.shortcut_status = match self.shortcuts.save(&path) {
            Ok(()) => format!("Saved to {}", path.display()),
            Err(error) => format!("Could not save shortcuts: {error}"),
        };
    }
}
