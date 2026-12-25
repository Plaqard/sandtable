//! Built-in set-ups. Coordinates are written for a 480x320 world and scaled.

use crate::material::Material::{self, *};
use crate::world::World;

pub const NAMES: [&str; 4] = ["cavern", "layers", "forge", "blank"];

const BASE_W: i32 = 480;
const BASE_H: i32 = 320;

/// Drips a material in along a short row, as long as there is not too much of it.
#[derive(Clone)]
struct Source {
    mat: Material,
    x0: i32,
    x1: i32,
    y: i32,
    one_in: u32,
    cap: u32,
}

/// Removes a material from a small area. With a gauge, only while the material
/// also reaches that cell, which holds a pool at a fixed level.
#[derive(Clone)]
struct Drain {
    /// `None` takes everything that moves.
    mat: Option<Material>,
    area: (i32, i32, i32, i32),
    gauge: Option<(i32, i32)>,
}

/// The taps and drains that keep a scene moving.
#[derive(Clone, Default)]
pub struct Scene {
    sources: Vec<Source>,
    drains: Vec<Drain>,
    /// Wear away exposed stone that formed from lava, and trim plants that have
    /// grown past a limit, so that the scene does not fill up.
    erosion: bool,
}

impl Scene {
    /// Run the taps and drains. Call once before each `World::step`.
    pub fn run(&self, world: &mut World) {
        for d in &self.drains {
            let takes = |m: Material| d.mat.map_or(m.density() < u8::MAX, |mat| m == mat);
            if d.gauge.is_some_and(|(x, y)| !takes(world.get(x, y))) {
                continue;
            }
            let (x0, y0, x1, y1) = d.area;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let m = world.get(x, y);
                    // A gauged drain opens gently so the pool stays level.
                    let open = d.gauge.is_none() || world.one_in(24, x, y, 0x52);
                    if m != Empty && takes(m) && open {
                        world.set(x, y, Empty);
                    }
                }
            }
        }
        if self.erosion {
            self.erode(world);
        }
        for s in &self.sources {
            for x in s.x0..=s.x1 {
                if world.count(s.mat) < s.cap
                    && world.get(x, s.y) == Empty
                    && world.one_in(s.one_in, x, s.y, 0x50)
                {
                    world.set(x, s.y, s.mat);
                }
            }
        }
    }

    /// Looks at every sixteenth row in turn.
    fn erode(&self, world: &mut World) {
        let first = world.frame() as usize % 16;
        let area = world.width() * world.height();
        let overgrown = world.count(Plant) as usize > area / 100;
        for y in (first..world.height()).step_by(16) {
            for x in 0..world.width() {
                let c = world.cells()[y * world.width() + x];
                if !(c.is_cooled_lava() || overgrown && c.has_grown()) {
                    continue;
                }
                let (x, y) = (x as i32, y as i32);
                let open = |dx, dy| world.get(x + dx, y + dy).density() <= Water.density();
                // Plants wither from either end of a stem.
                let exposed = open(0, -1)
                    || c.mat == Plant && open(0, 1)
                    || c.mat == Stone && (open(-1, 0) || open(1, 0));
                if exposed && world.one_in(6, x, y, 0x51) {
                    world.set(x, y, Empty);
                }
            }
        }
    }
}

/// Build a scene by name; `None` if there is no such scene.
pub fn build(name: &str, w: usize, h: usize, seed: u32) -> Option<(World, Scene)> {
    let mut b = Builder {
        world: World::new(w, h, seed),
        scene: Scene::default(),
    };
    match name {
        "cavern" => cavern(&mut b),
        "layers" => layers(&mut b),
        "forge" => forge(&mut b),
        "blank" => {}
        _ => return None,
    }
    Some((b.world, b.scene))
}

struct Builder {
    world: World,
    scene: Scene,
}

impl Builder {
    fn sx(&self, x: i32) -> i32 {
        x * self.world.width() as i32 / BASE_W
    }

    fn sy(&self, y: i32) -> i32 {
        y * self.world.height() as i32 / BASE_H
    }

