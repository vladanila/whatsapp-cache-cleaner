#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cache;
mod process;
mod theme;

use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use cache::{
    clean_targets, format_bytes, format_count, scan_system_cache, CacheCategory, CleanSummary,
    ScanResult,
};
use eframe::egui::{self, Align, Layout, RichText, Rounding, Stroke, Vec2};
use process::{close_whatsapp_processes, count_running_whatsapp_processes, launch_whatsapp};
use theme::{
    apply_black_titlebar, configure_fonts, configure_visuals, font_bold, font_medium,
    font_regular, font_semibold, BG_BLACK, BG_SURFACE, BG_SURFACE_ACTIVE, BORDER_SUBTLE,
    BORDER_WHITE, TEXT_HEADER_GRAY, TEXT_SUBHEADER_GRAY, TEXT_WHITE,
};

enum WorkerMessage {
    ScanDone {
        scan: ScanResult,
        running_procs: usize,
    },
    CleanDone {
        summary: CleanSummary,
        scan: ScanResult,
        running_procs: usize,
    },
}

struct CleanerApp {
    scan: ScanResult,
    running_procs: usize,
    include_media: bool,
    include_app_cache: bool,
    show_details: bool,
    is_scanning: bool,
    is_cleaning: bool,
    last_summary: Option<CleanSummary>,
    error_message: Option<String>,
    worker_rx: Option<Receiver<WorkerMessage>>,
    last_proc_check: Instant,
    #[cfg(debug_assertions)]
    screenshot_out: Option<std::path::PathBuf>,
    #[cfg(debug_assertions)]
    screenshot_requested: bool,
}

impl CleanerApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_fonts(&cc.egui_ctx);
        configure_visuals(&cc.egui_ctx);
        apply_black_titlebar(cc);

        let mut app = Self {
            scan: ScanResult::default(),
            running_procs: count_running_whatsapp_processes(),
            include_media: true,
            include_app_cache: true,
            show_details: has_screenshot_details_arg(),
            is_scanning: false,
            is_cleaning: false,
            last_summary: None,
            error_message: None,
            worker_rx: None,
            last_proc_check: Instant::now(),
            #[cfg(debug_assertions)]
            screenshot_out: parse_screenshot_arg(),
            #[cfg(debug_assertions)]
            screenshot_requested: false,
        };
        app.start_scan(cc.egui_ctx.clone());
        app
    }

    fn sync_target_selections(&mut self) {
        for target in &mut self.scan.targets {
            target.selected = match target.category {
                CacheCategory::Media => self.include_media,
                CacheCategory::AppCache => self.include_app_cache,
            };
        }
    }

    fn start_scan(&mut self, ctx: egui::Context) {
        if self.is_scanning || self.is_cleaning {
            return;
        }
        self.is_scanning = true;
        self.error_message = None;
        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);

        thread::spawn(move || {
            let scan = scan_system_cache();
            let running_procs = count_running_whatsapp_processes();
            let _ = tx.send(WorkerMessage::ScanDone {
                scan,
                running_procs,
            });
            ctx.request_repaint();
        });
    }

    fn start_clean(&mut self, ctx: egui::Context) {
        if self.is_scanning || self.is_cleaning {
            return;
        }
        self.sync_target_selections();
        if self.scan.selected_files() == 0 && self.scan.selected_bytes() == 0 {
            return;
        }

        self.is_cleaning = true;
        self.error_message = None;
        self.last_summary = None;

        let targets = self.scan.targets.clone();
        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);

        thread::spawn(move || {
            if count_running_whatsapp_processes() > 0 {
                if let Err(err) = close_whatsapp_processes() {
                    let scan = scan_system_cache();
                    let running_procs = count_running_whatsapp_processes();
                    let _ = tx.send(WorkerMessage::CleanDone {
                        summary: CleanSummary {
                            aborted_message: Some(err),
                            ..Default::default()
                        },
                        scan,
                        running_procs,
                    });
                    ctx.request_repaint();
                    return;
                }
            }

            let summary = clean_targets(&targets);
            let updated_scan = scan_system_cache();
            let running_procs = count_running_whatsapp_processes();
            let _ = tx.send(WorkerMessage::CleanDone {
                summary,
                scan: updated_scan,
                running_procs,
            });
            ctx.request_repaint();
        });
    }

    fn poll_worker(&mut self) {
        let msg = if let Some(rx) = &self.worker_rx {
            rx.try_recv().ok()
        } else {
            None
        };

        if let Some(message) = msg {
            self.worker_rx = None;
            match message {
                WorkerMessage::ScanDone {
                    scan,
                    running_procs,
                } => {
                    self.scan = scan;
                    self.sync_target_selections();
                    self.running_procs = running_procs;
                    self.is_scanning = false;
                }
                WorkerMessage::CleanDone {
                    summary,
                    scan,
                    running_procs,
                } => {
                    if let Some(err) = &summary.aborted_message {
                        self.error_message = Some(err.clone());
                    } else {
                        self.last_summary = Some(summary);
                    }
                    self.scan = scan;
                    self.sync_target_selections();
                    self.running_procs = running_procs;
                    self.is_cleaning = false;
                }
            }
            self.last_proc_check = Instant::now();
        }
    }
}

