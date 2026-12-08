#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analytics;
mod icons;
mod model;
mod scanner;
mod sw_backend;
mod theme;
mod treemap;
mod win_utils;

use analytics::{
    compare_snapshots, compute_category_and_ext_stats, export_csv, export_html, find_duplicates,
    find_old_or_temp_files, find_top_largest_files, CategoryStat, DuplicateGroup, ExtStat,
    FileEntrySummary, SnapshotDiffItem,
};
use eframe::egui::{self, Color32, Rounding, Stroke, Vec2};
use icons::{icon_button, icon_widget, Icon};
use model::{format_bytes, format_count, format_timestamp, FileCategory, FilterQuery, ScanTree};
use scanner::{scan_path, ScanProgress};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use theme::{apply_theme, contrast_text, setup_fonts, AppFont, ThemeConfig, ThemePreset};
use treemap::{build_treemap_blocks, draw_treemap, hit_test_treemap, ColorMode, TreemapBlock};
use win_utils::{list_drives, move_to_recycle_bin, open_in_explorer, DriveInfo};

const ACCENT_RED: Color32 = Color32::from_rgb(220, 62, 62);
const ACCENT_GREEN: Color32 = Color32::from_rgb(34, 177, 92);

fn theme_file_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("space_analysis_theme.json")))
        .unwrap_or_else(|| PathBuf::from("space_analysis_theme.json"))
}

fn load_saved_theme() -> ThemeConfig {
    let p = theme_file_path();
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<ThemeConfig>(&s).ok())
        .unwrap_or_default()
}

fn nav_tab_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    theme: &ThemeConfig,
) -> bool {
    let accent = theme.accent();
    let text_color = if selected {
        contrast_text(accent)
    } else {
        theme.muted_text()
    };
    let bg = if selected { accent } else { Color32::TRANSPARENT };

    let resp = egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::symmetric(10.0, 5.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                icon_widget(ui, icon, 14.0, text_color);
                ui.label(egui::RichText::new(label).color(text_color));
            });
        })
        .response
        .interact(egui::Sense::click());

    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() && !selected {
        ui.painter().rect_filled(resp.rect, Rounding::same(6.0), theme.hover_bg());
    }
    resp.clicked()
}

fn primary_button(ui: &mut egui::Ui, icon: Icon, label: &str, bg: Color32) -> bool {
    let fg = contrast_text(bg);
    let resp = egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::symmetric(12.0, 5.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                icon_widget(ui, icon, 13.0, fg);
                ui.label(egui::RichText::new(label).color(fg).strong());
            });
        })
        .response
        .interact(egui::Sense::click());

    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(
            resp.rect,
            Rounding::same(6.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 28),
        );
    }
    resp.clicked()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RightTab {
    Treemap,
    Analytics,
    Duplicates,
    OldTemp,
    Snapshots,
    Appearance,
}

struct SpaceAnalysisApp {
    drives: Vec<DriveInfo>,
    selected_target: String,

    // Theme & Appearance
    theme: ThemeConfig,
    show_appearance_modal: bool,

    // Scan state
    scanning: bool,
    scan_progress: Option<ScanProgress>,
    scan_result_slot: Arc<Mutex<Option<ScanTree>>>,
    tree: Option<Arc<ScanTree>>,

    // Navigation & selection
    zoom_root_id: usize,
    selected_id: Option<usize>,
    scroll_to_selected: bool,
    expanded_dirs: HashSet<usize>,
    right_tab: RightTab,

    // Treemap settings & cache
    filter_text: String,
    filter_query: FilterQuery,
    treemap_depth: usize,
    color_mode: ColorMode,
    cached_blocks: Vec<TreemapBlock>,
    last_layout_key: (usize, usize, i32, i32, usize, ColorMode, String, bool),

    // Analytics cache
    cat_stats: Vec<CategoryStat>,
    ext_stats: Vec<ExtStat>,
    top_files: Vec<FileEntrySummary>,
    analytics_root: Option<usize>,

    // Duplicate finder
    dup_min_mb: f32,
    dup_running: bool,
    dup_slot: Arc<Mutex<Option<Vec<DuplicateGroup>>>>,
    dup_groups: Vec<DuplicateGroup>,

    // Old / Temp finder
    old_days: u64,
    only_temp: bool,
    old_min_kb: u64,
    old_files: Vec<FileEntrySummary>,

    // Snapshots
    snapshot_diffs: Vec<SnapshotDiffItem>,
    loaded_snapshot_info: Option<String>,

    // Status message
    status_msg: String,
}

impl SpaceAnalysisApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::new_with_ctx(&cc.egui_ctx)
    }

    fn new_with_ctx(ctx: &egui::Context) -> Self {
        setup_fonts(ctx);
        let theme = load_saved_theme();
        apply_theme(ctx, &theme);

        let drives = list_drives();
        let selected_target = drives
            .first()
            .map(|d| d.root.clone())
            .unwrap_or_else(|| "C:\\".to_string());

        Self {
            drives,
            selected_target,
            theme,
            show_appearance_modal: false,
            scanning: false,
            scan_progress: None,
            scan_result_slot: Arc::new(Mutex::new(None)),
            tree: None,
            zoom_root_id: 0,
            selected_id: None,
            scroll_to_selected: false,
            expanded_dirs: HashSet::new(),
            right_tab: RightTab::Treemap,
            filter_text: String::new(),
            filter_query: FilterQuery::default(),
            treemap_depth: 3,
            color_mode: ColorMode::ByCategory,
            cached_blocks: Vec::new(),
            last_layout_key: (0, 0, 0, 0, 0, ColorMode::ByCategory, String::new(), true),
            cat_stats: Vec::new(),
            ext_stats: Vec::new(),
            top_files: Vec::new(),
            analytics_root: None,
            dup_min_mb: 1.0,
            dup_running: false,
            dup_slot: Arc::new(Mutex::new(None)),
            dup_groups: Vec::new(),
            old_days: 180,
            only_temp: false,
            old_min_kb: 1024,
            old_files: Vec::new(),
            snapshot_diffs: Vec::new(),
            loaded_snapshot_info: None,
            status_msg: "Ready — Select a drive or folder to analyze.".to_string(),
        }
    }

    fn start_scan(&mut self, path: String) {
        if self.scanning {
            return;
        }
        self.selected_target = path.clone();
        self.scanning = true;
        let progress = ScanProgress::new();
        self.scan_progress = Some(progress.clone());
        let slot = self.scan_result_slot.clone();
        *slot.lock().unwrap() = None;
        self.status_msg = format!("Scanning {} ...", path);

        thread::spawn(move || {
            let res = scan_path(&path, &progress);
            *slot.lock().unwrap() = Some(res);
        });
    }

    fn cancel_scan(&mut self) {
        if let Some(p) = &self.scan_progress {
            p.cancel.store(true, Ordering::Relaxed);
            self.status_msg = "Cancelling scan...".to_string();
        }
    }

    fn invalidate_caches(&mut self) {
        self.last_layout_key.0 = usize::MAX;
        self.analytics_root = None;
    }

    fn refresh_analytics_if_needed(&mut self) {
        let Some(tree) = &self.tree else { return };
        if self.analytics_root == Some(self.zoom_root_id) {
            return;
        }
        let (cats, exts) = compute_category_and_ext_stats(tree, self.zoom_root_id);
        let top = find_top_largest_files(tree, self.zoom_root_id, 100);
        self.cat_stats = cats;
        self.ext_stats = exts;
        self.top_files = top;
        self.analytics_root = Some(self.zoom_root_id);
    }

    fn delete_node_to_recycle_bin(&mut self, node_id: usize) {
        let Some(tree) = &mut self.tree else { return };
        let path = tree.full_path(node_id);
        match move_to_recycle_bin(&path) {
            Ok(()) => {
                Arc::make_mut(tree).remove_node_from_tree(node_id);
                if self.selected_id == Some(node_id) {
                    self.selected_id = None;
                }
                self.invalidate_caches();
                self.status_msg = format!("Moved to Recycle Bin: {}", path);
            }
            Err(e) => {
                self.status_msg = format!("Delete failed: {}", e);
            }
        }
    }

    fn delete_path_to_recycle_bin(&mut self, node_id: usize, path: &str) {
        match move_to_recycle_bin(path) {
            Ok(()) => {
                if let Some(tree) = &mut self.tree {
                    Arc::make_mut(tree).remove_node_from_tree(node_id);
                }
                self.invalidate_caches();
                self.status_msg = format!("Moved to Recycle Bin: {}", path);
            }
            Err(e) => {
                self.status_msg = format!("Delete failed: {}", e);
            }
        }
    }
}

