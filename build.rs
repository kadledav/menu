//! Rebuild when the embedded frontend changes: `include_dir!` does not notice
//! files added to its directories.

fn main() {
    println!("cargo::rerun-if-changed=web");
}