impl eframe::App for CleanerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();

        #[cfg(debug_assertions)]
        if let Some(out_path) = self.screenshot_out.clone() {
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|ev| {
                    if let egui::Event::Screenshot { image, .. } = ev {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(img) = captured {
                let _ = write_bmp(&out_path, &img);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            if !self.is_scanning && !self.screenshot_requested {
                self.screenshot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
        }

        if !self.is_scanning
            && !self.is_cleaning
            && self.last_proc_check.elapsed() >= Duration::from_secs(2)
        {
            self.running_procs = count_running_whatsapp_processes();
            self.last_proc_check = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_secs(2));

        let busy = self.is_scanning || self.is_cleaning;

        egui::TopBottomPanel::bottom("footer_panel")
            .frame(
                egui::Frame::none()
                    .fill(BG_BLACK)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(24.0, 12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Safe cleanup · Your login, chats, and contacts stay untouched")
                            .font(font_regular(12.0))
                            .color(TEXT_SUBHEADER_GRAY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let toggle_text = if self.show_details {
                            "Hide Details"
                        } else {
                            "Details"
                        };
                        if subtle_button(ui, toggle_text, !busy).clicked() {
                            self.show_details = !self.show_details;
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_BLACK)
                    .inner_margin(egui::Margin::symmetric(24.0, 18.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                // --- Top Header ---
                ui.horizontal(|ui| {
                    draw_app_logo(ui, 30.0);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("WhatsApp Cache Cleaner")
                            .font(font_bold(19.5))
                            .color(TEXT_HEADER_GRAY),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let refresh_resp =
                            refresh_icon_button(ui, ctx, self.is_scanning, !busy);
                        if refresh_resp.clicked() {
                            self.last_summary = None;
                            self.start_scan(ctx.clone());
                        }
                    });
                });

                ui.add_space(16.0);

                if self.show_details {
                    self.render_details_view(ui);
                } else {
                    self.render_main_view(ctx, ui, busy);
                }
                    });
            });
    }
}

impl CleanerApp {
    fn render_main_view(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, busy: bool) {
        // --- Hero Summary Card ---
        let selected_bytes = self.scan.selected_bytes();
        let selected_files = self.scan.selected_files();

        let (hero_header, hero_value, hero_sub) = if self.is_cleaning {
            (
                "CLEANING IN PROGRESS",
                "Cleaning...".to_string(),
                "Closing WhatsApp if needed and removing temporary files".to_string(),
            )
        } else if self.is_scanning && self.scan.targets.is_empty() {
            (
                "CHECKING STORAGE",
                "Scanning...".to_string(),
                "Looking for temporary WhatsApp files on this PC".to_string(),
            )
        } else if !self.scan.whatsapp_detected {
            (
                "WHATSAPP NOT FOUND",
                "0 B".to_string(),
                "Open WhatsApp on this PC at least once, then click Refresh".to_string(),
            )
        } else if let Some(summary) = &self.last_summary {
            let skipped = if summary.total_skipped_items > 0 {
                format!(" ({} in-use item skipped)", summary.total_skipped_items)
            } else {
                String::new()
            };
            (
                "CLEANUP COMPLETE",
                format!("{} Freed", format_bytes(summary.total_freed_bytes)),
                format!(
                    "Removed {} temporary files{} · You are still signed in",
                    format_count(summary.total_removed_files),
                    skipped
                ),
            )
        } else if self.scan.total_bytes() == 0 && self.scan.total_files() == 0 {
            (
                "ALL CLEAN",
                "0 B".to_string(),
                "No cached WhatsApp files left to clear".to_string(),
            )
        } else {
            (
                "READY TO CLEAR",
                format_bytes(selected_bytes),
                format!(
                    "{} temporary files ready to remove",
                    format_count(selected_files)
                ),
            )
        };

        egui::Frame::none()
            .fill(BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .rounding(Rounding::same(12.0))
            .inner_margin(egui::Margin::symmetric(20.0, 18.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(hero_header)
                            .font(font_semibold(11.0))
                            .color(TEXT_HEADER_GRAY),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(hero_value)
                            .font(font_bold(34.0))
                            .color(TEXT_WHITE),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(hero_sub)
                            .font(font_regular(13.0))
                            .color(TEXT_WHITE),
                    );
                });
            });

        ui.add_space(14.0);

        // --- Two Simple Plain-English Toggles ---
        egui::Frame::none()
            .fill(BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .rounding(Rounding::same(12.0))
            .inner_margin(egui::Margin::symmetric(18.0, 14.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("WHAT TO CLEAR")
                            .font(font_semibold(11.0))
                            .color(TEXT_HEADER_GRAY),
                    );
                    ui.add_space(10.0);

                    let media_changed = simple_category_row(
                        ui,
                        &mut self.include_media,
                        !busy,
                        "Downloaded Media",
                        "Photos, videos, and files you viewed in chats",
                        &format_bytes(self.scan.media_bytes),
                    );

                    ui.add_space(8.0);
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 1.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().line_segment(
                        [rect.left_center(), rect.right_center()],
                        Stroke::new(1.0_f32, COLOR32_DIVIDER),
                    );
                    ui.add_space(8.0);

                    let app_changed = simple_category_row(
                        ui,
                        &mut self.include_app_cache,
                        !busy,
                        "App & Web Cache",
                        "Temporary previews, cached scripts, and old logs",
                        &format_bytes(self.scan.app_bytes),
                    );

                    if media_changed || app_changed {
                        self.last_summary = None;
                        self.sync_target_selections();
                    }
                });
            });

        ui.add_space(14.0);

        // --- Primary Action Button ---
        let can_clear = !busy && (selected_bytes > 0 || selected_files > 0);
        let clean_btn_text = if self.is_cleaning {
            "Cleaning...".to_string()
        } else if can_clear {
            format!("Clear Cache ({})", format_bytes(selected_bytes))
        } else {
            "Nothing to Clear".to_string()
        };

        if primary_full_button(ui, &clean_btn_text, can_clear).clicked() {
            self.start_clean(ctx.clone());
        }

        // Helpful status line or Open WhatsApp button after cleaning
        if let Some(err) = &self.error_message {
            ui.add_space(10.0);
            ui.label(
                RichText::new(err)
                    .font(font_regular(12.5))
                    .color(TEXT_WHITE),
            );
        } else if self.last_summary.is_some() && self.scan.whatsapp_detected {
            ui.add_space(10.0);
            if secondary_full_button(ui, "Open WhatsApp", !busy).clicked() {
                if let Err(err) = launch_whatsapp() {
                    self.error_message = Some(err);
                }
            }
        } else if self.running_procs > 0 && can_clear {
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("WhatsApp is open and will close automatically before cleaning.")
                        .font(font_regular(12.0))
                        .color(TEXT_SUBHEADER_GRAY),
                );
            });
        }
    }

    fn render_details_view(&mut self, ui: &mut egui::Ui) {
        let showing_summary = self.last_summary.is_some();
        let header_title = if showing_summary {
            "CLEANUP BREAKDOWN"
        } else {
            "MONITORED CACHE FOLDERS"
        };

        egui::Frame::none()
            .fill(BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .rounding(Rounding::same(12.0))
            .inner_margin(egui::Margin::symmetric(18.0, 14.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(header_title)
                            .font(font_semibold(11.0))
                            .color(TEXT_HEADER_GRAY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if subtle_button(ui, "Back", true).clicked() {
                            self.show_details = false;
                        }
                    });
                });

                ui.add_space(10.0);

                if !self.scan.whatsapp_detected && !self.is_scanning {
                    ui.label(
                        RichText::new("No WhatsApp installation folders were found on this PC.")
                            .font(font_regular(13.0))
                            .color(TEXT_WHITE),
                    );
                    return;
                }

                egui::ScrollArea::vertical()
                    .max_height(350.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(summary) = &self.last_summary {
                            let mut any_cleaned = false;
                            for item in &summary.details {
                                if item.freed_bytes == 0 && item.removed_files == 0 {
                                    continue;
                                }
                                any_cleaned = true;
                                detail_line(
                                    ui,
                                    &item.description,
                                    None,
                                    &format!("{} freed", format_bytes(item.freed_bytes)),
                                    &format!("{} files", format_count(item.removed_files)),
                                );
                            }
                            if !any_cleaned {
                                ui.label(
                                    RichText::new("No temporary files needed cleaning.")
                                        .font(font_regular(13.0))
                                        .color(TEXT_WHITE),
                                );
                            }
                        } else if self.scan.targets.is_empty() {
                            ui.label(
                                RichText::new("Scanning folders...")
                                    .font(font_regular(13.0))
                                    .color(TEXT_WHITE),
                            );
                        } else {
                            for t in &self.scan.targets {
                                let path_str = t.path.to_string_lossy();
                                detail_line(
                                    ui,
                                    &t.description,
                                    Some(path_str.as_ref()),
                                    &format_bytes(t.bytes),
                                    &format!("{} files", format_count(t.files)),
                                );
                            }
                        }
                    });
            });
    }
}