impl eframe::App for SpaceAnalysisApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render_ui(ctx);
    }
}

impl SpaceAnalysisApp {
    fn render_ui(&mut self, ctx: &egui::Context) {
        if self.scanning {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
            let finished_scan = self
                .scan_result_slot
                .try_lock()
                .ok()
                .and_then(|mut guard| guard.take());
            if let Some(scanned) = finished_scan {
                let root_id = scanned.root_id;
                let root_node = scanned.node(root_id).cloned();
                self.status_msg = format!(
                    "Scanned {}  |  {} files, {} folders  |  {:.2}s  |  Skipped: {}",
                    scanned.root_path,
                    format_count(root_node.as_ref().map(|n| n.file_count).unwrap_or(0)),
                    format_count(root_node.as_ref().map(|n| n.dir_count).unwrap_or(0)),
                    scanned.scan_duration_ms as f64 / 1000.0,
                    scanned.skipped_errors
                );
                self.tree = Some(Arc::new(scanned));
                self.zoom_root_id = root_id;
                self.selected_id = Some(root_id);
                self.expanded_dirs.clear();
                self.expanded_dirs.insert(root_id);
                self.dup_groups.clear();
                self.old_files.clear();
                self.scanning = false;
                self.scan_progress = None;
                self.invalidate_caches();
            }
        }

        if self.dup_running {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
            let finished_dups = self
                .dup_slot
                .try_lock()
                .ok()
                .and_then(|mut guard| guard.take());
            if let Some(groups) = finished_dups {
                let total_waste: u64 = groups.iter().map(|g| g.wasted_bytes()).sum();
                self.status_msg = format!(
                    "Found {} duplicate groups (Potential savings: {})",
                    groups.len(),
                    format_bytes(total_waste)
                );
                self.dup_groups = groups;
                self.dup_running = false;
            }
        }

        let panel_bg = self.theme.panel();
        let base_bg = self.theme.bg();
        let border_c = self.theme.border();
        let text_c = self.theme.text();
        let muted_c = self.theme.muted_text();
        let accent_c = self.theme.accent();
        let folder_c = self.theme.folder();

        // Top toolbar
        egui::TopBottomPanel::top("top_toolbar")
            .frame(
                egui::Frame::none()
                    .fill(panel_bg)
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                    .stroke(Stroke::new(1.0_f32, border_c)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    icon_widget(ui, Icon::Treemap, 18.0, accent_c);
                    ui.label(
                        egui::RichText::new("SpaceAnalysis")
                            .size(16.0)
                            .strong()
                            .color(text_c),
                    );
                    ui.add_space(10.0);

                    egui::ComboBox::from_id_salt("drive_combo")
                        .selected_text(&self.selected_target)
                        .width(190.0)
                        .show_ui(ui, |ui| {
                            for d in &self.drives {
                                let label = format!(
                                    "{} {} ({} free)",
                                    d.root,
                                    if d.label.is_empty() {
                                        d.type_label()
                                    } else {
                                        &d.label
                                    },
                                    format_bytes(d.free_bytes),
                                );
                                ui.selectable_value(&mut self.selected_target, d.root.clone(), label);
                            }
                        });

                    if icon_button(ui, Icon::Folder, 15.0, folder_c, "Browse folder...") {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            self.selected_target = folder.to_string_lossy().to_string();
                        }
                    }

                    if self.scanning {
                        if primary_button(ui, Icon::Stop, "Cancel", ACCENT_RED) {
                            self.cancel_scan();
                        }
                    } else if primary_button(ui, Icon::Play, "Scan", accent_c) {
                        let target = self.selected_target.clone();
                        self.start_scan(target);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(
                            ui,
                            Icon::Settings,
                            15.0,
                            text_c,
                            "Appearance, Fonts & Colors",
                        ) {
                            if self.tree.is_some() {
                                self.right_tab = RightTab::Appearance;
                            } else {
                                self.show_appearance_modal = !self.show_appearance_modal;
                            }
                        }

                        if self.tree.is_some() {
                            if ui.button("HTML").on_hover_text("Export HTML Report").clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("space_report.html")
                                    .add_filter("HTML", &["html"])
                                    .save_file()
                                {
                                    if let Some(t) = &self.tree {
                                        match export_html(
                                            t,
                                            self.zoom_root_id,
                                            &path.to_string_lossy(),
                                        ) {
                                            Ok(()) => {
                                                self.status_msg =
                                                    format!("Exported HTML: {}", path.display())
                                            }
                                            Err(e) => {
                                                self.status_msg = format!("Export error: {}", e)
                                            }
                                        }
                                    }
                                }
                            }
                            if ui.button("CSV").on_hover_text("Export CSV").clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("space_analysis.csv")
                                    .add_filter("CSV", &["csv"])
                                    .save_file()
                                {
                                    if let Some(t) = &self.tree {
                                        match export_csv(
                                            t,
                                            self.zoom_root_id,
                                            &path.to_string_lossy(),
                                        ) {
                                            Ok(()) => {
                                                self.status_msg =
                                                    format!("Exported CSV: {}", path.display())
                                            }
                                            Err(e) => {
                                                self.status_msg = format!("Export error: {}", e)
                                            }
                                        }
                                    }
                                }
                            }
                            icon_widget(ui, Icon::Export, 14.0, muted_c);
                            ui.add_space(6.0);
                        }

                        let filter_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.filter_text)
                                .hint_text("Filter: *.mp4; >50MB")
                                .desired_width(170.0),
                        );
                        if filter_resp.changed() {
                            self.filter_query = FilterQuery::parse(&self.filter_text);
                            self.invalidate_caches();
                        }
                        icon_widget(ui, Icon::Search, 14.0, muted_c);
                    });
                });

                if let Some(prog) = &self.scan_progress {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        let files = prog.files_scanned.load(Ordering::Relaxed);
                        let dirs = prog.dirs_scanned.load(Ordering::Relaxed);
                        let bytes = prog.bytes_scanned.load(Ordering::Relaxed);
                        let cur = prog
                            .current_path
                            .lock()
                            .map(|s| s.clone())
                            .unwrap_or_default();
                        ui.label(
                            egui::RichText::new(format!(
                                "{} files  |  {} folders  |  {}  |  {}",
                                format_count(files),
                                format_count(dirs),
                                format_bytes(bytes),
                                cur
                            ))
                            .small()
                            .color(muted_c),
                        );
                    });
                }
            });

        // Bottom status bar
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::none()
                    .fill(panel_bg)
                    .inner_margin(egui::Margin::symmetric(12.0, 5.0))
                    .stroke(Stroke::new(1.0_f32, border_c)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&self.status_msg).small().color(muted_c));
                });
            });

        if self.show_appearance_modal && self.tree.is_none() {
            let mut open = self.show_appearance_modal;
            egui::Window::new("Appearance, Fonts & Colors")
                .open(&mut open)
                .default_width(480.0)
                .show(ctx, |ui| {
                    self.render_appearance_controls(ui, ctx);
                });
            self.show_appearance_modal = open;
        }

        if self.tree.is_none() {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(base_bg).inner_margin(24.0))
                .show(ctx, |ui| {
                    self.render_welcome(ui);
                });
            return;
        }

        // Left panel: TreeSize-style Directory Tree
        egui::SidePanel::left("dir_tree_panel")
            .default_width(370.0)
            .width_range(200.0..=900.0)
            .resizable(true)
            .frame(
                egui::Frame::none()
                    .fill(panel_bg)
                    .inner_margin(egui::Margin::same(10.0))
                    .stroke(Stroke::new(1.0_f32, border_c)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    icon_widget(ui, Icon::Folder, 15.0, folder_c);
                    ui.label(egui::RichText::new("Directory Tree").strong());
                });
                ui.add_space(4.0);
                ui.separator();
                self.render_directory_tree(ui);
            });

        // Central panel
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(base_bg)
                    .inner_margin(egui::Margin::same(10.0)),
            )
            .show(ctx, |ui| {
                let theme_clone = self.theme.clone();
                egui::Frame::none()
                    .fill(panel_bg)
                    .stroke(Stroke::new(1.0_f32, border_c))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::same(4.0))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if nav_tab_button(
                                ui,
                                Icon::Treemap,
                                "Treemap",
                                self.right_tab == RightTab::Treemap,
                                &theme_clone,
                            ) {
                                self.right_tab = RightTab::Treemap;
                            }
                            if nav_tab_button(
                                ui,
                                Icon::Chart,
                                "Analytics",
                                self.right_tab == RightTab::Analytics,
                                &theme_clone,
                            ) {
                                self.right_tab = RightTab::Analytics;
                            }
                            if nav_tab_button(
                                ui,
                                Icon::Duplicate,
                                "Duplicates",
                                self.right_tab == RightTab::Duplicates,
                                &theme_clone,
                            ) {
                                self.right_tab = RightTab::Duplicates;
                            }
                            if nav_tab_button(
                                ui,
                                Icon::Cleanup,
                                "Old & Temp",
                                self.right_tab == RightTab::OldTemp,
                                &theme_clone,
                            ) {
                                self.right_tab = RightTab::OldTemp;
                            }
                            if nav_tab_button(
                                ui,
                                Icon::Snapshot,
                                "Snapshots",
                                self.right_tab == RightTab::Snapshots,
                                &theme_clone,
                            ) {
                                self.right_tab = RightTab::Snapshots;
                            }
                            if nav_tab_button(
                                ui,
                                Icon::Settings,
                                "Appearance",
                                self.right_tab == RightTab::Appearance,
                                &theme_clone,
                            ) {
                                self.right_tab = RightTab::Appearance;
                            }
                        });
                    });

                ui.add_space(8.0);

                match self.right_tab {
                    RightTab::Treemap => self.render_treemap_tab(ui),
                    RightTab::Analytics => self.render_analytics_tab(ui),
                    RightTab::Duplicates => self.render_duplicates_tab(ui),
                    RightTab::OldTemp => self.render_old_temp_tab(ui),
                    RightTab::Snapshots => self.render_snapshots_tab(ui),
                    RightTab::Appearance => self.render_appearance_tab(ui),
                }
            });
    }
}

