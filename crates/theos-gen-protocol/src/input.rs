//! Input declarations of a recipe.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// The declaration of one recipe input, internally tagged by `type`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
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
    #[serde(skip)]
    Other {
        /// The value of `type`.
        type_name: String,
        /// The whole declaration object.
        raw: Value,
    },
}

/// The known shapes, used to read a declaration whose `type` is one of them.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Known {
    Number {
        #[serde(default)]
        default: Option<f64>,
        #[serde(default)]
        min: Option<f64>,
        #[serde(default)]
        max: Option<f64>,
        #[serde(default)]
        integer: bool,
    },
    Enum {
        values: Vec<String>,
        #[serde(default)]
        default: Option<String>,
    },
    Feature {
        #[serde(default)]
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
