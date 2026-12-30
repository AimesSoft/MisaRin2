//! Android JNI exports for canvas, pointer, gesture, overlay, text IME, and color wheel.

mod media_3d;

use super::*;
use jni_sys::{
    JNIEnv, jbyte, jbyteArray, jdouble, jdoubleArray, jfloat, jint, jintArray, jlong,
    jlongArray, jobject, jsize, jstring,
};

unsafe fn jni_read_jstring(env: *mut JNIEnv, s: jstring) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe {
        let chars = ((**env).v1_6.GetStringUTFChars)(env, s, std::ptr::null_mut());
        if chars.is_null() {
            return String::new();
        }
        let result = std::ffi::CStr::from_ptr(chars)
            .to_string_lossy()
            .into_owned();
        ((**env).v1_6.ReleaseStringUTFChars)(env, s, chars);
        result
    }
}

unsafe fn jni_read_utf8_bytes(env: *mut JNIEnv, arr: jbyteArray) -> Option<String> {
    if arr.is_null() {
        return Some(String::new());
    }
    unsafe {
        let len = ((**env).v1_6.GetArrayLength)(env, arr);
        if len <= 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u8; len as usize];
        ((**env).v1_6.GetByteArrayRegion)(env, arr, 0, len, buf.as_mut_ptr() as *mut jbyte);
        String::from_utf8(buf).ok()
    }
}

unsafe fn jni_make_byte_array(env: *mut JNIEnv, bytes: &[u8]) -> jbyteArray {
    let len = bytes.len().min(i32::MAX as usize) as jsize;
    unsafe {
        let arr = ((**env).v1_6.NewByteArray)(env, len);
        if !arr.is_null() && len > 0 {
            ((**env).v1_6.SetByteArrayRegion)(env, arr, 0, len, bytes.as_ptr() as *const jbyte);
        }
        arr
    }
}

unsafe fn jni_text_copy_selection(env: *mut JNIEnv, cut: jint) -> jbyteArray {
    let text = dispatch_text_copy_selection(cut != 0).unwrap_or_default();
    unsafe { jni_make_byte_array(env, text.as_bytes()) }
}

unsafe fn jni_text_get_content(env: *mut JNIEnv) -> jbyteArray {
    let text = text_content_utf8().unwrap_or_default();
    unsafe { jni_make_byte_array(env, text.as_bytes()) }
}

unsafe fn jni_text_get_ime_state(env: *mut JNIEnv) -> jdoubleArray {
    unsafe {
        if let Some((x0, y0, x1, y1, sl, slen, ml, mlen)) = text_ime_state() {
            let values: [jdouble; 8] = [
                x0 as jdouble,
                y0 as jdouble,
                x1 as jdouble,
                y1 as jdouble,
                sl as jdouble,
                slen as jdouble,
                ml as jdouble,
                mlen as jdouble,
            ];
            let arr = ((**env).v1_6.NewDoubleArray)(env, 8);
            if !arr.is_null() {
                ((**env).v1_6.SetDoubleArrayRegion)(env, arr, 0, 8, values.as_ptr());
            }
            arr
        } else {
            ((**env).v1_6.NewDoubleArray)(env, 0)
        }
    }
}

unsafe fn jni_canvas_dimensions(env: *mut JNIEnv) -> jintArray {
    let (w, h) = canvas_dimensions().unwrap_or((0, 0));
    let values: [jint; 2] = [w as jint, h as jint];
    // SAFETY: `env` is a valid JNI environment pointer from the JVM.
    unsafe {
        let arr = ((**env).v1_6.NewIntArray)(env, 2);
        if !arr.is_null() {
            ((**env).v1_6.SetIntArrayRegion)(env, arr, 0, 2, values.as_ptr());
        }
        arr
    }
}