impl SpaceAnalysisApp {
    fn render_welcome(&mut self, ui: &mut egui::Ui) {
        let accent_c = self.theme.accent();
        let text_c = self.theme.text();
        let muted_c = self.theme.muted_text();
        let panel_c = self.theme.panel();
        let elev_c = self.theme.elevated();
        let border_c = self.theme.border();

        ui.vertical_centered(|ui| {
            ui.add_space(32.0);
            icon_widget(ui, Icon::Treemap, 40.0, accent_c);
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("SpaceAnalysis")
                    .size(26.0)
                    .strong()
                    .color(text_c),
            );
            ui.label(
                egui::RichText::new("Fast visual disk analyzer & cleanup toolkit")
                    .color(muted_c),
            );
            ui.add_space(22.0);
        });

        let drives_clone = self.drives.clone();
        let avail_w = ui.available_width();
        let card_w = 270.0_f32;
        let cols = ((avail_w / (card_w + 16.0)).floor() as usize).max(1);

        ui.vertical_centered(|ui| {
            egui::Grid::new("welcome_drives_grid")
                .num_columns(cols)
                .spacing(Vec2::new(16.0, 16.0))
                .show(ui, |ui| {
                    for (idx, d) in drives_clone.into_iter().enumerate() {
                        let used = d.used_bytes();
                        let pct = if d.total_bytes > 0 {
                            used as f32 / d.total_bytes as f32
                        } else {
                            0.0
                        };
                        egui::Frame::none()
                            .fill(panel_c)
                            .stroke(Stroke::new(1.0_f32, border_c))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(16.0)
                            .show(ui, |ui| {
                                ui.set_min_size(Vec2::new(card_w, 112.0));
                                ui.set_max_width(card_w);
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        icon_widget(ui, Icon::Drive, 18.0, accent_c);
                                        let title = format!(
                                            "{} {}",
                                            d.root,
                                            if d.label.is_empty() {
                                                d.type_label()
                                            } else {
                                                &d.label
                                            }
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(title).strong().color(text_c),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!(
                                                "{}  |  {} free of {}",
                                                d.fs_name,
                                                format_bytes(d.free_bytes),
                                                format_bytes(d.total_bytes)
                                            ))
                                            .small()
                                            .color(muted_c),
                                        )
                                        .truncate(),
                                    );
                                    ui.add_space(10.0);

                                    let bar_color = if pct > 0.88 { ACCENT_RED } else { accent_c };
                                    let (bar_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(card_w, 6.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(bar_rect, 3.0_f32, elev_c);
                                    let fill_rect = egui::Rect::from_min_size(
                                        bar_rect.min,
                                        Vec2::new(bar_rect.width() * pct.clamp(0.0, 1.0), 6.0),
                                    );
                                    ui.painter().rect_filled(fill_rect, 3.0_f32, bar_color);

                                    ui.add_space(12.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("{:.0}% used", pct * 100.0))
                                                .small()
                                                .color(muted_c),
                                        );
                                        let btn_w = 78.0;
                                        let spacer = (ui.available_width() - btn_w).max(8.0);
                                        ui.add_space(spacer);
                                        if primary_button(ui, Icon::Play, "Scan", accent_c) {
                                            self.start_scan(d.root);
                                        }
                                    });
                                });
                            });