    /// Fill x0..x1, y0..y1 (end exclusive), at least one cell each way.
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, m: Material) {
        let (ax, ay) = (self.sx(x0), self.sy(y0));
        let (bx, by) = (self.sx(x1).max(ax + 1), self.sy(y1).max(ay + 1));
        for y in ay..by {
            for x in ax..bx {
                self.world.set(x, y, m);
            }
        }
    }

    fn source(&mut self, mat: Material, x0: i32, x1: i32, y: i32, one_in: u32, cap: u32) {
        let area = (self.world.width() * self.world.height()) as u32;
        let source = Source {
            mat,
            x0: self.sx(x0),
            x1: self.sx(x1),
            y: self.sy(y),
            one_in,
            cap: (f64::from(cap) * f64::from(area) / f64::from(BASE_W * BASE_H)) as u32,
        };
        self.scene.sources.push(source);
    }

    fn drain(
        &mut self,
        mat: Option<Material>,
        area: (i32, i32, i32, i32),
        gauge: Option<(i32, i32)>,
    ) {
        let area = (
            self.sx(area.0),
            self.sy(area.1),
            self.sx(area.2),
            self.sy(area.3),
        );
        let gauge = gauge.map(|(x, y)| (self.sx(x), self.sy(y)));
        self.scene.drains.push(Drain { mat, area, gauge });
    }
}

/// Smooth one-dimensional noise, -1..1.
fn wave(world: &World, x: f32, period: f32, salt: u32) -> f32 {
    let f = x / period + 100.0;
    let i = f.floor();
    let t = f - i;
    let at = |n: f32| world.roll(n as i32, 0, salt) as f32 / u32::MAX as f32 * 2.0 - 1.0;
    at(i) + (at(i + 1.0) - at(i)) * t * t * (3.0 - 2.0 * t)
}

/// Height at `x` along a line through sorted points.
fn profile(points: &[(f32, f32)], x: f32) -> f32 {
    let i = points
        .partition_point(|p| p.0 <= x)
        .clamp(1, points.len() - 1);
    let ((x0, y0), (x1, y1)) = (points[i - 1], points[i]);
    y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0)
}

impl Builder {
    /// Set every cell for which `f(x, y)`, in base coordinates, names a material.
    fn shape(&mut self, f: impl Fn(&World, f32, f32) -> Option<Material>) {
        let (w, h) = (self.world.width(), self.world.height());
        for y in 0..h {
            for x in 0..w {
                let bx = (x as f32 + 0.5) * BASE_W as f32 / w as f32;
                let by = (y as f32 + 0.5) * BASE_H as f32 / h as f32;
                if let Some(m) = f(&self.world, bx, by) {
                    self.world.set(x as i32, y as i32, m);
                }
            }
        }
    }

    /// A floating or wall-mounted rock whose top follows `top`, with a rough,
    /// tapering underside.
    fn rock(&mut self, top: &[(f32, f32)], thick: f32) {
        let (x0, x1) = (top[0].0, top[top.len() - 1].0);
        self.shape(|w, x, y| {
            if x < x0 || x > x1 {
                return None;
            }
            // Edges that run off the world stay thick.
            let left = if x0 <= 0.0 { 1.0 } else { (x - x0) / (x1 - x0) };
            let right = if x1 >= BASE_W as f32 {
                1.0
            } else {
                (x1 - x) / (x1 - x0)
            };
            let body = (left.min(right) * 2.0).min(1.0).sqrt();
            let y0 = profile(top, x);
            let rough = wave(w, x + y0, 11.0, 0x71) * 5.0 + wave(w, x, 4.0, 0x72) * 2.0;
            let y1 = y0 + 4.0 + thick * body + rough * body;
            (y >= y0 && y <= y1).then_some(Stone)
        });
    }

    /// Replace empty space inside a box.
    fn flood(&mut self, x: (f32, f32), y: (f32, f32), m: Material) {
        self.shape(|w, bx, by| {
            let free = w.get(
                (bx * w.width() as f32 / BASE_W as f32) as i32,
                (by * w.height() as f32 / BASE_H as f32) as i32,
            ) == Empty;
            (free && bx >= x.0 && bx < x.1 && by >= y.0 && by < y.1).then_some(m)
        });
    }

