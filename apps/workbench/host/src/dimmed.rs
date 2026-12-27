//! The native 3D view covers all that the window draws. Under a dialog, it is
//! dimmed like the rest, and a hole in it lets the dialog show.

use crate::Layer;
use crate::layout::Panel;
use gpui::{Bounds, Pixels};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{Encoding, RefEncode, class, msg_send};
use objc2_foundation::{NSPoint, NSRect, NSSize};

#[repr(C)]
struct CGColor([u8; 0]);

// SAFETY: Core Graphics declares CGColorRef as a pointer to this opaque struct.
unsafe impl RefEncode for CGColor {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
}

/// The parts of a view of this size around `hole`, from its top left corner.
fn around(size: [f64; 2], hole: [f64; 4]) -> [[f64; 4]; 4] {
    let [width, height] = size;
    let clamp = |value: f64, end: f64| value.clamp(0., end);
    let (left, top) = (clamp(hole[0], width), clamp(hole[1], height));
    let (right, bottom) = (clamp(hole[0] + hole[2], width), clamp(hole[1] + hole[3], height));
    [[0., 0., width, top], [0., bottom, width, height - bottom], [0., top, left, bottom - top], [right, top, width - right, bottom - top]]
}

/// Dims the view around a dialog, or shows it whole again. Both are places in the window.
pub(crate) fn dim(layer: &Layer, view: Bounds<Pixels>, dialog: Option<Bounds<Pixels>>) {
    cut(layer, view, dialog.map(|dialog| (dialog, Cover::Dialog)));
}

/// What floats over the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cover {
    /// It waits for an answer: the view is dimmed around it.
    Dialog,
    Menu,
    /// The place where a dragged panel goes: the view shows through.
    Drop,
}

/// Makes a hole in the view, for what floats over it.
fn cut(layer: &Layer, view: Bounds<Pixels>, cover: Option<(Bounds<Pixels>, Cover)>) {
    let number = |value: Pixels| f64::from(f32::from(value));
    // SAFETY: the layers are made and kept by Core Animation on the window's thread.
    unsafe {
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction), setDisableActions: true];
        let mask: Option<Retained<AnyObject>> = cover.map(|(dialog, cover)| {
            let size = [number(view.size.width), number(view.size.height)];
            let hole = [
                number(dialog.origin.x - view.origin.x),
                number(dialog.origin.y - view.origin.y),
                number(dialog.size.width),
                number(dialog.size.height),
            ];
            let mask: Retained<AnyObject> = msg_send![class!(CALayer), layer];
            let _: () = msg_send![&*mask, setFrame: NSRect::new(NSPoint::new(0., 0.), NSSize::new(size[0], size[1]))];
            let black: Retained<AnyObject> = msg_send![class!(NSColor), blackColor];
            let flipped: bool = msg_send![&*layer.0, contentsAreFlipped];
            let half: Retained<AnyObject> = msg_send![&*black, colorWithAlphaComponent: 0.5f64];
            let inside = (cover == Cover::Drop).then_some((hole, &half));
            for ([x, y, width, height], color) in around(size, hole).map(|part| (part, &black)).into_iter().chain(inside) {
                let color: *const CGColor = msg_send![&**color, CGColor];
                let part: Retained<AnyObject> = msg_send![class!(CALayer), layer];
                // Core Animation counts from the bottom, unless a view above says otherwise.
                let y = if flipped { y } else { size[1] - y - height };
                let _: () = msg_send![&*part, setFrame: NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))];
                let _: () = msg_send![&*part, setBackgroundColor: color];
                let _: () = msg_send![&*mask, addSublayer: &*part];
            }
            mask
        });
        let _: () = msg_send![&*layer.0, setMask: mask.as_deref()];
        let _: () = msg_send![&*layer.0, setOpacity: if cover.is_some_and(|(_, cover)| cover == Cover::Dialog) { 0.5f32 } else { 1. }];
        let _: () = msg_send![class!(CATransaction), commit];
    }
}

impl crate::Workbench {
    /// Whether a dialog waits for an answer.
    pub(crate) fn asking(&self) -> bool {
        self.external.asked.is_some() || self.node_classes.dialog.is_some() || self.sprites.cutter.is_some() || self.tree_tools.renaming.is_some()
    }

    /// Closes the menus that a dialog covers, and those whose panel is no
    /// longer there: a menu would show over the first, and leave its hole
    /// without the second.
    pub(crate) fn drop_menus(&mut self) {
        let asking = self.asking();
        if asking {
            self.script.trail = None;
        }
        if self.header_menu.is_some_and(|(panel, _)| asking || !self.panel_shown(panel)) {
            self.header_menu = None;
        }
        if self.workspace_controls.types.is_some_and(|panel| asking || !self.panel_shown(panel)) {
            self.workspace_controls.types = None;
        }
        if self.workspace_controls.panel_of_menu().is_some_and(|panel| asking || !self.panel_shown(panel)) {
            self.workspace_controls.close_panel_menu();
        }
        if asking || !self.panel_shown(Panel::Files) {
            self.files.menu = None;
        }
        if self.context_menu.as_ref().is_some_and(|menu| asking || !self.panel_shown(menu.panel)) {
            self.context_menu = None;
        }
        if asking || !self.panel_shown(Panel::Audio) {
            self.audio.close_menu();
        }
        for (editor, shaders) in [(Panel::Script, false), (Panel::Shader, true)] {
            if asking || !crate::theme::godot() || !self.panel_shown(editor) {
                self.script.ui_mut(shaders).menu = None;
            }
        }
    }

    /// Whether something floats over the panels in this frame.
    fn floating(&self) -> bool {
        self.asking() || self.workspace_controls.floats() || self.menu_open()
    }

    /// Whether a menu is open under the pointer: it may leave its panel.
    fn menu_open(&self) -> bool {
        self.files.menu.is_some() || self.context_menu.is_some() || self.audio.menu_open() || self.script.menu_open()
    }

    /// The view is whole again when nothing floats over it any more.
    pub(crate) fn uncover_view(&mut self) {
        if self.covered.is_some() && !self.floating() {
            self.covered = None;
            dim(&self.layer, self.view, None);
            crate::demo::set_cover(None);
        }
    }

    /// Lets what fills its parent show over the 3D view.
    pub(crate) fn cover(&self, cover: Cover, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement + use<> {
        use gpui::Styled;
        let entity = cx.entity();
        gpui::canvas(
            move |bounds, _, cx| {
                entity.update(cx, |this, _| {
                    this.covered = Some((bounds, cover));
                    cut(&this.layer, this.view, Some((bounds, cover)));
                    crate::demo::set_cover(Some((bounds, cover)));
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

/// For the tests: whether the view has its hole.
pub(crate) fn is_dimmed(layer: &Layer) -> bool {
    // SAFETY: as above.
    let mask: Option<Retained<AnyObject>> = unsafe { msg_send![&*layer.0, mask] };
    mask.is_some()
}

#[cfg(test)]
mod tests {
    use super::around;

    #[test]
    fn the_view_shows_around_the_dialog_only() {
        let area = |parts: [[f64; 4]; 4]| parts.iter().map(|part| part[2] * part[3]).sum::<f64>();
        assert_eq!(area(around([100., 50.], [20., 10., 30., 20.])), 5000. - 600.);
        assert_eq!(area(around([100., 50.], [-10., -10., 30., 20.])), 5000. - 200.);
        assert_eq!(area(around([100., 50.], [200., 0., 30., 20.])), 5000.);
    }
}
