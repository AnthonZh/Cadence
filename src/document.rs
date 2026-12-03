use super::*;

const RECENT_FILE: &str = "recent-projects.json";
const RECENT_LIMIT: usize = 10;

#[derive(Clone, Copy)]
enum UnsavedChoice {
    Save,
    Discard,
    Cancel,
}

pub fn load_recent_files() -> Vec<String> {
    fs::read(platform::existing_config_file(RECENT_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn current_directory() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn is_native_document(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()) == Some(FILE_EXTENSION)
}

/// Asks what to do with unsaved edits. Buttons appear in the given order.
fn unsaved_changes_window(
    ctx: &egui::Context,
    title: &str,
    message: &str,
    buttons: [(&str, UnsavedChoice); 3],
) -> Option<UnsavedChoice> {
    let mut chosen = None;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(message);
            ui.horizontal(|ui| {
                for (label, choice) in buttons {
                    if ui.button(label).clicked() {
                        chosen = Some(choice);
                    }
                }
            });
        });
    chosen
}

impl DrillApp {
    pub(super) fn document_name(&self) -> &str {
        self.file_path
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled.mdrill")
    }

    pub(super) fn save(&mut self) {
        if let Some(path) = self.file_path.clone() {
            self.save_to(path);
        } else {
            self.save_as();
        }
    }

    pub(super) fn save_as(&mut self) {
        let start = current_directory().join(format!("Untitled.{FILE_EXTENSION}"));
        let Some(mut path) = platform::choose(platform::DialogKind::SaveProject, &start) else {
            return;
        };
        if !is_native_document(&path) {
            path.set_extension(FILE_EXTENSION);
        }
        self.save_to(path);
    }

    fn save_to(&mut self, path: PathBuf) {
        match self.show.save(&path) {
            Ok(()) => {
                self.dirty = false;
                self.remember_file(&path);
                self.status = format!("Saved {}", path.display());
                self.file_path = Some(path);
            }
            Err(error) => self.status = format!("Save failed: {error}"),
        }
    }

    pub(super) fn open(&mut self) {
        let kind = platform::DialogKind::OpenProject;
        if let Some(path) = platform::choose(kind, &current_directory()) {
            self.request_open(path);
        }
    }

    pub(super) fn request_open(&mut self, path: PathBuf) {
        if self.dirty {
            self.pending_open_path = Some(path);
            self.confirm_open = true;
        } else {
            self.open_path(path);
        }
    }

