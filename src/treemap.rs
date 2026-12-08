use crate::model::{format_bytes, FilterQuery, ScanTree};
use crate::theme::{contrast_text, ThemeConfig};
use egui::{Color32, Pos2, Rect, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    ByCategory,
    ByDepth,
}

#[derive(Debug, Clone)]
pub struct TreemapBlock {
    pub node_id: usize,
    pub rect: Rect,
    pub depth: usize,
    pub is_dir: bool,
    pub color: Color32,
}

pub fn build_treemap_blocks(
    tree: &ScanTree,
    root_id: usize,
    bounds: Rect,
    max_depth: usize,
    color_mode: ColorMode,
    filter: &FilterQuery,
    theme: &ThemeConfig,
) -> Vec<TreemapBlock> {
    let mut blocks = Vec::with_capacity(2048);
    if bounds.width() < 4.0 || bounds.height() < 4.0 {
        return blocks;
    }
    layout_children_recursive(
        tree,
        root_id,
        bounds,
        0,
        max_depth,
        color_mode,
        filter,
        theme,
        &mut blocks,
    );
    blocks
}

#[allow(clippy::too_many_arguments)]
fn layout_children_recursive(
    tree: &ScanTree,
    dir_id: usize,
    bounds: Rect,
    depth: usize,
    max_depth: usize,
    color_mode: ColorMode,
    filter: &FilterQuery,
    theme: &ThemeConfig,
    out: &mut Vec<TreemapBlock>,
) {
    let Some(dir_node) = tree.node(dir_id) else {
        return;
    };
    if dir_node.children.is_empty() || bounds.width() < 6.0 || bounds.height() < 6.0 || out.len() >= 3500 {
        return;
    }

    let items: Vec<(usize, u64)> = dir_node
        .children
        .iter()
        .copied()
        .filter_map(|cid| {
            let child = tree.node(cid)?;
            if child.size == 0 {
                return None;
            }
            if !filter.is_empty() && !child.is_dir && !filter.matches(child) {
                return None;
            }
            Some((cid, child.size))
        })
        .collect();

    if items.is_empty() {
        return;
    }

    let total_size: u64 = items.iter().map(|(_, s)| *s).sum();
    if total_size == 0 {
        return;
    }

    let rects = squarify(&items, bounds, total_size);

    for (cid, rect) in rects {
        if out.len() >= 3500 {
            break;
        }
        if rect.width() < 4.0 || rect.height() < 4.0 {
            continue;
        }
        let Some(child) = tree.node(cid) else {
            continue;
        };

        let color = match color_mode {
            ColorMode::ByCategory => {
                if child.is_dir {
                    dir_color(depth, theme.is_dark())
                } else {
                    theme.category_color(child.category)
                }
            }
            ColorMode::ByDepth => depth_color(depth, child.is_dir),
        };

        out.push(TreemapBlock {
            node_id: cid,
            rect,
            depth,
            is_dir: child.is_dir,
            color,
        });

        if child.is_dir && depth < max_depth && rect.width() > 16.0 && rect.height() > 22.0 {
            let header_h = if rect.height() > 36.0 { 17.0 } else { 4.0 };
            let inner = Rect::from_min_max(
                Pos2::new(rect.min.x + 2.0, rect.min.y + header_h),
                Pos2::new(rect.max.x - 2.0, rect.max.y - 2.0),
            );
            if inner.width() > 6.0 && inner.height() > 6.0 {
                layout_children_recursive(
                    tree,
                    cid,
                    inner,
                    depth + 1,
                    max_depth,
                    color_mode,
                    filter,
                    theme,
                    out,
                );
            }
        }
    }
}

fn dir_color(depth: usize, is_dark: bool) -> Color32 {
    if is_dark {
        let base = 30 + (depth.min(6) as u8) * 10;
        Color32::from_rgb(base, base + 6, base + 16)
    } else {
        let base = 226 - (depth.min(6) as u8) * 14;
        Color32::from_rgb(base - 8, base - 2, base + 8)
    }
}

fn depth_color(depth: usize, is_dir: bool) -> Color32 {
    let palette = [
        Color32::from_rgb(59, 130, 246),
        Color32::from_rgb(16, 185, 129),
        Color32::from_rgb(245, 158, 11),
        Color32::from_rgb(239, 68, 68),
        Color32::from_rgb(139, 92, 246),
        Color32::from_rgb(20, 184, 166),
    ];
    let c = palette[depth % palette.len()];
    if is_dir {
        Color32::from_rgb(
            (c.r() as u16 * 3 / 5) as u8,
            (c.g() as u16 * 3 / 5) as u8,
            (c.b() as u16 * 3 / 5) as u8,
        )
    } else {
        c
    }
}

