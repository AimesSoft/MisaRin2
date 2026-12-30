//! Platform-conditional native C FFI bindings and RAII handle for GPU cloth backends.

use super::abi::{
    GpuClothButtonPull, GpuClothClosure, GpuClothEdge, GpuClothGripItem, GpuClothGroup,
    GpuClothHinge, GpuClothParams, GpuClothPlane, GpuClothVertexDyn, GpuClothWeaveElement,
};
use std::ffi::c_void;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
))]
use std::ffi::{CStr, c_char};

// ============================================================================
// 2. 平台条件 FFI 绑定
// ============================================================================

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
))]
unsafe extern "C" {
    pub(super) fn misarin_gpu_cloth_is_available() -> i32;
    pub(super) fn misarin_gpu_cloth_backend_name() -> *const c_char;
    pub(super) fn misarin_gpu_cloth_create_context() -> *mut c_void;
    pub(super) fn misarin_gpu_cloth_destroy_context(ctx: *mut c_void);
    pub(super) fn misarin_gpu_cloth_upload_mesh(
        ctx: *mut c_void,
        pos_inv_mass_xyzw: *const f32,
        vel_xyz0: *const f32,
        rest_pos_xyzw: *const f32,
        vertex_count: u32,
        faces_xyzw: *const u32,
        face_count: u32,
        edges: *const GpuClothEdge,
        edge_count: u32,
        edge_groups: *const GpuClothGroup,
        edge_group_count: u32,
        hinges: *const GpuClothHinge,
        hinge_count: u32,
        hinge_groups: *const GpuClothGroup,
        hinge_group_count: u32,
        weave_elements: *const GpuClothWeaveElement,
        weave_count: u32,
        weave_groups: *const GpuClothGroup,
        weave_group_count: u32,
        closures: *const GpuClothClosure,
        closure_count: u32,
        button_pulls: *const GpuClothButtonPull,
        pull_count: u32,
        grounded: u32,
    ) -> i32;
    pub(super) fn misarin_gpu_cloth_upload_state(
        ctx: *mut c_void,
        pos_inv_mass_xyzw: *const f32,
        vel_xyz0: *const f32,
        vertex_count: u32,
    ) -> i32;
    pub(super) fn misarin_gpu_cloth_step(
        ctx: *mut c_void,
        params: *const GpuClothParams,
        vertex_dyn: *const GpuClothVertexDyn,
        planes: *const GpuClothPlane,
        grip_items: *const GpuClothGripItem,
        grip_count: u32,
        substeps: u32,
        out_positions_xyz: *mut f32,
        out_velocities_xyz: *mut f32,
        out_touched: *mut u8,
    ) -> i32;
}

/// 探测本机原生 GPU Compute 布料后端是否可用。
pub fn is_native_gpu_cloth_available() -> bool {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android"
    ))]
    {
        unsafe { misarin_gpu_cloth_is_available() != 0 }
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android"
    )))]
    {
        false
    }
}

/// 返回本机编译链接的原生 GPU Compute 后端名称（如 `"Metal"`, `"D3D11"`, `"OpenGL 4.3"`, `"GLES 3.1"`, `"WebGPU"`）。
pub fn native_gpu_cloth_backend_name() -> &'static str {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android"
    ))]
    {
        unsafe {
            let ptr = misarin_gpu_cloth_backend_name();
            if ptr.is_null() {
                "Unknown"
            } else {
                CStr::from_ptr(ptr).to_str().unwrap_or("Unknown")
            }
        }
    }
    #[cfg(target_family = "wasm")]
    {
        "WebGPU"
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android",
        target_family = "wasm"
    )))]
    {
        "CPU (Rayon)"
    }
}

// ============================================================================
// 3. 安全原生 GPU 上下文与统一双后端封装
// ============================================================================

pub(super) struct RawGpuClothHandle {
    pub(super) ptr: *mut c_void,
}

unsafe impl Send for RawGpuClothHandle {}

impl Drop for RawGpuClothHandle {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            #[cfg(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "windows",
                target_os = "linux",
                target_os = "android"
            ))]
            unsafe {
                misarin_gpu_cloth_destroy_context(self.ptr);
            }
            self.ptr = std::ptr::null_mut();
        }
    }
}
