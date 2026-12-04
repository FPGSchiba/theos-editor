//! Input declarations of a recipe.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// The declaration of one recipe input, internally tagged by `type`.
#[derive(Debug, Clone, PartialEq)]
pub enum InputDecl {
    /// A number, optionally bounded or integral.
    Number {
        /// Default value.
        default: Option<f64>,
        /// Smallest allowed value.
        min: Option<f64>,
        /// Largest allowed value.
        max: Option<f64>,
        /// Whether only whole numbers are allowed.
        integer: bool,
    },
    /// One of a list of values.
    Enum {
        /// The allowed values.
        values: Vec<String>,
        /// Default value.
        default: Option<String>,
    },
    /// One feature of the source version.
    Feature {
        /// Feature types accepted; empty means any.
        parent_types: Vec<String>,
    },
    /// Views, filled from the map's cameras.
    Cameras,
    /// Any other type; kept as it was sent.
    Other {
        /// The value of `type`.
        type_name: String,
        /// The whole declaration object.
        raw: Value,
    },
}

/// The known shapes, used to read a declaration whose `type` is one of them.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Known {
    Number {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        integer: bool,
    },
    Enum {
        values: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<String>,
    },
    Feature {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        parent_types: Vec<String>,
    },
    Cameras,
}

impl<'de> Deserialize<'de> for InputDecl {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        let type_name = raw
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| D::Error::custom("an input declaration needs a string `type`"))?
            .to_owned();
        if !matches!(
            type_name.as_str(),
            "number" | "enum" | "feature" | "cameras"
        ) {
            return Ok(Self::Other { type_name, raw });
        }
        let known = Known::deserialize(&raw).map_err(D::Error::custom)?;
        Ok(match known {
            Known::Number {
                default,
                min,
                max,
                integer,
            } => Self::Number {
                default,
                min,
                max,
                integer,
            },
            Known::Enum { values, default } => Self::Enum { values, default },
            Known::Feature { parent_types } => Self::Feature { parent_types },
            Known::Cameras => Self::Cameras,
        })
    }
}

impl Serialize for InputDecl {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let known = match self {
            Self::Other { raw, .. } => return raw.serialize(serializer),
            Self::Number {
                default,
                min,
                max,
                integer,
            } => Known::Number {
                default: *default,
                min: *min,
                max: *max,
                integer: *integer,
            },
            Self::Enum { values, default } => Known::Enum {
                values: values.clone(),
                default: default.clone(),
            },
            Self::Feature { parent_types } => Known::Feature {
                parent_types: parent_types.clone(),
            },
            Self::Cameras => Known::Cameras,
        };
        known.serialize(serializer)
    }
}