    fn open_pending(&mut self) {
        self.confirm_open = false;
        if let Some(path) = self.pending_open_path.take() {
            self.open_path(path);
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        let show = match Show::load(&path) {
            Ok(show) => show,
            Err(error) => {
                self.status = format!("Open failed: {error}");
                return;
            }
        };
        self.stop_playback();
        self.show = show;
        self.undo.clear();
        self.redo.clear();

        self.current = 0;
        self.playhead = 0.0;
        self.active_subset = None;
        self.selected.clear();
        self.selected_symmetry_axis = None;
        self.motion_route.clear();
        self.follow_order.clear();
        self.tool = Tool::Select;
        self.show_project_hub = false;

        self.remember_file(&path);
        if is_native_document(&path) {
            self.status = format!("Opened {}", path.display());
            self.dirty = false;
            self.file_path = Some(path);
        } else {
            self.status = "Imported legacy project; save to create an .mdrill document".into();
            self.dirty = true;
            self.file_path = None;
        }
    }

    fn remember_file(&mut self, path: &Path) {
        let path = path.to_string_lossy().into_owned();
        self.recent_files.retain(|recent| *recent != path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(RECENT_LIMIT);
        self.save_recent_files();
    }

    pub(super) fn clear_recent_files(&mut self) {
        self.recent_files.clear();
        self.save_recent_files();
    }

    /// Losing this list is harmless, so a failed write does not interrupt the user.
    fn save_recent_files(&self) {
        if let Ok(bytes) = serde_json::to_vec_pretty(&self.recent_files) {
            let _ = fs::write(platform::config_file(RECENT_FILE), bytes);
        }
    }

    pub(super) fn export(&mut self) {
        let path = PathBuf::from(format!("set-{}.png", self.current + 1));
        self.status = match chart::export(&self.show, self.current, &path) {
            Ok(()) => format!("Exported {}", path.display()),
            Err(error) => format!("Export failed: {error}"),
        };
    }

    pub(super) fn export_performer_packets(&mut self) {
        let kind = platform::DialogKind::ExportFolder;
        let Some(directory) = platform::choose(kind, &current_directory()) else {
            return;
        };
        let directory = directory.join("performer-drill-packets");
        self.status = match drill_sheet::export_performer_packets(&self.show, &directory) {
            Ok(count) => format!(
                "Exported {count} performer packet(s) to {}",
                directory.display()
            ),
            Err(error) => format!("Packet export failed: {error}"),
        };
    }

    pub(super) fn attach_music(&mut self) {
        let kind = platform::DialogKind::OpenMusic;
        if let Some(path) = platform::choose(kind, &current_directory()) {
            self.snapshot();
            self.show.music.path = Some(path.to_string_lossy().into_owned());
            self.status = format!("Attached music: {}", path.display());
        }
    }

    pub(super) fn request_new_drill(&mut self) {
        if self.dirty {
            self.confirm_new = true;
        } else {
            self.new_drill();
        }
    }

    fn new_drill(&mut self) {
        self.stop_audio();
        *self = Self {
            shortcuts: self.shortcuts.clone(),
            recent_files: self.recent_files.clone(),
            show_project_hub: false,
            dirty: true,
            status: "New unsaved drill".into(),
            ..Self::default()
        };
    }

    pub(super) fn unsaved_changes_windows(&mut self, ctx: &egui::Context) {
        if self.confirm_new {
            self.confirm_new_drill(ctx);
        }
        if self.confirm_open {
            self.confirm_open_drill(ctx);
        }
        if self.confirm_close {
            self.confirm_close_app(ctx);
        }
    }

    /// Returns whether it is safe to replace the drill after the user's choice.
    fn resolve_unsaved_changes(&mut self, choice: UnsavedChoice) -> bool {
        match choice {
            UnsavedChoice::Save => {
                self.save();
                // The drill is still dirty when saving failed or was cancelled.
                !self.dirty
            }
            UnsavedChoice::Discard => true,
            UnsavedChoice::Cancel => false,
        }
    }

    fn confirm_new_drill(&mut self, ctx: &egui::Context) {
        let buttons = [
            ("Cancel", UnsavedChoice::Cancel),
            ("Save and Create", UnsavedChoice::Save),
            ("Discard and Create", UnsavedChoice::Discard),
        ];
        let message = "Save changes before creating a new drill?";
        match unsaved_changes_window(ctx, "Unsaved Drill", message, buttons) {
            Some(UnsavedChoice::Cancel) => self.confirm_new = false,
            Some(choice) if self.resolve_unsaved_changes(choice) => self.new_drill(),
            _ => {}
        }
    }

    fn confirm_open_drill(&mut self, ctx: &egui::Context) {
        let buttons = [
            ("Cancel", UnsavedChoice::Cancel),
            ("Save and Open", UnsavedChoice::Save),
            ("Discard and Open", UnsavedChoice::Discard),
        ];
        let message = "Opening another drill will discard unsaved edits.";
        match unsaved_changes_window(ctx, "Unsaved Drill", message, buttons) {
            Some(UnsavedChoice::Cancel) => {
                self.confirm_open = false;
                self.pending_open_path = None;
            }
            Some(choice) if self.resolve_unsaved_changes(choice) => self.open_pending(),
            _ => {}
        }
    }

    fn confirm_close_app(&mut self, ctx: &egui::Context) {
        let buttons = [
            ("Save and Close", UnsavedChoice::Save),
            ("Discard and Close", UnsavedChoice::Discard),
            ("Cancel", UnsavedChoice::Cancel),
        ];
        let message = "Save changes before closing Cadence?";
        match unsaved_changes_window(ctx, "Unsaved changes", message, buttons) {
            Some(UnsavedChoice::Cancel) => self.confirm_close = false,
            Some(choice) if self.resolve_unsaved_changes(choice) => {
                self.confirm_close = false;
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
    }
}