unsafe fn jni_render_composite_rgba(env: *mut JNIEnv, direct_buffer: jobject) -> jlongArray {
    // Returns `[status_or_bytes, width, height, revision]`:
    // - `status_or_bytes > 0`: bytes written directly into `direct_buffer`
    // - `status_or_bytes < 0`: `-required_bytes` (caller should reallocate DirectByteBuffer)
    // - `status_or_bytes == 0`: no active canvas engine
    let mut out_w: u32 = 0;
    let mut out_h: u32 = 0;
    let mut out_rev: u64 = 0;

    let (ptr, cap) = if direct_buffer.is_null() {
        (std::ptr::null_mut(), 0usize)
    } else {
        // SAFETY: caller passes a `java.nio.ByteBuffer` allocated with `allocateDirect`.
        unsafe {
            let addr = ((**env).v1_6.GetDirectBufferAddress)(env, direct_buffer) as *mut u8;
            let capacity = ((**env).v1_6.GetDirectBufferCapacity)(env, direct_buffer);
            if addr.is_null() || capacity <= 0 {
                (std::ptr::null_mut(), 0usize)
            } else {
                (addr, capacity as usize)
            }
        }
    };

    let status =
        misarin_bridge_render_composite_rgba(ptr, cap, &mut out_w, &mut out_h, &mut out_rev);
    if status > 0 {
        // SAFETY: the successful pull initialized this many bytes in the direct buffer.
        let pixels = unsafe { std::slice::from_raw_parts_mut(ptr, status as usize) };
        premultiply_android_canvas(pixels);
    }
    let values: [jlong; 4] = [
        status as jlong,
        out_w as jlong,
        out_h as jlong,
        out_rev as jlong,
    ];
    // SAFETY: `env` is a valid JNI environment pointer from the JVM.
    unsafe {
        let arr = ((**env).v1_6.NewLongArray)(env, 4);
        if !arr.is_null() {
            ((**env).v1_6.SetLongArrayRegion)(env, arr, 0, 4, values.as_ptr());
        }
        arr
    }
}

unsafe fn jni_overlay_json(env: *mut JNIEnv) -> jbyteArray {
    let json = overlay_json_string();
    let bytes = json.as_bytes();
    let len = bytes.len().min(i32::MAX as usize) as jsize;
    // SAFETY: `env` is a valid JNI environment pointer from the JVM.
    unsafe {
        let arr = ((**env).v1_6.NewByteArray)(env, len);
        if !arr.is_null() && len > 0 {
            ((**env).v1_6.SetByteArrayRegion)(env, arr, 0, len, bytes.as_ptr() as *const jbyte);
        }
        arr
    }
}