    /// Hang a vine from the first rock found above a point.
    fn vine(&mut self, x: i32, y: i32, length: i32) {
        let (mut cx, mut cy) = (self.sx(x), self.sy(y));
        while cy > 0 && self.world.get(cx, cy - 1) == Empty {
            cy -= 1;
        }
        for n in 0..self.sy(length) {
            if self.world.get(cx, cy) != Empty {
                return;
            }
            self.world.set(cx, cy, Plant);
            let r = self.world.roll(cx, cy, 0x73);
            let side = if r & 1 == 0 { -1 } else { 1 };
            if n % 5 == 4 {
                cx += side; // the stem bends
                if self.world.get(cx, cy) == Empty {
                    self.world.set(cx, cy, Plant);
                }
            } else if r & 6 != 0 {
                // Leaves, longer near the root.
                let leaf = 1 + (r >> 4) as i32 % (3 - 2 * n / self.sy(length).max(1));
                for k in 1..=leaf {
                    if self.world.get(cx + side * k, cy) == Empty {
                        self.world.set(cx + side * k, cy, Plant);
                    }
                }
            }
            cy += 1;
        }
    }
}

/// A cave in three parts: sand falling from ledge to ledge, a waterfall over a
/// mossy rock, and a lava fall whose lake is doused by a thin stream of water.
fn cavern(b: &mut Builder) {
    const FLOOR: [(f32, f32); 21] = [
        (0.0, 236.0),
        (18.0, 254.0),
        (62.0, 300.0),
        (88.0, 300.0),
        (124.0, 274.0),
        (134.0, 236.0),
        (139.0, 214.0),
        (165.0, 214.0),
        (170.0, 236.0),
        (186.0, 270.0),
        (238.0, 292.0),
        (292.0, 272.0),
        (308.0, 236.0),
        (314.0, 228.0),
        (324.0, 230.0),
        (334.0, 252.0),
        (350.0, 280.0),
        (400.0, 297.0),
        (446.0, 284.0),
        (464.0, 238.0),
        (480.0, 220.0),
    ];
    // Stalactites: position, length, half-width.
    const SPIKES: [(f32, f32, f32); 9] = [
        (28.0, 34.0, 12.0),
        (108.0, 30.0, 9.0),
        (138.0, 52.0, 12.0),
        (186.0, 26.0, 8.0),
        (276.0, 28.0, 8.0),
        (316.0, 56.0, 13.0),
        (372.0, 34.0, 10.0),
        (398.0, 20.0, 7.0),
        (462.0, 40.0, 14.0),
    ];
    b.shape(|w, x, y| {
        let rough = wave(w, x, 13.0, 0x74) * 3.0 + wave(w, x, 5.0, 0x75) * 1.5;
        let spike: f32 = SPIKES
            .iter()
            .map(|s| s.1 * (1.0 - (x - s.0).abs() / s.2).max(0.0).powf(1.4))
            .sum();
        let ceiling = 26.0 + wave(w, x, 60.0, 0x76) * 9.0 + rough + spike;
        let side = 9.0 + wave(w, y, 38.0, 0x77) * 6.0 + wave(w, y, 9.0, 0x78) * 2.0;
        // Two shafts let in daylight, sand and water.
        let wobble = wave(w, y, 14.0, 0x79) * 1.5;
        let shaft =
            y < 80.0 && ((x - 70.0 + wobble).abs() < 9.0 || (x - 236.0 + wobble).abs() < 11.0);
        let floor = profile(&FLOOR, x) + rough * 0.6;
        let rock = y < ceiling && !shaft || y > floor || x < side || x > 480.0 - side;
        rock.then_some(Stone)
    });

    // Sand: a boulder, a shelf and a pit with a drain at the bottom.
    b.rock(
        &[(48.0, 118.0), (60.0, 112.0), (84.0, 111.0), (100.0, 116.0)],
        16.0,
    );
    b.rock(&[(0.0, 168.0), (30.0, 176.0), (60.0, 180.0)], 16.0);
    b.flood((20.0, 24.0), (186.0, 300.0), Wood);
    b.flood((42.0, 46.0), (186.0, 300.0), Wood);
    b.flood((0.0, 134.0), (266.0, 320.0), Sand);
    b.fill(68, 296, 80, 306, Empty);
    b.drain(None, (68, 303, 79, 305), None);
    b.source(Sand, 66, 74, 0, 4, 9000);

    // A bowl of burning oil on the pillar between sand and water.
    b.shape(|_, x, y| {
        let u = (x - 152.0) / 9.0;
        (u.abs() < 1.0 && y > 206.0 && y < 223.0 - 5.0 * u * u).then_some(Empty)
    });
    b.flood((140.0, 164.0), (217.0, 224.0), Oil);
    b.drain(Some(Water), (143, 214, 161, 223), None);
    b.source(Oil, 148, 156, 209, 9, 260);
    b.source(Fire, 147, 157, 212, 40, 4000);

    // Waterfall: a dished rock that overflows on both sides into a pool.
    b.rock(
        &[
            (190.0, 124.0),
            (197.0, 122.0),
            (204.0, 132.0),
            (236.0, 135.0),
            (268.0, 132.0),
            (275.0, 122.0),
            (282.0, 124.0),
        ],
        20.0,
    );
    b.flood((192.0, 280.0), (123.0, 138.0), Water);
    b.flood((160.0, 316.0), (243.0, 320.0), Water);
    b.source(Water, 229, 243, 0, 3, 12_000);
    b.drain(Some(Water), (214, 280, 262, 288), Some((200, 242)));

    // Lava fall and lake, with a thread of water landing in it.
    b.rock(
        &[
            (376.0, 112.0),
            (384.0, 109.0),
            (440.0, 103.0),
            (480.0, 98.0),
        ],
        18.0,
    );
    b.flood((318.0, 480.0), (256.0, 320.0), Lava);
    b.source(Lava, 430, 438, 56, 4, 8000);
    b.drain(Some(Lava), (390, 288, 414, 291), Some((440, 255)));
    b.source(Water, 345, 350, 62, 5, 14_000);
    b.drain(Some(Water), (344, 268, 356, 274), Some((342, 260)));
    b.scene.erosion = true;

    for (x, y, length) in [
        (96, 70, 34),
        (120, 70, 58),
        (126, 70, 30),
        (150, 90, 46),
        (172, 70, 70),
        (180, 70, 38),
        (200, 70, 34),
        (272, 70, 40),
        (290, 70, 62),
        (298, 70, 36),
        (328, 80, 40),
        (214, 175, 30),
        (226, 178, 20),
        (246, 178, 38),
        (258, 175, 22),
        (24, 210, 22),
        (44, 212, 30),
    ] {
        b.vine(x, y, length);
    }
    for (x, y) in [(174, 242), (303, 243)] {
        b.fill(x, y, x + 1, y + 2, Plant);
    }
}

