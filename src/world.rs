use crate::material::Material;
use crate::rng::{hash, mix};

/// Side of a chunk, in cells.
pub const CHUNK: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cell {
    pub mat: Material,
    /// Fixed random value used only for colour.
    pub shade: u8,
    /// Remaining life of a gas or flame. For fuels: burn time left, 0 = not lit.
    pub life: u8,
    /// Frames spent in free fall. On stone and plants, `MADE` if the
    /// simulation produced the cell rather than a brush or a scene.
    pub(crate) fall: u8,
    /// Frame in which this cell last moved or was made; it acts only once a frame.
    pub(crate) stamp: u32,
}

impl Cell {
    pub(crate) const MADE: u8 = 1;

    /// Stone that formed when lava met water, as opposed to placed stone.
    pub fn is_cooled_lava(self) -> bool {
        self.mat == Material::Stone && self.fall == Self::MADE
    }

    /// A plant cell that grew, as opposed to one that was planted.
    pub(crate) fn has_grown(self) -> bool {
        self.mat == Material::Plant && self.fall == Self::MADE
    }
}

/// Inclusive bounds; empty when `x0 > x1`.
#[derive(Clone, Copy)]
struct Rect {
    x0: u16,
    y0: u16,
    x1: u16,
    y1: u16,
}

impl Rect {
    const EMPTY: Rect = Rect {
        x0: u16::MAX,
        y0: u16::MAX,
        x1: 0,
        y1: 0,
    };

    fn is_empty(self) -> bool {
        self.x0 > self.x1
    }

    fn add(&mut self, x0: usize, y0: usize, x1: usize, y1: usize) {
        self.x0 = self.x0.min(x0 as u16);
        self.y0 = self.y0.min(y0 as u16);
        self.x1 = self.x1.max(x1 as u16);
        self.y1 = self.y1.max(y1 as u16);
    }
}

/// The grid plus the bookkeeping that decides which cells need looking at.
///
/// Invariant: a cell outside every dirty rect would do nothing if updated,
/// whatever the dice said. Anything that might act later must call `wake`.
#[derive(Clone)]
pub struct World {
    w: usize,
    h: usize,
    cells: Vec<Cell>,
    chunks_x: usize,
    now: Vec<Rect>,
    next: Vec<Rect>,
    counts: [u32; Material::COUNT],
    liquids_in_row: Vec<u32>,
    /// Step in which a cell was last passed over while waking liquids in its row.
    passed: Vec<u32>,
    seed: u32,
    frame: u32,
    key: u32,
    sleeping: bool,
}

impl World {
    /// An empty world. Sizes are clamped to 1..=4096 a side.
    pub fn new(w: usize, h: usize, seed: u32) -> Self {
        let (w, h) = (w.clamp(1, 4096), h.clamp(1, 4096));
        let chunks_x = w.div_ceil(CHUNK);
        let chunks = chunks_x * h.div_ceil(CHUNK);
        let mut counts = [0; Material::COUNT];
        counts[Material::Empty as usize] = (w * h) as u32;
        World {
            w,
            h,
            cells: vec![Cell::default(); w * h],
            chunks_x,
            now: vec![Rect::EMPTY; chunks],
            next: vec![Rect::EMPTY; chunks],
            counts,
            liquids_in_row: vec![0; h],
            passed: vec![u32::MAX; w * h],
            seed,
            frame: 0,
            key: mix(seed),
            sleeping: true,
        }
    }

    pub fn width(&self) -> usize {
        self.w
    }

    pub fn height(&self) -> usize {
        self.h
    }

    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// Row-major cells.
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub fn count(&self, m: Material) -> u32 {
        self.counts[m as usize]
    }

    pub fn total_chunks(&self) -> usize {
        self.next.len()
    }

    /// Chunks that have work queued for the next step.
    pub fn awake_chunks(&self) -> usize {
        self.next.iter().filter(|r| !r.is_empty()).count()
    }

