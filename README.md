# sandtable

A falling-sand toy: every cell of the grid holds one material, and sand, water, oil, lava, fire and plants act on each other through simple local rules. It is a Rust library, a command-line tool that draws in the terminal, and a small WebAssembly player, with no third-party crates.

## Example

The `layers` scene drops sand, water and oil stacked in the wrong order. They sort themselves out, and then the whole world goes to sleep:

```
$ sandtable-cli --headless --scene layers --size 480x320 --frames 3000
scene layers, 480x320 cells, seed 1, 3000 frames
time  578.3 ms total, 0.193 ms average, 2.378 ms slowest
awake 0 of 600 chunks
empty  109922
stone   11678
sand    11520
water   10240
oil     10240
wood        0
fire        0
smoke       0
steam       0
lava        0
plant       0
```

The times are from one run on an Apple M4, and will differ on your machine. The counts depend only on the options.

## Run it

```
cargo run --release
cargo run --release -- --scene forge --seed 3
cargo run --release -- --headless --frames 1000
cargo run --release -- --help
cargo test
```

Drawing needs a terminal with 24-bit colour, at least 120 columns by 40 rows at the default size. Press Enter to quit.

| Option | Meaning |
| --- | --- |
| `--scene NAME` | `cavern` (default), `layers`, `forge` or `blank` |
| `--seed N` | random seed (default 1) |
| `--frames N` | stop after N frames |
| `--size WxH` | world size in cells, from 32x32 to 1000x1000 |
| `--headless` | do not draw; print timing and material counts |

The terminal version only plays scenes. Painting is in the web version.

### Web version

Build the module and copy it next to the page:

```
cargo build --release --lib --target wasm32-unknown-unknown && cp target/wasm32-unknown-unknown/release/sandtable.wasm web/
```

If the target is missing, add it with `rustup target add wasm32-unknown-unknown`. Then serve the folder, for example with `python3 -m http.server -d web`, and open http://localhost:8000.

Pick a material and drag to paint. Reset rebuilds the opening scene, and Clear empties the world and turns off its taps. The line below the picture counts filled cells and awake chunks. If your system asks for reduced motion, the page starts paused.

## How it works

Each frame visits the awake cells from the bottom row to the top, each row in a random direction. A cell moves at most once a frame.

- **Sand** falls, slides down slopes, and sinks through water and oil.
- **Water, oil and lava** fall, then run along their row towards the nearest drop, so they level out. Oil floats on water. Lava is slower.
- **Lava and water** turn into stone and steam where they touch. Lava also lights fuel beside it.
- **Oil, wood and plants** burn once lit and spread the fire. Oil catches fastest and wood burns longest. Oil only catches next to air, so a slick burns from the surface down.
- **Fire** drifts up and dies out. Water puts it out, along with burning wood and plants.
- **Smoke and steam** rise and fade. Some steam turns back into water.
- **Plants** grow upwards when they touch standing water, using one cell of water for each new cell.
- **Stone** never moves. Neither do wood and plants.

**Sleeping chunks.** The world is split into chunks of 16x16 cells. Each chunk remembers the smallest rectangle around the cells that might still act, and only that rectangle is visited. When a cell changes, it wakes its neighbours, and also any liquid along the row that could now reach a new gap. A chunk with nothing left to do costs almost nothing.

**Light.** Lava, flames and the open shafts of the cave feed a light map with one sample per 4x4 cells. Light spreads from sample to sample, loses more in rock than in air, and tints whatever it reaches. Drawing never changes the simulation.

**Steady scenes.** Taps and drains keep `cavern` running. In that scene, stone made by lava slowly wears away and overgrown plants wither. A test runs it for 36,000 frames, ten minutes at 60 frames a second, and checks that it neither fills up nor dies out.

**Repeatable.** Random choices are computed from the seed, the frame number and the cell's position, so the same seed and options always give the same world.

The tests check, among other things, that sleeping gives exactly the same world as visiting every cell, that sand, water and oil are neither lost nor created when nothing reacts, and that water levels out completely.

## Limits

- This is a toy, not a physics engine. There is no pressure, so water does not rise up the far side of a U-shaped pipe, and there is no temperature.
- In the browser, drawing costs more than simulating. With the opening scene a frame, light and all, took 3.9 ms on average over 1,500 frames in Node 26 on an Apple M4. After painting oil over the whole picture, 99 of 100 frames took under 7 ms in that run; on a busy machine it was nearer 11 ms.
- It runs on one thread.
- Scenes are built in. There is no way to save or load a world.
- The web version has a fixed 480x320 world, drawn at 960x640, and always opens with `cavern`.

## License

MIT. See [LICENSE](LICENSE).

Built with Claude Code.
