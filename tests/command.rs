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
fn a_program_that_hangs_is_stopped() {
    let error = command::run("sleep", &["60"], Duration::from_millis(100)).unwrap_err();

    assert!(error.contains("did not finish"), "{error}");
}
