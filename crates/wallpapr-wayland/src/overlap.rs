//! How much of a screen windows hide, from COSMIC's overlap reports.

use std::collections::BTreeMap;

/// A rectangle in a surface's own coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The fraction of a `screen`-sized area the union of `rects` covers,
/// after clipping them to it.
pub fn covered_fraction(screen: (u32, u32), rects: &[Rect]) -> f32 {
    let (sw, sh) = (screen.0 as i64, screen.1 as i64);
    if sw == 0 || sh == 0 {
        return 0.0;
    }
    let clipped: Vec<(i64, i64, i64, i64)> = rects
        .iter()
        .map(|r| {
            let x0 = (r.x as i64).clamp(0, sw);
            let y0 = (r.y as i64).clamp(0, sh);
            let x1 = (r.x as i64 + r.w.max(0) as i64).clamp(0, sw);
            let y1 = (r.y as i64 + r.h.max(0) as i64).clamp(0, sh);
            (x0, y0, x1, y1)
        })
        .filter(|(x0, y0, x1, y1)| x1 > x0 && y1 > y0)
        .collect();
    let mut xs: Vec<i64> = clipped.iter().flat_map(|c| [c.0, c.2]).collect();
    let mut ys: Vec<i64> = clipped.iter().flat_map(|c| [c.1, c.3]).collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    let mut area = 0i64;
    for wx in xs.windows(2) {
        for wy in ys.windows(2) {
            let (cx, cy) = (wx[0], wy[0]);
            if clipped
                .iter()
                .any(|c| c.0 <= cx && cx < c.2 && c.1 <= cy && cy < c.3)
            {
                area += (wx[1] - wx[0]) * (wy[1] - wy[0]);
            }
        }
    }
    (area as f64 / (sw * sh) as f64) as f32
}

/// What overlaps one screen's background surface.
#[derive(Debug, Clone, Default)]
pub struct OverlapTracker {
    toplevels: BTreeMap<u32, Rect>,
    layers: BTreeMap<String, Rect>,
}

impl OverlapTracker {
    /// A window overlaps; a repeat replaces its area.
    pub fn toplevel_enter(&mut self, id: u32, r: Rect) {
        self.toplevels.insert(id, r);
    }

    pub fn toplevel_leave(&mut self, id: u32) {
        self.toplevels.remove(&id);
    }

    pub fn toplevel_closed(&mut self, id: u32) {
        self.toplevels.remove(&id);
    }

    /// A layer surface overlaps. Only the top (2) and overlay (3) layers
    /// count: panels and docks, never other backgrounds.
    pub fn layer_enter(&mut self, ident: &str, layer: u32, r: Rect) {
        if layer >= 2 {
            self.layers.insert(ident.to_string(), r);
        } else {
            self.layers.remove(ident);
        }
    }

    pub fn layer_leave(&mut self, ident: &str) {
        self.layers.remove(ident);
    }

    /// Whether a window currently overlaps the surface.
    pub fn has_toplevel(&self, id: u32) -> bool {
        self.toplevels.contains_key(&id)
    }

    pub fn rects(&self) -> Vec<Rect> {
        self.rects_except(&|_| false)
    }

    /// Every overlapping area but those of the windows `skip` names.
    pub fn rects_except(&self, skip: &dyn Fn(u32) -> bool) -> Vec<Rect> {
        self.toplevels
            .iter()
            .filter(|(id, _)| !skip(**id))
            .map(|(_, r)| r)
            .chain(self.layers.values())
            .copied()
            .collect()
    }

    pub fn clear(&mut self) {
        self.toplevels.clear();
        self.layers.clear();
    }
}