fn squarify(items: &[(usize, u64)], bounds: Rect, total_size: u64) -> Vec<(usize, Rect)> {
    let mut result = Vec::with_capacity(items.len());
    let total_area = (bounds.width() * bounds.height()) as f64;
    if total_area <= 0.0 || total_size == 0 {
        return result;
    }

    let areas: Vec<(usize, f64)> = items
        .iter()
        .map(|&(id, sz)| (id, (sz as f64 / total_size as f64) * total_area))
        .collect();

    let mut remaining_rect = bounds;
    let mut row: Vec<(usize, f64)> = Vec::new();
    let mut idx = 0;

    while idx < areas.len() {
        let item = areas[idx];
        let short_side = remaining_rect.width().min(remaining_rect.height()) as f64;
        if short_side <= 0.5 {
            break;
        }

        if row.is_empty() {
            row.push(item);
            idx += 1;
        } else {
            let cur_worst = worst_aspect(&row, short_side);
            let mut next_row = row.clone();
            next_row.push(item);
            let next_worst = worst_aspect(&next_row, short_side);

            if next_worst <= cur_worst {
                row.push(item);
                idx += 1;
            } else {
                remaining_rect = layout_row(&row, remaining_rect, &mut result);
                row.clear();
            }
        }
    }

    if !row.is_empty() {
        layout_row(&row, remaining_rect, &mut result);
    }

    result
}

fn worst_aspect(row: &[(usize, f64)], short_side: f64) -> f64 {
    let sum: f64 = row.iter().map(|(_, a)| *a).sum();
    if sum <= 0.0 || short_side <= 0.0 {
        return f64::INFINITY;
    }
    let s2 = sum * sum;
    let w2 = short_side * short_side;
    let mut max_ratio = 0.0_f64;
    for &(_, a) in row {
        if a <= 0.0 {
            continue;
        }
        let r1 = (w2 * a) / s2;
        let r2 = s2 / (w2 * a);
        max_ratio = max_ratio.max(r1.max(r2));
    }
    max_ratio
}

fn layout_row(row: &[(usize, f64)], rect: Rect, out: &mut Vec<(usize, Rect)>) -> Rect {
    let row_area: f64 = row.iter().map(|(_, a)| *a).sum();
    if row_area <= 0.0 {
        return rect;
    }

    let horizontal = rect.width() >= rect.height();
    if horizontal {
        let thickness = ((row_area / rect.height() as f64) as f32).min(rect.width());
        let mut y = rect.min.y;
        for &(id, area) in row {
            let h = if thickness > 0.0 {
                ((area / thickness as f64) as f32).min(rect.max.y - y)
            } else {
                0.0
            };
            out.push((
                id,
                Rect::from_min_size(Pos2::new(rect.min.x, y), Vec2::new(thickness, h)),
            ));
            y += h;
        }
        Rect::from_min_max(Pos2::new(rect.min.x + thickness, rect.min.y), rect.max)
    } else {
        let thickness = ((row_area / rect.width() as f64) as f32).min(rect.height());
        let mut x = rect.min.x;
        for &(id, area) in row {
            let w = if thickness > 0.0 {
                ((area / thickness as f64) as f32).min(rect.max.x - x)
            } else {
                0.0
            };
            out.push((
                id,
                Rect::from_min_size(Pos2::new(x, rect.min.y), Vec2::new(w, thickness)),
            ));
            x += w;
        }
        Rect::from_min_max(Pos2::new(rect.min.x, rect.min.y + thickness), rect.max)
    }
}

pub fn draw_treemap(
    painter: &egui::Painter,
    tree: &ScanTree,
    blocks: &[TreemapBlock],
    selected_id: Option<usize>,
    hovered_id: Option<usize>,
    theme: &ThemeConfig,
) {
    let font_id = egui::FontId::proportional((theme.font_size - 2.0).max(10.0));
    let base_border = theme.bg();
    let sel_stroke = if theme.is_dark() {
        Color32::WHITE
    } else {
        Color32::from_rgb(15, 23, 42)
    };
    let hov_stroke = Color32::from_rgb(250, 204, 21);

    for b in blocks {
        let is_selected = selected_id == Some(b.node_id);
        let is_hovered = hovered_id == Some(b.node_id);

        let stroke = if is_selected {
            Stroke::new(2.2_f32, sel_stroke)
        } else if is_hovered {
            Stroke::new(2.0_f32, hov_stroke)
        } else {
            Stroke::new(1.0_f32, base_border)
        };

        painter.rect(b.rect, 3.0_f32, b.color, stroke);

        if b.rect.width() > 48.0 && b.rect.height() > 16.0 {
            if let Some(node) = tree.node(b.node_id) {
                let label = if b.rect.width() > 115.0 && (!b.is_dir || b.rect.height() <= 28.0) {
                    format!("{} ({})", node.name, format_bytes(node.size))
                } else {
                    node.name.clone()
                };
                let text_pos = Pos2::new(b.rect.min.x + 5.0, b.rect.min.y + 2.0);
                let clipped = painter.with_clip_rect(b.rect.shrink(2.0));
                let fg = contrast_text(b.color);
                clipped.text(text_pos, egui::Align2::LEFT_TOP, label, font_id.clone(), fg);
            }
        }
    }
}

pub fn hit_test_treemap(blocks: &[TreemapBlock], pos: Pos2) -> Option<usize> {
    blocks
        .iter()
        .rev()
        .find(|b| b.rect.contains(pos))
        .map(|b| b.node_id)
}
