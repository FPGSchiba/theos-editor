//! Reader for the answer of `git log --name-status -z` with the format of [`super::FORMAT`].
//!
//! Each commit is, as git 2.56 writes it: `0x1e`, six NUL-terminated header fields (the last NUL
//! is the end of the format under `-z`), a newline, then its name-status line as NUL-terminated
//! fields: the letter with its score (`R083`), the path, and for a rename or copy the new path.
//! The answer is read in that order, so a header field or a path may hold any byte but NUL. A
//! trailer block that cannot be split (a value holding `0x1c` or `0x1d`) leaves the commit
//! without trailers rather than failing the history.

use super::{Commit, Person, Trailer};
use crate::status::Change;
use crate::status::parse::change;

/// Starts a commit.
const RECORD: u8 = 0x1e;
/// Separates two trailers.
const TRAILERS: u8 = 0x1d;
/// Separates a trailer's key from its value.
const KEY_VALUE: u8 = 0x1c;
/// The fields of a header: id, name, email, date, trailers, subject.
const HEADER_FIELDS: usize = 6;

/// One file of a commit's name-status list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct File {
    /// How the commit changed the file.
    pub change: Change,
    /// The file's path in the commit.
    pub path: Vec<u8>,
    /// The path before, for a rename or copy.
    pub from: Option<Vec<u8>>,
}

/// One commit as read: the header, the raw message when the format asked for it, and every file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub id: String,
    pub author: Person,
    pub time: i64,
    pub offset_minutes: i32,
    pub subject: String,
    pub trailers: Vec<Trailer>,
    /// The raw message (`%B`), when read with a body.
    pub message: String,
    pub files: Vec<File>,
}

/// Reads every commit of the answer of [`super::FORMAT`], each with one file: the commits of a
/// file's history.
pub(crate) fn commits(out: &[u8]) -> Result<Vec<Commit>, String> {
    entries(out, false)?
        .into_iter()
        .map(|entry| {
            let [file] = <[File; 1]>::try_from(entry.files)
                .map_err(|files| format!("a commit has {} changes, not 1", files.len()))?;
            Ok(Commit {
                id: entry.id,
                author: entry.author,
                time: entry.time,
                offset_minutes: entry.offset_minutes,
                subject: entry.subject,
                trailers: entry.trailers,
                change: file.change,
                path: file.path,
                from: file.from,
            })
        })
        .collect()
}

/// Reads every commit of the answer, with any number of files each. `with_body`: the format has
/// one more NUL-ended field after the subject, the raw message.
pub(crate) fn entries(out: &[u8], with_body: bool) -> Result<Vec<Entry>, String> {
    let mut rest = out;
    let mut entries = Vec::new();
    while !rest.is_empty() {
        let (entry, after) = entry(rest, with_body)?;
        entries.push(entry);
        rest = after;
    }
    Ok(entries)
}

/// Reads the commit at the start of `input` and returns it with the input after it.
fn entry(input: &[u8], with_body: bool) -> Result<(Entry, &[u8]), String> {
    let input = input
        .strip_prefix(&[RECORD])
        .ok_or("a commit does not start with 0x1e")?;
    let count = HEADER_FIELDS + usize::from(with_body);
    let mut header = [&[][..]; HEADER_FIELDS + 1];
    let mut rest = input;
    for (index, slot) in header.iter_mut().take(count).enumerate() {
        let (value, after) =
            field(rest).map_err(|_| format!("a commit has {index} header fields, not {count}"))?;
        *slot = value;
        rest = after;
    }
    let mut rest = rest
        .strip_prefix(
            b"
",
        )
        .unwrap_or(rest);
    let mut files = Vec::new();
    while rest.first().is_some_and(|byte| *byte != RECORD) {
        let (file, after) = file(rest)?;
        files.push(file);
        rest = after;
    }
    let [id, name, email, date, trailers, subject, message] = header;
    let (time, offset_minutes) = raw_date(date)?;
    let entry = Entry {
        id: String::from_utf8(id.to_vec()).map_err(|_| "a commit id is not UTF-8")?,
        author: Person {
            name: text(name),
            email: text(email),
        },
        time,
        offset_minutes,
        subject: text(subject),
        trailers: trailer_list(trailers).unwrap_or_else(|message| {
            tracing::debug!(%message, "a commit's trailers are left out");
            Vec::new()
        }),
        message: text(message),
        files,
    };
    Ok((entry, rest))
}

