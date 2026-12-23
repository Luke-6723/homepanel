#![allow(clippy::unwrap_used)]

use std::time::Duration;

use homepanel_agent::command;

const LIMIT: Duration = Duration::from_secs(5);

#[test]
fn output_and_the_tools_own_error_are_returned() {
    assert_eq!(command::run("echo", &["$HOME"], LIMIT).unwrap(), "$HOME\n");

    let error = command::run("ls", &["/nonexistent"], LIMIT).unwrap_err();
    assert!(error.contains("No such file or directory"), "{error}");
}

#[test]
fn a_check_that_fails_keeps_everything_it_printed() {
    let script = "echo found; echo summary >&2; exit 1";

    let report = command::run_check("sh", &["-c", script], LIMIT).unwrap();

    assert_eq!(report, "found\n\nsummary\n");
}

#[test]
fn a_program_that_hangs_is_stopped() {
    let error = command::run("sleep", &["60"], Duration::from_millis(100)).unwrap_err();

    assert!(error.contains("did not finish"), "{error}");
}

#[test]
fn input_reaches_the_program_and_then_ends() {
    let printed = command::run_with_input("cat", &[], b"secret\n", LIMIT).unwrap();
    assert_eq!(printed, "secret\n");

    let error = command::run_with_input("cat", &[], &[b'a'; 5000], LIMIT).unwrap_err();
    assert!(error.contains("too long"), "{error}");
}