fn detail_line(
    ui: &mut egui::Ui,
    title: &str,
    tooltip_path: Option<&str>,
    size_text: &str,
    files_text: &str,
) {
    ui.horizontal(|ui| {
        let left_w = (ui.available_width() - 125.0).max(160.0);
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, 22.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let lbl = ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .font(font_regular(12.5))
                            .color(TEXT_WHITE),
                    )
                    .truncate(),
                );
                if let Some(p) = tooltip_path {
                    lbl.on_hover_text(p);
                }
            },
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(size_text)
                    .font(font_semibold(12.5))
                    .color(TEXT_WHITE),
            );
            ui.add_space(10.0);
            ui.label(
                RichText::new(files_text)
                    .font(font_regular(11.5))
                    .color(TEXT_SUBHEADER_GRAY),
            );
        });
    });
    ui.add_space(4.0);
}

const COLOR32_DIVIDER: egui::Color32 = egui::Color32::from_rgb(26, 26, 26);

fn simple_category_row(
    ui: &mut egui::Ui,
    checked: &mut bool,
    enabled: bool,
    title: &str,
    subtitle: &str,
    size_text: &str,
) -> bool {
    let mut changed = false;
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            let resp = ui.checkbox(checked, "");
            if resp.changed() {
                changed = true;
            }
            ui.add_space(4.0);

            ui.vertical(|ui| {
                ui.label(
                    RichText::new(title)
                        .font(font_medium(14.5))
                        .color(TEXT_WHITE),
                );
                ui.label(
                    RichText::new(subtitle)
                        .font(font_regular(12.0))
                        .color(TEXT_SUBHEADER_GRAY),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(size_text)
                        .font(font_semibold(14.5))
                        .color(TEXT_WHITE),
                );
            });
        });
    });
    changed
}

