//! Opening a scene: the preview process, its socket and the window's first state.

use crate::*;

impl Workbench {
    pub(crate) fn open(options: Options, window: &mut Window, cx: &mut Context<Self>) -> Result<Self, String> {
        verify::mark("editor");
        let original = std::fs::read(&options.document).map_err(|error| error.to_string())?;
        let copied = std::fs::read(options.preview.join(&options.scene))
            .map_err(|error| error.to_string())?;
        if original != copied {
            return Err("La scène a changé pendant la préparation de la prévisualisation.".into());
        }
        let mut files = files::Files::open(&options.document, Path::new(&options.scene));
        let recovery = recovery::Recovery::open(options.verify.is_some(), files.root());
        let document = Document::open(options.document)?;
        let breakpoints = tabs::breakpoints(tabs::session_path(options.verify.is_some()).as_deref(), &files);
        let tabs = tabs::Tabs::open(tabs::session_path(options.verify.is_some()), &options.scene, &files);
        let (view, layer) = unsafe {
            let view: Retained<AnyObject> = msg_send![class!(NSView), new];
            let layer: Retained<AnyObject> = msg_send![class!(CALayer), new];
            let gravity = objc2_foundation::NSString::from_str("resize");
            let _: () = msg_send![&*layer, setContentsGravity: &*gravity];
            // Godot leaves alpha at zero behind the sky. The 3D view is always opaque.
            let _: () = msg_send![&*layer, setOpaque: true];
            let _: () = msg_send![&*view, setLayer: &*layer];
            let _: () = msg_send![&*view, setWantsLayer: true];
            (view, Layer(layer))
        };
        let native = unsafe { NativeView::new(NonNull::from(&*view).cast(), window, cx) }
            .map_err(|error| error.to_string())?;
        let (events, mut updates) = mpsc::unbounded();
        let output = output::Output::new(&options.preview);
        let stream = output.stream.clone();
        let verify_pixels = options.verify.is_some() && !options.modes.canvas && !options.modes.start && !options.modes.session;
        let engine = revival::start_engine(
            &options.godot,
            &options.preview,
            &options.scene,
            Layer(layer.0.clone()),
            stream,
            events.clone(),
            Some(revival::FirstFrame { varied: verify_pixels }),
        )
        .map_err(|error| error.to_string())?;
        verify::mark("connected");

        cx.spawn_in(window, async move |entity, cx| {
            let mut shown_status = String::new();
            while let Some(update) = updates.next().await {
                let _ = cx.update(|window, cx| {
                    let pick = entity
                        .update(cx, |this, cx| {
                            let pick = this.receive(update, cx);
                            this.release_held(window, cx);
                            pick
                        })
                        .ok()
                        .flatten();
                    // Each new status message gets a moment on screen in a demo.
                    if demo::recording()
                        && let Ok(status) = entity.update(cx, |this, _| this.status.clone())
                        && status != shown_status
                    {
                        window.draw(cx).clear(cx);
                        demo::frame(window, 900, None);
                        shown_status = status;
                    }
                    if entity
                        .update(cx, |this, _| {
                            this.test.step
                                == if this.modes.keys {
                                    13
                                } else if this.modes.values {
                                    10
                                } else if this.modes.tracks {
                                    19
                                } else if this.modes.clips {
                                    20
                                } else if this.modes.player {
                                    7
                                } else if this.modes.bezier {
                                    21
                                } else if this.modes.instances {
                                    22
                                } else if this.modes.inherited {
                                    10
                                } else if this.modes.resources {
                                    19
                                } else if this.modes.tabs {
                                    14
                                } else if this.modes.level {
                                    8
                                } else if this.modes.collections {
                                    49
                                } else if this.modes.assets {
                                    37
                                } else if this.modes.editable {
                                    verify::editable::QUIT_STEP
                                } else if this.modes.views {
                                    views::QUIT_STEP
                                } else if this.modes.modal {
                                    modal::QUIT_STEP
                                } else if this.modes.properties {
                                    28
                                } else if this.modes.curves {
                                    25
                                } else if this.modes.animation {
                                    6
                                } else if this.modes.optics {
                                    14
                                } else if this.modes.create {
                                    5
                                } else if this.modes.delete {
                                    6
                                } else if this.modes.reparent {
                                    4
                                } else if this.modes.rename {
                                    5
                                } else if this.modes.duplicate {
                                    6
                                } else if this.modes.box_selection {
                                    8
                                } else if this.modes.group {
                                    13
                                } else if this.modes.selection || this.modes.gizmo {
                                    12
                                } else {
                                    13
                                }
                        })
                        .unwrap_or(false)
                    {
                        window.dispatch_action(Box::new(commands::RunCommand(commands::Command::Quit)), cx);
                    }
                    if let Some(input) = pick {
                        let entity = entity.clone();
                        window.defer(cx, move |window, cx| {
                            // Refresh hit areas even when macOS has paused window frames.
                            window.draw(cx).clear(cx);
                            let switch_axes = matches!(input, TestInput::GlobalAxesClick);
                            let choose_cube = matches!(input, TestInput::ChooseCube);
                            if choose_cube {
                                // The create test uses the Workbench menu: Godot's shortcut
                                // opens its dialog there. The level test switches to the Workbench keymap first.
                                let level = entity.update(cx, |this, _| this.modes.level).unwrap();
                                if level {
                                    window.dispatch_action(
                                        Box::new(commands::RunCommand(commands::Command::Keymap(commands::KeymapId::Workbench))),
                                        cx,
                                    );
                                    window.draw(cx).clear(cx);
                                    entity
                                        .update(cx, |this, _| assert_eq!(this.keymap(), commands::KeymapId::Workbench))
                                        .unwrap();
                                }
                                if level {
                                    test_key("shift-a", window, cx);
                                } else {
                                    entity.update(cx, |this, cx| this.run_command(commands::Command::PlaceNode, window, cx)).unwrap();
                                }
                                window.draw(cx).clear(cx);
                            }
                            let input = match input {
                                TestInput::AnimationStart => {
                                    animation::verify_animation(&entity, window, cx);
                                    return;
                                }
                                TestInput::Keys(step) => {
                                    animation::verify_keys(step, &entity, window, cx);
                                    return;
                                }
                                TestInput::Properties(step) => {
                                    properties::verify_step(step, &entity, window, cx);
                                    return;
                                }
                                TestInput::Tabs(step) => {
                                    tabs::verify_step(step, &entity, window, cx);
                                    return;
                                }
                                TestInput::Level(step) => {
                                    level::verify_step(step, &entity, window, cx);
                                    return;
                                }
                                TestInput::Views(step) => {
                                    views::verify_step(step, &entity, window, cx);
                                    return;
                                }
                                TestInput::Editable(step) => {
                                    verify::editable::verify_step(step, &entity, window, cx);
                                    return;
                                }
                                TestInput::AnimationButtons(names) => {
                                    for name in names {
                                        animation::click_animation_button(name, &entity, window, cx);
                                    }
                                    return;
                                }
                                TestInput::CameraViewClick => entity
                                    .update(cx, |this, _| {
                                        TestInput::Click(this.test.camera_view_button.expect("camera preview button was not drawn"))
                                    })
                                    .unwrap(),
                                TestInput::Optic(property, text) => {
                                    let point = entity.update(cx, |this, _| {
                                        let point = this.test.optic_buttons[&property];
                                        assert!(this.inspector_pane.contains(&point));
                                        point
                                    }).unwrap();
                                    run_test_input(TestInput::Click(point), window, cx);
                                    if let Some(text) = text {
                                        test_text(text, window, cx);
                                        test_key("enter", window, cx);
                                    }
                                    return;
                                }
                                TestInput::VisibilityClick => entity
                                    .update(cx, |this, _| {
                                        TestInput::Click(this.test.visibility_button.expect("visibility control was not drawn"))
                                    })
                                    .expect("test window was closed"),
                                TestInput::Profiles => {
                                    verify::profiles::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Canvas => {
                                    verify::canvas::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Shader => {
                                    verify::shader::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Files => {
                                    verify::files::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Import => {
                                    verify::import::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Model => {
                                    verify::model::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Scripts => {
                                    verify::scripts::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::External => {
                                    verify::external::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Late => {
                                    verify::late::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Crash => {
                                    verify::crash::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Export => {
                                    verify::export::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Debugger => {
                                    verify::debugger::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Project => {
                                    verify::project::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Calls => {
                                    verify::calls::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Interface => {
                                    verify::interface::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Grid => {
                                    verify::grid::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Magnet => {
                                    verify::magnet::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Perspective => {
                                    verify::perspective::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::NewScene => {
                                    verify::new_scene::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Docking => {
                                    verify::docking::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Presets => {
                                    verify::presets::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::FilePlaces => {
                                    verify::file_places::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Placing => {
                                    verify::placing::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Follow => {
                                    verify::follow::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::CanvasEdit => {
                                    verify::canvas_edit::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::ScriptEditor => {
                                    verify::script_editor::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::ShaderEditor => {
                                    verify::shader_editor::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Audio => {
                                    verify::audio::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Comfort => {
                                    verify::comfort::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Daylight => {
                                    verify::daylight::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Handles => {
                                    verify::handles::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Groups => {
                                    verify::groups::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Layers => {
                                    verify::layers::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Batch => {
                                    verify::batch::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Classes => {
                                    verify::classes::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Daily => {
                                    verify::daily::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Compare => {
                                    verify::compare::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Sprites(region) => {
                                    verify::sprites::verify(&entity, window, cx, region);
                                    return;
                                }
                                TestInput::CellsEdit => {
                                    verify::cells_edit::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Particles => {
                                    verify::particles::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Resize => {
                                    verify::resize::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Tree => {
                                    verify::tree_tools::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::TileSet => {
                                    verify::tile_set::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Cells => {
                                    verify::cells::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Sliders => {
                                    verify::sliders::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Materials => {
                                    verify::materials::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Previews => {
                                    verify::previews::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Launch => {
                                    launch::verify(&entity, window, cx);
                                    return;
                                }
                                TestInput::Signals => {
                                    let finished = entity.update(cx, |this, _| this.verify_signal_step()).unwrap();
                                    if finished {
                                        window.remove_window();
                                    }
                                    return;
                                }
                                TestInput::Script(step) => {
                                    verify::script::verify(step, &entity, window, cx);
                                    return;
                                }
                                TestInput::Modal(step) => {
                                    modal::verify_step(step, &entity, window, cx);
                                    return;
                                }
                                TestInput::TreeMenu(label) => {
                                    context_menu::verify_tree_menu(label, &entity, window, cx);
                                    return;
                                }
                                TestInput::ReparentRows => {
                                    let (start, end) = entity.update(cx, |this, _| {
                                        let start = this.test.scene_row.expect("source row was not drawn");
                                        let end = this.test.drop_row.expect("drop row was not drawn");
                                        assert!(
                                            this.scene_pane.contains(&start) && this.scene_pane.contains(&end),
                                            "tree rows {start:?}, {end:?} are outside {:?}", this.scene_pane
                                        );
                                        (start, end)
                                    }).unwrap();
                                    run_test_input(TestInput::Drag { start, end, cancel: true, snap: false }, window, cx);
                                    entity.update(cx, |this, _| {
                                        assert!(!this.tree_dragging && !this.busy() && !this.document.dirty());
                                        assert_eq!(this.status, "Déplacement du nœud annulé.");
                                    }).unwrap();
                                    println!("REPARENT ESCAPE PASS");
                                    window.draw(cx).clear(cx);
                                    run_test_input(TestInput::BoxPreview { start, end }, window, cx);
                                    window.draw(cx).clear(cx);
                                    run_test_input(TestInput::Release(end), window, cx);
                                    entity.update(cx, |this, _| {
                                        assert!(this.pending_reparent.is_some(), "tree drop did not start reparenting: {}", this.status);
                                    }).unwrap();
                                    return;
                                }
                                TestInput::SceneRow => entity
                                    .update(cx, |this, _| {
                                        let point = this.test.scene_row.expect("test tree row was not drawn");
                                        assert!(this.scene_pane.contains(&point));
                                        TestInput::Click(point)
                                    })
                                    .expect("test window was closed"),
                                TestInput::ChooseCube => entity
                                    .update(cx, |this, _| {
                                        TestInput::Click(
                                            this.test.create_button
                                                .expect("cube button was not drawn"),
                                        )
                                    })
                                    .expect("test window was closed"),
                                TestInput::GlobalAxesClick => entity
                                    .update(cx, |this, _| {
                                        TestInput::Click(
                                            this.test.axes_button
                                                .expect("axis selector was not drawn"),
                                        )
                                    })
                                    .expect("test window was closed"),
                                TestInput::LayoutInspectorClick(component) => {
                                    let original = entity
                                        .update(cx, |this, _| this.view.size.width)
                                        .unwrap();
                                    test_key("cmd-,", window, cx);
                                    window.draw(cx).clear(cx);
                                    for (index, label) in [(1, layout::FOCUS), (0, layout::STOCK)] {
                                        let point = entity
                                            .update(cx, |this, _| {
                                                this.workspace_controls.verify_presets[index]
                                                    .expect("layout preset button not drawn")
                                            })
                                            .unwrap();
                                        run_test_input(TestInput::Click(point), window, cx);
                                        window.draw(cx).clear(cx);
                                        entity
                                            .update(cx, |this, _| {
                                                assert_eq!(this.layout.active(), label);
                                                assert_eq!(this.selected_paths.as_slice(), ["ExtraFloor1"]);
                                                assert!(this.document.dirty() && this.document.can_undo());
                                                if label == layout::FOCUS {
                                                    assert!(this.view.size.width > original + px(400.));
                                                    assert!(!this.panel_shown(layout::Panel::Inspector));
                                                } else {
                                                    assert_eq!(this.view.size.width, original);
                                                    assert!(this.panel_shown(layout::Panel::Inspector));
                                                }
                                            })
                                            .unwrap();
                                    }
                                    test_key("escape", window, cx);
                                    window.draw(cx).clear(cx);
                                    verify_panel_editing(&entity, window, cx);
                                    files::verify_project_files(&entity, window, cx);
                                    output::verify_output(&entity, window, cx);
                                    println!("LAYOUT SWITCH PASS focus and stock retained the selection and pending edit");
                                    entity
                                        .update(cx, |this, _| this.inspector_test_click(component))
                                        .unwrap()
                                }
                                TestInput::InspectorClick(component) => entity
                                    .update(cx, |this, _| this.inspector_test_click(component))
                                    .expect("test window was closed"),
                                input => input,
                            };
                            run_test_input(input, window, cx);
                            if choose_cube {
                                window.draw(cx).clear(cx);
                                entity
                                    .update(cx, |this, _| {
                                        assert!(this.placing == Some(NodeKind::Cube));
                                        this.send("selection_probe ExtraFloor1");
                                    })
                                    .expect("test window was closed");
                            }
                            if switch_axes {
                                entity
                                    .update(cx, |this, _| {
                                        assert!(
                                            this.global_axes,
                                            "axis selector did not switch to Global"
                                        );
                                        println!("GLOBAL AXES CLICK PASS");
                                        this.verify_viewport();
                                    })
                                    .expect("test window was closed");
                            }
                        });
                    }
                });
            }
        })
        .detach();
        if demo::enabled() {
            // Between gestures, the recording follows reloads, playback and status changes.
            cx.spawn_in(window, async move |entity, cx| {
                loop {
                    cx.background_executor().timer(std::time::Duration::from_millis(150)).await;
                    let ready = entity.update(cx, |this, _| this.frames).unwrap_or(false);
                    if cx.update(|window, _| if ready { demo::frame(window, 150, None) }).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.confirm_close(window, cx))
                .unwrap_or(true)
        });
        window.set_window_title(&format!("GDSuite Workbench · {}", options.scene));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self::intercept_keys(window, cx);
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() && this.viewport_drag.is_some() {
                this.finish_pointer(None);
                cx.notify();
            }
            // The release of B goes to the other application.
            if !window.is_window_active() && this.release_vertex_snap(window) {
                cx.notify();
            }
            // The tests look when they choose to.
            if window.is_window_active() && this.verify.is_none() {
                this.window_returned(window, cx);
            }
        })
        .detach();
        if options.verify.is_some() {
            // Without a window, GPUI draws each change at once.
            if !windowless() {
                keep_drawing_when_hidden(window, cx);
            }
            if options.modes.start {
                verify::start::verify_opened(window, cx);
            }
        }
        // A new keyboard layout moves some shortcut keys: bind and show them again.
        let entity = cx.entity().downgrade();
        cx.on_keyboard_layout_change(move |cx| {
            entity.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
        let layout = layout::Layout::open(workspaces::settings_path(options.verify.is_some()));
        theme::set(
            std::env::var("WORKBENCH_THEME").ok().and_then(|name| theme::ColorsId::parse(&name)).unwrap_or(layout.colors()),
        );
        theme::set_style(std::env::var("WORKBENCH_STYLE").ok().and_then(|name| theme::StyleId::parse(&name)).unwrap_or(layout.style()));
        theme::set_mode(layout.mode());
        theme::set_own(layout.own());
        let (size, density) = layout.room();
        theme::set_text_size(size);
        theme::set_density(density);
        theme::set_system(window.appearance());
        script::component::paint(cx);
        cx.observe_window_appearance(window, |_, window, cx| {
            if theme::set_system(window.appearance()) {
                script::component::paint(cx);
                cx.notify();
            }
        })
        .detach();
        theme::set_godot(layout.interface() == commands::ProfileId::Godot);
        files.sort = layout.file_sort();
        files.set_view(layout.interface().tree(), layout.large_files());
        let mut workbench = Self {
            engine,
            events,
            layer,
            covered: false,
            revival: Default::default(),
            classes: classes::Classes::open(&options.preview),
            node_classes: create_dialog::NodeClasses::default(),
            naming_scene: false,
            recovery,
            external: Default::default(),
            camera_view: None,
            native,
            layout,
            workspace_controls: workspaces::WorkspaceControls::default(),
            menu_state: None,
            key_equivalents: commands::KeyEquivalents::default(),
            document,
            view: Bounds::default(),
            scene_pane: Bounds::default(),
            tree_scroll: gpui::UniformListScrollHandle::new(),
            godot: godot::GodotInterface::new(files.root()),
            files,
            output,
            animation: animation::Animation::default(),
            properties: properties::Properties::default(),
            tabs,
            views: Vec::new(),
            active_view: 0,
            inspector_pane: Bounds::default(),
            last_pointer: None,
            pending_pose: false,
            pending_edit: None,
            pending_group_history: None,
            pending_reload: None,
            add_palette: false,
            command_search: None,
            clipboard: None,
            pasting: None,
            context_menu: None,
            script: Default::default(),
            launcher: launch::Launcher::new(options.godot, options.verify.is_some().then(|| options.preview.join(shared::BRIDGE))),
            debugger: debugger::Debugger::new(breakpoints),
            signal_picker: None,
            header_menu: None,
            placing: None,
            pending_instance: None,
            pending_placement: None,
            pending_tree_instance: None,
            pending_reparent: None,
            tree_dragging: false,
            group_editable: false,
            structural_editable: false,
            canvas_anchors: false,
            canvas_presets: false,
            resizes_region: false,
            tree_message: String::new(),
            tree_tools: Default::default(),
            snapping_shown: false,
            daylight_shown: false,
            own: Default::default(),
            vertex_snap: None,
            canvas_pixels_verified: false,
            pixels: None,
            guides_seen: None,
            previews: Default::default(),
            ramps: Default::default(),
            values: Default::default(),
            layers: Default::default(),
            groups: Default::default(),
            goal: None,
            cells: Default::default(),
            tile_sets: Default::default(),
            sprites: Default::default(),
            particles: Default::default(),
            project: Default::default(),
            imports: Default::default(),
            exports: Default::default(),
            audio: Default::default(),
            find_files: Default::default(),
            compare: Default::default(),
            batch: Default::default(),
            viewport_drag: None,
            point_mode: Default::default(),
            gesture_id: 0,
            nodes: Arc::new(Vec::new()),
            selecting: Default::default(),
            waiting: Default::default(),
            view_box: None,
            selection: String::new(),
            selected_paths: Arc::default(),
            pose: None,
            component: Component::Position,
            global_axes: false,
            status: "Chargement de la scène…".into(),
            scene: options.scene,
            preview: options.preview,
            step_indices: [0; 3],
            number_input: None,
            rename_input: None,
            focus,
            frames: false,
            verify: options.verify,
            modes: options.modes,
            test: verify::State::default(),
            close_prompt: false,
            close_waits: false,
        };
        let (scripts, shown) = workbench.tabs.last_scripts();
        workbench.restore_scripts(&scripts, shown.as_deref());
        // The session now has this scene, even if nothing else changes.
        workbench.remember_tabs();
        Self::keep_copies(cx);
        Self::watch_preview(cx);
        workbench.check_external(window, cx);
        Ok(workbench)
    }
}

pub(crate) fn varied_pixels(image: &IOSurface) -> bool {
    let (width, height): (usize, usize) =
        unsafe { (msg_send![image, width], msg_send![image, height]) };
    let sample = |x, y| shared::read_pixel(image, (width * x / 8) as u32, (height * y / 8) as u32);
    let first = sample(1, 1);
    (1..8).any(|x| (1..8).any(|y| sample(x, y) != first))
}

pub(crate) fn show(layer: &Layer, image: &IOSurface) {
    unsafe {
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction), setDisableActions: true];
        let _: () = msg_send![&*layer.0, setContents: image];
        let _: () = msg_send![class!(CATransaction), commit];
        let _: () = msg_send![class!(CATransaction), flush];
    }
}
