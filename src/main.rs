#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod assignment;
mod canvas;
mod chart;
mod commands;
mod compass;
mod components;
mod constraints;
mod document;
mod drill_sheet;
mod editing;
mod field;
mod geometry;
mod guide_inspector;
mod guide_tools;
mod guides;
mod hub;
mod icons;
mod inspector;
mod model;
mod motion;
mod motion_input;
mod palettes;
mod platform;
mod playback;
mod shortcut_editor;
mod shortcuts;
mod symmetric_assignment;
mod symmetry;
mod theme;
mod timeline;
mod tool_panel;
mod workspace;

use assignment::{CompassRoute, Moves};
use canvas::{FieldView, draw_dashed_line};
use compass::CompassPreview;
use components::ComponentClipboard;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, PointerButton, Pos2, Rect, Sense, Stroke, Vec2,
};
use geometry::{
    is_closed, nearest_on_path, path_length, point_on_path, project_to_segment, rotated_point,
};
use guide_tools::ShapePreset;
use guides::GuideTransform;
use inspector::ReferenceEditor;
use model::{
    COUNT_TOLERANCE, FILE_EXTENSION, FormationGuide, GuideKind, Point, Set, Show, Subset,
    SymmetryAxis, SymmetryMode,
};
use motion::FollowRoute;
use palettes::PickChooser;
use shortcuts::{Action, Shortcut, ShortcutConfig};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Child,
    time::{Duration, Instant},
};
use symmetric_assignment::{SymmetryScore, measure_symmetry, symmetric_assignment};
use tool_panel::ToolPage;

const FIELD_W: f32 = field::LENGTH_STEPS;
const FIELD_H: f32 = field::WIDTH_STEPS;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Select,
    Place,
    Pan,
    LineGuide,
    CircleGuide,
    SplineGuide,
    MotionRoute,
}

struct DrillApp {
    show: Show,
    undo: Vec<Show>,
    redo: Vec<Show>,
    dirty: bool,
    file_path: Option<PathBuf>,
    pending_open_path: Option<PathBuf>,
    recent_files: Vec<String>,

    // Playback. Counts are measured from the start of the show.
    current: usize,
    active_subset: Option<u32>,
    playhead: f32,
    playing: bool,
    last_frame: Instant,
    snap_playhead: bool,
    beat_snap: f32,
    audio_process: Option<Child>,

    // Selection
    selected: BTreeSet<u32>,
    selected_guide: Option<u32>,
    selected_symmetry_axis: Option<u32>,
    pick_chooser: Option<PickChooser>,
    component_clipboard: Option<ComponentClipboard>,

    // Canvas
    tool: Tool,
    zoom: f32,
    pan: Vec2,
    cursor_field: Option<Point>,
    dragging_dots: bool,
    box_start: Option<Pos2>,
    box_current: Option<Pos2>,
    guide_start: Option<Point>,
    guide_current: Option<Point>,
    show_grid: bool,
    show_labels: bool,
    snap_to_grid: bool,
    grid_snap_steps: f32,
    nudge_steps: f32,

    // Inspector
    reference_editor: Option<ReferenceEditor>,
    guide_offset_x_yards: f32,
    guide_offset_y_yards: f32,
    guide_rotation_degrees: f32,
    guide_scale: f32,
    compass_preview: Option<CompassPreview>,

    // Tool properties
    tool_page: ToolPage,
    component_scale: f32,
    component_angle: f32,
    component_pivot_override: Option<Point>,
    /// Measured in yards.
    component_translation: Point,
    rotation_fraction: f32,
    rotation_degrees: f32,
    rotation_use_path: bool,
    motion_route: Vec<Point>,
    follow_route: FollowRoute,
    follow_order: Vec<u32>,
    follow_travel_steps: f32,
    follow_reverse: bool,
    move_delay: f32,
    move_duration: f32,
    move_stagger: f32,
    move_pace: f32,

    // Windows
    status: String,
    show_project_hub: bool,
    show_component_tools: bool,
    show_preview: bool,
    show_inspector: bool,
    show_shape_palette: bool,
    show_music_setup: bool,
    confirm_new: bool,
    confirm_open: bool,
    confirm_close: bool,
    allow_close: bool,
    shortcuts: ShortcutConfig,
    show_shortcut_editor: bool,
    recording_shortcut: Option<Action>,
    shortcut_status: String,
}

impl Default for DrillApp {
    fn default() -> Self {
        Self {
            show: Show::default(),
            undo: vec![],
            redo: vec![],
            dirty: false,
            file_path: None,
            pending_open_path: None,
            recent_files: document::load_recent_files(),

            current: 0,
            active_subset: None,
            playhead: 0.0,
            playing: false,
            last_frame: Instant::now(),
            snap_playhead: true,
            beat_snap: 1.0,
            audio_process: None,

            selected: BTreeSet::new(),
            selected_guide: None,
            selected_symmetry_axis: None,
            pick_chooser: None,
            component_clipboard: None,

            tool: Tool::Select,
            zoom: 1.0,
            pan: Vec2::ZERO,
            cursor_field: None,
            dragging_dots: false,
            box_start: None,
            box_current: None,
            guide_start: None,
            guide_current: None,
            show_grid: true,
            show_labels: true,
            snap_to_grid: true,
            grid_snap_steps: 1.0,
            nudge_steps: 1.0,

            reference_editor: None,
            guide_offset_x_yards: 0.0,
            guide_offset_y_yards: 0.0,
            guide_rotation_degrees: 0.0,
            guide_scale: 1.0,
            compass_preview: None,

            tool_page: ToolPage::Transform,
            component_scale: 1.0,
            component_angle: 0.0,
            component_pivot_override: None,
            component_translation: Point::default(),
            rotation_fraction: 0.25,
            rotation_degrees: 90.0,
            rotation_use_path: false,
            motion_route: vec![],
            follow_route: FollowRoute::Forward,
            follow_order: vec![],
            follow_travel_steps: 16.0,
            follow_reverse: false,
            move_delay: 0.0,
            move_duration: 8.0,
            move_stagger: 0.0,
            move_pace: 1.0,

            status: "Ready".into(),
            show_project_hub: true,
            show_component_tools: false,
            show_preview: true,
            show_inspector: true,
            show_shape_palette: false,
            show_music_setup: false,
            confirm_new: false,
            confirm_open: false,
            confirm_close: false,
            allow_close: false,
            shortcuts: shortcut_editor::load_shortcuts(),
            show_shortcut_editor: false,
            recording_shortcut: None,
            shortcut_status: String::new(),
        }
    }
}

