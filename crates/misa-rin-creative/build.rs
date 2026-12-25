use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=native/gpu_pt_abi.h");
    println!("cargo:rerun-if-changed=native/gpu_cloth_abi.h");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    // 1. 原有 GPU 路径追踪引擎（保持不变）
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

    // 2. HandRef M3 全 5 端原生 GPU Compute 布料物理引擎（第 6 端 Web 使用 cloth_wgsl.rs WebGPU 桥接）
    match target_os.as_str() {
        "macos" | "ios" => {
            println!("cargo:rerun-if-changed=native/gpu_cloth_metal.mm");
            cc::Build::new()
                .file("native/gpu_cloth_metal.mm")
                .include("native")
                .flag("-fobjc-arc")
                .flag("-std=c++17")
                .compile("misarin_gpu_cloth_metal");
            println!("cargo:rustc-link-lib=framework=Metal");
            println!("cargo:rustc-link-lib=framework=Foundation");
        }
        "windows" => {
            println!("cargo:rerun-if-changed=native/gpu_cloth_d3d11.cpp");
            let mut build = cc::Build::new();
            build
                .cpp(true)
                .file("native/gpu_cloth_d3d11.cpp")
                .include("native");
            if target_env == "msvc" {
                build.flag("/std:c++17");
            } else {
                build.flag("-std=c++17");
            }
            build.compile("misarin_gpu_cloth_d3d11");
            println!("cargo:rustc-link-lib=d3d11");
            println!("cargo:rustc-link-lib=d3dcompiler");
        }
        "linux" => {
            println!("cargo:rerun-if-changed=native/gpu_cloth_gl.c");
            cc::Build::new()
                .file("native/gpu_cloth_gl.c")
                .include("native")
                .flag("-std=c11")
                .compile("misarin_gpu_cloth_gl");
            println!("cargo:rustc-link-lib=dl");
        }
        "android" => {
            println!("cargo:rerun-if-changed=native/gpu_cloth_gles.c");
            cc::Build::new()
                .file("native/gpu_cloth_gles.c")
                .include("native")
                .flag("-std=c11")
                .compile("misarin_gpu_cloth_gles");
            println!("cargo:rustc-link-lib=dl");
        }
        _ => {
            // wasm32 等平台通过 cloth_wgsl.rs WebGPU 桥接或 solver_cpu.rs 回退。
        }
    }
}