    /// Turn chunk sleeping off to simulate every cell every frame. The result
    /// is the same, only slower; the tests rely on that.
    pub fn set_sleeping(&mut self, on: bool) {
        self.sleeping = on;
    }

    /// Material at a position; everything outside the world counts as stone.
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> Material {
        if self.contains(x, y) {
            self.cells[y as usize * self.w + x as usize].mat
        } else {
            Material::Stone
        }
    }

    #[inline]
    pub(crate) fn contains(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h
    }

    #[inline]
    pub(crate) fn index(&self, x: i32, y: i32) -> usize {
        debug_assert!(self.contains(x, y));
        y as usize * self.w + x as usize
    }

    #[inline]
    pub(crate) fn cell(&self, x: i32, y: i32) -> Cell {
        self.cells[self.index(x, y)]
    }

    #[inline]
    pub(crate) fn cell_mut(&mut self, x: i32, y: i32) -> &mut Cell {
        let i = self.index(x, y);
        &mut self.cells[i]
    }

    /// Random value for this cell, this frame and this purpose.
    #[inline]
    pub(crate) fn roll(&self, x: i32, y: i32, salt: u32) -> u32 {
        hash(self.key, (y as u32) << 12 ^ x as u32, salt)
    }

    #[inline]
    pub(crate) fn one_in(&self, n: u32, x: i32, y: i32, salt: u32) -> bool {
        self.roll(x, y, salt).is_multiple_of(n)
    }

    /// Put a material in a cell, replacing what is there. Out of range is ignored.
    pub fn set(&mut self, x: i32, y: i32, mat: Material) {
        if !self.contains(x, y) {
            return;
        }
        let r = self.roll(x, y, 0x5e7);
        let life = match mat {
            Material::Fire => 12 + r % 32,
            Material::Smoke => 40 + r % 70,
            Material::Steam => 120 + r % 130,
            _ => 0,
        } as u8;
        let i = self.index(x, y);
        let old = self.cells[i].mat;
        self.counts[old as usize] -= 1;
        self.counts[mat as usize] += 1;
        let row = &mut self.liquids_in_row[y as usize];
        *row = *row + mat.is_liquid() as u32 - old.is_liquid() as u32;
        self.cells[i] = Cell {
            mat,
            shade: (r >> 24) as u8,
            life,
            fall: 0,
            stamp: self.frame,
        };
        self.changed(x, y, mat.density() < old.density());
    }

    /// Swap two cells and mark both as having moved this frame.
    pub(crate) fn swap(&mut self, a: (i32, i32), b: (i32, i32)) {
        let (ia, ib) = (self.index(a.0, a.1), self.index(b.0, b.1));
        self.cells.swap(ia, ib);
        self.cells[ia].stamp = self.frame;
        self.cells[ib].stamp = self.frame;
        let (ma, mb) = (self.cells[ia].mat, self.cells[ib].mat);
        if a.1 != b.1 && ma.is_liquid() != mb.is_liquid() {
            let (gain, lose) = if ma.is_liquid() { (a, b) } else { (b, a) };
            self.liquids_in_row[gain.1 as usize] += 1;
            self.liquids_in_row[lose.1 as usize] -= 1;
        }
        self.changed(a.0, a.1, ma.density() < mb.density());
        self.changed(b.0, b.1, mb.density() < ma.density());
    }

    /// Queue one cell for this frame (if the sweep has yet to reach it) and the next.
    #[inline]
    pub(crate) fn wake(&mut self, x: i32, y: i32) {
        if self.contains(x, y) {
            let (x, y) = (x as usize, y as usize);
            let c = y / CHUNK * self.chunks_x + x / CHUNK;
            self.now[c].add(x, y, x, y);
            self.next[c].add(x, y, x, y);
        }
    }