fn primary_full_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let border_color = if enabled { BORDER_WHITE } else { BORDER_SUBTLE };
    let fill_color = if enabled { BG_SURFACE_ACTIVE } else { BG_SURFACE };
    let btn = egui::Button::new(
        RichText::new(text)
            .font(font_semibold(14.5))
            .color(if enabled { TEXT_WHITE } else { TEXT_SUBHEADER_GRAY }),
    )
    .fill(fill_color)
    .stroke(Stroke::new(1.0_f32, border_color))
    .rounding(Rounding::same(10.0))
    .min_size(Vec2::new(ui.available_width(), 44.0));

    ui.vertical_centered_justified(|ui| ui.add_enabled(enabled, btn))
        .inner
}

fn secondary_full_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(text)
            .font(font_medium(13.5))
            .color(if enabled { TEXT_WHITE } else { TEXT_SUBHEADER_GRAY }),
    )
    .fill(BG_SURFACE)
    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
    .rounding(Rounding::same(10.0))
    .min_size(Vec2::new(ui.available_width(), 38.0));

    ui.vertical_centered_justified(|ui| ui.add_enabled(enabled, btn))
        .inner
}

fn subtle_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(text)
            .font(font_medium(12.0))
            .color(if enabled { TEXT_WHITE } else { TEXT_SUBHEADER_GRAY }),
    )
    .fill(BG_BLACK)
    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
    .rounding(Rounding::same(7.0))
    .min_size(Vec2::new(0.0, 28.0));

    ui.add_enabled(enabled, btn)
}

