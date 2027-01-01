use std::process::Command;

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
