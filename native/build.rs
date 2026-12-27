//! Puts the icon into the program file, where Explorer and the window look for it, and the
//! part of Visual C++ that it would otherwise look for on the PC.
fn main() {
    // Windows doesn't bring that part along, so the program wouldn't start everywhere.
    static_vcruntime::metabuild();
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-env-changed=HUANGNOTES_ID");
    if let Err(e) = embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional() {
        println!("cargo:warning=the program has no icon: {e}");
    }
}
