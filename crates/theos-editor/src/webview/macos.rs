//! macOS: `WKWebView` reads its editing settings from the app's `NSUserDefaults`. Spell check goes
//! on; automatic spelling correction and automatic quote, dash and text substitution go off, so
//! typed characters and words are kept (G5).

use objc2_foundation::{NSString, NSUserDefaults};

/// The keys `WebKit` reads and the value each takes.
const SETTINGS: [(&str, bool); 5] = [
    ("WebContinuousSpellCheckingEnabled", true),
    ("WebAutomaticSpellingCorrectionEnabled", false),
    ("WebAutomaticQuoteSubstitutionEnabled", false),
    ("WebAutomaticDashSubstitutionEnabled", false),
    ("WebAutomaticTextReplacementEnabled", false),
];

/// Writes [`SETTINGS`] to the standard user defaults of the process.
pub(super) fn prepare() {
    let defaults = NSUserDefaults::standardUserDefaults();
    for (key, value) in SETTINGS {
        defaults.setBool_forKey(value, &NSString::from_str(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // AC: CE-35.3
    #[test]
    fn prepare_sets_spell_check_on_and_substitutions_off() {
        prepare();
        let defaults = NSUserDefaults::standardUserDefaults();
        // Spell check marks words; it never rewrites a typed word in place (G5).
        assert!(
            !defaults.boolForKey(&NSString::from_str("WebAutomaticSpellingCorrectionEnabled")),
            "automatic spelling correction stays off"
        );
        for (key, value) in SETTINGS {
            assert_eq!(
                defaults.boolForKey(&NSString::from_str(key)),
                value,
                "{key}"
            );
        }
    }
}
