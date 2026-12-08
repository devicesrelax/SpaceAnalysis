use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Folder,
    File,
    Drive,
    Play,
    Stop,
    Search,
    Treemap,
    Chart,
    Duplicate,
    Cleanup,
    Snapshot,
    Explorer,
    Copy,
    Trash,
    Export,
    Up,
    ChevronRight,
    ChevronDown,
    Settings,
}

pub fn draw_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    let stroke = Stroke::new(1.4_f32, color);

    match icon {
        Icon::Folder => {
            let x0 = rect.min.x + w * 0.10;
            let x1 = rect.max.x - w * 0.10;
            let y0 = rect.min.y + h * 0.22;
            let y1 = rect.max.y - h * 0.16;
            let tab_x = x0 + w * 0.34;
            let tab_y = y0 + h * 0.14;
            let body = Rect::from_min_max(Pos2::new(x0, tab_y), Pos2::new(x1, y1));
            painter.rect_filled(body, 2.0_f32, color);
            let tab = Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(tab_x, tab_y + 2.0));
            painter.rect_filled(tab, 1.5_f32, color);
        }
        Icon::File => {
            let x0 = rect.min.x + w * 0.22;
            let x1 = rect.max.x - w * 0.22;
            let y0 = rect.min.y + h * 0.12;
            let y1 = rect.max.y - h * 0.12;
            let r = Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
            painter.rect_stroke(r, 1.5_f32, stroke);
            painter.line_segment(
                [
                    Pos2::new(x0 + w * 0.12, y0 + h * 0.30),
                    Pos2::new(x1 - w * 0.12, y0 + h * 0.30),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(x0 + w * 0.12, y0 + h * 0.50),
                    Pos2::new(x1 - w * 0.18, y0 + h * 0.50),
                ],
                stroke,
            );
        }
        Icon::Drive => {
            let r = Rect::from_min_max(
                Pos2::new(rect.min.x + w * 0.12, rect.min.y + h * 0.26),
                Pos2::new(rect.max.x - w * 0.12, rect.max.y - h * 0.22),
            );
            painter.rect_stroke(r, 2.5_f32, stroke);
            painter.line_segment(
                [
                    Pos2::new(r.min.x, c.y + h * 0.08),
                    Pos2::new(r.max.x, c.y + h * 0.08),
                ],
                stroke,
            );
            painter.circle_filled(
                Pos2::new(r.max.x - w * 0.16, r.max.y - h * 0.11),
                1.4_f32,
                color,
            );
        }
        Icon::Play => {
            let pts = vec![
                Pos2::new(rect.min.x + w * 0.28, rect.min.y + h * 0.18),
                Pos2::new(rect.max.x - w * 0.20, c.y),
                Pos2::new(rect.min.x + w * 0.28, rect.max.y - h * 0.18),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Stop => {
            let r = rect.shrink(w * 0.26);
            painter.rect_filled(r, 2.0_f32, color);
        }
        Icon::Search => {
            let center = Pos2::new(c.x - w * 0.08, c.y - h * 0.08);
            painter.circle_stroke(center, w * 0.24, stroke);
            painter.line_segment(
                [
                    Pos2::new(center.x + w * 0.17, center.y + h * 0.17),
                    Pos2::new(rect.max.x - w * 0.14, rect.max.y - h * 0.14),
                ],
                Stroke::new(1.8_f32, color),
            );
        }
        Icon::Treemap => {
            let r = rect.shrink(w * 0.14);
            painter.rect_stroke(r, 2.0_f32, stroke);
            painter.line_segment(
                [Pos2::new(c.x, r.min.y), Pos2::new(c.x, r.max.y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y), Pos2::new(r.max.x, c.y)],
                stroke,
            );
        }
        Icon::Chart => {
            let y_base = rect.max.y - h * 0.16;
            let bw = w * 0.16;
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rect.min.x + w * 0.14, rect.min.y + h * 0.48),
                    Pos2::new(rect.min.x + w * 0.14 + bw, y_base),
                ),
                1.0_f32,
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(c.x - bw * 0.5, rect.min.y + h * 0.20),
                    Pos2::new(c.x + bw * 0.5, y_base),
                ),
                1.0_f32,
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rect.max.x - w * 0.14 - bw, rect.min.y + h * 0.34),
                    Pos2::new(rect.max.x - w * 0.14, y_base),
                ),
                1.0_f32,
                color,
            );
        }
        Icon::Duplicate => {
            let r1 = Rect::from_min_max(
                Pos2::new(rect.min.x + w * 0.16, rect.min.y + h * 0.16),
                Pos2::new(rect.max.x - w * 0.30, rect.max.y - h * 0.30),
            );
            let r2 = Rect::from_min_max(
                Pos2::new(rect.min.x + w * 0.32, rect.min.y + h * 0.32),
                Pos2::new(rect.max.x - w * 0.14, rect.max.y - h * 0.14),
            );
            painter.rect_stroke(r1, 1.5_f32, stroke);
            painter.rect_stroke(r2, 1.5_f32, stroke);
        }
        Icon::Cleanup => {
            // Sparkle star
            painter.line_segment(
                [Pos2::new(c.x, rect.min.y + h * 0.12), Pos2::new(c.x, rect.max.y - h * 0.12)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(rect.min.x + w * 0.12, c.y), Pos2::new(rect.max.x - w * 0.12, c.y)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(rect.min.x + w * 0.24, rect.min.y + h * 0.24),
                    Pos2::new(rect.max.x - w * 0.24, rect.max.y - h * 0.24),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(rect.max.x - w * 0.24, rect.min.y + h * 0.24),
                    Pos2::new(rect.min.x + w * 0.24, rect.max.y - h * 0.24),
                ],
                stroke,
            );
        }
        Icon::Snapshot => {
            // Stacked layers
            let top = [
                Pos2::new(c.x, rect.min.y + h * 0.16),
                Pos2::new(rect.max.x - w * 0.14, rect.min.y + h * 0.38),
                Pos2::new(c.x, rect.min.y + h * 0.60),
                Pos2::new(rect.min.x + w * 0.14, rect.min.y + h * 0.38),
            ];
            for i in 0..4 {
                painter.line_segment([top[i], top[(i + 1) % 4]], stroke);
            }
            painter.line_segment(
                [
                    Pos2::new(rect.min.x + w * 0.16, rect.min.y + h * 0.60),
                    Pos2::new(c.x, rect.max.y - h * 0.18),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, rect.max.y - h * 0.18),
                    Pos2::new(rect.max.x - w * 0.16, rect.min.y + h * 0.60),
                ],
                stroke,
            );
        }
        Icon::Explorer => {
            let r = Rect::from_min_max(
                Pos2::new(rect.min.x + w * 0.16, rect.min.y + h * 0.24),
                Pos2::new(rect.max.x - w * 0.16, rect.max.y - h * 0.18),
            );
            painter.rect_stroke(r, 1.5_f32, stroke);
            painter.line_segment(
                [Pos2::new(r.min.x, r.min.y + h * 0.16), Pos2::new(r.max.x, r.min.y + h * 0.16)],
                stroke,
            );
        }
        Icon::Copy => {
            let r1 = Rect::from_min_max(
                Pos2::new(rect.min.x + w * 0.20, rect.min.y + h * 0.14),
                Pos2::new(rect.max.x - w * 0.26, rect.max.y - h * 0.26),
            );
            let r2 = Rect::from_min_max(
                Pos2::new(rect.min.x + w * 0.30, rect.min.y + h * 0.28),
                Pos2::new(rect.max.x - w * 0.16, rect.max.y - h * 0.14),
            );
            painter.rect_stroke(r1, 1.2_f32, stroke);
            painter.rect_stroke(r2, 1.2_f32, stroke);
        }
        Icon::Trash => {
            let top_y = rect.min.y + h * 0.26;
            painter.line_segment(
                [Pos2::new(rect.min.x + w * 0.18, top_y), Pos2::new(rect.max.x - w * 0.18, top_y)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.12, rect.min.y + h * 0.16),
                    Pos2::new(c.x + w * 0.12, rect.min.y + h * 0.16),
                ],
                stroke,
            );
            let body = Rect::from_min_max(
                Pos2::new(rect.min.x + w * 0.24, top_y),
                Pos2::new(rect.max.x - w * 0.24, rect.max.y - h * 0.14),
            );
            painter.rect_stroke(body, 1.5_f32, stroke);
        }
        Icon::Export => {
            painter.line_segment(
                [Pos2::new(c.x, rect.min.y + h * 0.16), Pos2::new(c.x, rect.max.y - h * 0.34)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.18, rect.min.y + h * 0.34),
                    Pos2::new(c.x, rect.min.y + h * 0.16),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + w * 0.18, rect.min.y + h * 0.34),
                    Pos2::new(c.x, rect.min.y + h * 0.16),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(rect.min.x + w * 0.18, rect.max.y - h * 0.18),
                    Pos2::new(rect.max.x - w * 0.18, rect.max.y - h * 0.18),
                ],
                stroke,
            );
        }
        Icon::Up => {
            painter.line_segment(
                [Pos2::new(c.x, rect.min.y + h * 0.20), Pos2::new(c.x, rect.max.y - h * 0.20)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.22, rect.min.y + h * 0.42),
                    Pos2::new(c.x, rect.min.y + h * 0.20),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + w * 0.22, rect.min.y + h * 0.42),
                    Pos2::new(c.x, rect.min.y + h * 0.20),
                ],
                stroke,
            );
        }
        Icon::ChevronRight => {
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.14, c.y - h * 0.24),
                    Pos2::new(c.x + w * 0.14, c.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + w * 0.14, c.y),
                    Pos2::new(c.x - w * 0.14, c.y + h * 0.24),
                ],
                stroke,
            );
        }
        Icon::ChevronDown => {
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.24, c.y - h * 0.14),
                    Pos2::new(c.x, c.y + h * 0.14),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y + h * 0.14),
                    Pos2::new(c.x + w * 0.24, c.y - h * 0.14),
                ],
                stroke,
            );
        }
        Icon::Settings => {
            painter.circle_stroke(c, w * 0.22, stroke);
            for i in 0..6 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_3;
                let p1 = Pos2::new(c.x + ang.cos() * w * 0.25, c.y + ang.sin() * h * 0.25);
                let p2 = Pos2::new(c.x + ang.cos() * w * 0.40, c.y + ang.sin() * h * 0.40);
                painter.line_segment([p1, p2], Stroke::new(2.0_f32, color));
            }
        }
    }
}

pub fn icon_widget(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        draw_icon(ui.painter(), rect, icon, color);
    }
    resp
}

pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, color: Color32, tooltip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 6.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if resp.hovered() {
            Color32::from_rgb(44, 50, 64)
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, 4.0_f32, bg);
        }
        draw_icon(ui.painter(), rect.shrink(3.0), icon, color);
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let clicked = resp.clicked();
    if !tooltip.is_empty() {
        resp.on_hover_text(tooltip);
    }
    clicked
}