/// Blocks stacked in the wrong order; they sort themselves out and go to sleep.
fn layers(b: &mut Builder) {
    b.fill(0, 304, 480, 320, Stone);
    b.fill(40, 200, 52, 304, Stone);
    b.fill(428, 200, 440, 304, Stone);
    b.fill(80, 20, 400, 56, Sand);
    b.fill(80, 68, 400, 100, Water);
    b.fill(80, 112, 400, 144, Oil);
    b.rock(&[(180.0, 212.0), (240.0, 204.0), (300.0, 212.0)], 12.0);
}

/// Lava, water and timber in one room.
fn forge(b: &mut Builder) {
    b.fill(0, 300, 480, 320, Stone);
    b.rock(&[(40.0, 100.0), (220.0, 128.0)], 14.0);
    b.rock(&[(280.0, 140.0), (452.0, 112.0)], 14.0);
    b.fill(60, 224, 68, 300, Wood);
    b.fill(200, 224, 208, 300, Wood);
    b.fill(48, 212, 220, 224, Wood);
    b.fill(300, 260, 312, 300, Stone);
    b.fill(312, 268, 480, 300, Water);
    b.fill(312, 252, 480, 268, Oil);
    b.fill(444, 100, 452, 112, Plant);
    b.source(Lava, 56, 62, 0, 10, 6000);
    b.source(Water, 420, 422, 0, 6, 12_000);
}
