//! The few lines that say why a GitHub Actions job failed, picked from its log.
//!
//! The log comes from `gh api repos/<repo>/actions/jobs/<id>/logs`: each line reads
//! `<timestamp> <text>`, and the first one starts with a UTF-8 byte order mark. (The
//! `gh run view --log-failed` shape `<job>\t<step>\t<timestamp> <text>` is read too.) The filter
//! keeps, in order: the rows of the gate's verdict table that say `FAIL`, nextest's `FAIL [`
//! lines with their `panicked at` line and the line after it, cargo's `error[` and `error:`
//! lines, and `##[error]` lines.

/// The most lines the digest returns.
pub const MAX_LINES: usize = 10;
/// The most characters of one digest line.
pub const MAX_CHARS: usize = 200;

/// What the digest says when no rule matched.
const NOTHING_FOUND: &str = "(no failure lines found in the log; open the link)";

/// The tab that separates the job, the step and the text of a log line.
const TAB: char = '\u{9}';

/// The byte order mark the first line of a job log starts with.
const BOM: char = '\u{feff}';

/// The gate prints one row per check, `FAIL` and the check's name, at the start of the line.
const GATE_FAIL_ROW: &str = "FAIL  ";

/// Picks the failure lines of a job log: at most [`MAX_LINES`], each cut to [`MAX_CHARS`]
/// characters, without repeats, in the order of the log.
#[must_use]
pub fn digest(log: &str) -> Vec<String> {
    let clean: Vec<String> = log.lines().map(plain).collect();
    let texts: Vec<&str> = clean.iter().map(|line| text_of(line)).collect();
    let mut found: Vec<String> = Vec::new();
    for (at, text) in texts.iter().enumerate() {
        let mut keep = |line: &str| {
            let line = cut(line.trim_start());
            if !found.contains(&line) {
                found.push(line);
            }
        };
        if text.starts_with(GATE_FAIL_ROW)
            || text.contains("FAIL [")
            || text.starts_with("error[")
            || text.starts_with("error:")
            || text.contains("##[error]")
        {
            keep(text);
        } else if text.contains("panicked at") {
            keep(text);
            if let Some(next) = texts.get(at + 1).filter(|next| !next.trim().is_empty()) {
                keep(next);
            }
        }
        if found.len() >= MAX_LINES {
            break;
        }
    }
    found.truncate(MAX_LINES);
    if found.is_empty() {
        found.push(NOTHING_FOUND.to_owned());
    }
    found
}

/// A line of text from GitHub as one clean line (see [`single_line`]), at most [`MAX_CHARS`]
/// characters.
#[must_use]
pub fn clean_line(line: &str) -> String {
    cut(&single_line(line))
}

