fn main() {
    // Keep the NativeActivity glue reachable when linking the Android cdylib.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-arg=-u");
        println!("cargo:rustc-link-arg=ANativeActivity_onCreate");
    }
}
