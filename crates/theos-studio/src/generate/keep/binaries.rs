//! Copying a seed's outputs into the binaries folder (P09 §5.8 step 2, data model §10): each
//! output becomes `<kind folder>/<parent>/<version>-<role>-<first 8 hex>.<extension>`, hashed
//! while it is copied. A file of that name is reused when its bytes hash the same; other bytes
//! refuse the keep, since a binary the editor did not write is never overwritten.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::generate::GenError;

/// What follows the path in a binary reference.
pub(crate) const HASH_MARK: &str = "@sha256:";

/// Copies `outputs` (role → path relative to `seed_dir`) into `binaries` under
/// `<kind_folder>/<parent>/`; role → `path@sha256:<hex>`, the path relative to `binaries` with
/// `/`.
///
/// Each output must be a regular file inside `seed_dir` (no symbolic link, no `..`), checked
/// again here, at copy time.
///
/// # Errors
/// [`GenError::Refused`] for a missing binaries folder, a role or an output that cannot name a
/// file, an output outside the seed folder or not a regular file, or an existing file of the
/// same name with other bytes; [`GenError::Io`] when a file cannot be read or written.
pub fn copy_outputs(
    binaries: &Path,
    kind_folder: &str,
    parent: &str,
    version: &str,
    seed_dir: &Path,
    outputs: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, GenError> {
    if !binaries.is_dir() {
        return Err(GenError::Refused(format!(
            "the binaries folder {} does not exist",
            binaries.display()
        )));
    }
    let target = binaries.join(kind_folder).join(parent);
    std::fs::create_dir_all(&target).map_err(io_at(&target))?;
    let seed_root = std::fs::canonicalize(seed_dir).map_err(io_at(seed_dir))?;
    let mut refs = BTreeMap::new();
    for (role, relative) in outputs {
        check_name(role, "role")?;
        let source = output_file(&seed_root, relative)?;
        let extension = match Path::new(relative).extension() {
            Some(ext) => {
                let ext = ext.to_str().unwrap_or_default();
                check_name(ext, "extension")?;
                format!(".{ext}")
            }
            None => String::new(),
        };
        let (temp, hash) = copy_to_temp(&source, &target)?;
        let short = hash.get(..8).unwrap_or(&hash);
        let name = format!("{version}-{role}-{short}{extension}");
        place(temp, &target.join(&name), &hash)?;
        refs.insert(
            role.clone(),
            format!("{kind_folder}/{parent}/{name}{HASH_MARK}{hash}"),
        );
    }
    Ok(refs)
}

/// Streams `reader` into `writer` and returns the SHA-256 of the bytes as lower-case hex.
///
/// # Errors
/// The first read or write error.
pub(crate) fn copy_hashed(mut reader: impl Read, mut writer: impl Write) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut chunk = vec![0_u8; 64 * 1024];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
        writer.write_all(&chunk[..read])?;
    }
    writer.flush()?;
    Ok(hasher
        .finalize()
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0xf])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect())
}

/// The SHA-256 of the file at `path`, as lower-case hex.
///
/// # Errors
/// The file cannot be read.
pub(crate) fn hash_file(path: &Path) -> io::Result<String> {
    copy_hashed(std::fs::File::open(path)?, io::sink())
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> GenError + '_ {
    move |source| GenError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// A role or an extension goes into a file name: ASCII letters, digits, `-` and `_` only.
fn check_name(text: &str, what: &str) -> Result<(), GenError> {
    let fits = !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if fits {
        Ok(())
    } else {
        Err(GenError::Refused(format!(
            "the output {what} `{text}` cannot be part of a file name"
        )))
    }
}

/// The output `relative` as a regular file inside `seed_root` (canonical), checked now.
fn output_file(seed_root: &Path, relative: &str) -> Result<PathBuf, GenError> {
    let outside = || {
        GenError::Refused(format!(
            "the output {relative} is not a regular file inside the seed folder"
        ))
    };
    let path = Path::new(relative);
    if !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(outside());
    }
    let file = seed_root.join(path);
    let meta = std::fs::symlink_metadata(&file).map_err(|_| outside())?;
    if !meta.file_type().is_file() {
        return Err(outside());
    }
    let real = std::fs::canonicalize(&file).map_err(|_| outside())?;
    if !real.starts_with(seed_root) {
        return Err(outside());
    }
    Ok(real)
}

/// Copies `source` into a temporary file in `target` and returns it with the hash.
fn copy_to_temp(
    source: &Path,
    target: &Path,
) -> Result<(tempfile::NamedTempFile, String), GenError> {
    let reader = std::fs::File::open(source).map_err(io_at(source))?;
    let mut temp = tempfile::NamedTempFile::new_in(target).map_err(io_at(target))?;
    let hash = copy_hashed(reader, temp.as_file_mut()).map_err(io_at(source))?;
    Ok((temp, hash))
}

