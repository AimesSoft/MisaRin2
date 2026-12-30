//! Android JNI exports for reference viewer, 3D viewport, floating cards, and pixel images.

use super::super::*;
use super::{jni_make_byte_array, jni_read_utf8_bytes};
use jni_sys::{
    JNIEnv, jbyteArray, jdouble, jint, jlong, jlongArray, jobject,
};

unsafe fn jni_ref_meta(env: *mut JNIEnv, card_id_bytes: jbyteArray) -> jlongArray {
    let card_id = unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
    let rev = current_ref_revision();
    let (w, h) = active_core()
        .and_then(|arc| {
            let guard = arc.lock().unwrap_or_else(|p| p.into_inner());
            guard.resolve_reference_card_dims(&card_id)
        })
        .unwrap_or((0, 0));
    unsafe {
        let arr = ((**env).v1_6.NewLongArray)(env, 3);
        if !arr.is_null() {
            let vals: [jlong; 3] = [w as jlong, h as jlong, rev as jlong];
            ((**env).v1_6.SetLongArrayRegion)(env, arr, 0, 3, vals.as_ptr());
        }
        arr
    }
}

unsafe fn jni_ref_rgba(env: *mut JNIEnv, card_id_bytes: jbyteArray) -> jbyteArray {
    let card_id = unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
    let Some((_w, _h, _rev, rgba)) = read_ref_rgba_vec(&card_id) else {
        return unsafe { jni_make_byte_array(env, &[]) };
    };
    unsafe { jni_make_byte_array(env, &rgba) }
}

