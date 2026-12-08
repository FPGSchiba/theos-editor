//! `fake_generator_path()` builds and finds the fake generator, as other crates' tests use it.

#![cfg(feature = "fake")]

use std::ffi::OsString;

use theos_gen_protocol::process::{self, Cancel, Options, Outcome};

#[test]
fn the_path_helper_finds_a_generator_that_describes_itself() {
    let path = theos_gen_protocol::fake_generator().expect("the fake generator builds");
    assert!(path.is_file(), "{}", path.display());
    let command = [path.into_os_string(), OsString::from("ok")];
    let outcome = process::describe(&command, &Options::default(), &Cancel::new());
    assert!(matches!(outcome, Outcome::Ok(d) if d.name == "fake"));
}
