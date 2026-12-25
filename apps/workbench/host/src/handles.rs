//! The handles of the selected node in the view: the sides of a shape, the points of a
//! path or a polygon. Godot draws them and moves the live values, `preview/handles.gd`.

use crate::document::HandleEdit;
use crate::messages::Flow;
use crate::*;

/// The nodes whose points one can add and remove, as Godot's editors of curves and polygons do.
const POINTS: [&str; 9] = ["Path2D", "Path3D", "CollisionPolygon2D", "Polygon2D", "LightOccluder2D", "Line2D", "CollisionPolygon3D", "CSGPolygon3D", "OccluderInstance3D"];

/// What a click does on the points of the selected node.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum PointMode {
    #[default]
    Edit,
    Add,
    Remove,
}

impl PointMode {
    const ALL: [Self; 3] = [Self::Edit, Self::Add, Self::Remove];

    fn key(self) -> &'static str {
        match self {
            Self::Edit => "edit",
            Self::Add => "add",
            Self::Remove => "remove",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Edit => "CurveEdit",
            Self::Add => "CurveCreate",
            Self::Remove => "CurveDelete",
        }
    }

    fn tip(self, path: bool) -> &'static str {
        match self {
            Self::Edit if path => "Sélectionner les points\n⇧ glisser : sortir les tangentes\n⌥ glisser : séparer les tangentes\nClic sur la courbe : la couper · Clic droit : supprimer",
            Self::Edit => "Modifier les points\nClic sur un bord : le couper · Clic droit : supprimer",
            Self::Add => "Ajouter un point",
            Self::Remove => "Supprimer un point",
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct HandleEnd {
    id: u64,
    #[serde(default)]
    error: Option<String>,
    /// The empty slot a first point needs, with the class to put in it.
    #[serde(default)]
    missing: String,
    #[serde(default)]
    class: String,
    #[serde(flatten)]
    edit: HandleEdit,
}

impl Workbench {
    fn single_class(&self) -> Option<&str> {
        let [path] = &self.selected_paths[..] else { return None };
        self.nodes.iter().find(|row| &row.path == path).map(|row| row.class.as_str())
    }

    /// Whether the selected node has points to add and remove.
    pub(crate) fn has_points(&self) -> bool {
        self.camera_view.is_none() && self.single_class().is_some_and(|class| POINTS.contains(&class))
    }

    pub(crate) fn set_point_mode(&mut self, mode: PointMode) {
        if self.point_mode != mode {
            self.point_mode = mode;
            self.send(&format!("handle_mode {}", mode.key()));
        }
    }

    /// Asks Godot to change the points at once, without a drag.
    fn ask_points(&mut self, command: &str, place: &str) -> bool {
        if self.busy() || self.painting() || self.placing.is_some() || !self.has_points() || self.properties.pending_edit.is_some() {
            return false;
        }
        self.gesture_id += 1;
        let id = self.gesture_id;
        match self.send_command(&format!("{command} {id}{place}")) {
            Ok(()) => self.viewport_drag = Some(ViewportDrag { id, component: Component::Position, started: None, ending: true, modal: None }),
            Err(error) => self.status = format!("Le viewport Godot est indisponible. {error}"),
        }
        true
    }

    /// Removes the point under a right click, if there is one.
    pub(crate) fn erase_point(&mut self, point: Point<Pixels>, scale: f32) {
        if self.view_index_at(point, scale).is_some_and(|index| index != self.active_view) {
            return;
        }
        let [x, y] = self.point_in_viewport(point, scale);
        self.ask_points("handle_erase", &format!(" {x} {y}"));
    }

    pub(crate) fn on_handle_start(&mut self, id: u64) -> Flow {
        // The step of the magnet is the one of a move, whatever tool is on.
        if let Some(drag) = self.viewport_drag.as_mut().filter(|drag| drag.id == id) {
            drag.component = Component::Position;
        }
        Flow::Break(None)
    }

    pub(crate) fn on_handle_end(&mut self, message: HandleEnd, cx: &mut Context<Self>) -> Flow {
        let HandleEnd { id, error, missing, class, edit } = message;
        if self.viewport_drag.as_ref().is_none_or(|drag| drag.id != id) {
            return Flow::Break(None);
        }
        self.viewport_drag = None;
        let result = if let Some(error) = error {
            Err(error)
        } else if !missing.is_empty() {
            self.new_resource(&missing, &class).map(|()| self.status = "Courbe créée. Cliquez pour poser le premier point.".into())
        } else {
            let overridden = self.nodes.iter().any(|row| row.path == edit.path && (row.inherited || row.editable));
            self.document.edit_handle(&edit, overridden, &self.selected_paths)
                .and_then(|change| change.map_or(Ok(()), |change| self.stage_edit(change)))
        };
        if let Err(error) = result {
            assert!(self.verify.is_none(), "handle edit failed: {error}");
            self.send("handle_restore");
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    /// The tools of the points, beside those of the transform as in Godot's toolbar.
    pub(crate) fn point_tools(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        if !self.has_points() || self.painting() {
            return None;
        }
        let class = self.single_class().unwrap_or_default();
        let path = class.starts_with("Path");
        let closes = path || matches!(class, "Line2D" | "LightOccluder2D");
        let tools = PointMode::ALL.map(|mode| {
            let id = format!("points:{}", mode.key());
            theme::icon_control(mode.icon(), self.point_mode == mode)
                .id(mode.icon())
                .relative()
                .children(self.point_of(id, cx))
                .tooltip(theme::hint(mode.tip(path)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    this.set_point_mode(mode);
                    cx.notify();
                }))
        });
        let close = closes.then(|| {
            theme::icon_quiet("CurveClose")
                .id("CurveClose")
                .relative()
                .children(self.point_of("points:close".to_owned(), cx))
                .tooltip(theme::hint("Fermer la courbe, ou la rouvrir"))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    this.ask_points("handle_close", "");
                    cx.notify();
                }))
        });
        Some(theme::tool_group().children(tools).children(close))
    }
}
