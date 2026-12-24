//! The interface is part of the program. Without this, cargo would not notice
//! that it was built, or built again.
fn main() {
    println!("cargo:rerun-if-changed=../../ui/dist");
}