macro_rules! export_jni_bridge_for_class {
    (
        $dim_fn:ident,
        $render_fn:ident,
        $ptr_fn:ident,
        $gest_fn:ident,
        $overlay_fn:ident,
        $rev_fn:ident,
        $pixel_rev_fn:ident,
        $frame_tick_fn:ident,
        $reset_frame_clock_fn:ident,
        $set_render_backend_fn:ident,
        $text_is_editing_fn:ident,
        $text_insert_fn:ident,
        $text_set_preedit_fn:ident,
        $text_clear_preedit_fn:ident,
        $text_key_action_fn:ident,
        $text_pointer_click_fn:ident,
        $text_copy_sel_fn:ident,
        $text_get_content_fn:ident,
        $text_set_sel_utf16_fn:ident,
        $text_get_ime_state_fn:ident,
        $set_canvas_viewport_fn:ident
    ) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $dim_fn(env: *mut JNIEnv, _this: jobject) -> jintArray {
            unsafe { jni_canvas_dimensions(env) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $render_fn(
            env: *mut JNIEnv,
            _this: jobject,
            direct_buffer: jobject,
        ) -> jlongArray {
            unsafe { jni_render_composite_rgba(env, direct_buffer) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $ptr_fn(
            _env: *mut JNIEnv,
            _this: jobject,
            kind: jint,
            x: jdouble,
            y: jdouble,
            pressure: jdouble,
            tilt_x: jdouble,
            tilt_y: jdouble,
            device_type: jint,
            modifiers: jint,
            timestamp_ms: jdouble,
        ) -> jint {
            misarin_bridge_pointer_event(
                kind as u32,
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                device_type as u32,
                modifiers as u32,
                timestamp_ms,
            ) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $gest_fn(
            _env: *mut JNIEnv,
            _this: jobject,
            kind: jint,
            scale: jdouble,
            rotation_rad: jdouble,
            dx: jdouble,
            dy: jdouble,
        ) -> jint {
            misarin_bridge_gesture(kind as u32, scale, rotation_rad, dx, dy) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $overlay_fn(
            env: *mut JNIEnv,
            _this: jobject,
        ) -> jbyteArray {
            unsafe { jni_overlay_json(env) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $rev_fn(_env: *mut JNIEnv, _this: jobject) -> jlong {
            misarin_bridge_revision() as jlong
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $pixel_rev_fn(
            _env: *mut JNIEnv,
            _this: jobject,
        ) -> jlong {
            misarin_bridge_pixel_revision() as jlong
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $frame_tick_fn(
            _env: *mut JNIEnv,
            _this: jobject,
            timestamp_ms: jdouble,
        ) {
            frame_tick(timestamp_ms);
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $reset_frame_clock_fn(_env: *mut JNIEnv, _this: jobject) {
            reset_frame_clock();
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $set_render_backend_fn(
            env: *mut JNIEnv,
            _this: jobject,
            platform: jstring,
            backend: jstring,
        ) {
            let platform = unsafe { jni_read_jstring(env, platform) };
            let backend = unsafe { jni_read_jstring(env, backend) };
            set_render_backend_info(&platform, &backend);
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_is_editing_fn(
            _env: *mut JNIEnv,
            _this: jobject,
        ) -> jint {
            misarin_bridge_text_is_editing() as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_insert_fn(
            env: *mut JNIEnv,
            _this: jobject,
            utf8_bytes: jbyteArray,
        ) -> jint {
            let Some(text) = (unsafe { jni_read_utf8_bytes(env, utf8_bytes) }) else {
                return 0;
            };
            if dispatch_text_insert(&text) { 1 } else { 0 }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_set_preedit_fn(
            env: *mut JNIEnv,
            _this: jobject,
            utf8_bytes: jbyteArray,
            sel_start_utf16: jint,
            sel_len_utf16: jint,
        ) -> jint {
            let Some(text) = (unsafe { jni_read_utf8_bytes(env, utf8_bytes) }) else {
                return 0;
            };
            if dispatch_text_set_preedit(
                &text,
                sel_start_utf16.max(0) as u32,
                sel_len_utf16.max(0) as u32,
            ) {
                1
            } else {
                0
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_clear_preedit_fn(
            _env: *mut JNIEnv,
            _this: jobject,
        ) -> jint {
            misarin_bridge_text_clear_preedit() as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_key_action_fn(
            _env: *mut JNIEnv,
            _this: jobject,
            action_code: jint,
            modifiers: jint,
        ) -> jint {
            misarin_bridge_text_key_action(action_code as u32, modifiers as u32) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_pointer_click_fn(
            _env: *mut JNIEnv,
            _this: jobject,
            canvas_x: jdouble,
            canvas_y: jdouble,
            click_count: jint,
            modifiers: jint,
        ) -> jint {
            misarin_bridge_text_pointer_click(
                canvas_x,
                canvas_y,
                click_count.max(0) as u32,
                modifiers as u32,
            ) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_copy_sel_fn(
            env: *mut JNIEnv,
            _this: jobject,
            cut: jint,
        ) -> jbyteArray {
            unsafe { jni_text_copy_selection(env, cut) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_get_content_fn(
            env: *mut JNIEnv,
            _this: jobject,
        ) -> jbyteArray {
            unsafe { jni_text_get_content(env) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_set_sel_utf16_fn(
            _env: *mut JNIEnv,
            _this: jobject,
            loc: jint,
            len: jint,
        ) -> jint {
            misarin_bridge_text_set_selection_utf16(loc.max(0) as u32, len.max(0) as u32)
                as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $text_get_ime_state_fn(
            env: *mut JNIEnv,
            _this: jobject,
        ) -> jdoubleArray {
            unsafe { jni_text_get_ime_state(env) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $set_canvas_viewport_fn(
            _env: *mut JNIEnv,
            _this: jobject,
            view_w: jdouble,
            view_h: jdouble,
            ruler_px: jdouble,
        ) {
            misarin_bridge_set_canvas_viewport(view_w, view_h, ruler_px);
        }
    };
}

// Export JNI symbols for `MisaRinCanvasBridge` across Bern's generated `native_<scope>_canvas_surface`
// sub-packages (underscore in Java package names is JNI-mangled as `_1`).
export_jni_bridge_for_class!(
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
);
export_jni_bridge_for_class!(
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
);
export_jni_bridge_for_class!(
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
);
export_jni_bridge_for_class!(
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
);
export_jni_bridge_for_class!(
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
);
export_jni_bridge_for_class!(
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
);
export_jni_bridge_for_class!(
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
);
export_jni_bridge_for_class!(
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
);

macro_rules! export_jni_pointer_ext_for_class {
    ($ptr_ext_fn:ident) => {
        #[unsafe(no_mangle)]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "system" fn $ptr_ext_fn(
            _env: *mut JNIEnv,
            _this: jobject,
            kind: jint,
            x: jdouble,
            y: jdouble,
            pressure: jdouble,
            tilt_x: jdouble,
            tilt_y: jdouble,
            barrel_rotation_deg: jdouble,
            device_type: jint,
            modifiers: jint,
            timestamp_ms: jdouble,
        ) -> jint {
            misarin_bridge_pointer_event_ext(
                kind as u32,
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                barrel_rotation_deg,
                device_type as u32,
                modifiers as u32,
                timestamp_ms,
            ) as jint
        }
    };
}

export_jni_pointer_ext_for_class!(
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
);
export_jni_pointer_ext_for_class!(
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
);
export_jni_pointer_ext_for_class!(
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
);
export_jni_pointer_ext_for_class!(
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
);
export_jni_pointer_ext_for_class!(
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
);
export_jni_pointer_ext_for_class!(
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
);
export_jni_pointer_ext_for_class!(
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
);
export_jni_pointer_ext_for_class!(
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
);

macro_rules! export_jni_live_brush_cursor_diameter_for_class {
    ($live_diam_fn:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $live_diam_fn(
            _env: *mut JNIEnv,
            _this: jobject,
        ) -> jfloat {
            misarin_bridge_live_brush_cursor_diameter() as jfloat
        }
    };
}

export_jni_live_brush_cursor_diameter_for_class!(
    Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
);
export_jni_live_brush_cursor_diameter_for_class!(
    Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
);
export_jni_live_brush_cursor_diameter_for_class!(
    Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
);
export_jni_live_brush_cursor_diameter_for_class!(
    Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
);
export_jni_live_brush_cursor_diameter_for_class!(
    Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
);
export_jni_live_brush_cursor_diameter_for_class!(
    Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
);
export_jni_live_brush_cursor_diameter_for_class!(
    Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
);
export_jni_live_brush_cursor_diameter_for_class!(
    Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
);

macro_rules! export_jni_curve_editor_for_class {
    ($set_curve_fn:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $set_curve_fn(
            env: *mut JNIEnv,
            _this: jobject,
            channel_bytes: jbyteArray,
            curve_bytes: jbyteArray,
        ) -> jint {
            let channel =
                unsafe { jni_read_utf8_bytes(env, channel_bytes) }.unwrap_or_default();
            let curve = unsafe { jni_read_utf8_bytes(env, curve_bytes) }.unwrap_or_default();
            set_brush_curve(&channel, &curve) as jint
        }
    };
}

export_jni_curve_editor_for_class!(
    Java_com_misarin_studio_native_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
);
export_jni_curve_editor_for_class!(
    Java_com_misarin_studio_native_1dialogs_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
);
export_jni_curve_editor_for_class!(
    Java_com_misarin_studio_native_1brush_1studio_1modal_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
);
export_jni_curve_editor_for_class!(
    Java_com_misarin_studio_native_1brush_1editor_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
);
export_jni_curve_editor_for_class!(
    Java_com_misarin_studio_native_1brush_1studio_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
);
export_jni_curve_editor_for_class!(
    Java_com_misarin_studio_native_1brush_1dynamics_1editor_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
);

macro_rules! export_jni_color_wheel_for_class {
    ($set_hsv_fn:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $set_hsv_fn(
            _env: *mut JNIEnv,
            _this: jobject,
            h: jdouble,
            s: jdouble,
            v: jdouble,
        ) -> jint {
            misarin_bridge_set_hsv(h, s, v) as jint
        }
    };
}

export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);
export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1color_1wheel_1section_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);
export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1navigator_1and_1color_1panel_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);
export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1panels_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);
export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1color_1panel_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);
export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1right_1inspector_1dock_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);
export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1main_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);
export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1app_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);
export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1workspace_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);
export_jni_color_wheel_for_class!(
    Java_com_misarin_studio_native_1studio_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
);