impl DrillApp {
    fn window_title(&self) -> String {
        if self.show_project_hub {
            return "Cadence — Project Hub".into();
        }
        let unsaved_mark = if self.dirty { " *" } else { "" };
        format!("Cadence — {}{unsaved_mark}", self.document_name())
    }

    fn hub_layout(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("hub_header")
            .exact_size(theme::HUB_HEADER_HEIGHT)
            .frame(theme::chrome_frame())
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label("CADENCE");
                    ui.separator();
                    ui.label("Project Hub");
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::CHROME_LIGHT))
            .show(ui, |ui| self.project_hub(ui));
    }

    fn workspace_layout(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.key_commands(ctx);
        egui::Panel::top("menu")
            .exact_size(theme::MENU_HEIGHT)
            .frame(theme::chrome_frame())
            .show(ui, |ui| self.menu_bar(ui));
        egui::Panel::top("toolbar")
            .exact_size(theme::TOOLBAR_HEIGHT)
            .frame(theme::chrome_frame())
            .show(ui, |ui| self.workspace_toolbar(ui));
        egui::Panel::top("tool_options")
            .exact_size(theme::OPTIONS_HEIGHT)
            .frame(theme::chrome_frame())
            .show(ui, |ui| self.workspace_options(ui));
        egui::Panel::bottom("status")
            .exact_size(theme::STATUS_HEIGHT)
            .frame(theme::chrome_frame())
            .show(ui, |ui| self.status_bar(ui));
        egui::Panel::bottom("timeline")
            .exact_size(theme::TIMELINE_HEIGHT)
            .frame(theme::chrome_frame())
            .show(ui, |ui| self.timeline(ui));
        if self.show_component_tools {
            egui::Panel::right("tool_properties")
                .default_size(theme::COMMAND_PANEL_WIDTH)
                .resizable(true)
                .frame(theme::chrome_frame())
                .show(ui, |ui| self.component_tools_panel(ui));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::CANVAS))
            .show(ui, |ui| self.canvas(ui));

        self.preview_palette(ctx);
        self.inspector_palette(ctx);
        self.enforce_sketch_constraints();
        self.shortcut_editor(ctx);
        self.shape_palette(ctx);
        self.music_setup_window(ctx);
        self.compass_preview_window(ctx);
        self.pick_chooser_window(ctx);
    }
}

impl eframe::App for DrillApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title()));
        let close_requested = ctx.input(|input| input.viewport().close_requested());
        if close_requested && self.dirty && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
        }

        if self.playing && !self.show_project_hub {
            self.advance_playback(&ctx);
        }
        // Some edits pause the drill without touching the music.
        if !self.playing && self.audio_process.is_some() {
            self.stop_audio();
        }

        if self.show_project_hub {
            self.hub_layout(ui);
        } else {
            self.workspace_layout(ui, &ctx);
        }
        self.unsaved_changes_windows(&ctx);
    }

    fn on_exit(&mut self) {
        self.stop_audio();
    }
}

/// Draws a "C" on a drill grid, with one performer in its opening.
fn app_icon() -> egui::IconData {
    const SIZE: usize = 64;
    const RED: [u8; 4] = [127, 37, 41, 255];
    const WHITE: [u8; 4] = [255, 255, 255, 255];
    const BLUE: [u8; 4] = [156, 211, 225, 255];
    const ORANGE: [u8; 4] = [237, 157, 30, 255];

    let is_grid_line = |at: usize| at.is_multiple_of(8) && (8..SIZE - 8).contains(&at);
    let is_grid_length = |at: usize| (5..SIZE - 5).contains(&at);
    let mut rgba = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let is_dot = (43..51).contains(&x) && (28..36).contains(&y);
            let is_letter = (16..48).contains(&x)
                && (16..49).contains(&y)
                && (x < 21 || !(21..44).contains(&y));
            let is_grid =
                is_grid_line(x) && is_grid_length(y) || is_grid_line(y) && is_grid_length(x);
            let is_border = x < 2 || y < 2 || x >= SIZE - 2 || y >= SIZE - 2;
            let color = if is_dot {
                ORANGE
            } else if is_letter || is_border {
                RED
            } else if is_grid {
                BLUE
            } else {
                WHITE
            };
            rgba.extend(color);
        }
    }
    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([theme::WINDOW_WIDTH, theme::WINDOW_HEIGHT])
            .with_title("Cadence")
            .with_icon(app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Cadence",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(DrillApp::default()))
        }),
    )
}

#[cfg(test)]
mod editor_tests;
