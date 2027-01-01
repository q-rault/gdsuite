use std::process::Command;

#[test]
fn reentry_precedes_transform_restore_and_deferred_work_precedes_deletion() {
    let output = Command::new(env!("CARGO_BIN_EXE_gdsuite-engine"))
        .args(["--path", "conformance/mutations", "--", "3"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let trace = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        trace.lines().collect::<Vec<_>>(),
        [
            "enter Carrier (-2.0, 9.0)",
            "enter A (-1.0, 9.0)",
            "enter B (-2.0, 10.0)",
            "ready A",
            "ready B",
            "ready Carrier",
            "first B",
            "exit B (-2.0, 10.0)",
            "exit A (-1.0, 9.0)",
            "exit Carrier (-2.0, 9.0)",
            "enter Carrier (12.0, 5.0)",
            "enter A (13.0, 5.0)",
            "enter B (12.0, 6.0)",
            "report (-13.0, 6.0) (-2.0, 9.0) false",
            "shifted (1.0, 10.0)",
            "exit B (1.0, 11.0)",
            "exit A (2.0, 10.0)",
            "exit Carrier (1.0, 10.0)",
            "enter Carrier (-13.0, 14.0)",
            "enter A (-12.0, 14.0)",
            "enter B (-13.0, 15.0)",
            "queued true",
            "report (-10.0, 7.0) (-13.0, 14.0) true",
            "exit B (-13.0, 15.0)",
            "exit A (-12.0, 14.0)",
            "exit Carrier (-13.0, 14.0)"
        ]
    );
}

#[test]
fn all_nodes_enter_before_any_ready_and_siblings_keep_scene_order() {
    let output = Command::new(env!("CARGO_BIN_EXE_gdsuite-engine"))
        .args(["--path", "conformance/node2d", "--", "0"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let trace = String::from_utf8(output.stdout).unwrap();
    let callbacks: Vec<_> = trace
        .lines()
        .filter(|line| !line.starts_with("reset "))
        .collect();
    assert_eq!(
        callbacks,
        [
            "enter World (10.0, -2.0)",
            "enter Rig (6.0, 7.0)",
            "enter Tip (7.0, 11.0)",
            "enter Marker (10.0, -1.0)",
            "ready Tip (1.0, 4.0) (7.0, 12.0)",
            "ready Rig (-4.0, 9.0) (6.0, 8.0)",
            "ready Marker (0.0, 1.0) (10.0, 0.0)",
            "ready World (10.0, -1.0) (10.0, -1.0)",
        ]
    );
}

#[test]
fn rejects_out_of_range_input_before_execution() {
    let output = Command::new(env!("CARGO_BIN_EXE_gdsuite-engine"))
        .args(["--path", "conformance/node2d", "--", "100000"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("coordinate outside supported range"));
}
