use crate::model::FileCategory;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Rounding, Stroke, TextStyle, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    MidnightDark,
    CleanLight,
    HighContrast,
    Nordic,
}

impl ThemePreset {
    pub const ALL: [Self; 4] = [
        Self::MidnightDark,
        Self::CleanLight,
        Self::HighContrast,
        Self::Nordic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MidnightDark => "Midnight Dark",
            Self::CleanLight => "Clean Light",
            Self::HighContrast => "High Contrast",
            Self::Nordic => "Nordic Slate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppFont {
    SegoeUI,
    Tahoma,
    Arial,
    Consolas,
    BuiltIn,
}

impl AppFont {
    pub const ALL: [Self; 5] = [
        Self::SegoeUI,
        Self::Tahoma,
        Self::Arial,
        Self::Consolas,
        Self::BuiltIn,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::SegoeUI => "Segoe UI (Windows)",
            Self::Tahoma => "Tahoma",
            Self::Arial => "Arial",
            Self::Consolas => "Consolas (Mono)",
            Self::BuiltIn => "Built-in Default",
        }
    }

    pub fn family_name(self) -> Option<&'static str> {
        match self {
            Self::SegoeUI => Some("segoe_ui"),
            Self::Tahoma => Some("tahoma"),
            Self::Arial => Some("arial"),
            Self::Consolas => Some("consolas"),
            Self::BuiltIn => None,
        }
    }

    fn font_path(self) -> Option<&'static str> {
        match self {
            Self::SegoeUI => Some("C:\\Windows\\Fonts\\segoeui.ttf"),
            Self::Tahoma => Some("C:\\Windows\\Fonts\\tahoma.ttf"),
            Self::Arial => Some("C:\\Windows\\Fonts\\arial.ttf"),
            Self::Consolas => Some("C:\\Windows\\Fonts\\consola.ttf"),
            Self::BuiltIn => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub preset: ThemePreset,
    pub font: AppFont,
    pub font_size: f32,
    pub bg_color: [u8; 3],
    pub panel_color: [u8; 3],
    pub text_color: [u8; 3],
    pub accent_color: [u8; 3],
    pub folder_color: [u8; 3],
    pub category_colors: [[u8; 3]; 9],
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self::from_preset(ThemePreset::MidnightDark)
    }
}

impl ThemeConfig {
    pub fn from_preset(preset: ThemePreset) -> Self {
        let default_cats = [
            [225, 85, 105],  // Video
            [165, 105, 225], // Audio
            [56, 152, 236],  // Image
            [234, 158, 52],  // Archive
            [46, 174, 118],  // Document
            [38, 178, 192],  // Code
            [228, 108, 62],  // Executable
            [100, 116, 139], // System
            [125, 135, 150], // Other
        ];

        match preset {
            ThemePreset::MidnightDark => Self {
                preset,
                font: AppFont::SegoeUI,
                font_size: 13.5,
                bg_color: [15, 23, 42],       // #0F172A
                panel_color: [30, 41, 59],    // #1E293B
                text_color: [241, 245, 249],  // #F1F5F9
                accent_color: [59, 130, 246], // #3B82F6
                folder_color: [245, 180, 65],
                category_colors: default_cats,
            },
            ThemePreset::CleanLight => Self {
                preset,
                font: AppFont::SegoeUI,
                font_size: 13.5,
                bg_color: [241, 245, 249],    // #F1F5F9
                panel_color: [255, 255, 255], // #FFFFFF
                text_color: [15, 23, 42],     // #0F172A
                accent_color: [37, 99, 235],  // #2563EB
                folder_color: [217, 138, 22],
                category_colors: default_cats,
            },
            ThemePreset::HighContrast => Self {
                preset,
                font: AppFont::SegoeUI,
                font_size: 14.0,
                bg_color: [9, 9, 11],
                panel_color: [24, 24, 27],
                text_color: [250, 250, 250],
                accent_color: [56, 189, 248],
                folder_color: [250, 204, 21],
                category_colors: default_cats,
            },
            ThemePreset::Nordic => Self {
                preset,
                font: AppFont::SegoeUI,
                font_size: 13.5,
                bg_color: [46, 52, 64],       // #2E3440
                panel_color: [59, 66, 82],    // #3B4252
                text_color: [236, 239, 244],  // #ECEFF4
                accent_color: [136, 192, 208],// #88C0D0
                folder_color: [235, 203, 139],// #EBCB8B
                category_colors: [
                    [191, 97, 106],
                    [180, 142, 173],
                    [129, 161, 193],
                    [208, 135, 112],
                    [163, 190, 140],
                    [136, 192, 208],
                    [235, 203, 139],
                    [76, 86, 106],
                    [140, 150, 168],
                ],
            },
        }
    }

    pub fn bg(&self) -> Color32 {
        c32(self.bg_color)
    }

    pub fn panel(&self) -> Color32 {
        c32(self.panel_color)
    }

    pub fn text(&self) -> Color32 {
        c32(self.text_color)
    }

    pub fn accent(&self) -> Color32 {
        c32(self.accent_color)
    }

    pub fn folder(&self) -> Color32 {
        c32(self.folder_color)
    }

    pub fn is_dark(&self) -> bool {
        luminance(self.bg()) < 0.45
    }

    pub fn muted_text(&self) -> Color32 {
        blend(self.text(), self.bg(), 0.38)
    }

    pub fn elevated(&self) -> Color32 {
        if self.is_dark() {
            shift_lightness(self.panel(), 12)
        } else {
            shift_lightness(self.panel(), -12)
        }
    }

