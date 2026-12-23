use std::{fs, io, path::Path};

/// The embedded folder must exist, even before the frontend has been built.
fn main() -> io::Result<()> {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/dist");
    println!("cargo::rerun-if-changed={}", dist.display());

    fs::create_dir_all(dist)
}
