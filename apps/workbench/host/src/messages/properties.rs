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
            assert!(self.verify.is_none() || self.modes.session, "canvas edit failed: {error}");
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_node_property(&mut self, message: payload::NodeProperty, cx: &mut Context<Self>) -> Flow {
        let payload::NodeProperty { request, error, path, property, before, after, order, node_paths, changes, resource, file } = message;
        if self.properties.pending_edit != Some(request) {
            return Flow::Break(None);
        }
        self.properties.pending_edit = None;
        let after = if crate::mutants::on("default") { after.or(before.clone()) } else { after };
        let change = match error {
            Some(error) => Err(error),
            None if !changes.is_empty() => self.document.set_resource_lines(&file, &resource, &changes, &order, &self.selected_paths),
            None if !file.is_empty() => self.document.set_file_property(
                &file,
                &resource,
                &property,
                before.as_deref(),
                after.as_deref(),
                &order,
                &self.selected_paths,
            ),
            None if resource.is_empty() => {
                self.document.set_node_property(&path, &property, before.as_deref(), after.as_deref(), &order, node_paths.as_deref())
            }
            None => self.document.set_resource_property(
                &resource,
                &property,
                before.as_deref(),
                after.as_deref(),
                &order,
                &self.selected_paths,
            ),
        };
        let unchanged = matches!(change, Ok(None));
        let result = change.and_then(|change| change.map_or(Ok(()), |change| self.stage_edit(change)));
        if unchanged || result.is_err() {
            // No scene is coming to replace the dragged value.
            self.end_live();
            self.ramps.settle();
            self.values.settle();
        }
        if let Err(error) = result {
            assert!(self.verify.is_none() || self.modes.session, "property edit failed: {error}");
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_node_resource_new(&mut self, message: payload::NodeResourceNew, cx: &mut Context<Self>) -> Flow {
        let payload::NodeResourceNew { request, error, path, resource, property, class, order, holder } = message;
        if self.properties.pending_edit != Some(request) {
            return Flow::Break(None);
        }
        self.properties.pending_edit = None;
        let change = match error {
            Some(error) => Err(error),
            None if holder.is_empty() => self.document.new_sub_resource(&path, &resource, &property, &class, &order),
            None => self.document.new_file_sub_resource(&holder, &resource, &property, &class, &order, &self.selected_paths),
        };
        let result = change.and_then(|change| self.stage_edit(change));
        if result.is_ok() {
            self.resource_created();
        }
        if let Err(error) = result {
            assert!(self.verify.is_none() || self.modes.session, "property edit failed: {error}");
            self.status = error;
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
            assert!(self.verify.is_none() || self.modes.session, "resource save failed: {error}");
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    pub(crate) fn on_node_resource_file(&mut self, message: payload::NodeResourceFile, cx: &mut Context<Self>) -> Flow {
        let payload::NodeResourceFile { request, error, path, resource, property, file, kind, uid, stored, order, holder } = message;
        if self.properties.pending_edit != Some(request) {
            return Flow::Break(None);
        }
        self.properties.pending_edit = None;
        let external = document::ExternalFile { kind: &kind, uid: &uid, path: &file };
        let external = (!file.is_empty()).then_some(&external);
        let change = match error {
            Some(error) => Err(error),
            None if holder.is_empty() => self.document.set_resource_file(&path, &resource, &property, external, stored, &order),
            None => self.document.set_file_resource_file(&holder, &resource, &property, external, stored, &order, &self.selected_paths),
        };
        let result = change.and_then(|change| self.stage_edit(change));
        if let Err(error) = result {
            assert!(self.verify.is_none() || self.modes.session, "resource file edit failed: {error}");
            self.discard_new_shader();
            self.status = error;
        } else {
            self.open_new_shader(cx);
        }
        cx.notify();
        Flow::Continue(())
    }
}
