//! A hostile file name never reaches the terminal raw (specs/integrations.md#file-handling).
#![cfg(unix)]

use std::process::{Command, Output};

const HOSTILE: &str = "evil\u{1b}[2J\u{202e}\nforged.mmd";

fn merlion(args: &[&str]) -> Output {
    let dir = std::env::temp_dir().join(format!("merlion-cli-names-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Command::new(env!("CARGO_BIN_EXE_merlion"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

fn assert_escaped(args: &[&str]) {
    let out = merlion(args);
    assert!(!out.status.success(), "{args:?}");
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("evil\\u{1b}"), "{args:?}: {err:?}");
    assert!(
        !err.contains(['\u{1b}', '\u{202e}']) && !err.contains("\nforged"),
        "{args:?}: {err:?}"
    );
}

#[test]
fn unreadable_input() {
    assert_escaped(&["render", HOSTILE]);
    assert_escaped(&["check", HOSTILE]);
}

#[test]
fn unwritable_output() {
    let out = format!("/dev/null/{HOSTILE}");
    assert_escaped(&["render", "-o", &out]);
}

#[test]
fn usage_error_quoting_an_argument() {
    assert_escaped(&[HOSTILE]);
}

#[test]
fn missing_batch_directory() {
    assert_escaped(&["render", "--batch", HOSTILE]);
}
