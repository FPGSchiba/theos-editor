//! Build script: the commit for `--version`.

include!("../theos-studio/build_commit.rs");

fn main() {
    emit_commit();
}
