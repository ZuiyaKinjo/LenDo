//! Snapping while moving or resizing: edges and centers line up with what is around,
//! and a thin guide shows what they lined up with. Works in any units (board or slide).

use eframe::egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2, pos2, vec2};

/// The guide color: a clear pink that reads on light and dark boards alike.
pub const GUIDE: Color32 = Color32::from_rgb(0xf2, 0x3d, 0x82);

/// A line the guides can follow: its position and the span of the box it belongs to on the other axis.
#[derive(Clone, Copy)]
struct Line {
    at: f32,
    lo: f32,
    hi: f32,
}

fn lines(r: Rect, vertical: bool) -> [Line; 3] {
    if vertical {
        [r.left(), r.center().x, r.right()].map(|at| Line { at, lo: r.top(), hi: r.bottom() })
    } else {
        [r.top(), r.center().y, r.bottom()].map(|at| Line { at, lo: r.left(), hi: r.right() })
    }
}

/// The smallest shift (within `tol`) that puts one of `mine` on one of `theirs`.
fn best(mine: &[f32], theirs: &[Line], tol: f32) -> Option<f32> {
    let mut out: Option<f32> = None;
    for m in mine {
        for t in theirs {
            let d = t.at - m;
            if d.abs() <= tol && out.is_none_or(|o| d.abs() < o.abs()) {
                out = Some(d);
            }
        }
    }
    out
}

/// Guides for every line of `r` that now sits on a line of the others.
fn guides(r: Rect, theirs: &[Line], vertical: bool, only: &[f32]) -> Vec<[Pos2; 2]> {
    let mut out = vec![];
    for m in lines(r, vertical) {
        if !only.iter().any(|o| (o - m.at).abs() < 0.01) {
            continue;
        }
        let hits: Vec<&Line> = theirs.iter().filter(|t| (t.at - m.at).abs() < 0.01).collect();
        if hits.is_empty() {
            continue;
        }
        let lo = hits.iter().map(|t| t.lo).fold(m.lo, f32::min);
        let hi = hits.iter().map(|t| t.hi).fold(m.hi, f32::max);
        out.push(if vertical { [pos2(m.at, lo), pos2(m.at, hi)] } else { [pos2(lo, m.at), pos2(hi, m.at)] });
    }
    out
}

pub struct Snapped {
    /// add this to the box
    pub shift: Vec2,
    /// lines to draw, in the same units as the boxes
    pub guides: Vec<[Pos2; 2]>,
}

/// Snap a box being moved to the boxes around it. `tol` is in the boxes' units.
pub fn moving(r: Rect, others: &[Rect], tol: f32) -> Snapped {
    let xs: Vec<Line> = others.iter().flat_map(|o| lines(*o, true)).collect();
    let ys: Vec<Line> = others.iter().flat_map(|o| lines(*o, false)).collect();
    let dx = best(&lines(r, true).map(|l| l.at), &xs, tol).unwrap_or(0.0);
    let dy = best(&lines(r, false).map(|l| l.at), &ys, tol).unwrap_or(0.0);
    let r2 = r.translate(vec2(dx, dy));
    let mut g = guides(r2, &xs, true, &lines(r2, true).map(|l| l.at));
    g.extend(guides(r2, &ys, false, &lines(r2, false).map(|l| l.at)));
    Snapped { shift: vec2(dx, dy), guides: g }
}

/// Snap the moving edges of a box being resized from one corner.
/// `right`/`bottom` say which edges move (false means the left or top edge moves instead).
/// With `keep` set the box keeps its proportions, so only the axis that snaps closest is used.
pub fn resizing(r: Rect, others: &[Rect], tol: f32, right: bool, bottom: bool, keep: bool) -> (Rect, Vec<[Pos2; 2]>) {
    let xs: Vec<Line> = others.iter().flat_map(|o| lines(*o, true)).collect();
    let ys: Vec<Line> = others.iter().flat_map(|o| lines(*o, false)).collect();
    let ex = if right { r.right() } else { r.left() };
    let ey = if bottom { r.bottom() } else { r.top() };
    let mut dx = best(&[ex], &xs, tol);
    let mut dy = best(&[ey], &ys, tol);
    let mut out = r;
    if keep && r.height() > 0.0 {
        let a = r.width() / r.height();
        match (dx, dy) {
            (Some(x), Some(y)) if x.abs() <= y.abs() => dy = None,
            (Some(_), Some(_)) => dx = None,
            _ => {}
        }
        if let Some(x) = dx {
            let w = (r.width() + if right { x } else { -x }).max(1.0);
            let h = w / a;
            out = with_size(r, w, h, right, bottom);
        } else if let Some(y) = dy {
            let h = (r.height() + if bottom { y } else { -y }).max(1.0);
            let w = h * a;
            out = with_size(r, w, h, right, bottom);
        }
    } else {
        if let Some(x) = dx {
            if right {
                out.max.x += x;
            } else {
                out.min.x += x;
            }
        }
        if let Some(y) = dy {
            if bottom {
                out.max.y += y;
            } else {
                out.min.y += y;
            }
        }
    }
    let vx = [if right { out.right() } else { out.left() }];
    let vy = [if bottom { out.bottom() } else { out.top() }];
    let mut g = guides(out, &xs, true, &vx);
    g.extend(guides(out, &ys, false, &vy));
    (out, g)
}

/// A box of this size, anchored at the corner opposite the one being dragged.
fn with_size(r: Rect, w: f32, h: f32, right: bool, bottom: bool) -> Rect {
    let x0 = if right { r.left() } else { r.right() - w };
    let y0 = if bottom { r.top() } else { r.bottom() - h };
    Rect::from_min_size(pos2(x0, y0), vec2(w, h))
}

/// Draw guides given in some units, with `to_screen` turning them into screen points.
pub fn draw(pa: &Painter, guides: &[[Pos2; 2]], to_screen: impl Fn(Pos2) -> Pos2) {
    for [a, b] in guides {
        pa.line_segment([to_screen(*a), to_screen(*b)], Stroke::new(1.0, GUIDE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_up_edges_and_centers() {
        let other = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        // left edge 3 units off the other's right edge
        let s = moving(Rect::from_min_size(pos2(103.0, 40.0), vec2(50.0, 50.0)), &[other], 6.0);
        assert_eq!(s.shift.x, -3.0);
        assert!(!s.guides.is_empty());
        // too far: no snap
        let s = moving(Rect::from_min_size(pos2(120.0, 300.0), vec2(30.0, 30.0)), &[other], 6.0);
        assert_eq!(s.shift, Vec2::ZERO);
        // resizing the right edge onto the other's right edge
        let (r, g) = resizing(Rect::from_min_size(pos2(10.0, 200.0), vec2(88.0, 40.0)), &[other], 6.0, true, true, false);
        assert_eq!(r.right(), 100.0);
        assert_eq!(g.len(), 1);
        // keeping proportions
        let (r, _) = resizing(Rect::from_min_size(pos2(10.0, 200.0), vec2(88.0, 44.0)), &[other], 6.0, true, true, true);
        assert_eq!(r.right(), 100.0);
        assert!((r.width() / r.height() - 2.0).abs() < 0.001);
    }
}
