use sandtable::{scene, Material, World};
use Material::*;

fn fill(w: &mut World, x: std::ops::Range<i32>, y: std::ops::Range<i32>, m: Material) {
    for yy in y {
        for xx in x.clone() {
            w.set(xx, yy, m);
        }
    }
}

fn run(w: &mut World, frames: u32) {
    for _ in 0..frames {
        w.step();
    }
}

fn counts(w: &World) -> [u32; Material::COUNT] {
    Material::ALL.map(|m| w.count(m))
}

/// The running totals must agree with the grid.
fn check_counts(w: &World) {
    for m in Material::ALL {
        let real = w.cells().iter().filter(|c| c.mat == m).count() as u32;
        assert_eq!(w.count(m), real, "count of {m:?}");
    }
}

/// Step until nothing is awake; panics if that takes longer than `limit`.
fn settle(w: &mut World, limit: u32) {
    for _ in 0..limit {
        if w.awake_chunks() == 0 {
            return;
        }
        w.step();
    }
    panic!("still awake after {limit} frames");
}

/// Mean row of a material (larger is lower down).
fn mean_y(w: &World, m: Material) -> f64 {
    let (mut sum, mut n) = (0, 0);
    for (i, c) in w.cells().iter().enumerate() {
        if c.mat == m {
            sum += i / w.width();
            n += 1;
        }
    }
    sum as f64 / n as f64
}

#[test]
fn inert_materials_are_conserved_every_frame() {
    for seed in 0..5 {
        let mut w = World::new(90, 70, seed);
        fill(&mut w, 30..60, 40..43, Stone);
        fill(&mut w, 10..80, 2..12, Sand);
        fill(&mut w, 10..80, 14..24, Water);
        fill(&mut w, 10..80, 26..36, Oil);
        let before = counts(&w);
        for _ in 0..800 {
            w.step();
            assert_eq!(counts(&w), before);
        }
        check_counts(&w);
    }
}

#[test]
fn sand_sinks_through_water() {
    let mut w = World::new(30, 40, 3);
    fill(&mut w, 0..30, 20..40, Water);
    fill(&mut w, 0..30, 5..10, Sand);
    settle(&mut w, 5000);
    // The grains need not lie flat, but no water may be left under any of them.
    for y in 1..40 {
        for x in 0..30 {
            assert!(!(w.get(x, y) == Water && w.get(x, y - 1) == Sand));
        }
    }
    assert_eq!((w.count(Sand), w.count(Water)), (150, 600));
}

#[test]
fn oil_ends_above_water() {
    let mut w = World::new(40, 40, 4);
    fill(&mut w, 0..40, 30..40, Oil);
    fill(&mut w, 5..35, 5..15, Water);
    settle(&mut w, 8000);
    assert!(mean_y(&w, Oil) < mean_y(&w, Water));
    for y in 1..40 {
        for x in 0..40 {
            assert!(!(w.get(x, y) == Oil && w.get(x, y - 1) == Water));
        }
    }
}

#[test]
fn water_levels_out_completely() {
    for seed in 0..10 {
        // Wider than one chunk row, and the amount does not fill whole rows.
        let mut w = World::new(200, 60, seed);
        fill(&mut w, 0..20, 5..58, Water);
        let n = w.count(Water);
        settle(&mut w, 8000);
        let full = (n / 200) as i32;
        for y in 0..60 {
            let row = (0..200).filter(|&x| w.get(x, y) == Water).count() as u32;
            let expect = match 59 - y {
                d if d < full => 200,
                d if d == full => n % 200,
                _ => 0,
            };
            assert_eq!(row, expect, "seed {seed}, row {y}");
        }
    }
}

#[test]
fn far_away_water_notices_an_opened_drain() {
    // Settled water on a shelf; the hole opens many sleeping chunks away.
    let mut w = World::new(200, 40, 1);
    fill(&mut w, 0..200, 20..22, Stone);
    fill(&mut w, 0..4, 19..20, Water);
    run(&mut w, 5);
    settle(&mut w, 100);
    fill(&mut w, 190..191, 20..22, Empty);
    settle(&mut w, 1000);
    let below = (0..200).filter(|&x| w.get(x, 39) == Water).count();
    assert_eq!(below, 4);
}

