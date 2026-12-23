#![allow(clippy::unwrap_used)]

use homepanel_agent::work::WorkBoard;

#[test]
fn disruptive_work_only_runs_alone() {
    let board = WorkBoard::default();
    let disk = board.begin("preparing a disk").unwrap();
    let stack = board.begin("starting a stack").unwrap();

    assert!(board.begin_disruptive("restarting the server").is_err());
    drop(disk);
    assert!(board.begin_disruptive("restarting the server").is_err());
    drop(stack);
    let restart = board.begin_disruptive("restarting the server").unwrap();
    assert!(board.begin("preparing a disk").is_err());
    assert!(board.begin_disruptive("installing updates").is_err());
    drop(restart);

    assert!(board.begin("preparing a disk").is_ok());
}
