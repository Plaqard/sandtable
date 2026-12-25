use sandtable::{scene, Material, Renderer, World};
use std::fmt::Write as _;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HELP: &str = "\
sandtable: a falling-sand toy for the terminal

Usage: sandtable-cli [OPTIONS]

  --scene NAME   cavern (default), layers, forge or blank
  --seed N       random seed, 0 to 4294967295 (default 1)
  --frames N     stop after N frames (default: run until Enter is pressed,
                 or 600 with --headless)
  --size WxH     world size in cells, 32x32 to 1000x1000 (default 120x80,
                 or 480x320 with --headless); one column per cell, two
                 cells per terminal row
  --headless     do not draw; print timing and material counts
  -h, --help     show this help

Drawing needs a terminal with 24-bit colour. Press Enter to quit.";

struct Options {
    scene: String,
    seed: u32,
    frames: Option<u32>,
    size: Option<(usize, usize)>,
    headless: bool,
}

/// `Ok(None)` means help was asked for.
fn parse(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut o = Options {
        scene: scene::NAMES[0].into(),
        seed: 1,
        frames: None,
        size: None,
        headless: false,
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--headless" => o.headless = true,
            "--scene" => {
                o.scene = value()?;
                if !scene::NAMES.contains(&o.scene.as_str()) {
                    return Err(format!(
                        "unknown scene '{}'; choose one of: {}",
                        o.scene,
                        scene::NAMES.join(", ")
                    ));
                }
            }
            "--seed" => o.seed = number(&arg, &value()?)?,
            "--frames" => o.frames = Some(number(&arg, &value()?)?),
            "--size" => {
                let v = value()?;
                let size = v
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|(w, h)| (32..=1000).contains(w) && (32..=1000).contains(h));
                if size.is_none() {
                    return Err(format!(
                        "bad size '{v}'; expected WxH from 32x32 to 1000x1000, such as 120x80"
                    ));
                }
                o.size = size;
            }
            _ => return Err(format!("unknown option '{arg}'")),
        }
    }
    Ok(Some(o))
}

fn number(option: &str, text: &str) -> Result<u32, String> {
    text.parse()
        .map_err(|_| format!("{option} needs a whole number from 0 to 4294967295, not '{text}'"))
}

fn main() -> ExitCode {
    // `args` would panic on arguments that are not valid Unicode.
    let args = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned());
    let options = match parse(args) {
        Ok(Some(o)) => o,
        Ok(None) => return finish(writeln!(io::stdout(), "{HELP}")),
        Err(e) => {
            let _ = writeln!(io::stderr(), "error: {e}\nTry --help.");
            return ExitCode::from(2);
        }
    };
    let default_size = if options.headless {
        (480, 320)
    } else {
        (120, 80)
    };
    let (w, h) = options.size.unwrap_or(default_size);
    let Some((world, taps)) = scene::build(&options.scene, w, h, options.seed) else {
        return ExitCode::from(2); // `parse` has already checked the name.
    };
    finish(if options.headless {
        headless(world, &taps, &options)
    } else {
        draw(world, &taps, options.frames)
    })
}

/// A closed pipe (`| head`) is a normal way to stop.
fn finish(result: io::Result<()>) -> ExitCode {
    match result {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            let _ = writeln!(io::stderr(), "error: {e}");
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}

fn headless(mut world: World, taps: &scene::Scene, o: &Options) -> io::Result<()> {
    let frames = o.frames.unwrap_or(600);
    let start = Instant::now();
    let mut slowest = Duration::ZERO;
    for _ in 0..frames {
        let t = Instant::now();
        taps.run(&mut world);
        world.step();
        slowest = slowest.max(t.elapsed());
    }
    let total = start.elapsed().as_secs_f64() * 1e3;

    let mut out = io::stdout().lock();
    writeln!(
        out,
        "scene {}, {}x{} cells, seed {}, {} frames",
        o.scene,
        world.width(),
        world.height(),
        o.seed,
        frames
    )?;
    writeln!(
        out,
        "time  {total:.1} ms total, {:.3} ms average, {:.3} ms slowest",
        total / f64::from(frames.max(1)),
        slowest.as_secs_f64() * 1e3
    )?;
    writeln!(
        out,
        "awake {} of {} chunks",
        world.awake_chunks(),
        world.total_chunks()
    )?;
    for m in Material::ALL {
        writeln!(out, "{:<6}{:>7}", m.name(), world.count(m))?;
    }
    Ok(())
}

fn draw(mut world: World, taps: &scene::Scene, frames: Option<u32>) -> io::Result<()> {
    let quit = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&quit);
    std::thread::spawn(move || {
        // End of input (say, `< /dev/null`) is not a request to stop.
        if matches!(io::stdin().lock().read_line(&mut String::new()), Ok(n) if n > 0) {
            flag.store(true, Ordering::Relaxed);
        }
    });

    let mut out = io::stdout().lock();
    write!(out, "\x1b[?25l\x1b[2J")?;
    let result = animate(&mut world, taps, frames, &quit, &mut out);
    let restored = writeln!(out, "\x1b[0m\x1b[?25h").and_then(|()| out.flush());
    result.and(restored)
}

fn animate(
    world: &mut World,
    taps: &scene::Scene,
    frames: Option<u32>,
    quit: &AtomicBool,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut renderer = Renderer::default();
    let mut text = String::new();
    let mut due = Instant::now();
    let mut n = 0;
    while !quit.load(Ordering::Relaxed) && frames.is_none_or(|f| n < f) {
        taps.run(world);
        world.step();
        n = n.saturating_add(1);
        // 60 steps a second, drawn at 30.
        if n % 2 == 0 || Some(n) == frames {
            text.clear();
            compose(renderer.render(world), world.width(), &mut text);
            out.write_all(text.as_bytes())?;
            out.flush()?;
        }
        due += Duration::from_micros(16_667);
        match due.checked_duration_since(Instant::now()) {
            Some(wait) => std::thread::sleep(wait),
            None => due = Instant::now(),
        }
    }
    Ok(())
}

/// Two cells per character: the upper half block's foreground and background.
fn compose(colours: &[[u8; 3]], width: usize, text: &mut String) {
    text.push_str("\x1b[H");
    for (i, rows) in colours.chunks(width * 2).enumerate() {
        if i > 0 {
            text.push_str("\r\n");
        }
        let (top, bottom) = rows.split_at(width);
        let (mut fg, mut bg) = (None, None);
        for (x, &a) in top.iter().enumerate() {
            let b = bottom.get(x).copied().unwrap_or([12, 15, 18]);
            // Writing to a String cannot fail.
            if fg != Some(a) {
                let _ = write!(text, "\x1b[38;2;{};{};{}m", a[0], a[1], a[2]);
                fg = Some(a);
            }
            if bg != Some(b) {
                let _ = write!(text, "\x1b[48;2;{};{};{}m", b[0], b[1], b[2]);
                bg = Some(b);
            }
            text.push('\u{2580}');
        }
        text.push_str("\x1b[0m");
    }
}
