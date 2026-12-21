use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    match target_os.as_str() {
        "macos" | "ios" => {
            println!("cargo:rerun-if-changed=native/timelapse_apple.m");
            cc::Build::new()
                .file("native/timelapse_apple.m")
                .flag("-fobjc-arc")
                .compile("misarin_timelapse_apple");
            println!("cargo:rustc-link-lib=framework=AVFoundation");
            println!("cargo:rustc-link-lib=framework=CoreMedia");
            println!("cargo:rustc-link-lib=framework=CoreVideo");
            println!("cargo:rustc-link-lib=framework=Foundation");
        }
        "windows" => {
            println!("cargo:rerun-if-changed=native/timelapse_win32.cpp");
            println!("cargo:rerun-if-changed=native/wintab_win32.cpp");
            let mut build = cc::Build::new();
            build
                .cpp(true)
                .file("native/timelapse_win32.cpp")
                .file("native/wintab_win32.cpp");
            if target_env == "msvc" {
                build.flag("/std:c++17");
            } else {
                build.flag("-std=c++17");
            }
            build.compile("misarin_win32");
            println!("cargo:rustc-link-lib=comctl32");
            println!("cargo:rustc-link-lib=mfplat");
            println!("cargo:rustc-link-lib=mfreadwrite");
            println!("cargo:rustc-link-lib=mfuuid");
            println!("cargo:rustc-link-lib=ole32");
        }
        _ => {
            // Linux / Android / Web use system pipeline / JNI MediaCodec / WebCodecs host.
        }
    }
}