                        if (idx + 1) % cols == 0 {
                            ui.end_row();
                        }
                    }
                });
        });
    }

    fn render_directory_tree(&mut self, ui: &mut egui::Ui) {
        let mut action_zoom: Option<usize> = None;
        let mut action_select: Option<usize> = None;
        let mut action_delete: Option<usize> = None;
        let mut action_open: Option<String> = None;
        let mut action_copy: Option<String> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
            let Some(tree) = self.tree.clone() else { return };
            let root_id = tree.root_id;
            self.render_tree_node(
                ui,
                &tree,
                root_id,
                0,
                tree.node(root_id).map(|n| n.size).unwrap_or(1),
                &mut action_zoom,
                &mut action_select,
                &mut action_delete,
                &mut action_open,
                &mut action_copy,
            );
        });

        if let Some(id) = action_select {
            self.selected_id = Some(id);
            if let Some(tree) = &self.tree {
                if let Some(node) = tree.node(id) {
                    let target_zoom = if node.is_dir {
                        id
                    } else {
                        node.parent.unwrap_or(tree.root_id)
                    };
                    if self.zoom_root_id != target_zoom {
                        self.zoom_root_id = target_zoom;
                        self.invalidate_caches();
                    }
                }
            }
        }
        if let Some(id) = action_zoom {
            self.zoom_root_id = id;
            self.selected_id = Some(id);
            self.expanded_dirs.insert(id);
            self.invalidate_caches();
        }
        if let Some(path) = action_open {
            open_in_explorer(&path);
        }
        if let Some(path) = action_copy {
            ui.ctx().copy_text(path.clone());
            self.status_msg = format!("Copied: {}", path);
        }
        if let Some(id) = action_delete {
            self.delete_node_to_recycle_bin(id);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tree_node(
        &mut self,
        ui: &mut egui::Ui,
        tree: &ScanTree,
        node_id: usize,
        depth: usize,
        parent_size: u64,
        action_zoom: &mut Option<usize>,
        action_select: &mut Option<usize>,
        action_delete: &mut Option<usize>,
        action_open: &mut Option<String>,
        action_copy: &mut Option<String>,
    ) {
        let Some(node) = tree.node(node_id) else {
            return;
        };
        if !self.filter_query.is_empty() && !node.is_dir && !self.filter_query.matches(node) {
            return;
        }

        let is_expanded = self.expanded_dirs.contains(&node_id);
        let is_selected = self.selected_id == Some(node_id);
        let pct = if parent_size > 0 {
            (node.size as f64 / parent_size as f64) * 100.0
        } else {
            0.0
        };

        let muted_c = self.theme.muted_text();
        let elev_c = self.theme.elevated();
        let accent_c = self.theme.accent();
        let folder_c = self.theme.folder();
        let cat_c = self.theme.category_color(node.category);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let right_col_w = 158.0_f32;
            let total_w = ui.available_width();
            let left_col_w = (total_w - right_col_w - 6.0).max(80.0);

            // Left truncated column (indent + chevron + icon + name)
            ui.allocate_ui_with_layout(
                Vec2::new(left_col_w, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_max_width(left_col_w);
                    ui.shrink_clip_rect(ui.available_rect_before_wrap());
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    ui.add_space(depth as f32 * 14.0);

                    if node.is_dir && !node.children.is_empty() {
                        let chev = if is_expanded {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        };
                        if icon_button(ui, chev, 10.0, muted_c, "") {
                            if is_expanded {
                                self.expanded_dirs.remove(&node_id);
                            } else {
                                self.expanded_dirs.insert(node_id);
                            }
                        }
                    } else {
                        ui.add_space(16.0);
                    }

                    if node.is_dir {
                        icon_widget(ui, Icon::Folder, 14.0, folder_c);
                    } else {
                        icon_widget(ui, Icon::File, 14.0, cat_c);
                    }

                    let sel = ui
                        .add(egui::SelectableLabel::new(is_selected, &node.name))
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if self.scroll_to_selected && is_selected {
                        sel.scroll_to_me(Some(egui::Align::Center));
                        self.scroll_to_selected = false;
                    }
                    if sel.clicked() {
                        *action_select = Some(node_id);
                    }
                    if sel.double_clicked() && node.is_dir {
                        *action_zoom = Some(node_id);
                    }

                    let full_path = tree.full_path(node_id);
                    sel.context_menu(|ui| {
                        if node.is_dir && ui.button("Zoom Treemap Here").clicked() {
                            *action_zoom = Some(node_id);
                            ui.close_menu();
                        }
                        if ui.button("Open in Explorer").clicked() {
                            *action_open = Some(full_path.clone());
                            ui.close_menu();
                        }
                        if ui.button("Copy Path").clicked() {
                            *action_copy = Some(full_path.clone());
                            ui.close_menu();
                        }
                        if node.parent.is_some() && ui.button("Move to Recycle Bin").clicked() {
                            *action_delete = Some(node_id);
                            ui.close_menu();
                        }
                    });
                },
            );

            // Right fixed-width metrics column (bar + size + %)
            ui.allocate_ui_with_layout(
                Vec2::new(right_col_w, 20.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.label(
                        egui::RichText::new(format!("{:>4.1}%", pct))
                            .small()
                            .color(muted_c),
                    );
                    ui.label(egui::RichText::new(format_bytes(node.size)).small().strong());

                    let bar_w = 42.0;
                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(bar_w, 6.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar_rect, 3.0_f32, elev_c);
                    let fill_w = (bar_w * (pct as f32 / 100.0)).clamp(0.0, bar_w);
                    let fill_rect =
                        egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, 6.0));
                    let bar_color = if node.is_dir { accent_c } else { cat_c };
                    ui.painter().rect_filled(fill_rect, 3.0_f32, bar_color);
                },
            );
        });

        if node.is_dir && is_expanded {
            let mut max_show = 500;
            if let Some(sel_id) = self.selected_id {
                if let Some(pos) = node.children.iter().position(|&c| c == sel_id) {
                    if pos >= max_show {
                        max_show = pos + 1;
                    }
                }
            }
            for &cid in node.children.iter().take(max_show) {
                self.render_tree_node(
                    ui,
                    tree,
                    cid,
                    depth + 1,
                    node.size.max(1),
                    action_zoom,
                    action_select,
                    action_delete,
                    action_open,
                    action_copy,
                );
            }
            if node.children.len() > max_show {
                ui.horizontal(|ui| {
                    ui.add_space((depth + 1) as f32 * 14.0 + 20.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "... {} more items",
                            node.children.len() - max_show
                        ))
                        .small()
                        .color(muted_c),
                    );
                });
            }
        }
    }

    fn render_treemap_tab(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = self.tree.clone() else { return };
        let text_c = self.theme.text();
        let muted_c = self.theme.muted_text();
        let accent_c = self.theme.accent();

        ui.horizontal_wrapped(|ui| {
            let parent_id = tree.node(self.zoom_root_id).and_then(|n| n.parent);
            if parent_id.is_some()
                && icon_button(ui, Icon::Up, 14.0, text_c, "Up one folder")
            {
                if let Some(pid) = parent_id {
                    self.zoom_root_id = pid;
                    self.selected_id = Some(pid);
                    self.invalidate_caches();
                }
            }

            for ancestor_id in tree.ancestors(self.zoom_root_id) {
                if let Some(an) = tree.node(ancestor_id) {
                    if ui
                        .button(&an.name)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.zoom_root_id = ancestor_id;
                        self.selected_id = Some(ancestor_id);
                        self.invalidate_caches();
                    }
                    ui.label(egui::RichText::new("/").color(muted_c));
                }
            }

            if let Some(zn) = tree.node(self.zoom_root_id) {
                ui.label(
                    egui::RichText::new(format!(
                        "{}  ({} files)",
                        format_bytes(zn.size),
                        format_count(zn.file_count)
                    ))
                    .strong()
                    .color(accent_c),
                );
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::ComboBox::from_id_salt("color_mode")
                    .selected_text(match self.color_mode {
                        ColorMode::ByCategory => "Color: Type",
                        ColorMode::ByDepth => "Color: Depth",
                    })
                    .width(105.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.color_mode,
                            ColorMode::ByCategory,
                            "Color: Type",
                        );
                        ui.selectable_value(
                            &mut self.color_mode,
                            ColorMode::ByDepth,
                            "Color: Depth",
                        );
                    });

                ui.add(egui::Slider::new(&mut self.treemap_depth, 1..=5).show_value(true));
                ui.label(egui::RichText::new("Depth").small().color(muted_c));
            });
        });

        ui.horizontal_wrapped(|ui| {
            for cat in FileCategory::ALL {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(8.0, 8.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 2.0_f32, self.theme.category_color(cat));
                ui.label(egui::RichText::new(cat.label()).small().color(muted_c));
            }
        });

        ui.add_space(4.0);

        let avail = ui.available_rect_before_wrap();
        let (rect, response) =
            ui.allocate_exact_size(avail.size(), egui::Sense::click_and_drag());

        let layout_key = (
            self.zoom_root_id,
            tree.nodes.len(),
            rect.width() as i32,
            rect.height() as i32,
            self.treemap_depth,
            self.color_mode,
            self.filter_text.clone(),
            self.theme.is_dark(),
        );
        if self.last_layout_key != layout_key {
            self.cached_blocks = build_treemap_blocks(
                &tree,
                self.zoom_root_id,
                rect,
                self.treemap_depth,
                self.color_mode,
                &self.filter_query,
                &self.theme,
            );
            self.last_layout_key = layout_key;
        }

        let hovered_id = response
            .hover_pos()
            .and_then(|pos| hit_test_treemap(&self.cached_blocks, pos));
        if hovered_id.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        draw_treemap(
            ui.painter(),
            &tree,
            &self.cached_blocks,
            self.selected_id,
            hovered_id,
            &self.theme,
        );

        if let Some(hid) = hovered_id {
            if let Some(hn) = tree.node(hid) {
                let parent_sz = hn
                    .parent
                    .and_then(|pid| tree.node(pid))
                    .map(|p| p.size)
                    .unwrap_or(hn.size);
                let pct = if parent_sz > 0 {
                    (hn.size as f64 / parent_sz as f64) * 100.0
                } else {
                    0.0
                };
                response.clone().on_hover_ui_at_pointer(|ui| {
                    ui.strong(&hn.name);
                    ui.label(egui::RichText::new(tree.full_path(hid)).small().color(muted_c));
                    ui.label(format!("Size: {} ({:.1}% of parent)", format_bytes(hn.size), pct));
                    if hn.is_dir {
                        ui.label(format!(
                            "Contains: {} files, {} folders",
                            format_count(hn.file_count),
                            format_count(hn.dir_count)
                        ));
                    }
                    ui.label(format!("Modified: {}", format_timestamp(hn.modified_secs)));
                });
            }
        }

        if response.clicked() {
            if let Some(hid) = hovered_id {
                self.selected_id = Some(hid);
                self.scroll_to_selected = true;
                for anc in tree.ancestors(hid) {
                    if tree.node(anc).is_some_and(|n| n.is_dir) {
                        self.expanded_dirs.insert(anc);
                    }
                }
                ui.ctx().request_repaint();
            }
        }

        if response.double_clicked() {
            if let Some(hid) = hovered_id {
                if let Some(hn) = tree.node(hid) {
                    if hn.is_dir {
                        self.zoom_root_id = hid;
                        self.selected_id = Some(hid);
                        self.scroll_to_selected = true;
                        self.expanded_dirs.insert(hid);
                        self.invalidate_caches();
                        ui.ctx().request_repaint();
                    } else {
                        open_in_explorer(&tree.full_path(hid));
                    }
                }
            }
        }

        if let Some(target_id) = hovered_id.or(self.selected_id) {
            let full_path = tree.full_path(target_id);
            let is_dir = tree.node(target_id).is_some_and(|n| n.is_dir);
            let has_parent = tree.node(target_id).and_then(|n| n.parent).is_some();
            let mut do_delete = false;
            response.context_menu(|ui| {
                ui.strong(tree.node(target_id).map(|n| n.name.as_str()).unwrap_or(""));
                ui.separator();
                if is_dir && ui.button("Zoom Here").clicked() {
                    self.zoom_root_id = target_id;
                    self.invalidate_caches();
                    ui.close_menu();
                }
                if ui.button("Open in Explorer").clicked() {
                    open_in_explorer(&full_path);
                    ui.close_menu();
                }
                if ui.button("Copy Path").clicked() {
                    ui.ctx().copy_text(full_path.clone());
                    self.status_msg = format!("Copied: {}", full_path);
                    ui.close_menu();
                }
                if has_parent && ui.button("Move to Recycle Bin").clicked() {
                    do_delete = true;
                    ui.close_menu();
                }
            });
            if do_delete {
                self.delete_node_to_recycle_bin(target_id);
            }
        }
    }

    fn render_analytics_tab(&mut self, ui: &mut egui::Ui) {
        self.refresh_analytics_if_needed();
        let total_bytes: u64 = self.cat_stats.iter().map(|c| c.total_bytes).sum();
        let panel_c = self.theme.panel();
        let elev_c = self.theme.elevated();
        let border_c = self.theme.border();
        let muted_c = self.theme.muted_text();
        let text_c = self.theme.text();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
            ui.columns(2, |cols| {
                egui::Frame::none()
                    .fill(panel_c)
                    .rounding(Rounding::same(8.0))
                    .stroke(Stroke::new(1.0_f32, border_c))
                    .inner_margin(12.0)
                    .show(&mut cols[0], |ui| {
                        ui.label(egui::RichText::new("Storage by File Category").strong());
                        ui.add_space(6.0);
                        for c in &self.cat_stats {
                            let pct = if total_bytes > 0 {
                                c.total_bytes as f32 / total_bytes as f32
                            } else {
                                0.0
                            };
                            ui.horizontal(|ui| {
                                ui.label(format!("{:<12}", c.category.label()));
                                let (bar_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(130.0, 8.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(bar_rect, 4.0_f32, elev_c);
                                let fill = egui::Rect::from_min_size(
                                    bar_rect.min,
                                    Vec2::new(130.0 * pct.clamp(0.0, 1.0), 8.0),
                                );
                                ui.painter()
                                    .rect_filled(fill, 4.0_f32, self.theme.category_color(c.category));
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{:.1}%  ({})",
                                        pct * 100.0,
                                        format_bytes(c.total_bytes)
                                    ))
                                    .small()
                                    .color(muted_c),
                                );
                            });
                        }
                    });

                egui::Frame::none()
                    .fill(panel_c)
                    .rounding(Rounding::same(8.0))
                    .stroke(Stroke::new(1.0_f32, border_c))
                    .inner_margin(12.0)
                    .show(&mut cols[1], |ui| {
                        ui.label(egui::RichText::new("Top Extensions").strong());
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .id_salt("ext_scroll")
                            .max_height(210.0)
                            .show(ui, |ui| {
                                for e in &self.ext_stats {
                                    ui.horizontal(|ui| {
                                        ui.strong(format!("{:<10}", e.ext));
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{}  ({} files)",
                                                format_bytes(e.total_bytes),
                                                format_count(e.file_count)
                                            ))
                                            .small()
                                            .color(muted_c),
                                        );
                                    });
                                }
                            });
                    });
            });

            ui.add_space(10.0);
            egui::Frame::none()
                .fill(panel_c)
                .rounding(Rounding::same(8.0))
                .stroke(Stroke::new(1.0_f32, border_c))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Top 100 Largest Files").strong());
                    ui.add_space(6.0);
                    let mut to_delete: Option<(usize, String)> = None;
                    egui::Grid::new("top_files_grid")
                        .striped(true)
                        .min_col_width(60.0)
                        .show(ui, |ui| {
                            ui.strong("Size");
                            ui.strong("Modified");
                            ui.strong("Actions");
                            ui.strong("Path");
                            ui.end_row();

                            for f in &self.top_files {
                                ui.label(format_bytes(f.size));
                                ui.label(
                                    egui::RichText::new(format_timestamp(f.modified_secs))
                                        .small()
                                        .color(muted_c),
                                );
                                ui.horizontal(|ui| {
                                    if icon_button(
                                        ui,
                                        Icon::Explorer,
                                        13.0,
                                        text_c,
                                        "Open in Explorer",
                                    ) {
                                        open_in_explorer(&f.path);
                                    }
                                    if icon_button(
                                        ui,
                                        Icon::Trash,
                                        13.0,
                                        ACCENT_RED,
                                        "Move to Recycle Bin",
                                    ) {
                                        to_delete = Some((f.node_id, f.path.clone()));
                                    }
                                });
                                ui.label(&f.path);
                                ui.end_row();
                            }
                        });
                    if let Some((nid, path)) = to_delete {
                        self.delete_path_to_recycle_bin(nid, &path);
                        self.top_files.retain(|f| f.node_id != nid);
                    }
                });
        });
    }

    fn render_duplicates_tab(&mut self, ui: &mut egui::Ui) {
        let accent_c = self.theme.accent();
        let text_c = self.theme.text();
        let muted_c = self.theme.muted_text();

        ui.horizontal(|ui| {
            ui.label("Minimum file size (MB):");
            ui.add(
                egui::DragValue::new(&mut self.dup_min_mb)
                    .range(0.01..=10000.0)
                    .speed(0.5),
            );

            if self.dup_running {
                ui.spinner();
                ui.label("Hashing files in parallel...");
            } else if primary_button(ui, Icon::Search, "Find Duplicate Files", accent_c) {
                if let Some(tree) = self.tree.clone() {
                    let root = self.zoom_root_id;
                    let min_bytes = (self.dup_min_mb * 1024.0 * 1024.0) as u64;
                    let slot = self.dup_slot.clone();
                    *slot.lock().unwrap() = None;
                    self.dup_running = true;
                    thread::spawn(move || {
                        let groups = find_duplicates(&tree, root, min_bytes.max(1));
                        *slot.lock().unwrap() = Some(groups);
                    });
                }
            }
        });
        ui.separator();

        let mut to_delete: Option<(usize, String)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
            if self.dup_groups.is_empty() && !self.dup_running {
                ui.label(
                    egui::RichText::new(
                        "Click 'Find Duplicate Files' to scan for identical files (SHA-256).",
                    )
                    .color(muted_c),
                );
            }
            for (idx, grp) in self.dup_groups.iter().enumerate() {
                egui::CollapsingHeader::new(format!(
                    "#{}  —  {} copies × {} = {} wasted",
                    idx + 1,
                    grp.files.len(),
                    format_bytes(grp.size),
                    format_bytes(grp.wasted_bytes()),
                ))
                .default_open(idx < 5)
                .show(ui, |ui| {
                    for f in &grp.files {
                        ui.horizontal(|ui| {
                            if icon_button(
                                ui,
                                Icon::Explorer,
                                13.0,
                                text_c,
                                "Open in Explorer",
                            ) {
                                open_in_explorer(&f.path);
                            }
                            if icon_button(
                                ui,
                                Icon::Trash,
                                13.0,
                                ACCENT_RED,
                                "Move to Recycle Bin",
                            ) {
                                to_delete = Some((f.node_id, f.path.clone()));
                            }
                            ui.label(&f.path);
                        });
                    }
                });
            }
        });

        if let Some((nid, path)) = to_delete {
            self.delete_path_to_recycle_bin(nid, &path);
            for g in &mut self.dup_groups {
                g.files.retain(|f| f.node_id != nid);
            }
            self.dup_groups.retain(|g| g.files.len() > 1);
        }
    }

    fn render_old_temp_tab(&mut self, ui: &mut egui::Ui) {
        let accent_c = self.theme.accent();
        let text_c = self.theme.text();
        let muted_c = self.theme.muted_text();

        ui.horizontal_wrapped(|ui| {
            ui.label("Older than (days):");
            ui.add(egui::DragValue::new(&mut self.old_days).range(0..=3650));
            ui.checkbox(&mut self.only_temp, "Temp / Log / Cache only");
            ui.label("Min size (KB):");
            ui.add(egui::DragValue::new(&mut self.old_min_kb).range(0..=1_000_000));
            if primary_button(ui, Icon::Search, "Search", accent_c) {
                if let Some(tree) = &self.tree {
                    self.old_files = find_old_or_temp_files(
                        tree,
                        self.zoom_root_id,
                        self.old_days,
                        self.only_temp,
                        self.old_min_kb * 1024,
                        200,
                    );
                }
            }
        });
        ui.separator();

        let mut to_delete: Option<(usize, String)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
            egui::Grid::new("old_temp_grid")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Size");
                    ui.strong("Modified");
                    ui.strong("Actions");
                    ui.strong("Path");
                    ui.end_row();
                    for f in &self.old_files {
                        ui.label(format_bytes(f.size));
                        ui.label(
                            egui::RichText::new(format_timestamp(f.modified_secs))
                                .small()
                                .color(muted_c),
                        );
                        ui.horizontal(|ui| {
                            if icon_button(
                                ui,
                                Icon::Explorer,
                                13.0,
                                text_c,
                                "Open in Explorer",
                            ) {
                                open_in_explorer(&f.path);
                            }
                            if icon_button(
                                ui,
                                Icon::Trash,
                                13.0,
                                ACCENT_RED,
                                "Move to Recycle Bin",
                            ) {
                                to_delete = Some((f.node_id, f.path.clone()));
                            }
                        });
                        ui.label(&f.path);
                        ui.end_row();
                    }
                });
        });

        if let Some((nid, path)) = to_delete {
            self.delete_path_to_recycle_bin(nid, &path);
            self.old_files.retain(|f| f.node_id != nid);
        }
    }

    fn render_snapshots_tab(&mut self, ui: &mut egui::Ui) {
        let accent_c = self.theme.accent();
        let muted_c = self.theme.muted_text();

        ui.horizontal(|ui| {
            if primary_button(ui, Icon::Snapshot, "Save Snapshot", accent_c) {
                if let Some(tree) = &self.tree {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("snapshot.json")
                        .add_filter("JSON Snapshot", &["json"])
                        .save_file()
                    {
                        match serde_json::to_string(tree.as_ref())
                            .map_err(|e| e.to_string())
                            .and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()))
                        {
                            Ok(()) => {
                                self.status_msg = format!("Saved snapshot to {}", path.display())
                            }
                            Err(e) => self.status_msg = format!("Save snapshot failed: {}", e),
                        }
                    }
                }
            }

            if ui.button("Load & Compare Snapshot...").clicked() {
                if let Some(new_tree) = &self.tree {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("JSON Snapshot", &["json"])
                        .pick_file()
                    {
                        match std::fs::read_to_string(&path)
                            .map_err(|e| e.to_string())
                            .and_then(|s| {
                                serde_json::from_str::<ScanTree>(&s).map_err(|e| e.to_string())
                            }) {
                            Ok(old_tree) => {
                                self.loaded_snapshot_info = Some(format!(
                                    "Compared against {} ({})",
                                    old_tree.root_path,
                                    format_timestamp(old_tree.timestamp_secs)
                                ));
                                self.snapshot_diffs = compare_snapshots(&old_tree, new_tree);
                            }
                            Err(e) => self.status_msg = format!("Load snapshot failed: {}", e),
                        }
                    }
                }
            }
        });

        if let Some(info) = &self.loaded_snapshot_info {
            ui.label(egui::RichText::new(info).small().color(muted_c));
        }
        ui.separator();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
            egui::Grid::new("snapshot_diff_grid")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Change");
                    ui.strong("Old Size");
                    ui.strong("New Size");
                    ui.strong("Folder Path");
                    ui.end_row();
                    for d in &self.snapshot_diffs {
                        let (sign, color) = if d.delta >= 0 {
                            ("+", ACCENT_RED)
                        } else {
                            ("-", ACCENT_GREEN)
                        };
                        ui.colored_label(
                            color,
                            format!("{}{}", sign, format_bytes(d.delta.unsigned_abs())),
                        );
                        ui.label(format_bytes(d.old_size));
                        ui.label(format_bytes(d.new_size));
                        ui.label(&d.path);
                        ui.end_row();
                    }
                });
        });
    }

    fn render_appearance_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
            self.render_appearance_controls(ui, &ctx);
        });
    }

    fn render_appearance_controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut changed = false;

        ui.heading("Theme & Presets");
        ui.horizontal_wrapped(|ui| {
            for preset in ThemePreset::ALL {
                if ui
                    .selectable_label(self.theme.preset == preset, preset.label())
                    .clicked()
                {
                    let font = self.theme.font;
                    let font_size = self.theme.font_size;
                    self.theme = ThemeConfig::from_preset(preset);
                    self.theme.font = font;
                    self.theme.font_size = font_size;
                    changed = true;
                }
            }
        });

        ui.add_space(10.0);
        ui.separator();
        ui.heading("Font Settings");
        ui.horizontal(|ui| {
            ui.label("Font Family:");
            egui::ComboBox::from_id_salt("font_combo")
                .selected_text(self.theme.font.label())
                .width(180.0)
                .show_ui(ui, |ui| {
                    for f in AppFont::ALL {
                        if ui
                            .selectable_value(&mut self.theme.font, f, f.label())
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label("Font Size:");
            if ui
                .add(egui::Slider::new(&mut self.theme.font_size, 10.0..=20.0).suffix(" px"))
                .changed()
            {
                changed = true;
            }
        });

        ui.add_space(10.0);
        ui.separator();
        ui.heading("Interface Colors");
        egui::Grid::new("ui_colors_grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("Background:");
                if ui.color_edit_button_srgb(&mut self.theme.bg_color).changed() {
                    changed = true;
                }
                ui.end_row();

                ui.label("Panel / Card:");
                if ui
                    .color_edit_button_srgb(&mut self.theme.panel_color)
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                ui.label("Text Color:");
                if ui
                    .color_edit_button_srgb(&mut self.theme.text_color)
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                ui.label("Accent Color:");
                if ui
                    .color_edit_button_srgb(&mut self.theme.accent_color)
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                ui.label("Folder Icon:");
                if ui
                    .color_edit_button_srgb(&mut self.theme.folder_color)
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();
            });

        ui.add_space(10.0);
        ui.separator();
        ui.heading("Treemap Category Colors");
        egui::Grid::new("cat_colors_grid")
            .num_columns(4)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                for (i, cat) in FileCategory::ALL.iter().enumerate() {
                    ui.label(cat.label());
                    if ui
                        .color_edit_button_srgb(&mut self.theme.category_colors[i])
                        .changed()
                    {
                        changed = true;
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if primary_button(ui, Icon::Settings, "Save Theme", self.theme.accent()) {
                match serde_json::to_string_pretty(&self.theme)
                    .map_err(|e| e.to_string())
                    .and_then(|s| std::fs::write(theme_file_path(), s).map_err(|e| e.to_string()))
                {
                    Ok(()) => self.status_msg = "Saved theme settings.".to_string(),
                    Err(e) => self.status_msg = format!("Failed to save theme: {}", e),
                }
            }
            if ui.button("Reset Default").clicked() {
                self.theme = ThemeConfig::default();
                changed = true;
                self.status_msg = "Reset theme to default.".to_string();
            }
        });

        if changed {
            apply_theme(ctx, &self.theme);
            self.invalidate_caches();
        }
    }
}