    pub fn hover_bg(&self) -> Color32 {
        if self.is_dark() {
            shift_lightness(self.panel(), 24)
        } else {
            shift_lightness(self.panel(), -22)
        }
    }

    pub fn border(&self) -> Color32 {
        if self.is_dark() {
            shift_lightness(self.panel(), 28)
        } else {
            shift_lightness(self.panel(), -32)
        }
    }

    pub fn input_bg(&self) -> Color32 {
        if self.is_dark() {
            shift_lightness(self.bg(), -6)
        } else {
            Color32::WHITE
        }
    }

    pub fn category_color(&self, cat: FileCategory) -> Color32 {
        let idx = match cat {
            FileCategory::Video => 0,
            FileCategory::Audio => 1,
            FileCategory::Image => 2,
            FileCategory::Archive => 3,
            FileCategory::Document => 4,
            FileCategory::Code => 5,
            FileCategory::Executable => 6,
            FileCategory::System => 7,
            FileCategory::Other => 8,
        };
        c32(self.category_colors[idx])
    }
}

pub fn c32(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

pub fn luminance(c: Color32) -> f32 {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Returns high-contrast readable text color (dark slate or crisp white) for any background.
pub fn contrast_text(bg: Color32) -> Color32 {
    if luminance(bg) > 0.46 {
        Color32::from_rgb(15, 23, 42)
    } else {
        Color32::from_rgb(248, 250, 252)
    }
}

fn shift_lightness(c: Color32, delta: i16) -> Color32 {
    let r = (c.r() as i16 + delta).clamp(0, 255) as u8;
    let g = (c.g() as i16 + delta).clamp(0, 255) as u8;
    let b = (c.b() as i16 + delta).clamp(0, 255) as u8;
    Color32::from_rgb(r, g, b)
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let inv = 1.0 - t;
    Color32::from_rgb(
        (a.r() as f32 * inv + b.r() as f32 * t) as u8,
        (a.g() as f32 * inv + b.g() as f32 * t) as u8,
        (a.b() as f32 * inv + b.b() as f32 * t) as u8,
    )
}

pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for font_opt in AppFont::ALL {
        let (Some(name), Some(path)) = (font_opt.family_name(), font_opt.font_path()) else {
            continue;
        };
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.to_string(), FontData::from_owned(bytes));
            let mut list = vec![name.to_string()];
            if let Some(existing) = fonts.families.get(&FontFamily::Proportional) {
                list.extend(existing.clone());
            }
            fonts
                .families
                .insert(FontFamily::Name(name.into()), list);
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context, cfg: &ThemeConfig) {
    let mut style = (*ctx.style()).clone();

    let family = cfg
        .font
        .family_name()
        .zip(cfg.font.font_path())
        .filter(|(_, p)| std::path::Path::new(p).exists())
        .map(|(n, _)| FontFamily::Name(n.into()))
        .unwrap_or(FontFamily::Proportional);

    let sz = cfg.font_size.clamp(10.0, 22.0);
    let mut text_styles: BTreeMap<TextStyle, FontId> = BTreeMap::new();
    text_styles.insert(TextStyle::Small, FontId::new((sz - 1.5).max(9.0), family.clone()));
    text_styles.insert(TextStyle::Body, FontId::new(sz, family.clone()));
    text_styles.insert(TextStyle::Button, FontId::new(sz, family.clone()));
    text_styles.insert(TextStyle::Heading, FontId::new(sz + 3.5, family.clone()));
    text_styles.insert(TextStyle::Monospace, FontId::new(sz, FontFamily::Monospace));
    style.text_styles = text_styles;

    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(10.0);

    let bg = cfg.bg();
    let panel = cfg.panel();
    let text = cfg.text();
    let accent = cfg.accent();
    let elevated = cfg.elevated();
    let hover = cfg.hover_bg();
    let border = cfg.border();
    let input_bg = cfg.input_bg();
    let is_dark = cfg.is_dark();

    let r_sm = Rounding::same(6.0);
    let r_md = Rounding::same(8.0);

    style.visuals.dark_mode = is_dark;
    style.visuals.override_text_color = Some(text);
    style.visuals.panel_fill = bg;
    style.visuals.window_fill = panel;
    style.visuals.extreme_bg_color = input_bg;
    style.visuals.faint_bg_color = elevated;
    style.visuals.window_rounding = r_md;
    style.visuals.window_stroke = Stroke::new(1.0_f32, border);
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, accent);

    style.visuals.widgets.noninteractive.bg_fill = panel;
    style.visuals.widgets.noninteractive.weak_bg_fill = panel;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, text);
    style.visuals.widgets.noninteractive.rounding = r_sm;

    style.visuals.widgets.inactive.bg_fill = elevated;
    style.visuals.widgets.inactive.weak_bg_fill = elevated;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, text);
    style.visuals.widgets.inactive.rounding = r_sm;

    style.visuals.widgets.hovered.bg_fill = hover;
    style.visuals.widgets.hovered.weak_bg_fill = hover;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, text);
    style.visuals.widgets.hovered.rounding = r_sm;

    style.visuals.widgets.active.bg_fill = accent;
    style.visuals.widgets.active.weak_bg_fill = accent;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, contrast_text(accent));
    style.visuals.widgets.active.rounding = r_sm;

    style.visuals.widgets.open.bg_fill = hover;
    style.visuals.widgets.open.weak_bg_fill = hover;
    style.visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, accent);
    style.visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, text);
    style.visuals.widgets.open.rounding = r_sm;

    ctx.set_style(style);
}
