//! What Godot reports to the 3D view tests about what it drew.

use crate::messages::{Flow, payload};
use crate::*;

impl Workbench {
    pub(crate) fn on_box_probe(&mut self, message: payload::BoxProbe) -> Flow {
        let payload::BoxProbe { start, end, size } = message;
        assert!(self.modes.box_selection);
        let start = self.test_viewport_point(start, size);
        let end = self.test_viewport_point(end, size);
        assert!(self.view.contains(&start) && self.view.contains(&end));
        if self.test.step == 3 {
            self.test.box_end = Some(end);
            return Flow::Break(Some(TestInput::BoxPreview { start, end }));
        }
        Flow::Break(Some(TestInput::Drag {
            start,
            end,
            cancel: self.test.step == 4,
            snap: self.test.step >= 6,
        }))
    }

    pub(crate) fn on_box_drawn(&mut self) -> Flow {
        println!("BOX PIXELS PASS");
        Flow::Break(Some(TestInput::Release(
            self.test.box_end
                .take()
                .expect("missing rectangle endpoint"),
        )))
    }

    pub(crate) fn on_selection_probe(&mut self, message: payload::SelectionProbe) -> Flow {
        let payload::SelectionProbe { point, size } = message;
        assert!(
            self.modes.selection
                || self.modes.group
                || self.modes.modal_group
                || self.modes.duplicate
                || self.modes.delete
                || self.modes.create
                || self.modes.views
                || self.modes.late
        );
        let pick = self.test_viewport_point(point, size);
        assert!(self.view.contains(&pick));
        if self.modes.late {
            self.test.points.insert("probe".into(), pick);
            return Flow::Break(None);
        }
        if self.modes.create || self.modes.views {
            return Flow::Break(Some(TestInput::Click(pick)));
        }
        Flow::Break(Some(
            if self.modes.group
                || self.modes.modal_group
                || self.modes.duplicate
                || self.modes.delete
                || matches!(self.test.step, 3..=6 | 8 | 10)
            {
                TestInput::ShiftClick(pick)
            } else {
                TestInput::Click(pick)
            },
        ))
    }

    pub(crate) fn on_gizmo_probe(&mut self, message: payload::GizmoProbe) -> Flow {
        let payload::GizmoProbe { start, end, size } = message;
        if self.modes.magnet {
            self.test.handle = Some((self.test_viewport_point(start, size), self.test_viewport_point(end, size)));
            return Flow::Continue(());
        }
        assert!(self.modes.gizmo || self.modes.views);
        if self.modes.views {
            let start = self.test_viewport_point(start, size);
            let end = self.test_viewport_point(end, size);
            return Flow::Break(Some(TestInput::Drag { start, end, cancel: false, snap: false }));
        }
        let start = self.test_viewport_point(start, size);
        let end = self.test_viewport_point(end, size);
        let end = if self.modes.snap && !self.modes.planes && self.test.step != 2 {
            start + (end - start) * 2.
        } else {
            end
        };
        assert!(self.view.contains(&start) && self.view.contains(&end));
        Flow::Break(Some(TestInput::Drag {
            start,
            end,
            cancel: self.test.step == if self.modes.group { 3 } else { 2 },
            snap: self.modes.snap && self.test.step != 2,
        }))
    }
}
