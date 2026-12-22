fn main() {
    println!("cargo:rerun-if-changed=i18n/po");
    // (Names of elements, which the interface tests find things by, are left out of a
    // release.)
    let debug = std::env::var("PROFILE").map(|profile| profile != "release").unwrap_or(true);
    let config = slint_build::CompilerConfiguration::new().with_debug_info(debug).with_bundled_translations("i18n/po");
    slint_build::compile_with_config("ui/main.slint", config).expect("the interface failed to compile");
}
