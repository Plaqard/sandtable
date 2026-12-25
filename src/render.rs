//! Colours. Nothing here feeds back into the simulation.

use crate::light::{Fields, BLOOM, COOL, FIELDS, OPEN, SMOKE, STEAM, WARM};
use crate::material::Material::{self, *};
use crate::rng::hash;
use crate::world::{Cell, World};

type Rgb = [f32; 3];

/// Side of the repeating noise texture; a power of two.
const TILE: usize = 128;
const MAX_EMBERS: usize = 140;
/// Length of the streak behind a falling cell.
const TRAIL: u8 = 7;

fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Piecewise-linear colour ramp over 0..1, evenly spaced stops.
fn ramp(stops: &[Rgb], t: f32) -> Rgb {
    let f = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let i = (f as usize).min(stops.len() - 2);
    blend(stops[i], stops[i + 1], f - i as f32)
}

fn table(f: impl Fn(f32) -> Rgb) -> Vec<Rgb> {
    (0..256).map(|i| f(i as f32 / 255.0)).collect()
}

#[inline]
fn look_up(table: &[Rgb], t: f32) -> Rgb {
    table[((t * 255.0) as usize).min(255)]
}

/// A spark drifting up from lava or flames, in cells. Purely decorative.
struct Ember {
    x: f32,
    y: f32,
    drift: f32,
    rise: f32,
    age: f32,
    span: f32,
}

/// What the renderer remembers of a column while working down it.
#[derive(Clone, Copy, Default)]
struct Column {
    /// Cells since the material changed.
    depth: u16,
    /// Cells of water passed since its surface.
    sunk: u16,
    /// What fell past just above, and how much of its streak is left.
    trail: Material,
    trail_left: u8,
}

/// Turns a world into one RGB colour per cell.
pub struct Renderer {
    fields: Fields,
    noise: Vec<f32>,
    /// Hot to cold colours for lava and flames, warm light, and water by depth.
    molten: Vec<Rgb>,
    flame: Vec<Rgb>,
    glow: Vec<Rgb>,
    water: Vec<Rgb>,
    /// Fixed rock patterns for stone and for the far wall, one pair per cell.
    rock: Vec<[f32; 2]>,
    rock_width: usize,
    columns: Vec<Column>,
    row: Vec<[f32; FIELDS]>,
    embers: Vec<Ember>,
    out: Vec<[u8; 3]>,
}

impl Default for Renderer {
    fn default() -> Self {
        Renderer {
            fields: Fields::default(),
            noise: noise_tile(),
            molten: table(|t| {
                ramp(
                    &[
                        [38.0, 14.0, 14.0],
                        [122.0, 28.0, 18.0],
                        [226.0, 72.0, 34.0],
                        [255.0, 122.0, 62.0],
                        [255.0, 184.0, 88.0],
                        [255.0, 240.0, 190.0],
                    ],
                    t,
                )
            }),
            flame: table(|t| {
                ramp(
                    &[
                        [70.0, 30.0, 26.0],
                        [176.0, 44.0, 24.0],
                        [255.0, 106.0, 61.0],
                        [255.0, 176.0, 80.0],
                        [255.0, 238.0, 184.0],
                    ],
                    t,
                )
            }),
            // Weak light is a deep red, strong light nearly white.
            glow: table(|t| [2.5 * t, 1.75 * t.powf(1.55), 1.25 * t.powf(2.2)]),
            water: table(|t| {
                ramp(
                    &[
                        [92.0, 208.0, 222.0],
                        [50.0, 150.0, 184.0],
                        [30.0, 104.0, 154.0],
                        [20.0, 70.0, 122.0],
                        [14.0, 46.0, 92.0],
                    ],
                    t.sqrt(),
                )
            }),
            rock: Vec::new(),
            rock_width: 0,
            columns: Vec::new(),
            row: Vec::new(),
            embers: Vec::new(),
            out: Vec::new(),
        }
    }
}

/// Smooth repeating noise, 0..1.
fn noise_tile() -> Vec<f32> {
    let octave = |x: usize, y: usize, size: usize| {
        let n = TILE / size;
        let at = |i: usize, j: usize| {
            hash(size as u32, (j % n * n + i % n) as u32, 11) as f32 / u32::MAX as f32
        };
        let ease = |v: usize| {
            let t = (v % size) as f32 / size as f32;
            t * t * (3.0 - 2.0 * t)
        };
        let (i, j, tx, ty) = (x / size, y / size, ease(x), ease(y));
        let top = at(i, j) + (at(i + 1, j) - at(i, j)) * tx;
        let low = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * tx;
        top + (low - top) * ty
    };
    let raw: Vec<f32> = (0..TILE * TILE)
        .map(|i| {
            let (x, y) = (i % TILE, i / TILE);
            octave(x, y, 16) * 0.55 + octave(x, y, 8) * 0.3 + octave(x, y, 4) * 0.15
        })
        .collect();
    // Summing octaves crowds the middle; stretch it back out.
    raw.iter()
        .map(|v| ((v - 0.5) * 1.7 + 0.5).clamp(0.0, 1.0))
        .collect()
}

