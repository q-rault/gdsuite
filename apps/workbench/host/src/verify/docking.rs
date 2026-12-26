//! The `docking` mode: panels dragged to the sides of others and to the edges
//! of the window, sides closed by their divider and brought back, and the menu
//! of the layouts over the view.

use super::interface::Interface;
use crate::commands::{Command, ProfileId};
use crate::layout::{Axis, Dock, Half, Panel};
use crate::{Workbench, demo};
use gpui::{App, Bounds, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, PlatformInput, Point, WeakEntity, Window, point, px};

const STEPS: usize = 9;

impl Interface<'_> {
    fn hold(&mut self, at: Point<Pixels>) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        self.window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position: at, modifiers, click_count: 1, ..Default::default() }), self.cx);
        self.moved(at + point(px(6.), px(3.)));
    }

    fn moved(&mut self, position: Point<Pixels>) {
        let moved = MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default() };
        self.window.dispatch_event(PlatformInput::MouseMove(moved), self.cx);
        self.draw();
        demo::frame(self.window, 500, Some(position));
    }

    fn release(&mut self, at: Point<Pixels>) {
        super::input::test_mouse_up(at, Modifiers::default(), self.window, self.cx);
        self.draw();
        demo::frame(self.window, 900, Some(at));
    }

    fn area(&mut self, panel: Panel) -> Bounds<Pixels> {
        self.draw();
        self.with(|this| this.workspace_controls.areas.borrow().iter().find(|(shown, _)| *shown == panel).unwrap_or_else(|| panic!("{panel:?} has no area")).1)
    }

    fn dock(&mut self) -> Dock {
        self.with(|this| this.layout.dock.clone().unwrap())
    }

    fn docking(&mut self, step: usize) -> bool {
        match step {
            0 => {
                self.command(Command::Profile(ProfileId::Godot));
                self.shows(&[Panel::Scene, Panel::Files, Panel::Viewport, Panel::Inspector]);
                demo::clip("docking-godot");
                let view = self.area(Panel::Viewport);
                let from = self.at("dock:Inspecteur");
                self.hold(from);
                self.with(|this| assert!(!this.workspace_controls.floats(), "over its own area, it stays"));
                let left = point(view.left() + px(60.), view.center().y);
                self.moved(left);
                self.with(|this| assert!(this.workspace_controls.floats() && crate::system::is_dimmed(&this.layer), "the place shows over the 3D view"));
                demo::save_last("docking-side.png");
                self.release(left);
                self.with(|this| assert!(!crate::system::is_dimmed(&this.layer)));
                assert!(self.area(Panel::Inspector).right() <= self.area(Panel::Viewport).left());
                println!("DOCKING SIDES PASS dropped on the left side of the view");
            }
            1 => {
                let from = self.at("dock:Inspecteur");
                let body = self.with(|this| this.workspace_controls.body.get());
                let right = point(body.right() - px(8.), body.center().y);
                self.hold(from);
                self.moved(right);
                demo::save_last("docking-edge.png");
                self.release(right);
                let inspector = self.area(Panel::Inspector);
                assert!(inspector.right() > body.right() - px(12.) && inspector.size.height > body.size.height - px(12.));
                println!("DOCKING EDGE PASS dropped along the right edge of the window");
            }
            2 => {
                let from = self.at("dock:Inspecteur");
                let tree = self.area(Panel::Scene).center();
                self.hold(from);
                self.moved(tree);
                self.release(tree);
                assert_eq!(self.dock().area(Panel::Scene), [Panel::Scene, Panel::Inspector]);
                self.shows(&[Panel::Inspector]);
                self.hides(&[Panel::Scene]);
                // Godot has no dock among the tabs of its scenes: the nearest side takes it.
                let from = self.at("dock:Inspecteur");
                let view = self.area(Panel::Viewport).center();
                self.hold(from);
                self.moved(view);
                println!("DOCKING TAB PASS dropped in the middle of the tree, as one of its tabs");
                self.key("escape");
                self.with(|this| assert!(!this.workspace_controls.floats()));
                self.moved(view + point(px(9.), px(9.)));
                self.release(view);
                assert_eq!(self.dock().area(Panel::Scene), [Panel::Scene, Panel::Inspector]);
                println!("DOCKING CANCEL PASS Escape leaves the panel where it was");
            }
            3 => {
                self.command(Command::ResetLayout);
                self.shows(&[Panel::Scene, Panel::Files, Panel::Viewport, Panel::Inspector]);
                let (tree, view) = (self.area(Panel::Scene), self.area(Panel::Viewport));
                let handle = self.at("split:[]");
                self.hold(handle);
                self.moved(point(px(110.), handle.y));
                let narrow = self.area(Panel::Scene).size.width;
                assert!((narrow - px(106.)).abs() < px(8.), "no smallest width: {narrow:?}");
                self.moved(point(px(20.), handle.y));
                self.hides(&[Panel::Scene, Panel::Files]);
                self.release(point(px(20.), handle.y));
                self.hides(&[Panel::Scene, Panel::Files]);
                assert!(self.area(Panel::Viewport).size.width > view.size.width + tree.size.width - px(12.));
                demo::save_last("docking-closed.png");
                self.press(&format!("folded:{:?}:{:?}", Axis::Horizontal, Half::First));
                self.shows(&[Panel::Scene, Panel::Files]);
                let back = self.area(Panel::Scene);
                assert!((back.size.width - tree.size.width).abs() < px(1.), "as wide as before: {back:?} {tree:?}");
            }
            4 => {
                self.press("side:Right");
                self.hides(&[Panel::Inspector]);
                self.press("side:Right");
                self.shows(&[Panel::Inspector]);
                self.command(Command::LeftPanels);
                self.hides(&[Panel::Scene]);
                self.command(Command::LeftPanels);
                self.shows(&[Panel::Scene]);
                println!("DOCKING CLOSE PASS dragged until it is gone, and back with one click");
                self.press("dock-menu:Inspecteur");
                self.draw();
                demo::frame(self.window, 1500, None);
                demo::save_last("docking-menu.png");
                self.press("panel-menu:menu:Masquer ce panneau");
                self.hides(&[Panel::Inspector]);
                self.command(Command::ResetLayout);
            }
            5 => {
                self.press("space:layouts");
                self.draw();
                self.with(|this| assert!(this.workspace_controls.open && crate::system::is_dimmed(&this.layer)));
                demo::frame(self.window, 1500, None);
                demo::save_last("docking-layouts.png");
                self.press("panel:Output");
                self.shows(&[Panel::Output]);
                self.press("panel:Output");
                self.hides(&[Panel::Output]);
                // Its button closes it, and so does a click elsewhere.
                self.press("space:layouts");
                self.with(|this| assert!(!this.workspace_controls.open));
                self.press("space:layouts");
                // The menu covers most of this small window, but not its left edge.
                let files = self.area(Panel::Files);
                let files = gpui::point(files.left() + gpui::px(40.), files.center().y);
                crate::run_test_input(crate::TestInput::Click(files), self.window, self.cx);
                self.draw();
                self.with(|this| assert!(!this.workspace_controls.open && !crate::system::is_dimmed(&this.layer)));
                demo::clip_end();
                println!("DOCKING MENU PASS the layouts and the panels float over the view");
            }
            6 => {
                self.command(Command::Profile(ProfileId::Workbench));
                demo::clip("docking-workbench");
                self.shows(&[Panel::Viewport]);
                self.press("side:Left");
                self.press("side:Right");
                self.shows(&[Panel::Scene, Panel::Files, Panel::Viewport, Panel::Inspector]);
            }
            7 => {
                demo::frame(self.window, 1500, None);
                demo::save_last("docking-workbench.png");
                let from = self.at("grip:Inspector");
                let files = self.area(Panel::Files);
                let bottom = point(files.center().x, files.bottom() - px(40.));
                self.hold(from);
                self.moved(bottom);
                self.release(bottom);
                assert!(self.area(Panel::Inspector).top() >= self.area(Panel::Files).bottom());
                self.press("grip:Inspector");
                self.press("panel-menu:menu:Placer à droite de la fenêtre");
                assert!(self.area(Panel::Inspector).left() >= self.area(Panel::Viewport).right());
                self.press("space:layouts");
                self.draw();
                demo::frame(self.window, 1500, None);
                demo::save_last("docking-workbench-layouts.png");
                self.key("escape");
                self.with(|this| assert!(!this.workspace_controls.open));
                demo::clip_end();
                println!("DOCKING WORKBENCH PASS the same with the handles of the headers");
            }
            _ => self.with(|this| assert!(!this.document.dirty())),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    super::shader_editor::run(entity, window, cx, "DOCKING", STEPS, |test, step| test.docking(step));
}
