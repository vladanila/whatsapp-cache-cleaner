use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Rounding, Stroke};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

pub const BG_BLACK: Color32 = Color32::from_rgb(0, 0, 0);
pub const BG_SURFACE: Color32 = Color32::from_rgb(11, 11, 11);
pub const BG_SURFACE_HOVER: Color32 = Color32::from_rgb(22, 22, 22);
pub const BG_SURFACE_ACTIVE: Color32 = Color32::from_rgb(34, 34, 34);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(38, 38, 38);
pub const BORDER_MUTED: Color32 = Color32::from_rgb(72, 72, 78);
pub const BORDER_WHITE: Color32 = Color32::from_rgb(255, 255, 255);

pub const TEXT_HEADER_GRAY: Color32 = Color32::from_rgb(156, 163, 175);
pub const TEXT_SUBHEADER_GRAY: Color32 = Color32::from_rgb(122, 122, 130);
pub const TEXT_WHITE: Color32 = Color32::from_rgb(255, 255, 255);

const FAMILY_MEDIUM: &str = "dm_medium";
const FAMILY_SEMIBOLD: &str = "dm_semibold";
const FAMILY_BOLD: &str = "dm_bold";

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MEDIUM.into()))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_SEMIBOLD.into()))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_BOLD.into()))
}

pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "dm_sans_regular".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/DMSans-Regular.ttf")),
    );
    fonts.font_data.insert(
        "dm_sans_medium".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/DMSans-Medium.ttf")),
    );
    fonts.font_data.insert(
        "dm_sans_semibold".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/DMSans-SemiBold.ttf")),
    );
    fonts.font_data.insert(
        "dm_sans_bold".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/DMSans-Bold.ttf")),
    );

    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "dm_sans_regular".to_owned());
    }
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.insert(0, "dm_sans_regular".to_owned());
    }

    fonts.families.insert(
        FontFamily::Name(FAMILY_MEDIUM.into()),
        vec!["dm_sans_medium".to_owned(), "dm_sans_regular".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name(FAMILY_SEMIBOLD.into()),
        vec!["dm_sans_semibold".to_owned(), "dm_sans_regular".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name(FAMILY_BOLD.into()),
        vec!["dm_sans_bold".to_owned(), "dm_sans_regular".to_owned()],
    );

    ctx.set_fonts(fonts);
}

pub fn configure_visuals(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();

    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT_WHITE);
    visuals.panel_fill = BG_BLACK;
    visuals.window_fill = BG_BLACK;
    visuals.extreme_bg_color = BG_BLACK;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.code_bg_color = BG_SURFACE;
    visuals.hyperlink_color = TEXT_WHITE;
    visuals.warn_fg_color = TEXT_WHITE;
    visuals.error_fg_color = TEXT_WHITE;

    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.window_rounding = Rounding::same(10.0);

    visuals.selection.bg_fill = Color32::from_rgb(48, 48, 52);
    visuals.selection.stroke = Stroke::new(1.0_f32, BORDER_WHITE);

    visuals.widgets.noninteractive.bg_fill = BG_BLACK;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_WHITE);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.5_f32, TEXT_WHITE);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_MUTED);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, TEXT_WHITE);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);

    visuals.widgets.active.bg_fill = BG_SURFACE_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_SURFACE_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, BORDER_WHITE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, TEXT_WHITE);
    visuals.widgets.active.rounding = Rounding::same(8.0);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.scroll.bar_width = 6.0;
    ctx.set_style(style);
}

pub fn apply_black_titlebar(cc: &eframe::CreationContext<'_>) {
    if let Ok(handle) = cc.window_handle() {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            let hwnd = win32.hwnd.get();
            unsafe {
                // DWMWA_USE_IMMERSIVE_DARK_MODE (20)
                let dark: i32 = 1;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    20,
                    &dark as *const i32 as *const _,
                    std::mem::size_of::<i32>() as u32,
                );
                // DWMWA_CAPTION_COLOR (35) -> pure black 0x00000000 on Windows 11
                let black: u32 = 0x0000_0000;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    35,
                    &black as *const u32 as *const _,
                    std::mem::size_of::<u32>() as u32,
                );
                // DWMWA_TEXT_COLOR (36) -> muted gray title text (COLORREF: 0x00BBGGRR)
                let gray_text: u32 = 0x00AF_A3_9C;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    36,
                    &gray_text as *const u32 as *const _,
                    std::mem::size_of::<u32>() as u32,
                );
            }
        }
    }
}