fn draw_app_logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let painter = ui.painter();

    // Rounded black surface badge matching theme
    painter.rect(
        rect,
        Rounding::same(8.0),
        BG_SURFACE,
        Stroke::new(1.0_f32, BORDER_SUBTLE),
    );

    let cx = rect.center().x;
    let cy = rect.center().y - 0.5;
    let r = size * 0.285;

    // Speech bubble outline (tail pointing bottom-left at ~135 deg in screen space)
    let start_deg = 154.0_f32;
    let end_deg = 480.0_f32; // 120 deg + 360
    let steps = 28usize;

    let mut pts = Vec::with_capacity(steps + 3);
    let tail_tip = egui::pos2(cx - r * 1.02, cy + r * 1.02);
    pts.push(tail_tip);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let rad = (start_deg + t * (end_deg - start_deg)).to_radians();
        pts.push(egui::pos2(cx + r * rad.cos(), cy + r * rad.sin()));
    }
    pts.push(tail_tip);

    painter.add(egui::Shape::line(
        pts,
        Stroke::new(1.65_f32, TEXT_WHITE),
    ));

    // Clean 4-point sparkle inside the bubble (two convex intersecting diamonds)
    let star_outer = r * 0.48;
    let star_inner = r * 0.14;
    let vert_diamond = vec![
        egui::pos2(cx, cy - star_outer),
        egui::pos2(cx + star_inner, cy),
        egui::pos2(cx, cy + star_outer),
        egui::pos2(cx - star_inner, cy),
    ];
    let horiz_diamond = vec![
        egui::pos2(cx, cy - star_inner),
        egui::pos2(cx + star_outer, cy),
        egui::pos2(cx, cy + star_inner),
        egui::pos2(cx - star_outer, cy),
    ];
    painter.add(egui::Shape::convex_polygon(
        vert_diamond,
        TEXT_HEADER_GRAY,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        horiz_diamond,
        TEXT_HEADER_GRAY,
        Stroke::NONE,
    ));
}

