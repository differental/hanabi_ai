fn main() {
    // The built web page is embedded in the binary.
    println!("cargo:rerun-if-changed=web/dist");
}
