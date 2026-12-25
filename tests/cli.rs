use std::process::{Command, Output, Stdio};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sandtable-cli"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn help_and_headless_succeed() {
    let help = run(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--headless"));

    let out = run(&["--headless", "--frames", "20", "--size", "64x48"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("64x48") && text.contains("sand"));
    assert!(run(&["--headless", "--frames", "0"]).status.success());
}

#[test]
fn bad_input_is_a_clear_error() {
    for args in [
        &["--scene", "moon"][..],
        &["--scene"],
        &["--seed", "-1"],
        &["--frames", "many"],
        &["--size", "0x10"],
        &["--size", "99999x99999"],
        &["--size", "wide"],
        &["--wat"],
    ] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stderr).starts_with("error: "));
    }
}

#[test]
fn drawing_restores_the_cursor() {
    let out = run(&["--frames", "4", "--size", "40x33"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains('\u{2580}'));
    assert!(text.find("\x1b[?25l") < text.rfind("\x1b[?25h"));
}