/// Reads one name-status entry: the letter with its score (`R083`), the path, and for a rename or
/// copy the new path.
fn file(input: &[u8]) -> Result<(File, &[u8]), String> {
    let (letters, rest) = field(input)?;
    let letter = *letters.first().ok_or("a commit has an empty change")?;
    let change = change(letter)?;
    let (first, rest) = field(rest)?;
    if matches!(change, Change::Renamed | Change::Copied) {
        let (second, rest) = field(rest)?;
        let file = File {
            change,
            path: second.to_vec(),
            from: Some(first.to_vec()),
        };
        Ok((file, rest))
    } else {
        let file = File {
            change,
            path: first.to_vec(),
            from: None,
        };
        Ok((file, rest))
    }
}

/// The bytes up to the next NUL, and the input after it.
fn field(input: &[u8]) -> Result<(&[u8], &[u8]), String> {
    let end = input
        .iter()
        .position(|byte| *byte == 0)
        .ok_or("a field does not end with a NUL")?;
    Ok((&input[..end], &input[end + 1..]))
}

/// Text that git re-encodes to UTF-8; a commit without an encoding header may hold other bytes,
/// which are read lossily rather than failing the whole history.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `--date=raw`: `<seconds> <±hhmm>`, as seconds and minutes east of UTC.
fn raw_date(date: &[u8]) -> Result<(i64, i32), String> {
    let wrong = || format!("`{}` is not a raw date", String::from_utf8_lossy(date));
    let date = std::str::from_utf8(date).map_err(|_| wrong())?;
    let (seconds, zone) = date.split_once(' ').ok_or_else(wrong)?;
    let seconds: i64 = seconds.parse().map_err(|_| wrong())?;
    let (sign, digits) = match zone.split_at_checked(1) {
        Some(("+", digits)) => (1, digits),
        Some(("-", digits)) => (-1, digits),
        _ => return Err(wrong()),
    };
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(wrong());
    }
    let (hours, minutes) = digits.split_at(2);
    let hours: i32 = hours.parse().map_err(|_| wrong())?;
    let minutes: i32 = minutes.parse().map_err(|_| wrong())?;
    Ok((seconds, sign * (hours * 60 + minutes)))
}

