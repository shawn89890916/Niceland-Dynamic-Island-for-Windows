fn main() {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=island.manifest");
    println!("cargo:rustc-link-arg-bin=IslandMotion=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bin=IslandMotion=/MANIFESTINPUT:{root}/island.manifest");
}
