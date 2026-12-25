use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Property {
    Energy,
    Color,
    Shadows,
    OmniRange,
    SpotRange,
    SpotAngle,
    Projection,
    Fov,
    Size,
    Near,
    Far,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PropertyValue {
    Number(f64),
    Color([f64; 4]),
    Toggle(bool),
    Projection(u8),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Optics {
    Light {
        color: [f64; 4],
        energy: f64,
        shadows: bool,
        omni_range: Option<f64>,
        spot_range: Option<f64>,
        spot_angle: Option<f64>,
    },
    Camera {
        projection: u8,
        fov: f64,
        size: f64,
        near: f64,
        far: f64,
    },
}

impl Optics {
    pub fn fields(&self) -> Vec<(Property, PropertyValue)> {
        use Property::*;
        let number = PropertyValue::Number;
        match *self {
            Self::Light {
                color,
                energy,
                shadows,
                omni_range,
                spot_range,
                spot_angle,
            } => {
                let mut fields = vec![
                    (Energy, number(energy)),
                    (Color, PropertyValue::Color(color)),
                    (Shadows, PropertyValue::Toggle(shadows)),
                ];
                fields.extend(
                    [
                        (OmniRange, omni_range),
                        (SpotRange, spot_range),
                        (SpotAngle, spot_angle),
                    ]
                    .into_iter()
                    .filter_map(|(property, value)| value.map(|value| (property, number(value)))),
                );
                fields
            }
            Self::Camera {
                projection,
                fov,
                size,
                near,
                far,
            } => {
                let framing = if projection == 0 {
                    (Fov, number(fov))
                } else {
                    (Size, number(size))
                };
                vec![
                    (Projection, PropertyValue::Projection(projection)),
                    framing,
                    (Near, number(near)),
                    (Far, number(far)),
                ]
            }
        }
    }

    pub fn allows(&self, property: Property, value: PropertyValue) -> Result<(), &'static str> {
        if let Self::Camera { near, far, .. } = *self {
            match (property, value) {
                (Property::Near, PropertyValue::Number(value)) if value >= far => {
                    return Err("Le plan proche doit précéder le plan lointain.");
                }
                (Property::Far, PropertyValue::Number(value)) if value <= near => {
                    return Err("Le plan lointain doit suivre le plan proche.");
                }
                _ => {}
            }
        }
        Ok(())
    }
}

impl Property {
    pub fn key(self) -> &'static str {
        match self {
            Self::Energy => "light_energy",
            Self::Color => "light_color",
            Self::Shadows => "shadow_enabled",
            Self::OmniRange => "omni_range",
            Self::SpotRange => "spot_range",
            Self::SpotAngle => "spot_angle",
            Self::Projection => "projection",
            Self::Fov => "fov",
            Self::Size => "size",
            Self::Near => "near",
            Self::Far => "far",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Energy => "Énergie",
            Self::Color => "Couleur",
            Self::Shadows => "Ombres",
            Self::OmniRange | Self::SpotRange => "Portée",
            Self::SpotAngle => "Demi-angle",
            Self::Projection => "Projection",
            Self::Fov => "Champ de vision",
            Self::Size => "Taille",
            Self::Near => "Plan proche",
            Self::Far => "Plan lointain",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Fov | Self::SpotAngle => "°",
            _ => "",
        }
    }

    pub fn source(self, value: PropertyValue) -> Result<String, &'static str> {
        use PropertyValue::*;
        match (self, value) {
            (Self::Color, Color(rgba))
                if rgba.into_iter().all(|channel| (channel as f32).is_finite()) =>
            {
                let [r, g, b, a] = rgba;
                Ok(format!("Color({r}, {g}, {b}, {a})"))
            }
            (Self::Shadows, Toggle(value)) => Ok(value.to_string()),
            (Self::Projection, Projection(value @ 0..=2)) => Ok(value.to_string()),
            (Self::Energy, Number(value)) if value >= 0. && (value as f32).is_finite() => {
                Ok(value.to_string())
            }
            (
                Self::OmniRange | Self::SpotRange | Self::Size | Self::Near | Self::Far,
                Number(value),
            ) if (value as f32) > 0. && (value as f32).is_finite() => Ok(value.to_string()),
            (Self::Fov, Number(value)) if value > 0. && value < 180. => Ok(value.to_string()),
            (Self::SpotAngle, Number(value)) if value > 0. && value <= 180. => {
                Ok(value.to_string())
            }
            _ => Err("Valeur hors limites pour cette propriété."),
        }
    }
}

impl PropertyValue {
    pub fn display(self, property: Property) -> String {
        match self {
            Self::Number(value) => format!("{value:.3}{}", property.unit()),
            Self::Color(rgba) => format!("#{:06X}", color_swatch(rgba)),
            Self::Toggle(value) => if value { "Activées" } else { "Désactivées" }.into(),
            Self::Projection(value) => match value {
                0 => "Perspective",
                1 => "Orthogonale",
                2 => "Frustum",
                _ => "Inconnue",
            }
            .into(),
        }
    }

    pub fn parse(self, input: &str) -> Option<Self> {
        match self {
            Self::Number(_) => crate::numbers::evaluate(input).map(Self::Number),
            Self::Color([_, _, _, alpha]) => {
                let digits = input.strip_prefix('#').unwrap_or(input);
                if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return None;
                }
                let color = u32::from_str_radix(digits, 16).ok()?;
                let channel = |shift| f64::from((color >> shift) & 255_u32) / 255.;
                Some(Self::Color([channel(16), channel(8), channel(0), alpha]))
            }
            _ => None,
        }
    }
}

pub fn color_swatch(rgba: [f64; 4]) -> u32 {
    let [r, g, b, _] = rgba.map(|channel| (channel.clamp(0., 1.) * 255.).round() as u32);
    (r << 16) | (g << 8) | b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_color_replacement_preserves_alpha_and_rejects_malformed_input() {
        let color = PropertyValue::Color([0., 0., 0., 0.5]);
        assert_eq!(
            color.parse("#FF0080"),
            Some(PropertyValue::Color([1., 0., 128. / 255., 0.5]))
        );
        assert_eq!(color.parse("+FF000"), None);
    }

    #[test]
    fn rejects_inverted_clip_planes() {
        let camera = Optics::Camera {
            projection: 0,
            fov: 75.,
            size: 1.,
            near: 0.05,
            far: 100.,
        };
        assert!(
            camera
                .allows(Property::Near, PropertyValue::Number(100.))
                .is_err()
        );
        assert!(
            camera
                .allows(Property::Far, PropertyValue::Number(0.01))
                .is_err()
        );
        assert!(
            camera
                .allows(Property::Far, PropertyValue::Number(500.))
                .is_ok()
        );
    }
}
