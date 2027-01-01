use serde::{Deserialize, Serialize};

pub type Axes = [f64; 3];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Component {
    #[default]
    Position,
    Rotation,
    Scale,
}

impl Component {
    pub const ALL: [Self; 3] = [Self::Position, Self::Rotation, Self::Scale];

    pub fn key(self) -> &'static str {
        match self {
            Self::Position => "position",
            Self::Rotation => "rotation",
            Self::Scale => "scale",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Position => "Position",
            Self::Rotation => "Rotation",
            Self::Scale => "Échelle",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Position => 0,
            Self::Rotation => 1,
            Self::Scale => 2,
        }
    }

    pub fn defaults(self) -> Axes {
        match self {
            Self::Position | Self::Rotation => [0.; 3],
            Self::Scale => [1.; 3],
        }
    }

    pub fn steps(self) -> Axes {
        match self {
            Self::Position => [0.25, 1., 5.],
            Self::Rotation => [5., 15., 45.],
            Self::Scale => [0.1, 0.25, 1.],
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Pose {
    pub position: Axes,
    pub rotation: Option<Axes>,
    pub rotation_degrees: Option<Axes>,
    pub scale: Option<Axes>,
    // Godot writes Transform3D's basis in row-major order in .tscn files.
    pub basis: [f64; 9],
}

impl Pose {
    pub fn axes(self, component: Component) -> Option<Axes> {
        match component {
            Component::Position => Some(self.position),
            Component::Rotation => self.rotation_degrees,
            Component::Scale => self.scale,
        }
    }
}