#[test]
fn lava_and_water_make_stone_and_steam() {
    let mut w = World::new(40, 40, 5);
    fill(&mut w, 0..40, 30..40, Water);
    fill(&mut w, 15..25, 5..10, Lava);
    let mut steamed = false;
    for _ in 0..600 {
        w.step();
        steamed |= w.count(Steam) > 0;
    }
    assert!(steamed);
    assert!(w.count(Stone) > 0);
    // Each stone was one lava cell and used one water cell.
    assert_eq!(w.count(Stone) + w.count(Lava), 50);
    assert!(w.count(Water) < 400);
    check_counts(&w);
}

#[test]
fn fire_burns_wood_then_dies_out() {
    for seed in 0..10 {
        let mut w = World::new(50, 50, seed);
        fill(&mut w, 15..35, 30..36, Wood);
        fill(&mut w, 15..35, 28..30, Fire);
        settle(&mut w, 20_000);
        assert!(w.count(Wood) < 60, "seed {seed}: {} left", w.count(Wood));
        assert_eq!(w.count(Fire), 0);
        assert_eq!(w.count(Smoke), 0);
    }
}

#[test]
fn unlit_fuel_never_burns() {
    let mut w = World::new(40, 40, 2);
    fill(&mut w, 0..40, 30..40, Oil);
    fill(&mut w, 0..40, 10..14, Wood);
    let before = counts(&w);
    run(&mut w, 500);
    assert_eq!(counts(&w), before);
}

#[test]
fn oil_burns_while_floating_on_water() {
    let mut w = World::new(60, 40, 6);
    fill(&mut w, 0..60, 25..40, Water);
    fill(&mut w, 0..60, 20..25, Oil);
    fill(&mut w, 0..60, 18..20, Fire);
    settle(&mut w, 20_000);
    assert!(w.count(Oil) < 60);
    assert_eq!(w.count(Water), 60 * 15);
}

#[test]
fn plant_grows_only_with_water() {
    let mut dry = World::new(40, 60, 7);
    dry.set(20, 59, Plant);
    settle(&mut dry, 10);
    assert_eq!(dry.count(Plant), 1);

    let mut wet = World::new(40, 60, 7);
    fill(&mut wet, 0..40, 56..60, Water);
    wet.set(20, 59, Plant);
    run(&mut wet, 3000);
    assert!(wet.count(Plant) > 10);
    // Growth uses water one for one.
    assert_eq!(wet.count(Plant) + wet.count(Water), 160);
}

#[test]
fn a_poured_pile_has_no_left_right_bias() {
    let (mut left, mut right) = (0u32, 0u32);
    let mut lean = 0.0;
    let seeds = 60;
    for seed in 0..seeds {
        let mut w = World::new(121, 60, seed);
        for _ in 0..600 {
            w.set(60, 0, Sand);
            w.step();
        }
        settle(&mut w, 1000);
        let (mut l, mut r) = (0, 0);
        for (i, c) in w.cells().iter().enumerate() {
            if c.mat == Sand {
                l += (i % 121 < 60) as u32;
                r += (i % 121 > 60) as u32;
            }
        }
        // Each single pile is close to even as well.
        assert!(l.abs_diff(r) * 10 < l + r, "seed {seed}: {l} against {r}");
        lean += (r as f64 - l as f64).signum();
        left += l;
        right += r;
    }
    let share = f64::from(left) / f64::from(left + right);
    assert!((share - 0.5).abs() < 0.005, "left share {share}");
    assert!(f64::abs(lean) < f64::from(seeds) * 0.5, "lean {lean}");
}

#[test]
fn settled_world_sleeps_and_painting_wakes_it() {
    let (mut w, taps) = scene::build("layers", 240, 160, 1).unwrap();
    for _ in 0..6000 {
        taps.run(&mut w);
        w.step();
    }
    assert_eq!(w.awake_chunks(), 0);
    let asleep = w.cells().to_vec();
    run(&mut w, 50);
    assert!(w.cells() == asleep);

    w.paint_disc(120, 5, 3, Sand, 1);
    assert!(w.awake_chunks() > 0);
    assert!(w.awake_chunks() < w.total_chunks() / 4);
    let before = mean_y(&w, Sand);
    run(&mut w, 30);
    assert!(mean_y(&w, Sand) > before);
    settle(&mut w, 3000);
}

