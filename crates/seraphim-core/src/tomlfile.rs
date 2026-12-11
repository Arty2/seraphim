//! Seraphim's data files written and read as TOML.
//!
//! `seraphim.show.toml`, `seraphim.history.toml` and the profiles, like the settings
//! and the keys. TOML has no `null`: a value that's empty (`None`) is left out, and
//! reads back as empty.

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Why a file couldn't be written or read as TOML.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Error(String);

/// `value` as a TOML document.
///
/// # Errors
///
/// When it holds what TOML can't (an empty value in a list, a number past 2⁶³).
pub fn to_string<T: Serialize>(value: &T) -> Result<String, Error> {
    let mut v = serde_json::to_value(value).map_err(|e| Error(e.to_string()))?;
    drop_empty(&mut v);
    toml::to_string_pretty(&v).map_err(|e| Error(e.to_string()))
}

/// Reads a TOML document as `T`.
///
/// # Errors
///
/// When the text isn't TOML, or isn't a `T`.
pub fn from_str<T: DeserializeOwned>(text: &str) -> Result<T, Error> {
    let v: toml::Value = toml::from_str(text).map_err(|e| Error(e.message().to_owned()))?;
    let v = serde_json::to_value(v).map_err(|e| Error(e.to_string()))?;
    serde_json::from_value(v).map_err(|e| Error(e.to_string()))
}

/// Leaves out every empty value of a table, at any depth.
fn drop_empty(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(m) => {
            m.retain(|_, x| !x.is_null());
            m.values_mut().for_each(drop_empty);
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(drop_empty),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct T {
        name: String,
        gone: Option<u32>,
        here: Option<u32>,
        list: Vec<Inner>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Inner {
        x: i32,
        y: Option<String>,
    }

    #[test]
    fn empty_values_are_left_out_and_read_back() {
        let t = T {
            name: "a".into(),
            gone: None,
            here: Some(3),
            list: vec![Inner { x: -1, y: None }],
        };
        let text = super::to_string(&t).unwrap();
        assert!(!text.contains("gone") && !text.contains("y ="), "{text}");
        assert_eq!(super::from_str::<T>(&text).unwrap(), t);
        super::from_str::<T>("name = ").unwrap_err();
    }
}