    /// Wake everything whose behaviour may depend on the cell at `x, y`.
    /// `opened` says the cell became easier to move into.
    fn changed(&mut self, x: i32, y: i32, opened: bool) {
        for yy in y - 1..=y + 1 {
            for xx in x - 1..=x + 1 {
                self.wake(xx, yy);
            }
        }
        if !opened {
            return;
        }
        // Liquids look along their row for somewhere to drop, so a new gap can
        // matter to a liquid far away: in this row (its path cleared) or in the
        // row above (a drop appeared below its path).
        for row in [y - 1, y] {
            if row < 0 || self.liquids_in_row[row as usize] == 0 {
                continue;
            }
            self.wake_along(x, row, -1);
            self.wake_along(x, row, 1);
        }
    }

    /// Wake the liquids in a row that can look as far as `x`.
    ///
    /// A cell passed over earlier in the same step ends the walk: that walk
    /// went on in both directions as far as anything could look, whatever it
    /// woke is still awake, and any obstacle removed since had a walk of its
    /// own. So each step passes a cell about once, however much is moving.
    fn wake_along(&mut self, x: i32, row: i32, dir: i32) {
        let mut xx = x;
        loop {
            match self.get(xx, row) {
                Material::Oil => self.wake(xx, row),
                // No liquid can look past these two.
                Material::Water | Material::Lava => return self.wake(xx, row),
                m if m.density() == 0 => {}
                _ => return,
            }
            let i = self.index(xx, row);
            if xx != x && self.passed[i] == self.frame {
                return;
            }
            self.passed[i] = self.frame;
            xx += dir;
        }
    }

    /// Advance one frame.
    pub fn step(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.key = mix(self.seed ^ mix(self.frame));
        std::mem::swap(&mut self.now, &mut self.next);
        self.next.fill(Rect::EMPTY);
        if !self.sleeping {
            let (w, h) = (self.w, self.h);
            for (i, r) in self.now.iter_mut().enumerate() {
                let (x, y) = (i % self.chunks_x * CHUNK, i / self.chunks_x * CHUNK);
                r.add(x, y, (x + CHUNK).min(w) - 1, (y + CHUNK).min(h) - 1);
            }
        }
        // Bottom to top, each row in a random direction. Rects are re-read on
        // every cell because an update may grow the one being swept.
        for y in (0..self.h).rev() {
            let base = y / CHUNK * self.chunks_x;
            let rightward = self.roll(-1, y as i32, 1) & 1 == 0;
            for n in 0..self.chunks_x {
                let c = base + if rightward { n } else { self.chunks_x - 1 - n };
                let r = self.now[c];
                if r.is_empty() || y < r.y0 as usize || y > r.y1 as usize {
                    continue;
                }
                if rightward {
                    let mut x = r.x0;
                    while x <= self.now[c].x1 {
                        self.update(x as i32, y as i32);
                        x += 1;
                    }
                } else {
                    let mut x = r.x1 as i32;
                    while x >= self.now[c].x0 as i32 {
                        self.update(x, y as i32);
                        x -= 1;
                    }
                }
            }
        }
    }

    /// Fill a disc with a material, or erase it with `Empty`. Painting only
    /// fills free space, except that stone and wood also displace liquids.
    /// `one_in` thins the disc out: 1 is solid, 3 fills about a third.
    pub fn paint_disc(&mut self, cx: i32, cy: i32, radius: i32, mat: Material, one_in: u32) {
        let solid = matches!(mat, Material::Stone | Material::Wood);
        let r2 = radius * radius + radius;
        for y in (cy - radius).max(0)..=(cy + radius).min(self.h as i32 - 1) {
            for x in (cx - radius).max(0)..=(cx + radius).min(self.w as i32 - 1) {
                if (x - cx).pow(2) + (y - cy).pow(2) > r2 {
                    continue;
                }
                let old = self.get(x, y);
                let free = mat == Material::Empty || old.density() == 0 || solid && old.is_liquid();
                if old != mat && free && self.one_in(one_in.max(1), x, y, 0xb2) {
                    self.set(x, y, mat);
                }
            }
        }
    }
}