fn refresh_icon_button(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    spinning: bool,
    enabled: bool,
) -> egui::Response {
    let size = 30.0;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::splat(size),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );

    let bg = if !enabled {
        BG_BLACK
    } else if response.is_pointer_button_down_on() {
        BG_SURFACE_ACTIVE
    } else if response.hovered() {
        BG_SURFACE
    } else {
        BG_BLACK
    };

    let border = if response.hovered() && enabled {
        theme::BORDER_MUTED
    } else {
        BORDER_SUBTLE
    };
    let icon_color = if enabled || spinning {
        TEXT_WHITE
    } else {
        TEXT_SUBHEADER_GRAY
    };

    let painter = ui.painter();
    painter.rect(rect, Rounding::same(7.0), bg, Stroke::new(1.0_f32, border));

    let spin_offset = if spinning {
        ctx.request_repaint();
        (ctx.input(|i| i.time) * 5.2) as f32
    } else {
        0.0
    };

    let center = rect.center();
    let r = 6.2_f32;
    let start_rad = (25.0_f32).to_radians() + spin_offset;
    let sweep_rad = (290.0_f32).to_radians();
    let steps = 24usize;

    let mut arc_pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start_rad + (i as f32 / steps as f32) * sweep_rad;
        arc_pts.push(egui::pos2(center.x + r * a.cos(), center.y + r * a.sin()));
    }
    painter.add(egui::Shape::line(arc_pts, Stroke::new(1.6_f32, icon_color)));

    // Arrowhead at the end of the arc (clockwise)
    let end_rad = start_rad + sweep_rad;
    let tip = egui::pos2(
        center.x + r * end_rad.cos(),
        center.y + r * end_rad.sin(),
    );
    // Clockwise tangent (-sin, cos), outward normal (cos, sin)
    let tx = -end_rad.sin();
    let ty = end_rad.cos();
    let nx = end_rad.cos();
    let ny = end_rad.sin();

    let wing_back = 3.4_f32;
    let wing_side = 2.8_f32;
    let p_out = egui::pos2(
        tip.x - tx * wing_back + nx * wing_side,
        tip.y - ty * wing_back + ny * wing_side,
    );
    let p_in = egui::pos2(
        tip.x - tx * wing_back - nx * wing_side,
        tip.y - ty * wing_back - ny * wing_side,
    );
    painter.add(egui::Shape::line(
        vec![p_out, tip, p_in],
        Stroke::new(1.6_f32, icon_color),
    ));

    let tooltip = if spinning { "Checking..." } else { "Refresh" };
    response.on_hover_text(tooltip)
}

fn build_app_icon() -> egui::IconData {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    let samples = 4usize;

    let dist_seg = |px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32| -> f32 {
        let vx = bx - ax;
        let vy = by - ay;
        let wx = px - ax;
        let wy = py - ay;
        let len_sq = vx * vx + vy * vy;
        let t = if len_sq > 0.0 {
            (wx * vx + wy * vy) / len_sq
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let dx = px - (ax + t * vx);
        let dy = py - (ay + t * vy);
        (dx * dx + dy * dy).sqrt()
    };

    let cx = 16.0_f32;
    let cy = 15.5_f32;
    let r = 8.8_f32;
    let start_deg = 154.0_f32;
    let end_deg = 480.0_f32;
    let arc_steps = 32usize;
    let tail_x = cx - r * 1.02;
    let tail_y = cy + r * 1.02;

    let mut poly: Vec<(f32, f32)> = Vec::with_capacity(arc_steps + 3);
    poly.push((tail_x, tail_y));
    for i in 0..=arc_steps {
        let t = i as f32 / arc_steps as f32;
        let rad = (start_deg + t * (end_deg - start_deg)).to_radians();
        poly.push((cx + r * rad.cos(), cy + r * rad.sin()));
    }
    poly.push((tail_x, tail_y));

    for y in 0..size {
        for x in 0..size {
            let mut r_acc = 0.0_f32;
            let mut g_acc = 0.0_f32;
            let mut b_acc = 0.0_f32;
            let mut a_acc = 0.0_f32;

            for sy in 0..samples {
                for sx in 0..samples {
                    let px = x as f32 + (sx as f32 + 0.5) / samples as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / samples as f32;

                    // Rounded square badge bounds (radius 7)
                    let dx = (px - 16.0).abs() - 8.0;
                    let dy = (py - 16.0).abs() - 8.0;
                    let sdf_box =
                        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - 7.0;

                    if sdf_box > 0.0 {
                        continue;
                    }

                    // Bubble stroke SDF
                    let mut min_d = f32::MAX;
                    for seg in poly.windows(2) {
                        let d = dist_seg(px, py, seg[0].0, seg[0].1, seg[1].0, seg[1].1);
                        if d < min_d {
                            min_d = d;
                        }
                    }

                    // Inner 4-point sparkle
                    let lx = (px - cx).abs();
                    let ly = (py - cy).abs();
                    let in_star = (lx / 3.8 + ly / 1.3 <= 1.0) || (ly / 3.8 + lx / 1.3 <= 1.0);

                    let (cr, cg, cb) = if min_d <= 0.95 {
                        (255.0, 255.0, 255.0)
                    } else if in_star {
                        (180.0, 186.0, 196.0)
                    } else if sdf_box >= -1.0 {
                        (56.0, 56.0, 62.0)
                    } else {
                        (10.0, 10.0, 10.0)
                    };

                    r_acc += cr;
                    g_acc += cg;
                    b_acc += cb;
                    a_acc += 255.0;
                }
            }

            let denom = (samples * samples) as f32;
            let idx = (y * size + x) * 4;
            rgba[idx] = (r_acc / denom).round() as u8;
            rgba[idx + 1] = (g_acc / denom).round() as u8;
            rgba[idx + 2] = (b_acc / denom).round() as u8;
            rgba[idx + 3] = (a_acc / denom).round() as u8;
        }
    }

    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

#[cfg(debug_assertions)]
fn has_screenshot_details_arg() -> bool {
    std::env::args().skip(1).any(|a| a == "--details")
}

#[cfg(not(debug_assertions))]
fn has_screenshot_details_arg() -> bool {
    false
}

#[cfg(debug_assertions)]
fn parse_screenshot_arg() -> Option<std::path::PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--screenshot" {
            return args.next().map(std::path::PathBuf::from);
        }
    }
    None
}

