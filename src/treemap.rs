use crate::models::GhostItem;
use crate::util::{basename, fmt_size};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke};

pub fn squarify(sizes: &[f64], mut x: f64, mut y: f64, mut w: f64, mut h: f64) -> Vec<(f64, f64, f64, f64)> {
    let total: f64 = sizes.iter().sum();
    if total <= 0.0 || w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let k = w * h / total;
    let areas: Vec<f64> = sizes.iter().map(|s| s * k).collect();
    let mut rects = Vec::with_capacity(areas.len());

    let worst = |row: &[f64], side: f64| -> f64 {
        let s: f64 = row.iter().sum();
        row.iter()
            .map(|r| ((side * side * r) / (s * s)).max((s * s) / (side * side * r)))
            .fold(0.0, f64::max)
    };

    let mut i = 0;
    while i < areas.len() {
        let side = w.min(h);
        let mut row = vec![areas[i]];
        let mut j = i + 1;
        while j < areas.len() {
            let mut cand = row.clone();
            cand.push(areas[j]);
            if worst(&cand, side) <= worst(&row, side) {
                row = cand;
                j += 1;
            } else {
                break;
            }
        }
        let s: f64 = row.iter().sum();
        if w >= h {
            let cw = s / h;
            let mut cy = y;
            for a in &row {
                rects.push((x, cy, cw, a / cw));
                cy += a / cw;
            }
            x += cw;
            w -= cw;
        } else {
            let rh = s / w;
            let mut cx = x;
            for a in &row {
                rects.push((cx, y, a / rh, rh));
                cx += a / rh;
            }
            y += rh;
            h -= rh;
        }
        i = j;
    }
    rects
}

fn hue_of(s: &str) -> f32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    (h % 360) as f32 / 360.0
}

pub fn show(ui: &mut egui::Ui, items: &[GhostItem]) {
    let mut v: Vec<&GhostItem> = items.iter().filter(|i| i.size > 0).collect();
    v.sort_by(|a, b| b.size.cmp(&a.size));
    v.truncate(120);
    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, crate::theme::bg());
    let sizes: Vec<f64> = v.iter().map(|i| i.size as f64).collect();
    let rects = squarify(&sizes, rect.min.x as f64, rect.min.y as f64, rect.width() as f64, rect.height() as f64);
    let hover = resp.hover_pos();
    let mut tip: Option<String> = None;
    for (it, &(x, y, w, h)) in v.iter().zip(rects.iter()) {
        let cell = Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32));
        let val = if it.checked { 0.59 } else { 0.35 };
        let col: Color32 = egui::ecolor::Hsva::new(hue_of(&it.root), 0.55, val, 1.0).into();
        painter.rect_filled(cell, 0.0, col);
        painter.rect_stroke(cell, 0.0, Stroke::new(2.0_f32, crate::theme::bg()));
        if w > 70.0 && h > 34.0 {
            let clip = painter.with_clip_rect(cell.shrink(3.0));
            clip.text(
                cell.min + egui::vec2(5.0, 4.0),
                Align2::LEFT_TOP,
                format!("{}\n{}", basename(&it.path), fmt_size(it.size)),
                FontId::proportional(12.0),
                Color32::WHITE,
            );
        }
        if hover.is_some_and(|p| cell.contains(p)) {
            tip = Some(format!("{}\n{}", it.path, fmt_size(it.size)));
        }
    }
    if let Some(t) = tip {
        resp.on_hover_text(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_tile_the_area() {
        let sizes = [60.0, 25.0, 10.0, 5.0];
        let r = squarify(&sizes, 0.0, 0.0, 200.0, 100.0);
        assert_eq!(r.len(), 4);
        let area: f64 = r.iter().map(|(_, _, w, h)| w * h).sum();
        assert!((area - 20000.0).abs() < 1e-6);
        for ((_, _, w, h), s) in r.iter().zip(sizes) {
            assert!((w * h - s / 100.0 * 20000.0).abs() < 1e-6);
        }
        for (x, y, w, h) in &r {
            assert!(*x >= -1e-9 && *y >= -1e-9 && x + w <= 200.0 + 1e-9 && y + h <= 100.0 + 1e-9);
        }
    }

    #[test]
    fn degenerate_inputs() {
        assert!(squarify(&[], 0.0, 0.0, 10.0, 10.0).is_empty());
        assert!(squarify(&[1.0], 0.0, 0.0, 0.0, 10.0).is_empty());
    }
}