/// The trailers of `%(trailers:only,unfold,separator=%x1d,key_value_separator=%x1c)`; empty when
/// none.
fn trailer_list(trailers: &[u8]) -> Result<Vec<Trailer>, String> {
    if trailers.is_empty() {
        return Ok(Vec::new());
    }
    trailers
        .split(|byte| *byte == TRAILERS)
        .map(|trailer| {
            let mut parts = trailer.splitn(2, |byte| *byte == KEY_VALUE);
            match (parts.next(), parts.next()) {
                (Some(key), Some(value)) => Ok(Trailer {
                    key: text(key),
                    value: text(value),
                }),
                _ => Err(format!("the trailer `{}` has no value", text(trailer))),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Person, Trailer};
    use crate::status::Change;

    const ID_A: &str = "9ba7ef97af7f1dd1a92bc20e28dfab34affc423d";
    const ID_B: &str = "634bad3d5d95b082ad0e0f78caab480ddfbf384f";
    const ID_C: &str = "47195abac1c7fbd0f2e0135d8783b27df513adeb";

    /// One commit as git writes it: the format, its NUL, a newline, then the name-status fields.
    fn record(id: &str, date: &str, subject: &str, trailers: &str, status: &[&str]) -> Vec<u8> {
        let mut out = format!(
            "\x1e{id}\0Synthetic\0synthetic@example.invalid\0{date}\0{trailers}\0{subject}\0\n"
        )
        .into_bytes();
        for field in status {
            out.extend_from_slice(field.as_bytes());
            out.push(0);
        }
        out
    }

    fn author() -> Person {
        Person {
            name: "Synthetic".to_owned(),
            email: "synthetic@example.invalid".to_owned(),
        }
    }

    fn trailer(key: &str, value: &str) -> Trailer {
        Trailer {
            key: key.to_owned(),
            value: value.to_owned(),
        }
    }

    #[test]
    fn an_empty_answer_has_no_commits() {
        assert_eq!(commits(b""), Ok(Vec::new()));
    }

    #[test]
    fn a_rename_with_a_trailer_gives_both_paths_and_the_trailer() {
        let out = record(
            ID_A,
            "1795790482 +0100",
            "rename ilse",
            "Approved-by\x1cJann",
            &["R083", "mother-ilse.md", "mother-ilsa.md"],
        );
        assert_eq!(
            commits(&out),
            Ok(vec![Commit {
                id: ID_A.to_owned(),
                author: author(),
                time: 1_795_790_482,
                offset_minutes: 60,
                subject: "rename ilse".to_owned(),
                trailers: vec![trailer("Approved-by", "Jann")],
                change: Change::Renamed,
                path: b"mother-ilsa.md".to_vec(),
                from: Some(b"mother-ilse.md".to_vec()),
            }])
        );
    }

    /// Id, time, change, path and path before of a commit.
    type Summary<'a> = (&'a str, i64, Change, &'a [u8], Option<&'a [u8]>);

    #[test]
    fn three_commits_come_back_in_git_order() -> Result<(), String> {
        let mut out = record(ID_A, "3 +0000", "rename", "", &["R090", "a.md", "b.md"]);
        out.extend(record(ID_B, "2 +0000", "edit", "", &["M", "a.md"]));
        out.extend(record(ID_C, "1 +0000", "add", "", &["A", "a.md"]));
        let read = commits(&out)?;
        let summary: Vec<Summary<'_>> = read
            .iter()
            .map(|commit| {
                (
                    commit.id.as_str(),
                    commit.time,
                    commit.change,
                    commit.path.as_slice(),
                    commit.from.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (ID_A, 3, Change::Renamed, &b"b.md"[..], Some(&b"a.md"[..])),
                (ID_B, 2, Change::Modified, &b"a.md"[..], None),
                (ID_C, 1, Change::Added, &b"a.md"[..], None),
            ]
        );
        assert!(read.iter().all(|commit| commit.trailers.is_empty()));
        Ok(())
    }

    #[test]
    fn a_subject_keeps_percent_quotes_tabs_and_non_ascii() -> Result<(), String> {
        let subject = "fix 100% \"quoted\"\tand 'single' \u{e9}t\u{e9}";
        let out = record(ID_A, "1 +0000", subject, "", &["M", "a.md"]);
        let read = commits(&out)?;
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].subject, subject);
        Ok(())
    }

    #[test]
    fn two_trailers_one_unfolded_come_back_in_order() -> Result<(), String> {
        // git joins the folded second line of the first trailer with a space (`unfold`).
        let out = record(
            ID_A,
            "1 +0000",
            "edit",
            "Approved-by\x1cJann after a long review\x1dCo-Authored-By\x1cClaude <noreply@example.invalid>",
            &["M", "a.md"],
        );
        let read = commits(&out)?;
        assert_eq!(
            read[0].trailers,
            [
                trailer("Approved-by", "Jann after a long review"),
                trailer("Co-Authored-By", "Claude <noreply@example.invalid>"),
            ]
        );
        Ok(())
    }

    #[test]
    fn a_negative_half_hour_zone_gives_negative_minutes() -> Result<(), String> {
        let out = record(ID_A, "1795790482 -0330", "edit", "", &["M", "a.md"]);
        let read = commits(&out)?;
        assert_eq!(read[0].offset_minutes, -210);
        assert_eq!(read[0].time, 1_795_790_482);
        Ok(())
    }

    #[test]
    fn a_path_with_separator_bytes_is_read_whole() -> Result<(), String> {
        let out = record(ID_A, "1 +0000", "edit", "", &["M", "odd\x1e\x1fname.md"]);
        let read = commits(&out)?;
        assert_eq!(read[0].path, b"odd\x1e\x1fname.md");
        Ok(())
    }

    #[test]
    fn a_commit_with_too_few_header_fields_is_an_error() {
        let out = b"\x1eabc\0Synthetic\0synthetic@example.invalid\x001 +0000";
        assert_eq!(
            commits(out),
            Err("a commit has 3 header fields, not 6".to_owned())
        );
    }

    #[test]
    fn a_name_and_a_subject_with_separator_bytes_are_read_whole() -> Result<(), String> {
        let mut out = format!(
            "\x1e{ID_A}\0Syn\x1fthe\x1etic\0synthetic@example.invalid\x001 +0000\0\0a\x1fb\x1ec\0\n"
        )
        .into_bytes();
        out.extend_from_slice(b"M\0a.md\0");
        let read = commits(&out)?;
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].author.name, "Syn\x1fthe\x1etic");
        assert_eq!(read[0].subject, "a\x1fb\x1ec");
        Ok(())
    }

    #[test]
    fn a_trailer_block_that_cannot_be_split_leaves_the_commit_without_trailers()
    -> Result<(), String> {
        let out = record(
            ID_A,
            "1 +0000",
            "edit",
            "Approved-by\x1ca\x1cb\x1dc",
            &["M", "a.md"],
        );
        let read = commits(&out)?;
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].trailers, Vec::new());
        assert_eq!(read[0].subject, "edit");
        Ok(())
    }

    #[test]
    fn a_commit_without_its_change_is_an_error() {
        let out = record(ID_A, "1 +0000", "edit", "", &[]);
        assert!(commits(&out).is_err());
    }

    #[test]
    fn a_rename_without_its_second_path_is_an_error() {
        let out = record(ID_A, "1 +0000", "edit", "", &["R083", "a.md"]);
        assert!(commits(&out).is_err());
    }

    #[test]
    fn an_answer_that_does_not_start_a_commit_is_an_error() {
        assert!(commits(b"M\0a.md\0").is_err());
    }

    #[test]
    fn a_date_that_is_not_raw_is_an_error() {
        let out = record(ID_A, "yesterday", "edit", "", &["M", "a.md"]);
        assert!(commits(&out).is_err());
    }

    #[test]
    fn a_zone_without_a_sign_or_with_bad_digits_is_an_error() {
        for date in ["1 0100", "1 x0100", "1 +100", "1 +01x0", "1 +01000", "1"] {
            assert!(raw_date(date.as_bytes()).is_err(), "{date}");
        }
        assert!(raw_date(&[0xff, b' ', b'+']).is_err());
    }

    #[test]
    fn entries_collect_every_file_and_the_body() -> Result<(), String> {
        let mut out = format!(
            "\x1e{ID_A}\0Synthetic\0synthetic@example.invalid\01 +0000\0\0two files\0two files\n\nbody\n\0\n"
        )
        .into_bytes();
        for field in ["R100", "a.md", "b.md", "A", "c d.md"] {
            out.extend_from_slice(field.as_bytes());
            out.push(0);
        }
        out.extend(format!("\x1e{ID_B}\0S\0e\02 +0000\0\0empty\0empty\n\0\n").into_bytes());
        let read = entries(&out, true)?;
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].message, "two files\n\nbody\n");
        assert_eq!(read[0].files.len(), 2);
        assert_eq!(read[0].files[1].path, b"c d.md");
        assert_eq!(read[1].files.len(), 0);
        Ok(())
    }
}
