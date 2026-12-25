//! What each material does when its turn comes.
//!
//! Every rule follows one discipline: if a cell could act but the dice said
//! "not now", it wakes itself so that it is asked again next frame.

use crate::material::Material::{self, *};
use crate::world::{Cell, World};

const SIDES: [(i32, i32); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];
const AROUND: [(i32, i32); 8] = [
    (0, -1),
    (-1, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (1, 1),
    (0, 1),
];
/// Longest stem a plant can push a new shoot through.
const MAX_CLIMB: u32 = 40;

/// Chance (one in n, per attempt) that a fuel catches.
fn catch_odds(fuel: Material) -> u32 {
    match fuel {
        Oil => 2,
        Plant => 3,
        _ => 7,
    }
}

impl World {
    pub(crate) fn update(&mut self, x: i32, y: i32) {
        let c = self.cell(x, y);
        if c.stamp == self.frame() {
            return; // Already acted; `changed` has queued it for the next frame.
        }
        match c.mat {
            Empty | Stone => {}
            Sand => self.powder(x, y),
            Water => self.liquid(x, y, Water),
            Oil => {
                if c.life == 0 || self.burn(x, y) {
                    self.liquid(x, y, Oil);
                }
            }
            Lava => self.lava(x, y),
            Wood => {
                if c.life > 0 {
                    self.burn(x, y);
                }
            }
            Plant => self.plant(x, y),
            Fire => self.fire(x, y),
            Smoke | Steam => self.gas(x, y),
        }
    }

    fn find(&self, x: i32, y: i32, near: &[(i32, i32)], m: Material) -> Option<(i32, i32)> {
        near.iter()
            .map(|d| (x + d.0, y + d.1))
            .find(|p| self.get(p.0, p.1) == m)
    }

    /// Shared by sand and liquids: straight down, accelerating through air.
    /// Returns false when the cell is resting on something.
    fn fall(&mut self, x: i32, y: i32, mat: Material) -> bool {
        let below = self.get(x, y + 1);
        if !mat.sinks_into(below) {
            if self.cell(x, y).fall != 0 {
                self.cell_mut(x, y).fall = 0;
            }
            return false;
        }
        let mut to = y + 1;
        if below.density() == 0 {
            let fall = self.cell(x, y).fall;
            // Lava is thick and never falls fast.
            let reach = 1 + (fall as i32 / 4).min(if mat == Lava { 1 } else { 4 });
            while to < y + reach && self.get(x, to + 1).density() == 0 {
                to += 1;
            }
            self.cell_mut(x, y).fall = fall.saturating_add(1);
        } else if self.one_in(2, x, y, 2) {
            self.wake(x, y); // Sinking through a liquid is slower.
            return true;
        }
        // Streams fray a little on the way down.
        let r = self.roll(x, y, 7);
        let fray = match mat {
            Sand => 16,
            Water | Oil => 7,
            _ => u32::MAX,
        };
        let side = if r & 256 == 0 { -1 } else { 1 };
        let open = |dx: i32, y: i32| self.get(x + dx, y).density() == 0;
        let frays = below.density() == 0 && (r >> 9).is_multiple_of(fray);
        let dx = if frays && open(side, y) && open(side, to) {
            side
        } else {
            0
        };
        self.swap((x, y), (x + dx, to));
        true
    }

    fn powder(&mut self, x: i32, y: i32) {
        if self.fall(x, y, Sand) {
            return;
        }
        let first = if self.roll(x, y, 3) & 1 == 0 { -1 } else { 1 };
        for d in [first, -first] {
            let to = self.get(x + d, y + 1);
            if Sand.sinks_into(self.get(x + d, y)) && Sand.sinks_into(to) {
                if to.density() > 0 {
                    if self.one_in(2, x, y, 4) {
                        self.wake(x, y);
                    } else {
                        self.swap((x, y), (x + d, y + 1));
                    }
                    return;
                }
                // Slide on down an open slope.
                let mut n = 1;
                while n < 3
                    && self.get(x + d * n, y + n + 1).density() > 0
                    && self.get(x + d * (n + 1), y + n).density() == 0
                    && self.get(x + d * (n + 1), y + n + 1).density() == 0
                {
                    n += 1;
                }
                self.swap((x, y), (x + d * n, y + n));
                return;
            }
        }
    }

    /// Distance to the nearest place in this row where the liquid could drop,
    /// or `None` if something blocks the way first.
    fn drop_distance(&self, x: i32, y: i32, dir: i32, mat: Material) -> Option<i32> {
        let mut k = 1;
        while mat.sinks_into(self.get(x + dir * k, y)) {
            if mat.sinks_into(self.get(x + dir * k, y + 1)) {
                return Some(k);
            }
            k += 1;
        }
        None
    }

    fn liquid(&mut self, x: i32, y: i32, mat: Material) {
        if self.fall(x, y, mat) {
            return;
        }
        // Moving only towards a drop means every move lowers something, so
        // liquids level out completely and then stop.
        let Some(first) = self.downhill(x, y, mat, x, y) else {
            return;
        };
        let (speed, wait) = match mat {
            Water => (8, 1),
            Oil => (5, 1),
            _ => (4, 2),
        };
        if !self.one_in(wait, x, y, 6) {
            self.wake(x, y);
            return;
        }
        // Run several cells down a slope in one go; otherwise a strong stream
        // would heap up like sand.
        let (mut px, mut py, mut left) = (x, y, speed);
        let mut next = Some(first);
        while let Some((dir, k)) = next {
            if k == 1 {
                (px, py, left) = (px + dir, py + 1, left - 1);
            } else {
                let n = left.min(k - 1);
                (px, left) = (px + dir * n, left - n);
            }
            if left <= 0 || mat.sinks_into(self.get(px, py + 1)) {
                break; // Out of steps, or free to fall next frame.
            }
            next = self.downhill(px, py, mat, x, y);
        }
        self.swap((x, y), (px, py));
    }

    /// Direction of and distance to the nearest drop, if there is one. The
    /// liquid being moved started at `sx, sy`, which settles ties.
    fn downhill(&self, x: i32, y: i32, mat: Material, sx: i32, sy: i32) -> Option<(i32, i32)> {
        let left = self.drop_distance(x, y, -1, mat);
        let right = self.drop_distance(x, y, 1, mat);
        match (left, right) {
            (None, None) => None,
            (Some(k), None) => Some((-1, k)),
            (None, Some(k)) => Some((1, k)),
            (Some(a), Some(b)) => {
                let go_left = a < b || a == b && self.roll(sx, sy, 5) & 1 == 0;
                Some(if go_left { (-1, a) } else { (1, b) })
            }
        }
    }

    fn lava(&mut self, x: i32, y: i32) {
        if let Some((wx, wy)) = self.find(x, y, &SIDES, Water) {
            self.set(wx, wy, Steam);
            self.set(x, y, Stone);
            self.cell_mut(x, y).fall = Cell::MADE;
            return;
        }
        for (i, d) in SIDES.iter().enumerate() {
            let (nx, ny) = (x + d.0, y + d.1);
            if self.get(nx, ny).is_flammable() {
                self.wake(x, y);
                if self.one_in(10, x, y, 10 + i as u32) {
                    self.ignite(nx, ny);
                }
            }
        }
        self.liquid(x, y, Lava);
    }

    /// Light a fuel cell if it is not already burning. Oil needs air to catch,
    /// so a slick burns from the surface down.
    fn ignite(&mut self, x: i32, y: i32) {
        let c = self.cell(x, y);
        let r = self.roll(x, y, 20);
        let life = match c.mat {
            Oil if AROUND
                .iter()
                .any(|d| self.get(x + d.0, y + d.1).density() == 0) =>
            {
                30 + r % 50
            }
            Plant => 25 + r % 30,
            Wood => 130 + r % 120,
            _ => return,
        };
        if c.life == 0 {
            self.cell_mut(x, y).life = life as u8;
            self.wake(x, y);
        }
    }

    /// Try to light one randomly chosen neighbour.
    fn spread(&mut self, x: i32, y: i32) {
        let r = self.roll(x, y, 21);
        let d = AROUND[(r & 7) as usize];
        let (nx, ny) = (x + d.0, y + d.1);
        let m = self.get(nx, ny);
        if m.is_flammable() && (r >> 3).is_multiple_of(catch_odds(m)) {
            self.ignite(nx, ny);
        }
    }

    /// One frame of burning. Returns false once the fuel is used up.
    fn burn(&mut self, x: i32, y: i32) -> bool {
        self.wake(x, y);
        let mat = self.cell(x, y).mat;
        if mat != Oil && self.find(x, y, &SIDES, Water).is_some() {
            self.cell_mut(x, y).life = 0;
            return true;
        }
        // Wood smoulders: its clock runs at half speed.
        if mat != Wood || self.one_in(2, x, y, 22) {
            self.cell_mut(x, y).life -= 1;
        }
        if self.cell(x, y).life == 0 {
            let smoke = self.one_in(3, x, y, 23);
            self.set(x, y, if smoke { Smoke } else { Empty });
            return false;
        }
        self.spread(x, y);
        let r = self.roll(x, y, 24);
        let d = AROUND[(r % 5) as usize]; // above or beside
        if self.get(x + d.0, y + d.1) == Empty && (r >> 8).is_multiple_of(5) {
            self.set(x + d.0, y + d.1, Fire);
        }
        true
    }

    fn fire(&mut self, x: i32, y: i32) {
        let life = self.cell(x, y).life;
        if life <= 1 || self.find(x, y, &SIDES, Water).is_some() {
            let smoke = self.one_in(4, x, y, 30);
            self.set(x, y, if smoke { Smoke } else { Empty });
            return;
        }
        self.cell_mut(x, y).life = life - 1;
        self.wake(x, y);
        self.spread(x, y);
        self.rise(x, y, 4);
    }

    fn gas(&mut self, x: i32, y: i32) {
        self.wake(x, y);
        let c = self.cell(x, y);
        if self.one_in(2, x, y, 31) {
            if c.life <= 1 {
                let rain = c.mat == Steam && self.one_in(8, x, y, 32);
                self.set(x, y, if rain { Water } else { Empty });
                return;
            }
            self.cell_mut(x, y).life = c.life - 1;
        }
        self.rise(x, y, 3);
    }

    /// Drift upwards into empty space, staying put one time in `rest`.
    fn rise(&mut self, x: i32, y: i32, rest: u32) {
        if self.one_in(rest, x, y, 33) {
            return;
        }
        let r = self.roll(x, y, 34);
        let side = if r & 1 == 0 { -1 } else { 1 };
        let tries = if (r >> 1) % 5 < 3 {
            [(0, -1), (side, -1), (side, 0)]
        } else {
            [(side, -1), (0, -1), (-side, 0)]
        };
        for d in tries {
            if self.get(x + d.0, y + d.1) == Empty {
                self.swap((x, y), (x + d.0, y + d.1));
                return;
            }
        }
    }

    fn plant(&mut self, x: i32, y: i32) {
        if self.cell(x, y).life > 0 {
            self.burn(x, y);
        } else if let Some(water) = self.find(x, y, &AROUND, Water) {
            self.wake(x, y);
            // Only water at rest feeds a plant, not a passing stream.
            let resting = self.cell(water.0, water.1).fall == 0
                && self.get(water.0, water.1 + 1).density() > 0;
            if resting && self.one_in(30, x, y, 40) {
                self.grow(x, y, water);
            }
        }
    }

    /// Follow the stem upwards from a wet cell and add one cell near its tip.
    /// Each new cell uses up one cell of water.
    fn grow(&mut self, x: i32, y: i32, water: (i32, i32)) {
        let (mut tx, mut ty) = (x, y);
        for i in 0..MAX_CLIMB {
            let r = self.roll(x, y, 50 + i);
            if r.is_multiple_of(24) {
                break; // Stop early now and then, which makes a side branch.
            }
            let side = if r & 256 == 0 { -1 } else { 1 };
            let up = [(0, -1), (side, -1), (-side, -1)];
            let start = (r >> 9) as usize % 3;
            let step = (0..3)
                .map(|n| up[(start + n) % 3])
                .find(|d| self.get(tx + d.0, ty + d.1) == Plant);
            match step {
                Some(d) => (tx, ty) = (tx + d.0, ty + d.1),
                None => break,
            }
        }
        if y - ty >= MAX_CLIMB as i32 - 1 {
            return;
        }
        let d = [(0, -1), (0, -1), (-1, -1), (1, -1)][self.roll(x, y, 41) as usize % 4];
        let (nx, ny) = (tx + d.0, ty + d.1);
        let target = self.get(nx, ny);
        let crowd = AROUND
            .iter()
            .filter(|d| self.get(nx + d.0, ny + d.1) == Plant)
            .count();
        if crowd > 2 || !(target == Water || target.density() == 0) {
            return;
        }
        if target != Water {
            self.set(water.0, water.1, Empty);
        }
        self.set(nx, ny, Plant);
        self.cell_mut(nx, ny).fall = Cell::MADE;
    }
}