#[cfg(debug_assertions)]
fn write_bmp(path: &std::path::Path, image: &egui::ColorImage) -> std::io::Result<()> {
    use std::io::Write;
    let w = image.width() as u32;
    let h = image.height() as u32;
    let row_stride = ((w * 3 + 3) / 4) * 4;
    let pixel_bytes = row_stride * h;
    let file_size = 54 + pixel_bytes;

    let mut buf = Vec::with_capacity(file_size as usize);
    buf.extend_from_slice(b"BM");
    buf.extend_from_slice(&file_size.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&54u32.to_le_bytes());
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&w.to_le_bytes());
    buf.extend_from_slice(&h.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&24u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&pixel_bytes.to_le_bytes());
    buf.extend_from_slice(&2835u32.to_le_bytes());
    buf.extend_from_slice(&2835u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());

    let pad = (row_stride - w * 3) as usize;
    for y in (0..h as usize).rev() {
        for x in 0..w as usize {
            let p = image.pixels[y * w as usize + x];
            buf.push(p.b());
            buf.push(p.g());
            buf.push(p.r());
        }
        buf.extend(std::iter::repeat(0u8).take(pad));
    }
    let mut f = std::fs::File::create(path)?;
    f.write_all(&buf)
}

fn handle_headless_cli() -> bool {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .map(|a| a.trim().to_lowercase())
        .collect();
    if args.is_empty() {
        return false;
    }

    let filter = if args.iter().any(|a| a == "/media" || a == "-media" || a == "--media") {
        Some(CacheCategory::Media)
    } else if args.iter().any(|a| a == "/app" || a == "-app" || a == "--app") {
        Some(CacheCategory::AppCache)
    } else if args.iter().any(|a| {
        matches!(
            a.as_str(),
            "/silent" | "-silent" | "--silent" | "/all" | "-all" | "--all"
        )
    }) {
        None
    } else {
        return false;
    };

    let mut scan = scan_system_cache();
    if let Some(cat) = filter {
        for t in &mut scan.targets {
            t.selected = t.category == cat;
        }
    }
    if count_running_whatsapp_processes() > 0 {
        let _ = close_whatsapp_processes();
    }
    let _ = clean_targets(&scan.targets);
    true
}

fn main() -> eframe::Result<()> {
    if handle_headless_cli() {
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("WhatsApp Cache Cleaner")
            .with_inner_size([520.0, 550.0])
            .with_min_inner_size([460.0, 480.0])
            .with_icon(build_app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "WhatsApp Cache Cleaner",
        options,
        Box::new(|cc| Ok(Box::new(CleanerApp::new(cc)))),
    )
}
