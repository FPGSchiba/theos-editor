//! Reading newline-delimited output with a cap on the length of a line.

use std::io::{self, BufRead, Read};

/// What reading one line found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Line {
    /// A line without its line break (`\n` or `\r\n`).
    Text(Vec<u8>),
    /// The line is longer than the cap; its rest is still unread.
    TooLong,
    /// The end of the stream.
    End,
}

/// Reads the next line, which may hold at most `cap` bytes without its line break.
pub(crate) fn read_line(reader: &mut impl BufRead, cap: usize) -> io::Result<Line> {
    let mut buf = Vec::new();
    let limit = u64::try_from(cap).unwrap_or(u64::MAX).saturating_add(1);
    let read = reader.by_ref().take(limit).read_until(b'\n', &mut buf)?;
    if read == 0 {
        return Ok(Line::End);
    }
    let ended = buf.last() == Some(&b'\n');
    if ended {
        buf.pop();
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
    } else if buf.len() > cap {
        return Ok(Line::TooLong);
    }
    Ok(Line::Text(buf))
}

/// Discards the rest of the current line.
pub(crate) fn skip_line(reader: &mut impl BufRead) -> io::Result<()> {
    loop {
        let (used, found) = {
            let chunk = reader.fill_buf()?;
            if chunk.is_empty() {
                return Ok(());
            }
            match chunk.iter().position(|b| *b == b'\n') {
                Some(at) => (at + 1, true),
                None => (chunk.len(), false),
            }
        };
        reader.consume(used);
        if found {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_split_and_the_last_may_lack_a_break() -> io::Result<()> {
        let mut input: &[u8] = b"one\r\ntwo\nlast";
        assert_eq!(read_line(&mut input, 10)?, Line::Text(b"one".to_vec()));
        assert_eq!(read_line(&mut input, 10)?, Line::Text(b"two".to_vec()));
        assert_eq!(read_line(&mut input, 10)?, Line::Text(b"last".to_vec()));
        assert_eq!(read_line(&mut input, 10)?, Line::End);
        Ok(())
    }

    #[test]
    fn a_line_of_exactly_the_cap_is_kept_and_one_more_byte_is_too_long() -> io::Result<()> {
        let mut input: &[u8] = b"abcd\nabcde\nrest\n";
        assert_eq!(read_line(&mut input, 4)?, Line::Text(b"abcd".to_vec()));
        assert_eq!(read_line(&mut input, 4)?, Line::TooLong);
        skip_line(&mut input)?;
        assert_eq!(read_line(&mut input, 4)?, Line::Text(b"rest".to_vec()));
        Ok(())
    }

    #[test]
    fn a_last_line_over_the_cap_without_a_break_is_too_long() -> io::Result<()> {
        let mut input: &[u8] = b"abcdef";
        assert_eq!(read_line(&mut input, 4)?, Line::TooLong);
        Ok(())
    }
}
