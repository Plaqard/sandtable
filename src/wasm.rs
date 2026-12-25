//! The C ABI used by the browser player.
//!
//! The names are exported unmangled only on wasm. On a native target an
//! unmangled `stat` would replace libc's `stat` for the whole process.
//!
//! State lives in a thread-local, so no `unsafe` is needed. Every call sets the
//! toy up first if `init` has not been called.

use crate::toy::{Toy, FRAME_H, FRAME_W};
use std::cell::RefCell;

const DEFAULT_SEED: u32 = 1;

thread_local! {
    static TOY: RefCell<Option<Toy>> = const { RefCell::new(None) };
}

fn with<T>(f: impl FnOnce(&mut Toy) -> T) -> T {
    TOY.with_borrow_mut(|slot| f(slot.get_or_insert_with(|| Toy::new(DEFAULT_SEED))))
}

/// Set up or reset the scene. Leaves `frame_ptr` unchanged after the first call.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn init(seed: u32) {
    TOY.with_borrow_mut(|slot| match slot {
        Some(toy) => toy.reset(seed),
        None => *slot = Some(Toy::new(seed)),
    });
}

/// Advance one frame and redraw.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn tick() {
    with(Toy::tick)
}

/// RGBA8, row-major, `width() * height() * 4` bytes.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn frame_ptr() -> *const u8 {
    with(|t| t.pixels().as_ptr())
}

#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn width() -> u32 {
    FRAME_W as u32
}

#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn height() -> u32 {
    FRAME_H as u32
}

/// Pointer in framebuffer pixels; `down` is nonzero while pressed.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn pointer(x: i32, y: i32, down: u32) {
    with(|t| t.pointer(x, y, down != 0))
}

/// 0 reset, 1 clear, 10..=18 choose a brush; anything else is ignored.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn action(id: u32) {
    with(|t| t.action(id))
}

/// 0 non-empty cells, 1 awake chunks, 2 total chunks; otherwise 0.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn stat(id: u32) -> f32 {
    with(|t| match id {
        0 => t.world.cells().len() as f32 - t.world.count(crate::Material::Empty) as f32,
        1 => t.world.awake_chunks() as f32,
        2 => t.world.total_chunks() as f32,
        _ => 0.0,
    })
}
