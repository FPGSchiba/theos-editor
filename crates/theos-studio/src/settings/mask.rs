//! Hiding secret values in the raw text of a settings file.

use toml_edit::Value;

use super::layers::LayerFile;
use super::os_store::secret_keys;

/// The text shown instead of a secret's value.
const HIDDEN: &str = "«hidden»";
/// The text shown instead of a file whose secret could not be masked.
const UNMASKABLE: &str = "«hidden: this file holds a secret that could not be masked»";

/// The text of `file` with the value of every secret setting replaced by `«hidden»`.
///
/// `toml_edit` does the work: each secret key present is set to a placeholder string and the
/// document rendered, so inline tables, dotted keys and multi-line strings are masked as well.
#[must_use]
pub fn masked_text(file: &LayerFile) -> String {
    let mut copy = file.clone();
    for key in secret_keys() {
        if copy.get(key).is_some() {
            // Never fail open: a file whose secret cannot be masked is not shown at all.
            if copy.set(key, Value::from(HIDDEN)).is_err() {
                return UNMASKABLE.to_string();
            }
        }
    }
    copy.render().replace(&format!("\"{HIDDEN}\""), HIDDEN)
}

#[cfg(test)]
mod tests {
    use super::masked_text;
    use crate::settings::layers::LayerFile;

    #[test]
    fn masks_under_header_dotted_and_crlf() {
        let text = "[llm]\r\nendpoint = \"x\"\r\napi_key = \"s1\"\r\n";
        assert_eq!(
            masked_text(&LayerFile::parse(text).unwrap()),
            "[llm]\r\nendpoint = \"x\"\r\napi_key = «hidden»\r\n"
        );
        assert_eq!(
            masked_text(&LayerFile::parse("llm.api_key = \"s\"\n").unwrap()),
            "llm.api_key = «hidden»\n"
        );
        let other = "# api_key = 1\n[x]\napi_key = 1\n";
        assert_eq!(masked_text(&LayerFile::parse(other).unwrap()), other);
    }
}
