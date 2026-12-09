//! `--seeds`: a list of seeds and ranges.

use theos_studio::generate::request::MAX_SEEDS;

/// Reads `1-4`, `1,5,9` or a mix (`1-3,8`) as the seeds in the order written.
///
/// # Errors
/// The text says what is wrong: an empty part, a number that is not one, a range that runs
/// backwards, a duplicate seed or more than 64 seeds.
pub(crate) fn parse_seeds(text: &str) -> Result<Vec<u64>, String> {
    let mut seeds: Vec<u64> = Vec::new();
    let mut count: u64 = 0;
    for part in text.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(format!("`{text}` has an empty part"));
        }
        let (first, last) = if let Some((first, last)) = part.split_once('-') {
            (number(first)?, number(last)?)
        } else {
            let seed = number(part)?;
            (seed, seed)
        };
        if first > last {
            return Err(format!("the range `{part}` runs backwards"));
        }
        count = count.saturating_add((last - first).saturating_add(1));
        // A longer list is refused before it is expanded.
        if usize::try_from(count).map_or(true, |count| count > MAX_SEEDS) {
            return Err(format!("a run takes at most {MAX_SEEDS} seeds"));
        }
        for seed in first..=last {
            if seeds.contains(&seed) {
                return Err(format!("seed {seed} is listed twice"));
            }
            seeds.push(seed);
        }
    }
    Ok(seeds)
}

/// The seeds of `--seeds`, a type of its own so clap reads the list as one value.
#[derive(Clone, Debug)]
pub(crate) struct Seeds(pub Vec<u64>);

/// [`parse_seeds`] as a clap value parser.
pub(crate) fn seed_list(text: &str) -> Result<Seeds, String> {
    parse_seeds(text).map(Seeds)
}

fn number(text: &str) -> Result<u64, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("`{}` is not a seed number", text.trim()))
}

#[cfg(test)]
mod tests {
    use super::parse_seeds;

    // AC: CE-30.4
    #[test]
    fn parse_seeds_reads_ranges_and_lists() {
        assert_eq!(parse_seeds("1-4"), Ok(vec![1, 2, 3, 4]));
        assert_eq!(parse_seeds("1,5,9"), Ok(vec![1, 5, 9]));
        assert_eq!(parse_seeds("1-3,8"), Ok(vec![1, 2, 3, 8]));
        assert_eq!(parse_seeds("7"), Ok(vec![7]));
        for bad in [
            "4-1",
            "",
            "1,,2",
            "1,1",
            "1-3,2",
            "a",
            "1-",
            "1-1000",
            "0-18446744073709551615",
        ] {
            assert!(parse_seeds(bad).is_err(), "{bad}");
        }
    }
}
