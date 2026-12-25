use crate::material::Material;
use crate::render::Renderer;
use crate::scene::{self, Scene};
use crate::world::World;

pub const WORLD_W: usize = 480;
pub const WORLD_H: usize = 320;
const SCALE: usize = 2;
const WARM_UP: u32 = 240;
pub const FRAME_W: usize = WORLD_W * SCALE;
pub const FRAME_H: usize = WORLD_H * SCALE;

/// The interactive demo: a scene, a brush and an RGBA framebuffer.
pub struct Toy {
    pub world: World,
    scene: Scene,
    seed: u32,
    brush: Material,
    /// Last pointer position in world cells while pressed.
    pointer: Option<(i32, i32)>,
    renderer: Renderer,
    pixels: Vec<u8>,
}

impl Toy {
    pub fn new(seed: u32) -> Self {
        let mut toy = Toy {
            world: World::new(WORLD_W, WORLD_H, seed),
            scene: Scene::default(),
            seed,
            brush: Material::Sand,
            pointer: None,
            renderer: Renderer::default(),
            pixels: vec![255; FRAME_W * FRAME_H * 4],
        };
        toy.reset(seed);
        toy
    }

    /// Rebuild the opening scene. The framebuffer stays at the same address.
    pub fn reset(&mut self, seed: u32) {
        self.seed = seed;
        if let Some((world, scene)) = scene::build(scene::NAMES[0], WORLD_W, WORLD_H, seed) {
            self.world = world;
            self.scene = scene;
        }
        // Start with the streams already running.
        for _ in 0..WARM_UP {
            self.scene.run(&mut self.world);
            self.world.step();
        }
        self.renderer = Renderer::default();
        self.draw();
    }

    /// Empty the world and turn off the scene's taps.
    pub fn clear(&mut self) {
        self.world = World::new(WORLD_W, WORLD_H, self.seed);
        self.scene = Scene::default();
        self.renderer = Renderer::default();
        self.draw();
    }

    pub fn tick(&mut self) {
        if let Some(p) = self.pointer {
            self.stroke(p, p); // Holding still keeps pouring.
        }
        self.scene.run(&mut self.world);
        self.world.step();
        self.draw();
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Pointer position in framebuffer pixels; any value is allowed.
    pub fn pointer(&mut self, x: i32, y: i32, down: bool) {
        if !down {
            self.pointer = None;
            return;
        }
        // Far-away points are pulled in so a stroke never has many steps.
        let cell = |v: i32, max: usize| v.div_euclid(SCALE as i32).clamp(-64, max as i32 + 64);
        let p = (cell(x, WORLD_W), cell(y, WORLD_H));
        self.stroke(self.pointer.unwrap_or(p), p);
        self.pointer = Some(p);
    }

    pub fn action(&mut self, id: u32) {
        self.brush = match id {
            0 => return self.reset(self.seed),
            1 => return self.clear(),
            10 => Material::Sand,
            11 => Material::Water,
            12 => Material::Oil,
            13 => Material::Fire,
            14 => Material::Lava,
            15 => Material::Plant,
            16 => Material::Stone,
            17 => Material::Empty,
            18 => Material::Wood,
            _ => return,
        };
    }

    /// Stamp the brush at every cell along a line.
    fn stroke(&mut self, from: (i32, i32), to: (i32, i32)) {
        let (radius, one_in) = match self.brush {
            Material::Stone | Material::Wood => (6, 1),
            Material::Plant => (2, 1),
            Material::Empty => (12, 1),
            Material::Fire => (8, 4),
            _ => (10, 4),
        };
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let steps = dx.abs().max(dy.abs()).max(1);
        for i in 0..=steps {
            let (x, y) = (from.0 + dx * i / steps, from.1 + dy * i / steps);
            self.world.paint_disc(x, y, radius, self.brush, one_in);
        }
    }

    fn draw(&mut self) {
        let colours = self.renderer.render(&self.world);
        let stride = FRAME_W * 4;
        for (row, block) in colours
            .chunks_exact(WORLD_W)
            .zip(self.pixels.chunks_exact_mut(stride * SCALE))
        {
            let (first, rest) = block.split_at_mut(stride);
            for (c, px) in row.iter().zip(first.chunks_exact_mut(4 * SCALE)) {
                px.copy_from_slice(&[c[0], c[1], c[2], 255, c[0], c[1], c[2], 255]);
            }
            rest.copy_from_slice(first);
        }
        self.renderer.draw_embers(&mut self.pixels, FRAME_W, SCALE);
    }
}