/// Dice are hashed from seed, frame and position, not drawn in sequence, so
/// skipping idle cells cannot change anyone's roll and the two modes are
/// directly comparable, cell for cell.
#[test]
fn sleeping_gives_exactly_the_same_world() {
    for name in ["cavern", "layers", "forge"] {
        for seed in 1..4 {
            let (mut a, taps) = scene::build(name, 170, 130, seed).unwrap();
            let mut b = a.clone();
            b.set_sleeping(false);
            let mut skipped = false;
            for f in 0..2500u32 {
                if f % 40 == 0 {
                    // Scribble with every material in turn.
                    let mat = Material::ALL[(f / 40) as usize % Material::COUNT];
                    let (x, y) = ((f * 37 % 170) as i32, (f * 11 % 130) as i32);
                    a.paint_disc(x, y, 5, mat, 1 + f / 40 % 3);
                    b.paint_disc(x, y, 5, mat, 1 + f / 40 % 3);
                }
                taps.run(&mut a);
                taps.run(&mut b);
                a.step();
                b.step();
                assert!(a.cells() == b.cells(), "{name}, seed {seed}, frame {f}");
                skipped |= a.awake_chunks() < a.total_chunks();
            }
            assert!(skipped);
            check_counts(&a);
        }
    }
}

#[test]
fn drawing_does_not_change_the_simulation() {
    let (mut a, taps) = scene::build("cavern", 240, 160, 5).unwrap();
    let mut b = a.clone();
    let mut renderer = sandtable::Renderer::default();
    for _ in 0..300 {
        for w in [&mut a, &mut b] {
            taps.run(w);
            w.step();
        }
        renderer.render(&b);
    }
    assert!(a.cells() == b.cells());
}

#[test]
fn same_seed_same_world() {
    let play = |seed| {
        let (mut w, taps) = scene::build("cavern", 240, 160, seed).unwrap();
        for _ in 0..500 {
            taps.run(&mut w);
            w.step();
        }
        w.cells().to_vec()
    };
    assert!(play(9) == play(9));
    assert!(play(9) != play(10));
}

#[test]
fn odd_sizes_and_far_coordinates_are_safe() {
    for (w, h) in [(1, 1), (17, 1), (1, 33), (32, 32), (241, 47)] {
        for name in scene::NAMES {
            let (mut world, taps) = scene::build(name, w, h, 1).unwrap();
            world.set(-1, 5, Sand);
            world.set(5, i32::MAX, Sand);
            world.paint_disc(0, 0, 9, Water, 1);
            for _ in 0..200 {
                taps.run(&mut world);
                world.step();
            }
            check_counts(&world);
        }
    }
    assert!(scene::build("nope", 10, 10, 1).is_none());
}

/// Ten minutes at 60 frames a second, at the size the browser demo uses.
#[test]
fn opening_scene_neither_fills_up_nor_dies_out() {
    let (mut w, taps) = scene::build("cavern", 480, 320, 1).unwrap();
    let mut range = [(u32::MAX, 0); Material::COUNT];
    for f in 0..36_000 {
        taps.run(&mut w);
        w.step();
        if f > 1200 {
            for (r, n) in range.iter_mut().zip(counts(&w)) {
                *r = (r.0.min(n), r.1.max(n));
            }
        }
    }
    let of = |m: Material| range[m as usize];
    assert!(of(Empty).0 > 70_000, "{:?}", of(Empty));
    for (m, least) in [(Sand, 1000), (Water, 4000), (Lava, 3000), (Plant, 400)] {
        assert!(of(m).0 > least, "{m:?} fell to {}", of(m).0);
        assert!(of(m).1 < of(m).0 * 3, "{m:?} ranges over {:?}", of(m));
    }
    assert!(of(Fire).1 > 0 && of(Steam).0 > 0);
    assert!(w.awake_chunks() > 50);
}
