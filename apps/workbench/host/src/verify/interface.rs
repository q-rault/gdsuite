//! The `interface` mode: the Godot interface used with real clicks and Godot's
//! shortcuts. The filters and the arrows of the trees, the eye, the signals,
//! the bottom panels, the main areas, the scene tabs, then every tool that
//! Godot does not have, from the Workbench menu.

use crate::commands::{Command, ProfileId, RunCommand};
use crate::inspector::InputTarget;
use crate::layout::Panel;
use crate::{TestInput, Workbench, run_test_input, test_key, test_text, theme};
use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, PlatformInput, Point, WeakEntity, Window, point, px};
use std::time::{Duration, Instant};

const STEPS: usize = 29;

fn move_pointer(position: Point<Pixels>, window: &mut Window, cx: &mut App) {
    window.dispatch_event(PlatformInput::MouseMove(gpui::MouseMoveEvent { position, ..Default::default() }), cx);
}

pub(super) struct Interface<'a> {
    pub(super) entity: &'a WeakEntity<Workbench>,
    pub(super) window: &'a mut Window,
    pub(super) cx: &'a mut App,
}

impl Interface<'_> {
    pub(super) fn with<R>(&mut self, read: impl FnOnce(&mut Workbench) -> R) -> R {
        self.entity.update(self.cx, |this, _| read(this)).unwrap()
    }

    /// Its failure names the step, and what the editor said last.
    #[track_caller]
    pub(super) fn holds(&mut self, line: &str) {
        let (found, told) = self.with(|this| (this.document.text().contains(line), format!("{:?}, selected {:?}, steps {:?}", this.status, this.selected_paths, this.document.steps())));
        assert!(found, "{line:?} is missing: {told}");
    }

    pub(super) fn draw(&mut self) {
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
    }

    pub(super) fn at(&mut self, name: &str) -> Point<Pixels> {
        self.with(|this| this.test.forget());
        self.draw();
        // A tab out of a narrow row: its arrow brings it.
        for _ in 0..12 {
            let Some(arrow) = self.with(|this| this.test.arrow_to(name).map(|arrow| this.test.points[&arrow])) else { break };
            run_test_input(TestInput::Click(arrow), self.window, self.cx);
            self.with(|this| this.test.forget());
            self.draw();
        }
        self.with(|this| *this.test.points.get(name).unwrap_or_else(|| panic!("{name} was not drawn")))
    }

    pub(super) fn press(&mut self, name: &str) {
        let at = self.at(name);
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    /// Presses a shortcut as this Mac's keyboard types it: ⌘é for ⌘2 in French.
    pub(super) fn key(&mut self, key: &str) {
        let key = self.with(|this| this.key_equivalents.apply(key));
        test_key(&key, self.window, self.cx);
        self.draw();
    }

    /// The same while a code editor has the keys.
    pub(super) fn code_key(&mut self, key: &str) {
        let key = self.with(|this| this.key_equivalents.apply(&crate::keys::code(key)));
        test_key(&key, self.window, self.cx);
        self.draw();
    }

    /// The nodes shown in the tree.
    fn tree(&mut self) -> Vec<String> {
        self.with(|this| this.godot_rows().into_iter().map(|row| this.nodes[row].name.clone()).collect())
    }

    /// Types in a filter, which follows each key. Enter keeps it.
    pub(super) fn filter(&mut self, name: &str, text: &str) {
        self.press(&format!("filter:{name}"));
        if text.is_empty() {
            self.key("backspace");
        } else {
            test_text(text, self.window, self.cx);
        }
        self.draw();
    }

    pub(super) fn file(&mut self, name: &str) -> Point<Pixels> {
        self.with(|this| this.files.verify_files.clear());
        self.draw();
        self.with(|this| *this.files.verify_files.get(name).unwrap_or_else(|| panic!("{name} is not in the tree: {:?} {:?}", this.files.filter, this.files.entry_names())))
    }

    pub(super) fn double_click(&mut self, position: Point<Pixels>) {
        for click_count in [1, 2] {
            let (button, modifiers) = (MouseButton::Left, Modifiers::default());
            self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count, ..Default::default() }), self.cx);
            self.window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count }), self.cx);
        }
        self.draw();
    }

    pub(super) fn command(&mut self, command: Command) {
        let focus = self.with(|this| this.focus.clone());
        focus.dispatch_action(&RunCommand(command), self.window, self.cx);
        self.draw();
    }

    #[track_caller]
    pub(super) fn shows(&mut self, panels: &[Panel]) {
        self.draw();
        let missing = self.with(|this| panels.iter().copied().filter(|panel| !this.panel_shown(*panel)).collect::<Vec<_>>());
        assert!(missing.is_empty(), "{missing:?} not shown: {}", self.with(|this| this.status.clone()));
    }

    #[track_caller]
    pub(super) fn hides(&mut self, panels: &[Panel]) {
        let shown = self.with(|this| panels.iter().copied().filter(|panel| this.panel_shown(*panel)).collect::<Vec<_>>());
        assert!(shown.is_empty(), "{shown:?} still shown");
    }

    /// The control shows without a click on an arrow, in a row that has some.
    #[track_caller]
    fn bottom_in_sight(&mut self, name: &str) {
        self.with(|this| this.test.forget());
        self.draw();
        self.with(|this| {
            assert!(this.test.points.contains_key(name), "{name} was not drawn");
            assert!(this.test.points.contains_key("strip:bottom:left"), "the row is not too narrow for its names");
            assert_eq!(this.test.arrow_to(name), None, "{name} is out of its row");
        });
    }

    /// Its entries would bring the hidden panel back.
    fn menu_closes_with_its_panel(&mut self) {
        self.press("dock-menu:Système de fichiers");
        self.at("floating:panel-menu");
        self.command(Command::TogglePanel(Panel::Files));
        self.hides(&[Panel::Files]);
        self.with(|this| {
            assert!(!this.panel_menu_open(Panel::Files), "the menu of a hidden panel");
            assert!(this.covered.is_none(), "a hole in the view without its menu");
        });
        self.command(Command::ResetLayout);
        self.shows(&[Panel::Files]);
    }

    /// From a wide panel to a narrow one: its name, the short one, then its icon alone.
    fn title_gets_shorter(&mut self, handle: &str) {
        let mut seen: Vec<Option<&str>> = Vec::new();
        self.command(Command::ResetLayout);
        for width in (9..=40).rev() {
            self.with(|this| {
                this.dock_right(Panel::Scene, width as f32 * 10.);
                this.test.forget();
            });
            self.draw();
            let title = self.with(|this| {
                assert!(this.test.points.contains_key(handle), "the header has no {handle}");
                let shown: Vec<_> = ["Arbre de scène", "Scène"].into_iter().filter(|name| this.test.points.contains_key(&format!("title:Scene:{name}"))).collect();
                assert!(shown.len() < 2, "two names at once: {shown:?}");
                shown.first().copied()
            });
            if seen.last() != Some(&title) {
                seen.push(title);
            }
        }
        assert_eq!(seen, [Some("Arbre de scène"), Some("Scène"), None]);
    }

    /// From a wide panel to a narrow one: the summary of a search never goes away.
    /// Its control is only drawn with its text.
    fn summary_stays(&mut self) {
        self.with(|this| {
            let place = crate::layout::Axis::Horizontal;
            this.layout.move_to_edge(Panel::Search, place, false);
        });
        let mut widths = Vec::new();
        for share in (5..=38).rev() {
            self.with(|this| {
                this.layout.set_share(&[], 1. - share as f32 * 0.025);
                this.test.forget();
            });
            self.draw();
            widths.push(self.with(|this| {
                let detail = this.test.probes.get("detail:Search").unwrap_or_else(|| panic!("the summary goes away, with {share} of 40 for its panel"));
                f32::from(detail.bounds.intersect(&detail.content_mask.bounds).size.width)
            }));
        }
        assert!(widths.iter().all(|width| *width >= 15.), "the summary goes away: {widths:?}");
        assert!(widths[widths.len() - 1] < widths[0], "the panel is never too narrow for its summary: {widths:?}");
    }

    /// Puts the pointer at the left end of a control, for its tooltip. `tooltip_says` reads it in a later step.
    fn point_at(&mut self, name: &str) {
        self.at(name);
        let visible = self.with(|this| {
            let probe = &this.test.probes[name];
            probe.bounds.intersect(&probe.content_mask.bounds)
        });
        let position = point(visible.left() + px(3.).min(visible.size.width / 2.), visible.center().y);
        theme::SHOWN.take();
        move_pointer(position, self.window, self.cx);
        self.with(|this| this.test.hovering = Some((position, Instant::now())));
    }

    #[track_caller]
    fn tooltip_says(&mut self, text: &str) {
        self.with(|this| this.test.hovering = None);
        let shown = theme::SHOWN.take().unwrap_or_default();
        assert!(shown.contains(text), "the tooltip says {shown:?}, not {text:?}");
    }

    fn step(&mut self, step: usize) {
        const DOCKS: [Panel; 4] = [Panel::Scene, Panel::Files, Panel::Viewport, Panel::Inspector];
        match step {
            0 => {
                assert!(theme::godot());
                self.shows(&DOCKS);
                self.at("hint:Filtrer les nœuds");
                self.filter("Filtrer les nœuds", "FLOOR");
                self.with(|this| this.test.forget());
                self.draw();
                self.with(|this| assert!(!this.test.points.contains_key("hint:Filtrer les nœuds"), "a text that was typed is no hint"));
                assert_eq!(self.tree(), ["Stage", "ExtraFloor1", "ExtraFloor2"], "the filter follows the keys");
                self.key("enter");
                assert_eq!(self.tree().len(), 3);
                self.filter("Filtrer les nœuds", "");
                self.key("enter");
                assert_eq!(self.tree().len(), 14);
            }
            1 => {
                // The arrow before the root's icon.
                let row = self.at("row:.");
                let arrow = point(self.with(|this| this.scene_pane.left()) + px(12.), row.y);
                run_test_input(TestInput::Click(arrow), self.window, self.cx);
                assert_eq!(self.tree(), ["Stage"]);
                run_test_input(TestInput::Click(arrow), self.window, self.cx);
                assert_eq!(self.tree().len(), 14);
                println!("INTERFACE TREE PASS a filter and a closed branch");
                self.key("cmd-f");
                self.with(|this| assert!(this.number_input.as_ref().is_some_and(|input| input.target == InputTarget::NodeFilter)));
                self.key("escape");
                // The eye, at the end of the row.
                let row = self.at("row:ExtraFloor1");
                let eye = point(self.with(|this| this.scene_pane.right()) - px(16.), row.y);
                run_test_input(TestInput::Click(eye), self.window, self.cx);
            }
            2 => {
                self.holds("visible = false\n");
                self.with(|this| assert_eq!(this.nodes.iter().find(|node| node.path == "ExtraFloor1").unwrap().seen, Some(false)));
                self.key("h");
            }
            3 => {
                self.with(|this| assert_eq!(this.nodes.iter().find(|node| node.path == "ExtraFloor1").unwrap().seen, Some(true)));
                self.key("cmd-z");
            }
            4 => {
                self.holds("visible = false\n");
                self.key("cmd-z");
            }
            5 => {
                self.with(|this| assert!(!this.document.dirty()));
                println!("INTERFACE EYE PASS hidden by a click, shown by H, both undone");
                // The filter brings a section that is under the view.
                self.filter("Filtrer les propriétés", "visib");
                self.press("section:Node3D›Visibility");
                self.with(|this| assert!(this.properties.open.contains("Node3D›Visibility")));
                self.filter("Filtrer les propriétés", "rotation");
                self.at("section:Node3D›Transform closed");
                self.with(|this| assert!(!this.test.points.contains_key("section:Node3D›Visibility"), "only what the filter finds"));
                self.filter("Filtrer les propriétés", "");
                self.key("enter");
                self.press("dock:Signaux");
                self.with(|this| assert!(this.signals_shown()));
            }
            6 => {
                self.with(|this| this.test.points.clear());
                self.draw();
                self.with(|this| assert!(!this.test.points.contains_key("category:Node3D")));
                self.press("dock:Inspecteur");
                self.at("category:Node3D");
                println!("INTERFACE INSPECTOR PASS its sections, its filter and the signals");
                self.press("bottom:Sortie");
                self.shows(&DOCKS);
                self.shows(&[Panel::Output]);
            }
            7 => {
                self.press("bottom:Animation");
                self.shows(&[Panel::Viewport, Panel::Animation]);
                self.hides(&[Panel::Output]);
                self.key("cmd-j");
                self.hides(&[Panel::Animation]);
                self.key("cmd-j");
                self.shows(&[Panel::Animation]);
                self.press("bottom:Animation");
                self.hides(&[Panel::Animation]);
                println!("INTERFACE BOTTOM PASS one panel at a time, closed by its name or by ⌘J");
            }
            8 => {
                self.press("files-sort");
                self.draw();
                self.with(|this| assert!(this.covered.is_some(), "the menu leaves its low panel"));
                self.key("cmd-shift-d");
                self.with(|this| assert!(this.covered.is_none(), "a hole in the view without its menu"));
                self.shows(&[Panel::Viewport]);
                self.hides(&[Panel::Scene, Panel::Files, Panel::Inspector]);
                self.press("godot:Mode sans distraction");
                self.shows(&DOCKS);
                self.press("area:Script");
                self.shows(&[Panel::Script, Panel::Scene]);
                self.hides(&[Panel::Viewport]);
                self.key("ctrl-cmd-2");
                self.shows(&DOCKS);
                self.key("ctrl-cmd-3");
                self.shows(&[Panel::Script]);
                self.press("area:3D");
                self.shows(&DOCKS);
                println!("INTERFACE AREAS PASS Script, 3D and no distraction");
            }
            9 => {
                self.key("w");
                self.key("e");
                self.with(|this| assert_eq!(this.component, crate::transform::Component::Rotation));
                self.key("w");
                self.with(|this| assert_eq!(this.component, crate::transform::Component::Position));
            }
            10 => {
                let folder = self.file("coin");
                let arrow = point(self.with(|this| this.files.pane.left()) + px(24.), folder.y);
                run_test_input(TestInput::Click(arrow), self.window, self.cx);
                self.file("coin/coin.tscn");
                self.file("stage");
                self.filter("Filtrer les fichiers", "player.gd");
                self.file("player/player.gd");
                self.with(|this| assert_eq!(this.files.entry_names().len(), 2, "{:?}", this.files.entry_names()));
                self.filter("Filtrer les fichiers", "");
                self.key("enter");
                let scene = self.file("coin/coin.tscn");
                self.double_click(scene);
            }
            11 => {
                self.with(|this| assert_eq!((this.scene.as_str(), this.tabs.entries.len()), ("coin/coin.tscn", 2)));
                println!("INTERFACE FILES PASS a folder opened, a filter, and a scene opened by a double click");
                self.key("ctrl-tab");
            }
            12 => {
                self.with(|this| assert_eq!(this.scene, "stage/stage.tscn"));
                self.press("tab:coin/coin.tscn");
            }
            13 => {
                self.with(|this| assert_eq!(this.scene, "coin/coin.tscn"));
                self.key("cmd-w");
            }
            14 => {
                self.with(|this| assert_eq!((this.scene.as_str(), this.tabs.entries.len()), ("stage/stage.tscn", 1)));
                self.key("cmd-shift-t");
            }
            15 => {
                self.with(|this| assert_eq!((this.scene.as_str(), this.tabs.entries.len()), ("coin/coin.tscn", 2)));
                println!("INTERFACE SCENES PASS ⌃⇥, ⌘W and ⇧⌘T");
                self.press("close:coin/coin.tscn");
            }
            16 => {
                self.with(|this| assert_eq!(this.tabs.entries.len(), 1));
                self.press("files-sort");
                self.with(|this| assert!(this.files.menu.is_some()));
                self.command(Command::CreateNode);
                self.with(|this| {
                    assert!(this.node_classes.dialog.is_some());
                    assert!(this.files.menu.is_none(), "a menu over a dialog");
                });
                self.key("escape");
                self.with(|this| assert!(this.node_classes.dialog.is_none()));
                self.menu_closes_with_its_panel();
                self.command(Command::TogglePanel(Panel::Compare));
                self.shows(&[Panel::Compare, Panel::Viewport, Panel::Scene, Panel::Inspector]);
            }
            17 => {
                self.command(Command::TogglePanel(Panel::Nodes));
                self.shows(&[Panel::Nodes, Panel::Viewport]);
                self.press("bottom:Nœuds du projet");
                self.hides(&[Panel::Nodes, Panel::Compare]);
                // The last panel stays in sight of its row when the centre narrows.
                self.with(|this| this.layout.set_share(&[], 0.35));
                self.command(Command::TogglePanel(Panel::Shader));
                self.shows(&[Panel::Shader]);
                self.bottom_in_sight("bottom:Éditeur de shader");
                self.with(|this| this.layout.set_share(&[], 0.45));
                self.draw();
                self.bottom_in_sight("bottom:Éditeur de shader");
                self.command(Command::TogglePanel(Panel::Shader));
                self.command(Command::ResetLayout);
                println!("INTERFACE TOOLS PASS the tools of the Workbench menu open under the view");
                self.key("cmd-,");
                self.with(|this| assert!(this.workspace_controls.open));
                self.key("cmd-,");
                self.with(|this| assert!(!this.workspace_controls.open));
            }
            18 => {
                self.command(Command::Profile(ProfileId::Workbench));
                assert!(!theme::godot());
                self.with(|this| assert!(!this.files.shows_tree()));
            }
            19 => {
                self.command(Command::Profile(ProfileId::Documents));
                self.title_gets_shorter("grip:Scene");
                self.command(Command::Profile(ProfileId::Zones));
                self.title_gets_shorter("area:Scene");
                self.command(Command::ResetLayout);
                self.command(Command::Profile(ProfileId::Documents));
                self.command(Command::ResetLayout);
                println!("INTERFACE TITLE PASS a narrow panel shows its short name, then its icon");
                self.command(Command::FindInFiles);
                test_text("velocity", self.window, self.cx);
                self.key("enter");
            }
            20 => {
                self.summary_stays();
                self.point_at("detail:Search");
            }
            21 => {
                self.tooltip_says(" résultats dans ");
                // Too narrow for its number: the handle tells it.
                self.with(|this| {
                    this.test.detail = Some("1234567 résultats dans 89 fichiers".into());
                    this.dock_right(Panel::Search, crate::layout::CLOSES);
                });
                self.point_at("grip:Search");
                self.with(|this| assert!(!this.test.points.contains_key("detail:Search"), "a number that is cut"));
            }
            22 => {
                self.tooltip_says("Recherche · 1234567 résultats dans 89 fichiers · ");
                self.with(|this| this.test.detail = None);
                self.key("escape");
                self.command(Command::ResetLayout);
                // The menus of the 3D view are drawn too, without tooltips.
                self.at("header:Viewport:Vue");
                self.with(|this| this.dock_right(Panel::Scene, 110.));
                self.point_at("header:Scene:Nœud");
            }
            23 => {
                self.tooltip_says("Nœud");
                self.command(Command::ResetLayout);
                self.with(|this| this.dock_right(Panel::Compare, crate::layout::CLOSES));
                self.point_at("compare:view");
            }
            24 => {
                self.tooltip_says("Dans la vue · Montrer les différences");
                self.command(Command::ResetLayout);
                self.point_at("filter:Filtrer les nœuds");
            }
            25 => {
                self.tooltip_says("Filtrer les nœuds");
                self.command(Command::Profile(ProfileId::Godot));
                self.command(Command::Search);
                self.point_at("godot:status");
            }
            26 => {
                self.tooltip_says("Entrée pour lancer · ← → pour choisir · Échap pour fermer");
                self.key("escape");
                println!("INTERFACE HINTS PASS what is cut is whole in a tooltip");
            }
            27 => {
                self.command(Command::Profile(ProfileId::Workbench));
            }
            28 => {
                self.command(Command::Profile(ProfileId::Godot));
                assert!(theme::godot());
                self.with(|this| assert!(this.files.shows_tree()));
                self.shows(&DOCKS);
                println!("INTERFACE SWITCH PASS to the Workbench interface and back");
            }
            _ => unreachable!(),
        }
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            for step in 0..STEPS {
                loop {
                    super::turn(&entity, cx, 100).await;
                    let waiting = cx
                        .update(|window, cx| {
                            window.refresh();
                            window.draw(cx).clear(cx);
                            let (waiting, hover) = entity
                                .update(cx, |this, _| {
                                    assert!(start.elapsed() < crate::verify::patience(80), "interface step {step}: {}", this.status);
                                    let waiting = this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || this.external.running() || this.find_files.busy();
                                    (waiting, this.test.hovering)
                                })
                                .unwrap();
                            if let Some((position, since)) = hover
                                && since.elapsed() < crate::verify::patience(3)
                                && theme::SHOWN.with_borrow(Option::is_none)
                            {
                                // GPUI can replace the synthetic position with the OS pointer
                                // when bounds change. Hover the freshly painted control again.
                                // A move within the same hitbox preserves GPUI's pending timer.
                                move_pointer(position, window, cx);
                                return true;
                            }
                            waiting
                        })
                        .unwrap();
                    if !waiting {
                        break;
                    }
                }
                cx.background_executor().timer(Duration::from_millis(if crate::demo::enabled() { 900 } else { 0 })).await;
                cx.update(|window, cx| {
                    Interface { entity: &entity, window, cx }.step(step);
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            }
            println!("INTERFACE PASS");
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
