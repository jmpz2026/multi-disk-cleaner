//! Squarified layout (Bruls, Huizing and van Wijk).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn area(&self) -> f64 {
        self.w * self.h
    }
}

/// One rectangle per size, in the same order. Sizes must be sorted from large to small and be above 0.
pub fn squarify(sizes: &[f64], mut r: Rect) -> Vec<Rect> {
    let total: f64 = sizes.iter().sum();
    let mut out = Vec::with_capacity(sizes.len());
    if total <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
        return out;
    }
    let scale = r.area() / total;
    let mut i = 0;
    while i < sizes.len() {
        let side = r.w.min(r.h);
        let (mut sum, mut end, mut worst) = (0.0, i, f64::INFINITY);
        let largest = sizes[i] * scale;
        while end < sizes.len() {
            let a = sizes[end] * scale;
            let s = sum + a;
            // Only the largest and the smallest of a row can be the worst shaped.
            let ratio = (side * side * largest / (s * s)).max(s * s / (side * side * a));
            if ratio > worst {
                break;
            }
            (sum, worst) = (s, ratio);
            end += 1;
        }
        let thick = if side > 0.0 { sum / side } else { 0.0 };
        let mut at = 0.0;
        for s in &sizes[i..end] {
            let len = if thick > 0.0 { s * scale / thick } else { 0.0 };
            out.push(if r.w >= r.h {
                Rect { x: r.x, y: r.y + at, w: thick, h: len }
            } else {
                Rect { x: r.x + at, y: r.y, w: len, h: thick }
            });
            at += len;
        }
        if r.w >= r.h {
            r.x += thick;
            r.w = (r.w - thick).max(0.0);
        } else {
            r.y += thick;
            r.h = (r.h - thick).max(0.0);
        }
        i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rect = Rect { x: 10.0, y: 20.0, w: 600.0, h: 400.0 };

    #[test]
    fn areas_match_sizes_and_nothing_overlaps_or_leaves() {
        let sizes: Vec<f64> = (1..=60).rev().map(|n| (n * n) as f64).collect();
        let total: f64 = sizes.iter().sum();
        let out = squarify(&sizes, R);
        assert_eq!(out.len(), sizes.len());
        for (a, s) in out.iter().zip(&sizes) {
            assert!((a.area() - s / total * R.area()).abs() < 1e-6);
            assert!(a.x >= R.x - 1e-6 && a.y >= R.y - 1e-6);
            assert!(a.x + a.w <= R.x + R.w + 1e-6 && a.y + a.h <= R.y + R.h + 1e-6);
        }
        for (i, a) in out.iter().enumerate() {
            for b in &out[i + 1..] {
                let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                assert!(w < 1e-6 || h < 1e-6);
            }
        }
    }

    #[test]
    fn known_example_from_the_paper() {
        let out = squarify(&[6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0], Rect { x: 0.0, y: 0.0, w: 6.0, h: 4.0 });
        assert_eq!(out[0], Rect { x: 0.0, y: 0.0, w: 3.0, h: 2.0 });
        assert_eq!(out[1], Rect { x: 0.0, y: 2.0, w: 3.0, h: 2.0 });
    }

    #[test]
    fn empty_and_flat_inputs_give_nothing() {
        assert!(squarify(&[], R).is_empty());
        assert!(squarify(&[1.0], Rect { w: 0.0, ..R }).is_empty());
    }
}