macro_rules! export_jni_ref_viewer_for_class {
    ($rev_fn:ident, $meta_fn:ident, $rgba_fn:ident, $view_fn:ident, $eyedrop_fn:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $rev_fn(_env: *mut JNIEnv, _this: jobject) -> jlong {
            misarin_bridge_ref_revision() as jlong
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $meta_fn(
            env: *mut JNIEnv,
            _this: jobject,
            card_id_bytes: jbyteArray,
        ) -> jlongArray {
            unsafe { jni_ref_meta(env, card_id_bytes) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $rgba_fn(
            env: *mut JNIEnv,
            _this: jobject,
            card_id_bytes: jbyteArray,
        ) -> jbyteArray {
            unsafe { jni_ref_rgba(env, card_id_bytes) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $view_fn(
            env: *mut JNIEnv,
            _this: jobject,
            card_id_bytes: jbyteArray,
            zoom: jdouble,
            pan_x: jdouble,
            pan_y: jdouble,
        ) -> jint {
            let card_id =
                unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
            if dispatch_ref_view_update(&card_id, zoom, pan_x, pan_y) {
                1
            } else {
                0
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $eyedrop_fn(
            env: *mut JNIEnv,
            _this: jobject,
            card_id_bytes: jbyteArray,
            u: jdouble,
            v: jdouble,
            commit: jint,
        ) -> jint {
            let card_id =
                unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
            dispatch_ref_eyedrop(&card_id, u, v, commit != 0) as jint
        }
    };
}

export_jni_ref_viewer_for_class!(
    Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRevision,
    Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefMeta,
    Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRgba,
    Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefViewUpdate,
    Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefEyedrop
);
export_jni_ref_viewer_for_class!(
    Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRevision,
    Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefMeta,
    Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRgba,
    Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefViewUpdate,
    Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefEyedrop
);
export_jni_ref_viewer_for_class!(
    Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRevision,
    Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefMeta,
    Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRgba,
    Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefViewUpdate,
    Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefEyedrop
);

unsafe fn jni_viewport3d_meta(env: *mut JNIEnv, viewport_id_bytes: jbyteArray) -> jlongArray {
    let viewport_id =
        unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
    let (w, h, rev) = read_viewport3d_frame(&viewport_id)
        .map(|f| (f.width as jlong, f.height as jlong, f.revision as jlong))
        .unwrap_or((0, 0, 0));
    unsafe {
        let arr = ((**env).v1_6.NewLongArray)(env, 3);
        if !arr.is_null() {
            let vals: [jlong; 3] = [w, h, rev];
            ((**env).v1_6.SetLongArrayRegion)(env, arr, 0, 3, vals.as_ptr());
        }
        arr
    }
}

unsafe fn jni_viewport3d_rgba(env: *mut JNIEnv, viewport_id_bytes: jbyteArray) -> jbyteArray {
    let viewport_id =
        unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
    let Some(frame) = read_viewport3d_frame(&viewport_id) else {
        return unsafe { jni_make_byte_array(env, &[]) };
    };
    unsafe { jni_make_byte_array(env, &frame.rgba) }
}

macro_rules! export_jni_viewport3d_for_class {
    (
        $rev_fn:ident,
        $meta_fn:ident,
        $rgba_fn:ident,
        $orbit_fn:ident,
        $pan_fn:ident,
        $roll_fn:ident,
        $zoom_fn:ident,
        $reset_fn:ident,
        $resize_fn:ident,
        $pointer_fn:ident
    ) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $rev_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
        ) -> jlong {
            let viewport_id =
                unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
            viewport3d_revision(&viewport_id) as jlong
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $meta_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
        ) -> jlongArray {
            unsafe { jni_viewport3d_meta(env, viewport_id_bytes) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $rgba_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
        ) -> jbyteArray {
            unsafe { jni_viewport3d_rgba(env, viewport_id_bytes) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $orbit_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
            dyaw_deg: jdouble,
            dpitch_deg: jdouble,
        ) -> jint {
            let viewport_id =
                unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
            i32::from(dispatch_viewport3d_orbit(
                &viewport_id,
                dyaw_deg,
                dpitch_deg,
            )) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $pan_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
            dx_norm: jdouble,
            dy_norm: jdouble,
        ) -> jint {
            let viewport_id =
                unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
            i32::from(dispatch_viewport3d_pan(&viewport_id, dx_norm, dy_norm)) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $roll_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
            droll_deg: jdouble,
        ) -> jint {
            let viewport_id =
                unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
            i32::from(dispatch_viewport3d_roll(&viewport_id, droll_deg)) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $zoom_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
            factor: jdouble,
        ) -> jint {
            let viewport_id =
                unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
            i32::from(dispatch_viewport3d_zoom(&viewport_id, factor)) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $reset_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
        ) -> jint {
            let viewport_id =
                unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
            i32::from(dispatch_viewport3d_reset(&viewport_id)) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $resize_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
            width: jint,
            height: jint,
        ) -> jint {
            let viewport_id =
                unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
            i32::from(dispatch_viewport3d_resize(
                &viewport_id,
                width.max(0) as u32,
                height.max(0) as u32,
            )) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $pointer_fn(
            env: *mut JNIEnv,
            _this: jobject,
            viewport_id_bytes: jbyteArray,
            phase: jint,
            u: jdouble,
            v: jdouble,
            button: jint,
            modifiers: jint,
        ) -> jint {
            let viewport_id =
                unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
            i32::from(dispatch_viewport3d_pointer(
                &viewport_id,
                phase.max(0) as u32,
                u,
                v,
                button.max(0) as u32,
                modifiers.max(0) as u32,
            )) as jint
        }
    };
}

// Export JNI symbols for `MisaRinViewport3dBridge` across Bern's generated `native_<scope>_viewport_3d` sub-packages.
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);
export_jni_viewport3d_for_class!(
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
    Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
);

macro_rules! export_jni_card_drag_for_class {
    ($focus_fn:ident, $drag_fn:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $focus_fn(
            env: *mut JNIEnv,
            _this: jobject,
            card_id_bytes: jbyteArray,
        ) -> jint {
            let card_id =
                unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
            i32::from(dispatch_card_focus(&card_id)) as jint
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $drag_fn(
            env: *mut JNIEnv,
            _this: jobject,
            card_id_bytes: jbyteArray,
            dx: jdouble,
            dy: jdouble,
        ) -> jint {
            let card_id =
                unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
            i32::from(dispatch_card_drag(&card_id, dx, dy)) as jint
        }
    };
}

// Export JNI symbols for `MisaRinFloatingDragBarBridge` across Bern's generated `native_<scope>_floating_drag_bar` sub-packages.
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1canvas_1stage_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1canvas_1stage_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1floating_1cards_1overlay_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1floating_1card_1overlay_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1floating_1card_1overlay_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1floating_1card_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1floating_1card_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1floating_1card_1item_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1floating_1card_1item_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1floating_1card_1view_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1floating_1card_1view_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1floating_1card_1header_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1floating_1card_1header_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1floating_1card_1chrome_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1floating_1card_1chrome_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1studio_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1studio_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1desktop_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1desktop_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);
export_jni_card_drag_for_class!(
    Java_com_misarin_studio_native_1floating_1drag_1bar_1host_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
    Java_com_misarin_studio_native_1floating_1drag_1bar_1host_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
);

unsafe fn jni_pixel_image_meta(env: *mut JNIEnv, url_bytes: jbyteArray) -> jlongArray {
    let url = unsafe { jni_read_utf8_bytes(env, url_bytes) }.unwrap_or_default();
    let (w, h) = crate::mem_images::read_raw_rgba(&url)
        .map(|(w, h, _)| (w as jlong, h as jlong))
        .unwrap_or((0, 0));
    unsafe {
        let arr = ((**env).v1_6.NewLongArray)(env, 2);
        if !arr.is_null() {
            let vals: [jlong; 2] = [w, h];
            ((**env).v1_6.SetLongArrayRegion)(env, arr, 0, 2, vals.as_ptr());
        }
        arr
    }
}

unsafe fn jni_pixel_image_rgba(env: *mut JNIEnv, url_bytes: jbyteArray) -> jbyteArray {
    let url = unsafe { jni_read_utf8_bytes(env, url_bytes) }.unwrap_or_default();
    let Some((_w, _h, rgba)) = crate::mem_images::read_raw_rgba(&url) else {
        return unsafe { jni_make_byte_array(env, &[]) };
    };
    unsafe { jni_make_byte_array(env, &rgba) }
}

macro_rules! export_jni_pixel_image_for_class {
    ($meta_fn:ident, $rgba_fn:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $meta_fn(
            env: *mut JNIEnv,
            _this: jobject,
            url_bytes: jbyteArray,
        ) -> jlongArray {
            unsafe { jni_pixel_image_meta(env, url_bytes) }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $rgba_fn(
            env: *mut JNIEnv,
            _this: jobject,
            url_bytes: jbyteArray,
        ) -> jbyteArray {
            unsafe { jni_pixel_image_rgba(env, url_bytes) }
        }
    };
}

// Export JNI symbols for `MisaRinPixelImageBridge` across Bern's generated `native_<scope>_pixel_image` sub-packages.
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1pixel_1image_1view_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1pixel_1image_1view_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1pixel_1image_1host_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1pixel_1image_1host_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1navigator_1section_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1navigator_1section_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1canvas_1stage_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1canvas_1stage_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1layer_1row_1content_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1layer_1row_1content_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1layers_1panel_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1layers_1panel_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1layers_1panel_1docked_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1layers_1panel_1docked_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1autosave_1manager_1modal_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1autosave_1manager_1modal_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1recent_1projects_1modal_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1recent_1projects_1modal_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1studio_1workspace_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1studio_1workspace_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1reference_1and_13d_1panel_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
export_jni_pixel_image_for_class!(
    Java_com_misarin_studio_native_1plugin_1ui_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
    Java_com_misarin_studio_native_1plugin_1ui_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
);
