use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=native/gpu_pt_abi.h");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    match target_os.as_str() {
        "macos" => {
            println!("cargo:rerun-if-changed=native/gpu_pt_metal.mm");
            cc::Build::new()
                .file("native/gpu_pt_metal.mm")
                .include("native")
                .flag("-fobjc-arc")
                .flag("-std=c++17")
                .compile("misarin_gpu_pt_metal");
            println!("cargo:rustc-link-lib=framework=Metal");
            println!("cargo:rustc-link-lib=framework=Foundation");
        }
        "windows" => {
            println!("cargo:rerun-if-changed=native/gpu_pt_d3d11.cpp");
            let mut build = cc::Build::new();
            build
                .cpp(true)
                .file("native/gpu_pt_d3d11.cpp")
                .include("native");
            if target_env == "msvc" {
                build.flag("/std:c++17");
            } else {
                build.flag("-std=c++17");
            }
            build.compile("misarin_gpu_pt_d3d11");
            println!("cargo:rustc-link-lib=d3d11");
            println!("cargo:rustc-link-lib=d3dcompiler");
        }
        "linux" => {
            println!("cargo:rerun-if-changed=native/gpu_pt_gl.c");
            cc::Build::new()
                .file("native/gpu_pt_gl.c")
                .include("native")
                .flag("-std=c11")
                .compile("misarin_gpu_pt_gl");
            println!("cargo:rustc-link-lib=dl");
        }
        _ => {
            // ios / android / wasm 等平台由 Rust 侧提供安全 no-op stub，或通过 WebGPU 桥接。
        }
    }
}