/// Moves `temp` (whose bytes hash to `hash`) to `dest` unless a file is there: one with the
/// same hash is reused, one with other bytes refuses.
fn place(temp: tempfile::NamedTempFile, dest: &Path, hash: &str) -> Result<(), GenError> {
    match temp.persist_noclobber(dest) {
        Ok(_) => Ok(()),
        Err(error) if dest.exists() => {
            // The temporary file is removed when `error` drops.
            drop(error);
            let found = hash_file(dest).map_err(io_at(dest))?;
            if found == hash {
                Ok(())
            } else {
                Err(GenError::Refused(format!(
                    "{} exists with other bytes; a binary is never overwritten",
                    dest.display()
                )))
            }
        }
        Err(error) => Err(GenError::Io {
            path: dest.to_path_buf(),
            source: error.error,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestResult;

    fn outputs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(role, path)| ((*role).to_owned(), (*path).to_owned()))
            .collect()
    }

    // AC: CE-29.2
    #[test]
    fn outputs_are_copied_under_hashed_names_and_reused() -> TestResult {
        let dir = tempfile::tempdir()?;
        let seed = dir.path().join("s2");
        std::fs::create_dir_all(&seed)?;
        std::fs::write(seed.join("s2-image.png"), "image")?;
        std::fs::write(seed.join("package"), "pkg")?;
        let binaries = dir.path().join("bin");
        std::fs::create_dir(&binaries)?;
        let wanted = outputs(&[("image", "s2-image.png"), ("package", "package")]);
        let refs = copy_outputs(&binaries, "maps", "m", "m-v2", &seed, &wanted)?;
        let image_hash = hash_file(&seed.join("s2-image.png"))?;
        let image = format!("maps/m/m-v2-image-{}.png", &image_hash[..8]);
        assert_eq!(refs["image"], format!("{image}@sha256:{image_hash}"));
        assert_eq!(std::fs::read(binaries.join(&image))?, b"image");
        let package_hash = hash_file(&seed.join("package"))?;
        let package = format!("maps/m/m-v2-package-{}", &package_hash[..8]);
        assert_eq!(refs["package"], format!("{package}@sha256:{package_hash}"));
        // Again: the same names and bytes are reused.
        assert_eq!(
            copy_outputs(&binaries, "maps", "m", "m-v2", &seed, &wanted)?,
            refs
        );
        let left: Vec<_> = std::fs::read_dir(binaries.join("maps/m"))?.collect();
        assert_eq!(left.len(), 2, "no temporary file stays");
        Ok(())
    }

    // AC: CE-29.2
    #[test]
    fn outputs_outside_the_seed_folder_or_bad_names_are_refused() -> TestResult {
        let dir = tempfile::tempdir()?;
        let seed = dir.path().join("s1");
        std::fs::create_dir_all(seed.join("sub"))?;
        std::fs::write(dir.path().join("secret.png"), "x")?;
        std::fs::write(seed.join("a.png"), "a")?;
        let binaries = dir.path().join("bin");
        std::fs::create_dir(&binaries)?;
        for (role, path) in [
            ("image", "../secret.png"),
            ("image", "sub"),
            ("image", "missing.png"),
            ("a/b", "a.png"),
        ] {
            let result = copy_outputs(
                &binaries,
                "maps",
                "m",
                "m-v1",
                &seed,
                &outputs(&[(role, path)]),
            );
            assert!(
                matches!(result, Err(GenError::Refused(_))),
                "{role} {path}: {result:?}"
            );
        }
        let missing = dir.path().join("none");
        let result = copy_outputs(
            &missing,
            "maps",
            "m",
            "m-v1",
            &seed,
            &outputs(&[("a", "a.png")]),
        );
        assert!(matches!(result, Err(GenError::Refused(_))), "{result:?}");
        Ok(())
    }

    // AC: CE-29.2
    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_is_no_output() -> TestResult {
        let dir = tempfile::tempdir()?;
        let seed = dir.path().join("s1");
        std::fs::create_dir_all(&seed)?;
        std::fs::write(dir.path().join("secret.png"), "x")?;
        std::os::unix::fs::symlink(dir.path().join("secret.png"), seed.join("a.png"))?;
        let binaries = dir.path().join("bin");
        std::fs::create_dir(&binaries)?;
        let result = copy_outputs(
            &binaries,
            "maps",
            "m",
            "m-v1",
            &seed,
            &outputs(&[("a", "a.png")]),
        );
        assert!(matches!(result, Err(GenError::Refused(_))), "{result:?}");
        Ok(())
    }
}