/// Text from outside as one line: ANSI colours removed, every control character (newline, tab,
/// a stray ESC) turned into a space, runs of spaces collapsed, the ends trimmed.
#[must_use]
pub fn single_line(text: &str) -> String {
    let plain = plain(text);
    plain
        .split(|c: char| c == ' ' || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A log line as plain text: ANSI escape sequences are removed, then every other control
/// character (a bare carriage return, a stray ESC) becomes a space, except the tabs of the prefix.
fn plain(line: &str) -> String {
    let text = anstream::adapter::strip_str(line.trim_start_matches(BOM)).to_string();
    text.chars()
        .map(|c| if c != TAB && c.is_control() { ' ' } else { c })
        .collect()
}

/// The text of a log line without its `<job>\t<step>\t` prefix and its timestamp.
fn text_of(line: &str) -> &str {
    let line = line.trim_end_matches('\r');
    let mut parts = line.splitn(3, '\t');
    let rest = match (parts.next(), parts.next(), parts.next()) {
        (Some(_), Some(_), Some(rest)) => rest,
        _ => line,
    };
    match rest.split_once(' ') {
        Some((stamp, text)) if is_timestamp(stamp) => text,
        _ if is_timestamp(rest) => "",
        _ => rest,
    }
}

/// Whether a word is an ISO timestamp such as `2026-12-01T12:17:37.5859299Z`.
fn is_timestamp(word: &str) -> bool {
    let bytes = word.as_bytes();
    bytes.len() >= 20
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[10] == b'T'
        && word.ends_with('Z')
}

/// At most [`MAX_CHARS`] characters of a line, cut on a character boundary; tabs become spaces.
fn cut(line: &str) -> String {
    line.chars()
        .take(MAX_CHARS)
        .map(|c| if c == TAB { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GATE: &str = include_str!("../../tests/fixtures/pr-watch/log-gate-fail.txt");
    const NEXTEST: &str = include_str!("../../tests/fixtures/pr-watch/log-nextest-fail.txt");
    const CARGO: &str = include_str!("../../tests/fixtures/pr-watch/log-cargo-error.txt");

    const API: &str = include_str!("../../tests/fixtures/pr-watch/log-api-job.txt");

    fn line(text: &str) -> String {
        format!("job\tstep\t2026-12-01T12:17:37.5859299Z {text}\n")
    }

    // AC: CE-08W.2
    #[test]
    fn a_gate_table_gives_its_fail_rows() {
        let found = digest(GATE);
        assert_eq!(found.len(), 7, "{found:?}");
        assert_eq!(found[0], "FAIL  commit-msg");
        assert!(
            found[1..].iter().all(|l| l.starts_with("##[error]")),
            "{found:?}"
        );
        assert!(found[6].ends_with("exit code 1."), "{found:?}");
    }

    // AC: CE-08W.2
    #[test]
    fn a_nextest_failure_gives_the_test_and_its_panic() {
        let found = digest(NEXTEST);
        assert_eq!(found.len(), 4, "{found:?}");
        assert_eq!(found[3], "error: test run failed");
        assert!(found[0].starts_with("FAIL ["), "{found:?}");
        assert!(found[0].ends_with("project_info::project_info_over_stdio"));
        assert!(found[1].contains("panicked at crates/theos-mcp/tests/mcp/project_info.rs:152:5"));
        assert!(
            found[2].starts_with("assertion `left == right` failed"),
            "{found:?}"
        );
    }

    // AC: CE-08W.2
    #[test]
    fn a_cargo_error_gives_the_error_line() {
        let found = digest(CARGO);
        assert_eq!(found[0], "error: function `menu_model` is never used");
        assert!(
            found
                .iter()
                .any(|l| l.starts_with("error: could not compile"))
        );
        assert!(!found.iter().any(|l| l.contains("Checking")), "{found:?}");
    }

    // AC: CE-08W.2
    #[test]
    fn an_api_log_has_a_bom_and_no_tab_prefix() {
        assert!(API.starts_with('\u{feff}'));
        assert_eq!(
            digest(API),
            ["##[error]Process completed with exit code 1."]
        );
        let bom = "\u{feff}2026-12-01T14:38:58.3800380Z error: first\n";
        assert_eq!(digest(bom), ["error: first"]);
    }

    // AC: CE-08W.2
    #[test]
    fn actions_error_lines_are_kept() {
        let log = format!(
            "{}{}",
            line("noise"),
            line("##[error]Process completed with exit code 1.")
        );
        assert_eq!(
            digest(&log),
            ["##[error]Process completed with exit code 1."]
        );
    }

    // AC: CE-08W.2
    #[test]
    fn at_most_ten_lines_of_at_most_200_chars() {
        let mut log = String::new();
        for n in 0..15 {
            log.push_str(&line(&format!("error: problem {n}")));
        }
        log.push_str(&line(&format!("error: {}", "ä".repeat(400))));
        let found = digest(&log);
        assert_eq!(found.len(), MAX_LINES);
        let wide = digest(&line(&format!("error: {}", "ä".repeat(400))));
        assert_eq!(wide[0].chars().count(), MAX_CHARS);
        assert_eq!(found[0], "error: problem 0");
    }

    // AC: CE-08W.2
    #[test]
    fn a_log_with_nothing_found_says_so() {
        assert_eq!(
            digest(&line("all good")),
            ["(no failure lines found in the log; open the link)"]
        );
        assert_eq!(digest("").len(), 1);
    }

    // AC: CE-08W.2
    #[test]
    fn colours_and_control_characters_are_removed() {
        let esc = char::from(27);
        let bell = char::from(7);
        let cr = char::from(13);
        let log = format!(
            "{}{}",
            line(&format!(
                "{esc}[1;31merror{esc}[0m: bad {esc}[31mred{esc}[0m{cr}text{bell}"
            )),
            line(&format!("##[error]x{esc}]0;title{bell}y")),
        );
        assert_eq!(digest(&log), ["error: bad red text", "##[error]xy"]);
    }

    // AC: CE-08W.2
    #[test]
    fn a_blank_line_after_a_panic_takes_no_slot() {
        let log = format!("{}{}", line("thread 't' panicked at a.rs:1:1:"), line(""));
        assert_eq!(digest(&log), ["thread 't' panicked at a.rs:1:1:"]);
    }

    // AC: CE-08W.2
    #[test]
    fn repeated_lines_are_kept_once() {
        let log = format!("{}{}", line("error: x"), line("error: x"));
        assert_eq!(digest(&log), ["error: x"]);
    }
}
