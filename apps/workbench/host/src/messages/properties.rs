//! Godot's answers to the inspector's edits of properties and resources.

use super::{Flow, payload};
use crate::*;

impl Workbench {
    pub(crate) fn on_node_properties(&mut self, message: payload::NodeProperties, cx: &mut Context<Self>) -> Flow {
        let payload::NodeProperties { request, error, path, groups } = message;
        if self.properties.pending != Some(request) {
            return Flow::Break(None);
        }
        self.properties.pending = None;
        match error {
            Some(error) => self.status = error,
            None => self.set_properties(path, groups),
        }
        cx.notify();
        if let Some(stage) = self.test.props_next.take() {
            return Flow::Break(if self.modes.level {
                self.verify_level_listed(stage)
            } else if self.modes.collections {
                self.verify_collections_listed(stage)
            } else if self.modes.assets {
                self.verify_assets_listed(stage)
            } else if self.modes.editable {
                self.verify_editable_listed(stage)
            } else if self.modes.inherited {
                self.verify_inherited_listed(stage)
            } else if self.modes.instances {
                self.verify_instances_listed(stage)
            } else if self.modes.resources {
                self.verify_resources_listed(stage)
            } else {
                self.verify_properties_listed(stage)
            });
        }
        Flow::Continue(())
    }

    pub(crate) fn on_canvas_end(&mut self, message: payload::CanvasEnd, cx: &mut Context<Self>) -> Flow {
        let payload::CanvasEnd { id, error, nodes } = message;
        if self.viewport_drag.as_ref().is_some_and(|drag| drag.id == id) {
            self.viewport_drag = None;
        } else if self.properties.pending_edit == Some(id) {
            self.properties.pending_edit = None;
            if error.is_some() || nodes.is_empty() {
                self.values.settle();
            }
        } else {
            return Flow::Break(None);
        }
        let result = match error {
            Some(error) => Err(error),
            None if nodes.is_empty() => Ok(()),
            None => self.document.set_canvas_properties(&nodes, &self.selected_paths)
                .and_then(|change| self.stage_edit(change)),
        };
        if let Err(error) = result {
            self.refuse_edit("canvas edit failed", error);
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_node_resource_save(&mut self, message: payload::NodeResourceSave, cx: &mut Context<Self>) -> Flow {
        let payload::NodeResourceSave { request, error, path, embedded, file, text, uid, kind } = message;
        if self.properties.pending_edit != Some(request) {
            return Flow::Break(None);
        }
        self.properties.pending_edit = None;
        self.number_input = None;
        let result = match error {
            Some(error) => Err(error),
            None => self.resource_saved(&path, &embedded, &file, &text, &uid, &kind),
        };
        if let Err(error) = result {
            self.refuse_edit("resource save failed", error);
        }
        cx.notify();
        Flow::Continue(())
    }
}
