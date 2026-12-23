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

#[test]
fn a_program_cannot_report_to_the_service_manager_as_the_agent() {
    let test = std::env::current_exe().unwrap();
    let arguments = [
        "--exact",
        "prints_the_notify_socket",
        "--ignored",
        "--nocapture",
    ];
    let output = std::process::Command::new(test)
        .args(arguments)
        .env("NOTIFY_SOCKET", "/run/example")
        .output()
        .unwrap();

    let printed = String::from_utf8(output.stdout).unwrap();
    assert!(printed.contains("[unset]"), "{printed}");
}

#[test]
#[ignore = "run by the test above, with the variable set"]
fn prints_the_notify_socket() {
    let script = "echo \"[${NOTIFY_SOCKET-unset}]\"";

    print!("{}", command::run("sh", &["-c", script], LIMIT).unwrap());
}
