//! Hiding secret values in the raw text of a settings file.
use std::fmt::Write as _;

/// `text` with every line whose dotted key is in `secret_keys` replaced by `<key> = «hidden»`.
///
/// This is a line scan, not a parser: it only masks, and the structure of the text is kept. It
/// follows `[table]` headers to know a key's full path.
#[must_use]
pub fn mask(text: &str, secret_keys: &[&str]) -> String {
    let mut header = String::new();
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let ending = &line[body.len()..];
        let trimmed = body.trim_start();
        if trimmed.starts_with('[') {
            header = path(trimmed.trim_matches(['[', ']', ' ', '\t']));
        } else if let Some((key, _)) = trimmed
            .split_once('=')
            .filter(|_| !trimmed.starts_with('#'))
        {
            let key = key.trim();
            let full = if header.is_empty() {
                path(key)
            } else {
                format!("{header}.{}", path(key))
            };
            if secret_keys.contains(&full.as_str()) {
                let indent = &body[..body.len() - trimmed.len()];
                let _ = write!(out, "{indent}{key} = «hidden»{ending}");
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

/// A dotted key without spaces or quotes around its parts.
fn path(key: &str) -> String {
    key.split('.')
        .map(|part| part.trim().trim_matches(['"', '\'']))
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::mask;

    #[test]
    fn masks_under_header_dotted_and_crlf() {
        let text = "[llm]\r\nendpoint = \"x\"\r\napi_key = \"s1\"\r\n";
        assert_eq!(
            mask(text, &["llm.api_key"]),
            "[llm]\r\nendpoint = \"x\"\r\napi_key = «hidden»\r\n"
        );
        assert_eq!(
            mask("llm.api_key = \"s\"\n", &["llm.api_key"]),
            "llm.api_key = «hidden»\n"
        );
        assert_eq!(
            mask("# api_key = 1\n[x]\napi_key = 1\n", &["llm.api_key"]),
            "# api_key = 1\n[x]\napi_key = 1\n"
        );
    }
}