fn build_window_icon() -> egui::IconData {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];
    let mut fill_rect = |x0: usize, y0: usize, x1: usize, y1: usize, c: [u8; 4]| {
        for y in y0..y1.min(size) {
            for x in x0..x1.min(size) {
                let idx = (y * size + x) * 4;
                rgba[idx..idx + 4].copy_from_slice(&c);
            }
        }
    };
    fill_rect(4, 4, 60, 60, [59, 130, 246, 255]);
    fill_rect(7, 7, 57, 57, [18, 22, 33, 255]);
    fill_rect(11, 11, 32, 53, [59, 130, 246, 255]);
    fill_rect(35, 11, 53, 33, [52, 184, 128, 255]);
    fill_rect(35, 36, 44, 53, [234, 158, 52, 255]);
    fill_rect(46, 36, 53, 53, [225, 85, 105, 255]);
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

fn show_error_box(title: &str, msg: &str) {
    let w_title = win_utils::to_wide_null(title);
    let w_msg = win_utils::to_wide_null(msg);
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            std::ptr::null_mut(),
            w_msg.as_ptr(),
            w_title.as_ptr(),
            windows_sys::Win32::UI::WindowsAndMessaging::MB_OK
                | windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
        );
    }
}

fn run_software_mode() {
    let sw_app: std::rc::Rc<std::cell::RefCell<Option<SpaceAnalysisApp>>> =
        std::rc::Rc::new(std::cell::RefCell::new(None));
    let sw_app_init = sw_app.clone();
    let sw_app_draw = sw_app.clone();
    let bg_color = load_saved_theme().bg();

    if let Err(sw_err) = sw_backend::run_software_app(
        "SpaceAnalysis — Disk Space Analyzer (Software Mode)",
        move |ctx| {
            *sw_app_init.borrow_mut() = Some(SpaceAnalysisApp::new_with_ctx(ctx));
        },
        move |ctx| {
            if let Some(app) = sw_app_draw.borrow_mut().as_mut() {
                app.render_ui(ctx);
            }
        },
        move || bg_color,
    ) {
        show_error_box(
            "SpaceAnalysis - Startup Error",
            &format!("Software renderer failed:\n{}", sw_err),
        );
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("{}", info);
        let _ = std::fs::write("space_panic.log", &msg);
        show_error_box("SpaceAnalysis - Unexpected Error", &msg);
    }));

    let force_sw = std::env::args().any(|a| a == "--software");
    if force_sw {
        run_software_mode();
        return;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([860.0, 560.0])
            .with_icon(std::sync::Arc::new(build_window_icon()))
            .with_title("SpaceAnalysis — Disk Space Analyzer"),
        ..Default::default()
    };

    if let Err(gl_err) = eframe::run_native(
        "SpaceAnalysis",
        options,
        Box::new(|cc| Ok(Box::new(SpaceAnalysisApp::new(cc)))),
    ) {
        // winit forbids creating a second EventLoop in the same process,
        // so relaunch ourselves directly in --software mode.
        if let Ok(exe) = std::env::current_exe() {
            if std::process::Command::new(exe)
                .arg("--software")
                .spawn()
                .is_ok()
            {
                return;
            }
        }
        show_error_box(
            "SpaceAnalysis - Startup Error",
            &format!("Hardware backend failed and could not relaunch in software mode:\n\n{}", gl_err),
        );
    }
}
