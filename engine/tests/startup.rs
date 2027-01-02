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

/// Runs a project with one scene, `world.tscn`, and returns what it reports.
fn failure(name: &str, settings: &str, scene: &str) -> String {
    let folder = std::env::temp_dir().join(format!("gdsuite-engine-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let settings =
        format!("config_version=5\n[application]\nrun/main_scene=\"res://world.tscn\"\n{settings}");
    std::fs::write(folder.join("project.godot"), settings).unwrap();
    std::fs::write(
        folder.join("world.tscn"),
        format!("[gd_scene format=3]\n{scene}"),
    )
    .unwrap();
    std::fs::write(
        folder.join("world.gd"),
        "extends Node\nfunc _ready():\n\tshow()\n\tprinterr(\"went on\")\n\
         func show():\n\tprint_orphan_nodes()\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_gdsuite-engine"))
        .arg("--path")
        .arg(&folder)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(!output.status.success());
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn what_is_unsupported_stops_with_an_error() {
    let world = "[node name=\"World\" type=\"Node\"]\n";
    let error = failure("setting", "run/main_loop_type=\"Mine\"\n", world);
    assert!(
        error.contains("unsupported value of the project setting application/run/main_loop_type"),
        "{error}"
    );
    let error = failure("class", "", "[node name=\"World\" type=\"Label\"]\n");
    assert!(error.contains("Label"), "{error}");
    let error = failure(
        "property",
        "",
        &format!("{world}editor_description = \"text\"\n"),
    );
    assert!(error.contains("editor_description"), "{error}");
    let itself = "[ext_resource type=\"PackedScene\" path=\"res://world.tscn\" id=\"1\"]\n";
    let error = failure("cycle", "", &format!("{itself}{world}"));
    assert!(error.contains("it needs itself"), "{error}");
    // Inside a function too, where an error of the script would go on.
    let script = "[ext_resource type=\"Script\" path=\"res://world.gd\" id=\"1\"]\n";
    let error = failure(
        "method",
        "",
        &format!("{script}{world}script = ExtResource(\"1\")\n"),
    );
    assert!(
        error.contains("print_orphan_nodes() is unsupported") && !error.contains("went on"),
        "{error}"
    );
}

/// What can't be saved stops the project, and leaves the file that was there.
#[test]
fn a_refused_save_keeps_the_file() {
    let folder = std::env::temp_dir().join(format!("gdsuite-engine-saves-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let write = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
    write(
        "project.godot",
        "config_version=5\n[application]\nrun/main_scene=\"res://world.tscn\"\n",
    );
    write(
        "world.tscn",
        "[gd_scene format=3]\n[ext_resource type=\"Script\" path=\"res://world.gd\" id=\"1\"]\n\
         [node name=\"World\" type=\"Node\"]\nscript = ExtResource(\"1\")\n",
    );
    let run = |lines: &str| {
        write(
            "world.gd",
            &format!(
                "extends Node\nclass Inner extends Resource:\n\tpass\nfunc _ready():\n\
                 \tvar it := Resource.new()\n{lines}\tprinterr(\"went on\")\n"
            ),
        );
        let output = Command::new(env!("CARGO_BIN_EXE_gdsuite-engine"))
            .arg("--path")
            .arg(&folder)
            .output()
            .unwrap();
        let error = String::from_utf8(output.stderr).unwrap();
        (output.status.success(), error)
    };
    for (name, value, why) in [
        ("kept.tres", "Inner.new()", "inner class"),
        ("kept.res", "Inner.new()", "inner class"),
        ("kept.tres", "self", "(Node) is unsupported"),
    ] {
        write(name, "before");
        // Writing step by step would already have put the first value in the file.
        let (done, error) = run(&format!(
            "\tit.set_meta(\"a\", \"text\")\n\tit.set_meta(\"b\", {value})\n\
             \tResourceSaver.save(it, \"res://{name}\")\n"
        ));
        assert!(!done && !error.contains("went on"), "{error}");
        assert!(error.contains(why), "{error}");
        assert_eq!(std::fs::read(folder.join(name)).unwrap(), b"before");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn replay_draws_the_last_frame() {
    let save = std::env::temp_dir().join(format!("gdsuite-engine-replay-{}", std::process::id()));
    let replay = |actions: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_gdsuite-engine"))
            .args(["--replay", "conformance/relay"])
            .arg(&save)
            .args(actions)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        let frame = std::fs::read(save.join("frame.ppm")).unwrap();
        let pixels = frame[frame.len() - 320 * 180 * 3..].to_vec();
        move |x: usize, y: usize| {
            let at = (y * 320 + x) * 3;
            u32::from_be_bytes([0, pixels[at], pixels[at + 1], pixels[at + 2]])
        }
    };
    let start = replay(&[]);
    assert_eq!(start(40, 90), 0x64ebcb);
    let mut actions = vec!["ui_right"; 6];
    actions.extend(["ui_up"; 2]);
    actions.extend(["ui_right"; 6]);
    actions.extend(["ui_down"; 2]);
    let end = replay(&actions);
    assert_eq!(end(260, 90), 0x64ebcb);
    assert_eq!(end(60, 90), 0xffdb75);
    assert_eq!(end(11, 8), 0xffdb75);
    assert_eq!(
        std::fs::read_to_string(save.join("relay.txt")).unwrap(),
        "260,90,1"
    );
    std::fs::remove_dir_all(&save).unwrap();
}
