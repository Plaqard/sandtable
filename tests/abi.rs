//! Drives the browser interface natively. Its state is per thread, and each
//! test runs on its own thread, so the tests do not disturb one another.

use sandtable::wasm::*;
use sandtable::{Toy, FRAME_H, FRAME_W};

#[test]
fn calls_before_init_work() {
    assert_eq!((width(), height()), (960, 640));
    pointer(10, 10, 1);
    action(11);
    tick();
    assert!(!frame_ptr().is_null());
    assert!(stat(0) > 0.0);
}

#[test]
fn thousands_of_ticks_with_wild_input() {
    init(7);
    let buffer = frame_ptr();
    assert_eq!(stat(2), 600.0);
    let odd = [i32::MIN, -5000, -1, 0, 1, 479, 959, 960, 9999, i32::MAX];
    for i in 0..3000usize {
        let (x, y) = (odd[i % 10], odd[i / 7 % 10]);
        pointer(x, y, u32::from(i % 13 != 0));
        if i % 5 == 0 {
            pointer((i * 7 % 960) as i32, (i * 3 % 640) as i32, 1);
        }
        if i % 50 == 0 {
            action([10, 11, 12, 13, 14, 15, 16, 17, 18, 99, u32::MAX][i / 50 % 11]);
        }
        if i % 1200 == 1199 {
            action((i / 1200 % 2) as u32);
        }
        tick();
        assert!(stat(1) <= stat(2));
    }
    init(8);
    assert_eq!(frame_ptr(), buffer, "the framebuffer must not move");
    assert_eq!(stat(77), 0.0);
}

#[test]
fn clear_empties_and_reset_restores() {
    init(3);
    let start = stat(0);
    action(1);
    assert_eq!(stat(0), 0.0);
    for _ in 0..100 {
        tick();
    }
    assert_eq!((stat(0), stat(1)), (0.0, 0.0));
    action(0);
    assert_eq!(stat(0), start);
}

#[test]
fn fast_strokes_are_continuous() {
    let mut toy = Toy::new(1);
    toy.clear();
    toy.action(16);
    toy.pointer(20, 40, true);
    toy.pointer(440, 200, true);
    for x in 10..=220 {
        let y = 20 + (x - 10) * 80 / 210; // two framebuffer pixels per cell
        assert_eq!(toy.world.get(x, y), sandtable::Material::Stone);
    }
    // Lifting the pointer ends the stroke.
    toy.pointer(0, 0, false);
    toy.pointer(20, 300, true);
    assert_eq!(toy.world.get(100, 100), sandtable::Material::Empty);
}

#[test]
fn framebuffer_is_opaque_and_doubled() {
    let mut toy = Toy::new(1);
    toy.tick();
    assert_eq!(toy.pixels().len(), FRAME_W * FRAME_H * 4);
    assert!(toy.pixels().chunks(4).all(|p| p[3] == 255));

    // Without heat there are no embers, which are drawn finer than a cell.
    toy.clear();
    for id in 10..13 {
        toy.action(id);
        toy.pointer(id as i32 * 60 - 500, 100, true);
        toy.tick();
    }
    let px = toy.pixels();
    let at = |x: usize, y: usize| &px[(y * FRAME_W + x) * 4..][..4];
    for y in (0..FRAME_H).step_by(2) {
        for x in (0..FRAME_W).step_by(2) {
            assert_eq!(at(x, y), at(x + 1, y));
            assert_eq!(at(x, y), at(x + 1, y + 1));
        }
    }
}
