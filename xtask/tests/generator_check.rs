//! `cargo xtask generator-check` against the fake process generator.

use std::error::Error;
use std::ffi::OsString;
use std::time::Duration;

use theos_gen_protocol::fake_generator_path;
use xtask::generator_check;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn check(mode: &str) -> TestResult<(bool, String)> {
    let command = [fake_generator_path().into_os_string(), OsString::from(mode)];
    let mut out = Vec::new();
    let passed = generator_check::run(&command, None, Duration::from_secs(60), &mut out)?;
    Ok((passed, String::from_utf8(out)?))
}

// AC: CE-29.5
#[test]
fn generator_check_exits_1_and_prints_the_rule() -> TestResult {
    let (passed, text) = check("output-outside")?;
    assert!(!passed, "{text}");
    assert!(text.contains("manifest.output-path:"), "{text}");
    assert_eq!(text.lines().last(), Some("FAIL"), "{text}");
    Ok(())
}

// AC: CE-29.5
#[test]
fn generator_check_passes_the_conforming_fake() -> TestResult {
    let (passed, text) = check("ok")?;
    assert!(passed, "{text}");
    assert_eq!(text, "pass\n");
    Ok(())
}
