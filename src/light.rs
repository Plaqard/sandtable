//! Low-resolution fields the renderer shades with: light, glow and haze.

use crate::material::Material::*;
use crate::world::World;

/// Cells per side of one sample.
pub(crate) const BLOCK: usize = 4;

pub(crate) const WARM: usize = 0;
pub(crate) const COOL: usize = 1;
pub(crate) const BLOOM: usize = 2;
pub(crate) const OPEN: usize = 3;
pub(crate) const SMOKE: usize = 4;
pub(crate) const STEAM: usize = 5;
pub(crate) const FIELDS: usize = 6;

#[derive(Default)]
pub(crate) struct Fields {
    w: usize,
    h: usize,
    /// How much light survives crossing a block.
    pass: Vec<f32>,
    emit: Vec<f32>,
    sky: Vec<f32>,
    data: [Vec<f32>; FIELDS],
    scratch: Vec<f32>,
}

impl Fields {
    pub(crate) fn update(&mut self, world: &World) {
        let (ww, wh) = (world.width(), world.height());
        let (w, h) = (ww.div_ceil(BLOCK), wh.div_ceil(BLOCK));
        let fresh = (self.w, self.h) != (w, h);
        (self.w, self.h) = (w, h);
        for v in [&mut self.pass, &mut self.emit, &mut self.sky] {
            v.clear();
            v.resize(w * h, 0.0);
        }
        for (i, v) in self.data.iter_mut().enumerate() {
            // Light is kept from frame to frame so that it can change gradually.
            if fresh || i > COOL {
                v.clear();
                v.resize(w * h, 0.0);
            }
        }

        const SHARE: f32 = 1.0 / (BLOCK * BLOCK) as f32;
        for (y, row) in world.cells().chunks_exact(ww).enumerate() {
            let base = y / BLOCK * w;
            for (bx, cells) in row.chunks(BLOCK).enumerate() {
                let b = base + bx;
                let (mut open, mut dim, mut heat) = (0.0, 0.0, 0.0);
                for c in cells {
                    match c.mat {
                        Empty => open += 1.0,
                        Fire => {
                            open += 1.0;
                            heat += 4.0;
                        }
                        Smoke => {
                            open += 1.0;
                            self.data[SMOKE][b] += SHARE * (c.life as f32 / 60.0).min(1.0);
                        }
                        Steam => {
                            open += 1.0;
                            self.data[STEAM][b] += SHARE * (c.life as f32 / 90.0).min(1.0);
                        }
                        Water => dim += 0.8,
                        Oil => {
                            dim += 0.7;
                            heat += if c.life > 0 { 1.5 } else { 0.0 };
                        }
                        Lava => {
                            dim += 0.8;
                            heat += 1.0;
                        }
                        Plant | Wood => {
                            dim += 0.5;
                            heat += if c.life > 0 { 1.2 } else { 0.0 };
                        }
                        Sand | Stone => {}
                    }
                }
                self.data[OPEN][b] += open * SHARE;
                self.pass[b] += (open + dim) * SHARE;
                self.emit[b] += heat * SHARE;
            }
        }
        for (b, e) in self.emit.iter_mut().enumerate() {
            *e = e.min(1.0);
            self.data[BLOOM][b] = *e;
            // Daylight comes in wherever the top edge of the world is open.
            if b < w {
                self.sky[b] = self.data[OPEN][b];
            }
            self.pass[b] = 0.64 + 0.315 * self.pass[b].min(1.0);
        }

        for (field, source) in [(WARM, &self.emit), (COOL, &self.sky)] {
            self.scratch.clone_from(source);
            flood(&mut self.scratch, &self.pass, w, h);
            // Ease towards the new value: flames flicker, the room should not.
            let ease = if fresh { 1.0 } else { 0.12 };
            for (v, t) in self.data[field].iter_mut().zip(&self.scratch) {
                *v += (t - *v) * ease;
            }
        }
        for (field, passes) in [(BLOOM, 2), (OPEN, 2), (SMOKE, 1), (STEAM, 1)] {
            for _ in 0..passes {
                blur(&mut self.data[field], &mut self.scratch, w, h);
            }
        }
    }