impl Renderer {
    /// Draw one frame. Call once per step: light and embers move with each call.
    pub fn render(&mut self, world: &World) -> &[[u8; 3]] {
        let w = world.width();
        self.fields.update(world);
        self.move_embers(world);
        self.prepare_rock(w, world.height());
        self.row.resize(w, [0.0; FIELDS]);
        // Borrowed out of `self` for the loop, then put back.
        let mut row = std::mem::take(&mut self.row);
        let mut columns = std::mem::take(&mut self.columns);
        let mut out = std::mem::take(&mut self.out);
        columns.clear();
        columns.resize(w, Column::default());
        out.clear();
        out.reserve(world.cells().len());
        for y in 0..world.height() {
            self.fields.row(y, &mut row);
            for (x, (f, column)) in row.iter().zip(&mut columns).enumerate() {
                let c = self.shade(world, x, y, f, column);
                out.push(c.map(|v| v as u8)); // `as` saturates
            }
        }
        self.row = row;
        self.columns = columns;
        self.out = out;
        &self.out
    }

    fn prepare_rock(&mut self, w: usize, h: usize) {
        if self.rock_width == w && self.rock.len() == w * h {
            return;
        }
        self.rock_width = w;
        self.rock = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let near = self.noise(x, y * 2) * 0.65 + self.noise(x * 3 + 9, y * 4) * 0.35;
                let far = self.noise(x + 50, y * 2 + 31) * 0.7 + self.noise(x * 3, y * 3) * 0.3;
                [0.55 + 0.85 * near, 0.45 + 1.1 * far]
            })
            .collect();
    }

    #[inline]
    fn noise(&self, x: usize, y: usize) -> f32 {
        self.noise[(y & (TILE - 1)) * TILE + (x & (TILE - 1))]
    }

    fn shade(
        &self,
        world: &World,
        x: usize,
        y: usize,
        f: &[f32; FIELDS],
        column: &mut Column,
    ) -> Rgb {
        let w = world.width();
        let i = y * w + x;
        let cells = world.cells();
        let c = cells[i];
        let time = world.frame() as usize;
        let above = if y > 0 { cells[i - w].mat } else { c.mat };
        let count = |go_on: bool, n: u16| if go_on { n.saturating_add(1) } else { 0 };
        let depth = count(above == c.mat, column.depth);
        let sunk = match c.mat {
            Water if above.density() != 0 => column.sunk.saturating_add(1),
            Sand => column.sunk, // grains sinking through do not break it
            _ => 0,
        };
        (column.depth, column.sunk) = (depth, sunk);
        if c.fall > 1 {
            (column.trail, column.trail_left) = (c.mat, TRAIL);
        } else if c.mat.density() != 0 {
            column.trail_left = 0;
        }

        let warm = look_up(&self.glow, f[WARM]);
        let cool = f[COOL];
        let lit = |ambient: f32| -> Rgb {
            [
                ambient * 0.88 + warm[0] + cool * 0.62,
                ambient * 0.97 + warm[1] + cool * 0.86,
                ambient * 1.12 + warm[2] + cool * 1.0,
            ]
        };
        let grain = c.shade as f32 / 255.0 - 0.5;
        // Only exposed tops catch the light.
        let crest = |strength: f32| match depth {
            _ if above.density() != 0 && depth == 0 => 0.0,
            0 => strength,
            1 | 2 => strength * 0.4,
            _ => 0.0,
        };
        // Surfaces sit near half-open; the inside of a mass falls into shadow.
        let inside = 0.3 + 1.1 * f[OPEN].min(0.7);

        let mut colour = match c.mat {
            Empty | Smoke | Steam => {
                // The cave's far wall, seen dimly.
                let k = self.rock[i][1];
                let l = lit(0.4);
                let wall = [36.0 * k * l[0], 38.0 * k * l[1], 43.0 * k * l[2]];
                let mut wall = [wall[0] + 3.0, wall[1] + 5.0, wall[2] + 7.0];
                // Soften the gaps in spray and between flames.
                let (mut wet, mut hot) = (0u8, 0u8);
                for j in [i + w, i.wrapping_sub(w), i + 1, i.wrapping_sub(1)] {
                    match cells.get(j).map(|c| c.mat) {
                        Some(Water) => wet += 1,
                        Some(Fire) => hot += 1,
                        _ => {}
                    }
                }
                if wet > 0 {
                    let l = lit(0.8);
                    let spray = [92.0 * l[0], 150.0 * l[1], 164.0 * l[2]];
                    wall = blend(wall, spray, f32::from(wet) * 0.17);
                }
                if hot > 0 {
                    wall = blend(wall, [240.0, 104.0, 48.0], 0.2 + f32::from(hot) * 0.17);
                }
                let left = column.trail_left;
                if left > 0 {
                    column.trail_left -= 1;
                    let l = lit(0.8);
                    let streak = match column.trail {
                        Water => [112.0 * l[0], 176.0 * l[1], 192.0 * l[2]],
                        Sand => [190.0 * l[0], 154.0 * l[1], 102.0 * l[2]],
                        Lava => [255.0, 112.0, 50.0],
                        _ => wall,
                    };
                    wall = blend(wall, streak, f32::from(left) / f32::from(TRAIL) * 0.6);
                }
                wall
            }
            Stone => {
                let k = (self.rock[i][0] + grain * 0.16) * inside + crest(0.42);
                let l = lit(0.62);
                let stone = [90.0 * k * l[0], 94.0 * k * l[1], 100.0 * k * l[2]];
                if c.is_cooled_lava() {
                    // Fresh stone is still glowing and darkens over a few seconds.
                    let age = world.frame().wrapping_sub(c.stamp) as f32;
                    let heat = (0.62 - age / 420.0).max(0.0);
                    blend(stone, look_up(&self.molten, heat), heat * 1.6)
                } else {
                    stone
                }
            }
            Sand => {
                let k = (0.86 + grain * 0.36) * (0.35 + inside * 0.85) + crest(0.2);
                let l = lit(0.86);
                [206.0 * k * l[0], 168.0 * k * l[1], 112.0 * k * l[2]]
            }
            Water => {
                let ripple = self.noise(x + time / 5, y * 2 + time / 9)
                    + self.noise(x * 2 + 300 - time / 7 % 256, y * 3 + 17);
                let falling = (c.fall as f32 / 10.0).min(1.0);
                let d = sunk as f32 / 70.0;
                let body = look_up(&self.water, d);
                let sparkle = 1.0 + (ripple - 1.0) * 0.38 + grain * 0.05;
                let body = body.map(|v| v * sparkle);
                let body = blend(body, [150.0, 214.0, 226.0], falling * 0.55);
                let body = if falling < 0.2 {
                    blend(body, [206.0, 244.0, 246.0], crest(0.75))
                } else {
                    body
                };
                let l = lit(0.72);
                let l = [0, 1, 2].map(|i| l[i] - warm[i] * 0.6);
                // Firelight glances off the top few cells.
                let glance = (1.0 - d * 3.0).max(0.0) * 26.0 * ripple;
                [
                    body[0] * l[0] + warm[0] * glance,
                    body[1] * l[1] + warm[1] * glance,
                    body[2] * l[2],
                ]
            }
            Oil => {
                let sheen = self.noise(x * 2 + time / 8, y * 4);
                let k = 0.8 + 0.5 * sheen + crest(0.7);
                let l = lit(0.8);
                let l = [0, 1, 2].map(|i| l[i] - warm[i] * 0.55);
                let oil = [
                    104.0 * k * l[0],
                    (66.0 + 26.0 * sheen) * k * l[1],
                    (112.0 - 22.0 * sheen) * k * l[2],
                ];
                self.char(oil, c, x, y, time)
            }
            Wood => {
                let rings = self.noise(x * 6, y);
                let k = (0.62 + 0.6 * rings + grain * 0.14) + crest(0.25);
                let l = lit(0.8);
                self.char(
                    [128.0 * k * l[0], 84.0 * k * l[1], 54.0 * k * l[2]],
                    c,
                    x,
                    y,
                    time,
                )
            }
            Plant => {
                let tip = above != Plant || cells.get(i + w).is_none_or(|c| c.mat != Plant);
                let k = 0.72 + grain * 0.6 + if tip { 0.45 } else { 0.0 };
                let l = lit(0.9);
                let hue = c.shade as f32 % 32.0;
                self.char(
                    [
                        (82.0 + hue) * k * l[0],
                        146.0 * k * l[1],
                        (78.0 + hue * 0.4) * k * l[2],
                    ],
                    c,
                    x,
                    y,
                    time,
                )
            }
            Lava => {
                let a = self.noise(x + time / 9, y + time / 13);
                let b = self.noise(x + 77 + (a * 14.0) as usize, y * 2 + 512 - time / 11 % 512);
                // Bright seams between darker plates; hottest away from edges.
                let seam = 1.0 - (a + b - 1.0).abs() * 1.9;
                let core = f[BLOOM];
                let falling = c.fall.min(8) as f32 * 0.05;
                let heat = 0.02 + core * 0.45 + seam * 0.36 + falling + crest(0.12);
                look_up(&self.molten, heat.max(0.1))
            }
            Fire => look_up(&self.flame, 0.12 + c.life as f32 / 30.0),
        };

        // Haze lies over the scene and takes the colour of the light in it.
        let steam = (f[STEAM] * 9.0).min(0.78);
        let smoke = (f[SMOKE] * 3.0).min(0.6);
        if steam > 0.004 {
            let l = lit(0.62);
            colour = blend(
                colour,
                [150.0 * l[0], 160.0 * l[1], 166.0 * l[2]].map(|v| v.min(236.0)),
                steam,
            );
        }
        if smoke > 0.004 {
            let l = lit(0.6);
            colour = blend(colour, [62.0 * l[0], 60.0 * l[1], 62.0 * l[2]], smoke);
        }
        if f[BLOOM] < 0.004 {
            return colour;
        }
        let bloom = f[BLOOM] * f[BLOOM].sqrt();
        [
            colour[0] + 120.0 * bloom,
            colour[1] + 48.0 * bloom,
            colour[2] + 16.0 * bloom,
        ]
    }

    /// Tint a fuel that is alight with slowly shifting embers.
    fn char(&self, base: Rgb, c: Cell, x: usize, y: usize, time: usize) -> Rgb {
        if c.life == 0 {
            return base;
        }
        let n = self.noise(x * 3 + time / 4, y * 3 + time / 3);
        blend(base, look_up(&self.flame, 0.25 + 0.6 * n), 0.4 + 0.5 * n)
    }

    fn move_embers(&mut self, world: &World) {
        let w = world.width();
        let time = world.frame();
        self.embers.retain_mut(|e| {
            e.age += 1.0;
            e.x += e.drift + (e.age * 0.07 + e.span).sin() * 0.22;
            e.y -= e.rise;
            e.age < e.span && world.get(e.x as i32, e.y as i32).density() == 0
        });
        // Look at one row in eight each frame, for speed.
        for y in (1..world.height()).filter(|y| (*y as u32 + time).is_multiple_of(8)) {
            for (x, c) in world.cells()[y * w..][..w].iter().enumerate() {
                let odds = match c.mat {
                    Lava if world.cells()[(y - 1) * w + x].mat.density() == 0 => 70,
                    Fire => 24,
                    _ => continue,
                };
                let r = hash(time, (y * w + x) as u32, 0xe3);
                if r.is_multiple_of(odds) && self.embers.len() < MAX_EMBERS {
                    let unit = |shift: u32| (r >> shift & 255) as f32 / 255.0;
                    self.embers.push(Ember {
                        x: x as f32,
                        y: y as f32 - 1.0,
                        drift: (unit(8) - 0.5) * 0.35,
                        rise: 0.25 + unit(16) * 0.55,
                        age: 0.0,
                        span: 70.0 + unit(24) * 150.0,
                    });
                }
            }
        }
    }

    /// Add the embers to an RGBA image drawn at `scale` pixels per cell.
    pub(crate) fn draw_embers(&self, pixels: &mut [u8], width: usize, scale: usize) {
        let height = pixels.len() / 4 / width;
        for e in &self.embers {
            let fade = (e.age / 12.0).min(1.0) * (1.0 - e.age / e.span);
            let (px, py) = ((e.x * scale as f32) as i32, (e.y * scale as f32) as i32);
            for dy in -1..=2 {
                for dx in -1..=2 {
                    let (x, y) = (px + dx, py + dy);
                    if x < 0 || y < 0 || x as usize >= width || y as usize >= height {
                        continue;
                    }
                    // A bright 2x2 centre with a faint rim.
                    let centre = (0..2).contains(&dx) && (0..2).contains(&dy);
                    let k = fade * if centre { 1.0 } else { 0.2 };
                    let at = (y as usize * width + x as usize) * 4;
                    for (p, v) in pixels[at..at + 3].iter_mut().zip([255.0, 138.0, 62.0]) {
                        *p = p.saturating_add((v * k) as u8);
                    }
                }
            }
        }
    }
}