    /// Interpolate every field along one row of cells.
    pub(crate) fn row(&self, y: usize, out: &mut [[f32; FIELDS]]) {
        let (y0, y1, ty) = between(y, self.h);
        let (a, b) = (y0 * self.w, y1 * self.w);
        let sample = |x: usize| -> [f32; FIELDS] {
            std::array::from_fn(|k| {
                let d = &self.data[k];
                d[a + x] + (d[b + x] - d[a + x]) * ty
            })
        };
        let mut left = (usize::MAX, usize::MAX);
        let (mut l, mut r) = ([0.0; FIELDS], [0.0; FIELDS]);
        for (x, o) in out.iter_mut().enumerate() {
            let (x0, x1, tx) = between(x, self.w);
            if left != (x0, x1) {
                (l, r) = (sample(x0), sample(x1));
                left = (x0, x1);
            }
            for k in 0..FIELDS {
                o[k] = l[k] + (r[k] - l[k]) * tx;
            }
        }
    }
}

/// The two samples around a cell and the weight of the second.
fn between(cell: usize, len: usize) -> (usize, usize, f32) {
    let f = ((cell as f32 + 0.5) / BLOCK as f32 - 0.5).max(0.0);
    let a = (f as usize).min(len - 1);
    (a, (a + 1).min(len - 1), f - a as f32)
}

/// Spread light outwards: each block takes the best of its neighbours, dimmed
/// by its own opacity. One sweep down and one up reach the whole map; a second
/// pair carries light around corners.
fn flood(v: &mut [f32], pass: &[f32], w: usize, h: usize) {
    for _ in 0..2 {
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let mut side = 0.0f32;
                let mut diagonal = 0.0f32;
                if x > 0 {
                    side = side.max(v[i - 1]);
                }
                if y > 0 {
                    side = side.max(v[i - w]);
                    if x > 0 {
                        diagonal = diagonal.max(v[i - w - 1]);
                    }
                    if x + 1 < w {
                        diagonal = diagonal.max(v[i - w + 1]);
                    }
                }
                let p = pass[i];
                v[i] = v[i].max(side * p).max(diagonal * p * (0.6 + 0.4 * p));
            }
            for x in (0..w.saturating_sub(1)).rev() {
                let i = y * w + x;
                v[i] = v[i].max(v[i + 1] * pass[i]);
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let i = y * w + x;
                let mut side = 0.0f32;
                let mut diagonal = 0.0f32;
                if x + 1 < w {
                    side = side.max(v[i + 1]);
                }
                if y + 1 < h {
                    side = side.max(v[i + w]);
                    if x + 1 < w {
                        diagonal = diagonal.max(v[i + w + 1]);
                    }
                    if x > 0 {
                        diagonal = diagonal.max(v[i + w - 1]);
                    }
                }
                let p = pass[i];
                v[i] = v[i].max(side * p).max(diagonal * p * (0.6 + 0.4 * p));
            }
            for x in 1..w {
                let i = y * w + x;
                v[i] = v[i].max(v[i - 1] * pass[i]);
            }
        }
    }
}

/// A five-wide tent filter along rows, then columns.
fn blur(v: &mut Vec<f32>, scratch: &mut Vec<f32>, w: usize, h: usize) {
    for (stride, len, lines, step) in [(1, w, h, w), (w, h, w, 1)] {
        scratch.clone_from(v);
        for line in 0..lines {
            for i in 0..len {
                let at = |j: usize| scratch[line * step + j.min(len - 1) * stride];
                v[line * step + i * stride] = (at(i.saturating_sub(2))
                    + 2.0 * at(i.saturating_sub(1))
                    + 3.0 * at(i)
                    + 2.0 * at(i + 1)
                    + at(i + 2))
                    / 9.0;
            }
        }
    }
}
