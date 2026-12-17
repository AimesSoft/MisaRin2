use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};

// =============================================================================
// Zero-dependency Runtime OpenGL 3.2+ / OpenGL ES 3.0+ GPU Canvas Renderer
// =============================================================================
// Uses `dlopen` / `dlsym` + `eglGetProcAddress` / `glXGetProcAddressARB` so Linux
// builds require zero extra build-time dev packages (`libgl-dev`/`libepoxy-dev`).
// Premultiplied BGRA8 dirty rects from `misa-rin-core` are uploaded directly via
// `glTexSubImage2D` as `GL_RGBA8`/`GL_RGBA` and swizzled (`.bgra`) in the fragment
// shader — zero CPU pixel conversion, 100% compatible with both Desktop GL & GLES 3.0
// (with incremental CPU-backed mipmap uploads), with seamless automatic fallback to Cairo.

const GL_NO_ERROR: c_uint = 0;
const GL_TRIANGLES: c_uint = 0x0004;
const GL_DEPTH_TEST: c_uint = 0x0B71;
const GL_CULL_FACE: c_uint = 0x0B44;
const GL_BLEND: c_uint = 0x0BE2;
const GL_SCISSOR_TEST: c_uint = 0x0C11;
const GL_UNPACK_ROW_LENGTH: c_uint = 0x0CF2;
const GL_UNPACK_SKIP_ROWS: c_uint = 0x0CF3;
const GL_UNPACK_SKIP_PIXELS: c_uint = 0x0CF4;
const GL_UNPACK_ALIGNMENT: c_uint = 0x0CF5;
const GL_MAX_TEXTURE_SIZE: c_uint = 0x0D33;
const GL_TEXTURE_2D: c_uint = 0x0DE1;
const GL_UNSIGNED_BYTE: c_uint = 0x1401;
const GL_RGBA: c_uint = 0x1908;
const GL_VENDOR: c_uint = 0x1F00;
const GL_RENDERER: c_uint = 0x1F01;
const GL_VERSION: c_uint = 0x1F02;
const GL_NEAREST: c_int = 0x2600;
const GL_LINEAR: c_int = 0x2601;
const GL_LINEAR_MIPMAP_LINEAR: c_int = 0x2703;
const GL_TEXTURE_MAG_FILTER: c_uint = 0x2800;
const GL_TEXTURE_MIN_FILTER: c_uint = 0x2801;
const GL_TEXTURE_WRAP_S: c_uint = 0x2802;
const GL_TEXTURE_WRAP_T: c_uint = 0x2803;
const GL_RGBA8: c_int = 0x8058;
const GL_CLAMP_TO_EDGE: c_int = 0x812F;
const GL_TEXTURE_BASE_LEVEL: c_uint = 0x813C;
const GL_TEXTURE_MAX_LEVEL: c_uint = 0x813D;
const GL_MAJOR_VERSION: c_uint = 0x821B;
const GL_MINOR_VERSION: c_uint = 0x821C;
const GL_TEXTURE0: c_uint = 0x84C0;
const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
const GL_VERTEX_SHADER: c_uint = 0x8B31;
const GL_COMPILE_STATUS: c_uint = 0x8B81;
const GL_LINK_STATUS: c_uint = 0x8B82;

const RTLD_LAZY: c_int = 1;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

fn is_valid_gl_proc(ptr: *const c_void) -> bool {
    let addr = ptr as usize;
    addr > 4 && addr != usize::MAX
}

struct GlFns {
    viewport: unsafe extern "C" fn(c_int, c_int, c_int, c_int),
    disable: unsafe extern "C" fn(c_uint),
    gen_textures: unsafe extern "C" fn(c_int, *mut c_uint),
    delete_textures: unsafe extern "C" fn(c_int, *const c_uint),
    bind_texture: unsafe extern "C" fn(c_uint, c_uint),
    active_texture: unsafe extern "C" fn(c_uint),
    tex_parameteri: unsafe extern "C" fn(c_uint, c_uint, c_int),
    pixel_storei: unsafe extern "C" fn(c_uint, c_int),
    tex_image_2d: unsafe extern "C" fn(
        c_uint,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_uint,
        c_uint,
        *const c_void,
    ),
    tex_sub_image_2d: unsafe extern "C" fn(
        c_uint,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_uint,
        c_uint,
        *const c_void,
    ),
    create_shader: unsafe extern "C" fn(c_uint) -> c_uint,
    shader_source: unsafe extern "C" fn(c_uint, c_int, *const *const c_char, *const c_int),
    compile_shader: unsafe extern "C" fn(c_uint),
    get_shaderiv: unsafe extern "C" fn(c_uint, c_uint, *mut c_int),
    delete_shader: unsafe extern "C" fn(c_uint),
    create_program: unsafe extern "C" fn() -> c_uint,
    attach_shader: unsafe extern "C" fn(c_uint, c_uint),
    link_program: unsafe extern "C" fn(c_uint),
    get_programiv: unsafe extern "C" fn(c_uint, c_uint, *mut c_int),
    delete_program: unsafe extern "C" fn(c_uint),
    use_program: unsafe extern "C" fn(c_uint),
    get_uniform_location: unsafe extern "C" fn(c_uint, *const c_char) -> c_int,
    uniform1i: unsafe extern "C" fn(c_int, c_int),
    uniform1f: unsafe extern "C" fn(c_int, f32),
    uniform2f: unsafe extern "C" fn(c_int, f32, f32),
    uniform3f: unsafe extern "C" fn(c_int, f32, f32, f32),
    gen_vertex_arrays: unsafe extern "C" fn(c_int, *mut c_uint),
    delete_vertex_arrays: unsafe extern "C" fn(c_int, *const c_uint),
    bind_vertex_array: unsafe extern "C" fn(c_uint),
    draw_arrays: unsafe extern "C" fn(c_uint, c_int, c_int),
    get_integerv: unsafe extern "C" fn(c_uint, *mut c_int),
    get_string: unsafe extern "C" fn(c_uint) -> *const u8,
    get_error: unsafe extern "C" fn() -> c_uint,
}

impl GlFns {
    unsafe fn load(is_gles: bool) -> Result<Self, &'static str> {
        let self_handle = unsafe { dlopen(std::ptr::null(), RTLD_LAZY) };
        let open_lib = |name: &str| -> *mut c_void {
            let Ok(c) = CString::new(name) else {
                return std::ptr::null_mut();
            };
            unsafe { dlopen(c.as_ptr(), RTLD_LAZY) }
        };

        let egl_lib = open_lib("libEGL.so.1");
        let gles_lib = open_lib("libGLESv2.so.2");
        let opengl_lib = open_lib("libOpenGL.so.0");
        let gl_lib = open_lib("libGL.so.1");

        let find_sym = |handles: &[*mut c_void], name: &str| -> *mut c_void {
            let Ok(c) = CString::new(name) else {
                return std::ptr::null_mut();
            };
            for &h in handles {
                if h.is_null() {
                    continue;
                }
                let p = unsafe { dlsym(h, c.as_ptr()) };
                if is_valid_gl_proc(p) {
                    return p;
                }
            }
            std::ptr::null_mut()
        };

        type EglGetCurrentContextFn = unsafe extern "C" fn() -> *mut c_void;
        type GetProcAddrFn = unsafe extern "C" fn(*const c_char) -> *const c_void;

        let egl_cur_ptr = find_sym(&[self_handle, egl_lib], "eglGetCurrentContext");
        let is_egl_current = if !egl_cur_ptr.is_null() {
            let f: EglGetCurrentContextFn = unsafe { std::mem::transmute(egl_cur_ptr) };
            !unsafe { f() }.is_null()
        } else {
            false
        };

        let egl_get_proc: Option<GetProcAddrFn> = if is_egl_current || is_gles {
            let p = find_sym(&[self_handle, egl_lib], "eglGetProcAddress");
            if !p.is_null() {
                Some(unsafe { std::mem::transmute(p) })
            } else {
                None
            }
        } else {
            None
        };

        let glx_get_proc: Option<GetProcAddrFn> = if !is_gles && !is_egl_current {
            let p = find_sym(&[self_handle, gl_lib], "glXGetProcAddressARB");
            let p = if p.is_null() {
                find_sym(&[self_handle, gl_lib], "glXGetProcAddress")
            } else {
                p
            };
            if !p.is_null() {
                Some(unsafe { std::mem::transmute(p) })
            } else {
                None
            }
        } else {
            None
        };

        let dlsym_order: [*mut c_void; 4] = if is_gles {
            [gles_lib, opengl_lib, gl_lib, self_handle]
        } else {
            [opengl_lib, gl_lib, gles_lib, self_handle]
        };

        let load_proc = |name: &str| -> Result<*const c_void, &'static str> {
            let c = CString::new(name).map_err(|_| "invalid GL symbol name")?;
            if let Some(get_proc) = egl_get_proc {
                let p = unsafe { get_proc(c.as_ptr()) };
                if is_valid_gl_proc(p) {
                    return Ok(p);
                }
            }
            if let Some(get_proc) = glx_get_proc {
                let p = unsafe { get_proc(c.as_ptr()) };
                if is_valid_gl_proc(p) {
                    return Ok(p);
                }
            }
            for &h in &dlsym_order {
                if h.is_null() {
                    continue;
                }
                let p = unsafe { dlsym(h, c.as_ptr()) };
                if is_valid_gl_proc(p) {
                    return Ok(p as *const c_void);
                }
            }
            Err("missing required OpenGL symbol")
        };

        macro_rules! resolve {
            ($name:literal) => {
                unsafe { std::mem::transmute(load_proc($name)?) }
            };
        }

        Ok(Self {
            viewport: resolve!("glViewport"),
            disable: resolve!("glDisable"),
            gen_textures: resolve!("glGenTextures"),
            delete_textures: resolve!("glDeleteTextures"),
            bind_texture: resolve!("glBindTexture"),
            active_texture: resolve!("glActiveTexture"),
            tex_parameteri: resolve!("glTexParameteri"),
            pixel_storei: resolve!("glPixelStorei"),
            tex_image_2d: resolve!("glTexImage2D"),
            tex_sub_image_2d: resolve!("glTexSubImage2D"),
            create_shader: resolve!("glCreateShader"),
            shader_source: resolve!("glShaderSource"),
            compile_shader: resolve!("glCompileShader"),
            get_shaderiv: resolve!("glGetShaderiv"),
            delete_shader: resolve!("glDeleteShader"),
            create_program: resolve!("glCreateProgram"),
            attach_shader: resolve!("glAttachShader"),
            link_program: resolve!("glLinkProgram"),
            get_programiv: resolve!("glGetProgramiv"),
            delete_program: resolve!("glDeleteProgram"),
            use_program: resolve!("glUseProgram"),
            get_uniform_location: resolve!("glGetUniformLocation"),
            uniform1i: resolve!("glUniform1i"),
            uniform1f: resolve!("glUniform1f"),
            uniform2f: resolve!("glUniform2f"),
            uniform3f: resolve!("glUniform3f"),
            gen_vertex_arrays: resolve!("glGenVertexArrays"),
            delete_vertex_arrays: resolve!("glDeleteVertexArrays"),
            bind_vertex_array: resolve!("glBindVertexArray"),
            draw_arrays: resolve!("glDrawArrays"),
            get_integerv: resolve!("glGetIntegerv"),
            get_string: resolve!("glGetString"),
            get_error: resolve!("glGetError"),
        })
    }

    fn get_string_lossy(&self, name: c_uint) -> String {
        let ptr = unsafe { (self.get_string)(name) };
        if ptr.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(ptr as *const c_char) }
            .to_string_lossy()
            .trim()
            .to_string()
    }
}

const GL_VERT_BODY: &str = r#"
void main() {
    vec2 pos;
    if (gl_VertexID == 0) {
        pos = vec2(-1.0, -1.0);
    } else if (gl_VertexID == 1) {
        pos = vec2(3.0, -1.0);
    } else {
        pos = vec2(-1.0, 3.0);
    }
    gl_Position = vec4(pos, 0.0, 1.0);
}
"#;

const GL_FRAG_BODY: &str = r#"
uniform vec2 u_viewSizePx;
uniform vec2 u_viewOrigin;
uniform vec2 u_dpr;
uniform float u_rulerSize;
uniform vec2 u_canvasSize;
uniform vec2 u_center;
uniform float u_zoom;
uniform vec2 u_rotSinCos;
uniform vec3 u_backdropColor;
uniform vec3 u_borderColor;
uniform float u_isDark;
uniform float u_showPixelGrid;
uniform float u_hasPixels;
uniform vec2 u_cursorPos;
uniform float u_cursorRadius;
uniform float u_cursorKind;
uniform sampler2D u_tex;

out vec4 outColor;

void main() {
    vec2 vp = vec2(gl_FragCoord.x, u_viewSizePx.y - gl_FragCoord.y) / u_dpr;
    vp += u_viewOrigin;

    if (vp.x < u_rulerSize || vp.y < u_rulerSize) {
        outColor = vec4(u_backdropColor, 1.0);
        return;
    }

    vec2 d = vp - u_center;
    float s = u_rotSinCos.x;
    float c = u_rotSinCos.y;
    float invZ = 1.0 / u_zoom;
    vec2 cp = vec2(d.x * c + d.y * s, -d.x * s + d.y * c) * invZ + u_canvasSize * 0.5;

    vec3 col = u_backdropColor;

    // Lightweight two-layer paper shadow
    float pad1 = 4.0 * invZ;
    float pad2 = 1.5 * invZ;
    float offY = 2.5 * invZ;
    if (
        cp.x >= -pad1 && cp.x <= u_canvasSize.x + pad1 &&
        cp.y >= -pad1 + offY && cp.y <= u_canvasSize.y + pad1 + offY
    ) {
        float a1 = u_isDark > 0.5 ? 0.22 : 0.06;
        col = mix(col, vec3(0.0), a1);
    }
    if (
        cp.x >= -pad2 && cp.x <= u_canvasSize.x + pad2 &&
        cp.y >= -pad2 + offY * 0.5 && cp.y <= u_canvasSize.y + pad2 + offY * 0.5
    ) {
        float a2 = u_isDark > 0.5 ? 0.34 : 0.10;
        col = mix(col, vec3(0.0), a2);
    }

    bool inside =
        cp.x >= 0.0 && cp.x <= u_canvasSize.x &&
        cp.y >= 0.0 && cp.y <= u_canvasSize.y;

    if (inside) {
        // O(1) checkerboard matching studio light/gray tiles
        float tile = max(4.0, ceil(12.0 / u_zoom));
        vec2 cell = floor(cp / tile);
        float parity = mod(cell.x + cell.y, 2.0);
        vec3 checker = mix(vec3(0.95, 0.95, 0.96), vec3(0.82, 0.82, 0.85), parity);

        if (u_hasPixels > 0.5) {
            vec2 uv = cp / u_canvasSize;
            // Premultiplied BGRA8 uploaded as GL_RGBA8/GL_RGBA -> swizzle .bgra
            vec4 tex = texture(u_tex, uv).bgra;
            col = checker * (1.0 - tex.a) + tex.rgb;
        } else {
            col = checker;
        }

        // O(1) 1-physical-pixel grid when zoomed >= 4x
        if (u_showPixelGrid > 0.5 && u_zoom >= 4.0) {
            float avgDpr = max(min(u_dpr.x, u_dpr.y), 1.0);
            float lineW = invZ / avgDpr;
            vec2 f = fract(cp);
            bool onX = (cp.x >= 0.5 && cp.x <= u_canvasSize.x - 0.5) && (f.x < lineW);
            bool onY = (cp.y >= 0.5 && cp.y <= u_canvasSize.y - 0.5) && (f.y < lineW);
            if (onX || onY) {
                col = mix(col, vec3(0.5, 0.5, 0.55), 0.35);
            }
        }
    }

    // Crisp 1-logical-pixel canvas border
    vec2 halfSize = u_canvasSize * 0.5;
    vec2 q = abs(cp - halfSize) - halfSize;
    float distToEdge = max(q.x, q.y);
    float borderHalf = 0.5 * invZ;
    if (abs(distToEdge) <= borderHalf && q.x <= borderHalf && q.y <= borderHalf) {
        col = u_borderColor;
    }

    // Zero-overhead GPU brush ring / crosshair cursor (zero Cairo redraw on hover)
    if (u_cursorKind > 0.5) {
        float aa = 0.65 / max(min(u_dpr.x, u_dpr.y), 1.0);
        vec2 dv = vp - u_cursorPos;
        if (u_cursorKind < 1.5) {
            float dist = length(dv);
            float r = u_cursorRadius;
            float aOut = 1.0 - smoothstep(0.5 - aa, 0.5 + aa, abs(dist - (r + 1.0)));
            col = mix(col, vec3(1.0), aOut);
            float aMid = 1.0 - smoothstep(0.5 - aa, 0.5 + aa, abs(dist - r));
            col = mix(col, vec3(0.0), aMid);
            if (r > 1.0) {
                float aIn = 1.0 - smoothstep(0.5 - aa, 0.5 + aa, abs(dist - (r - 1.0)));
                col = mix(col, vec3(1.0), aIn);
            } else {
                float aDot = 1.0 - smoothstep(0.5 - aa, 0.5 + aa, max(abs(dv.x), abs(dv.y)));
                col = mix(col, vec3(1.0), aDot);
            }
        } else {
            vec2 ad = abs(dv);
            float armHOuter = (1.0 - smoothstep(1.25 - aa, 1.25 + aa, ad.y))
                * smoothstep(3.0 - aa, 3.0 + aa, ad.x)
                * (1.0 - smoothstep(10.0 - aa, 10.0 + aa, ad.x));
            float armVOuter = (1.0 - smoothstep(1.25 - aa, 1.25 + aa, ad.x))
                * smoothstep(3.0 - aa, 3.0 + aa, ad.y)
                * (1.0 - smoothstep(10.0 - aa, 10.0 + aa, ad.y));
            col = mix(col, vec3(0.0), clamp(max(armHOuter, armVOuter), 0.0, 1.0) * 0.78);

            float armHInner = (1.0 - smoothstep(0.55 - aa, 0.55 + aa, ad.y))
                * smoothstep(3.0 - aa, 3.0 + aa, ad.x)
                * (1.0 - smoothstep(10.0 - aa, 10.0 + aa, ad.x));
            float armVInner = (1.0 - smoothstep(0.55 - aa, 0.55 + aa, ad.x))
                * smoothstep(3.0 - aa, 3.0 + aa, ad.y)
                * (1.0 - smoothstep(10.0 - aa, 10.0 + aa, ad.y));
            float centerDot = 1.0 - smoothstep(1.25 - aa, 1.25 + aa, length(dv));
            col = mix(col, vec3(1.0), clamp(max(max(armHInner, armVInner), centerDot), 0.0, 1.0) * 0.96);
        }
    }

    outColor = vec4(col, 1.0);
}
"#;

struct GlUniforms {
    view_size_px: c_int,
    view_origin: c_int,
    dpr: c_int,
    ruler_size: c_int,
    canvas_size: c_int,
    center: c_int,
    zoom: c_int,
    rot_sin_cos: c_int,
    backdrop_color: c_int,
    border_color: c_int,
    is_dark: c_int,
    show_pixel_grid: c_int,
    has_pixels: c_int,
    cursor_pos: c_int,
    cursor_radius: c_int,
    cursor_kind: c_int,
    tex: c_int,
}

pub(super) struct GlCanvasRenderer {
    gl: GlFns,
    program: c_uint,
    vao: c_uint,
    tex: c_uint,
    pub(super) tex_w: u32,
    pub(super) tex_h: u32,
    pub(super) has_pixels: bool,
    cpu_mips: Vec<Vec<u8>>,
    last_filter_tier: u8,
    max_tex_size: u32,
    uniforms: GlUniforms,
    pub(super) backend_label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MipUploadRect {
    level: usize,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    row_len: u32,
}

impl GlCanvasRenderer {
    pub(super) fn new(is_gles: bool) -> Result<Self, String> {
        let gl = unsafe { GlFns::load(is_gles).map_err(|e| e.to_string())? };

        // Clear any pre-existing GL error from GTK context initialization.
        while unsafe { (gl.get_error)() } != GL_NO_ERROR {}

        let mut major: c_int = 0;
        let mut minor: c_int = 0;
        unsafe {
            (gl.get_integerv)(GL_MAJOR_VERSION, &mut major);
            (gl.get_integerv)(GL_MINOR_VERSION, &mut minor);
        }
        if is_gles {
            if major < 3 {
                return Err(format!("OpenGL ES {major}.{minor} < 3.0"));
            }
        } else if major < 3 || (major == 3 && minor < 2) {
            return Err(format!("OpenGL {major}.{minor} < 3.2"));
        }

        let header = if is_gles {
            "#version 300 es\nprecision highp float;\n"
        } else if major == 3 && minor == 2 {
            "#version 150\n"
        } else {
            "#version 330 core\n"
        };
        let vert_src = format!("{header}{GL_VERT_BODY}");
        let frag_src = format!("{header}{GL_FRAG_BODY}");

        let vert = Self::compile_shader(&gl, GL_VERTEX_SHADER, &vert_src)?;
        let frag = match Self::compile_shader(&gl, GL_FRAGMENT_SHADER, &frag_src) {
            Ok(s) => s,
            Err(e) => {
                unsafe { (gl.delete_shader)(vert) };
                return Err(e);
            }
        };

        let program = unsafe { (gl.create_program)() };
        if program == 0 {
            unsafe {
                (gl.delete_shader)(vert);
                (gl.delete_shader)(frag);
            }
            return Err("glCreateProgram failed".to_string());
        }
        unsafe {
            (gl.attach_shader)(program, vert);
            (gl.attach_shader)(program, frag);
            (gl.link_program)(program);
            (gl.delete_shader)(vert);
            (gl.delete_shader)(frag);
        }
        let mut linked: c_int = 0;
        unsafe { (gl.get_programiv)(program, GL_LINK_STATUS, &mut linked) };
        if linked == 0 {
            unsafe { (gl.delete_program)(program) };
            return Err("glLinkProgram failed".to_string());
        }

        let mut vao: c_uint = 0;
        unsafe { (gl.gen_vertex_arrays)(1, &mut vao) };
        if vao == 0 {
            unsafe { (gl.delete_program)(program) };
            return Err("glGenVertexArrays failed".to_string());
        }

        let mut tex: c_uint = 0;
        unsafe { (gl.gen_textures)(1, &mut tex) };
        if tex == 0 {
            unsafe {
                (gl.delete_vertex_arrays)(1, &vao);
                (gl.delete_program)(program);
            }
            return Err("glGenTextures failed".to_string());
        }
        unsafe {
            (gl.bind_texture)(GL_TEXTURE_2D, tex);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            (gl.bind_texture)(GL_TEXTURE_2D, 0);
        }

        let mut max_tex: c_int = 0;
        unsafe { (gl.get_integerv)(GL_MAX_TEXTURE_SIZE, &mut max_tex) };
        let max_tex_size = if max_tex > 0 { max_tex as u32 } else { 4096 };

        let loc = |name: &str| -> c_int {
            let Ok(c) = CString::new(name) else {
                return -1;
            };
            unsafe { (gl.get_uniform_location)(program, c.as_ptr()) }
        };

        let uniforms = GlUniforms {
            view_size_px: loc("u_viewSizePx"),
            view_origin: loc("u_viewOrigin"),
            dpr: loc("u_dpr"),
            ruler_size: loc("u_rulerSize"),
            canvas_size: loc("u_canvasSize"),
            center: loc("u_center"),
            zoom: loc("u_zoom"),
            rot_sin_cos: loc("u_rotSinCos"),
            backdrop_color: loc("u_backdropColor"),
            border_color: loc("u_borderColor"),
            is_dark: loc("u_isDark"),
            show_pixel_grid: loc("u_showPixelGrid"),
            has_pixels: loc("u_hasPixels"),
            cursor_pos: loc("u_cursorPos"),
            cursor_radius: loc("u_cursorRadius"),
            cursor_kind: loc("u_cursorKind"),
            tex: loc("u_tex"),
        };

        let api_name = if is_gles { "OpenGL ES" } else { "OpenGL" };
        let renderer = gl.get_string_lossy(GL_RENDERER);
        let vendor = gl.get_string_lossy(GL_VENDOR);
        let version = gl.get_string_lossy(GL_VERSION);
        let gpu_tag = if !renderer.is_empty() {
            renderer
        } else if !vendor.is_empty() {
            vendor
        } else {
            version
        };
        let backend_label = if gpu_tag.is_empty() {
            format!("{api_name} {major}.{minor}")
        } else {
            format!("{api_name} {major}.{minor} ({gpu_tag})")
        };

        Ok(Self {
            gl,
            program,
            vao,
            tex,
            tex_w: 0,
            tex_h: 0,
            has_pixels: false,
            cpu_mips: Vec::new(),
            last_filter_tier: 255,
            max_tex_size,
            uniforms,
            backend_label,
        })
    }

    fn compile_shader(gl: &GlFns, kind: c_uint, source: &str) -> Result<c_uint, String> {
        let shader = unsafe { (gl.create_shader)(kind) };
        if shader == 0 {
            return Err("glCreateShader failed".to_string());
        }
        let c_src = CString::new(source).map_err(|_| "shader source contains NUL".to_string())?;
        let ptr = c_src.as_ptr();
        let len = source.len() as c_int;
        unsafe {
            (gl.shader_source)(shader, 1, &ptr, &len);
            (gl.compile_shader)(shader);
        }
        let mut ok: c_int = 0;
        unsafe { (gl.get_shaderiv)(shader, GL_COMPILE_STATUS, &mut ok) };
        if ok == 0 {
            unsafe { (gl.delete_shader)(shader) };
            return Err("glCompileShader failed".to_string());
        }
        Ok(shader)
    }

    /// Downsample `[x0..x1, y0..y1)` of `dst` (`nw × nh`) from `prev` (`pw × ph`).
    /// Uses an exact 2×2 box filter on even dimensions and a pure-integer 3-tap
    /// polyphase filter on odd dimensions (`pw = 2*nw + 1`, weights `(nw-dx, nw, dx+1)`)
    /// so trailing edge pixels are never dropped and premultiplied `C <= A` holds.
    #[allow(clippy::too_many_arguments)]
    fn downsample_mip_rect(
        prev: &[u8],
        pw: u32,
        ph: u32,
        dst: &mut [u8],
        nw: u32,
        nh: u32,
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
    ) {
        let pw_usize = pw as usize;
        let nw_usize = nw as usize;
        if pw > 1 && ph > 1 && pw % 2 == 0 && ph % 2 == 0 {
            for dy in y0..y1 {
                let row0 = (dy as usize * 2) * pw_usize;
                let row1 = row0 + pw_usize;
                let dst_row = dy as usize * nw_usize;
                for dx in x0..x1 {
                    let sx0 = dx as usize * 2;
                    let i00 = (row0 + sx0) * 4;
                    let i10 = i00 + 4;
                    let i01 = (row1 + sx0) * 4;
                    let i11 = i01 + 4;
                    let d = (dst_row + dx as usize) * 4;
                    for c in 0..4 {
                        let sum = prev[i00 + c] as u32
                            + prev[i10 + c] as u32
                            + prev[i01 + c] as u32
                            + prev[i11 + c] as u32;
                        dst[d + c] = ((sum + 2) / 4) as u8;
                    }
                }
            }
            return;
        }

        let odd_x = pw > 1 && pw % 2 == 1;
        let odd_y = ph > 1 && ph % 2 == 1;
        for dy in y0..y1 {
            let (sy_taps, sy_count, wy_sum): ([(usize, u64); 3], usize, u64) = if odd_y {
                let base = dy as usize * 2;
                (
                    [
                        (base, (nh - dy) as u64),
                        (base + 1, nh as u64),
                        (base + 2, (dy + 1) as u64),
                    ],
                    3,
                    ph as u64,
                )
            } else if ph == 1 {
                ([(0, 1), (0, 0), (0, 0)], 1, 1)
            } else {
                let base = dy as usize * 2;
                ([(base, 1), (base + 1, 1), (0, 0)], 2, 2)
            };
            let dst_row = dy as usize * nw_usize;
            for dx in x0..x1 {
                let (sx_taps, sx_count, wx_sum): ([(usize, u64); 3], usize, u64) = if odd_x {
                    let base = dx as usize * 2;
                    (
                        [
                            (base, (nw - dx) as u64),
                            (base + 1, nw as u64),
                            (base + 2, (dx + 1) as u64),
                        ],
                        3,
                        pw as u64,
                    )
                } else if pw == 1 {
                    ([(0, 1), (0, 0), (0, 0)], 1, 1)
                } else {
                    let base = dx as usize * 2;
                    ([(base, 1), (base + 1, 1), (0, 0)], 2, 2)
                };
                let total_w = wx_sum * wy_sum;
                let half_w = total_w / 2;
                let mut sums = [0u64; 4];
                for &(sy, wy) in &sy_taps[..sy_count] {
                    let row_off = sy * pw_usize;
                    for &(sx, wx) in &sx_taps[..sx_count] {
                        let w_ij = wx * wy;
                        let idx = (row_off + sx) * 4;
                        sums[0] += prev[idx] as u64 * w_ij;
                        sums[1] += prev[idx + 1] as u64 * w_ij;
                        sums[2] += prev[idx + 2] as u64 * w_ij;
                        sums[3] += prev[idx + 3] as u64 * w_ij;
                    }
                }
                let d = (dst_row + dx as usize) * 4;
                dst[d] = ((sums[0] + half_w) / total_w) as u8;
                dst[d + 1] = ((sums[1] + half_w) / total_w) as u8;
                dst[d + 2] = ((sums[2] + half_w) / total_w) as u8;
                dst[d + 3] = ((sums[3] + half_w) / total_w) as u8;
            }
        }
    }

    fn build_cpu_mips(w: u32, h: u32, base: Vec<u8>) -> Vec<Vec<u8>> {
        let mut mips = vec![base];
        let mut pw = w;
        let mut ph = h;
        while pw > 1 || ph > 1 {
            let nw = (pw / 2).max(1);
            let nh = (ph / 2).max(1);
            let mut next = vec![0u8; nw as usize * nh as usize * 4];
            Self::downsample_mip_rect(
                &mips[mips.len() - 1],
                pw,
                ph,
                &mut next,
                nw,
                nh,
                0,
                0,
                nw,
                nh,
            );
            mips.push(next);
            pw = nw;
            ph = nh;
        }
        mips
    }

    fn cpu_mips_match_dims(cpu_mips: &[Vec<u8>], w: u32, h: u32) -> bool {
        if w == 0 || h == 0 || cpu_mips.is_empty() {
            return false;
        }
        let mut pw = w;
        let mut ph = h;
        let mut level = 0usize;
        loop {
            let Some(buf) = cpu_mips.get(level) else {
                return false;
            };
            if buf.len() != pw as usize * ph as usize * 4 {
                return false;
            }
            level += 1;
            if pw == 1 && ph == 1 {
                break;
            }
            pw = (pw / 2).max(1);
            ph = (ph / 2).max(1);
        }
        level == cpu_mips.len()
    }

    fn rebuild_cpu_mips_levels_in_place(cpu_mips: &mut [Vec<u8>], w: u32, h: u32) {
        let mut pw = w;
        let mut ph = h;
        for level in 1..cpu_mips.len() {
            let nw = (pw / 2).max(1);
            let nh = (ph / 2).max(1);
            let (prev_all, rest) = cpu_mips.split_at_mut(level);
            Self::downsample_mip_rect(
                &prev_all[level - 1],
                pw,
                ph,
                &mut rest[0],
                nw,
                nh,
                0,
                0,
                nw,
                nh,
            );
            pw = nw;
            ph = nh;
        }
    }

    /// Populate level 0 and rebuild all deeper mip levels, reusing the existing
    /// `cpu_mips` heap allocations in place whenever the canvas dimensions match.
    #[allow(clippy::too_many_arguments)]
    fn update_cpu_mips_full(
        cpu_mips: &mut Vec<Vec<u8>>,
        w: u32,
        h: u32,
        rx: u32,
        ry: u32,
        copy_w: u32,
        copy_h: u32,
        pixels: &[u8],
        src_row_len: u32,
        full_match: bool,
    ) {
        let base_bytes = w as usize * h as usize * 4;
        if Self::cpu_mips_match_dims(cpu_mips, w, h) {
            if full_match {
                cpu_mips[0].copy_from_slice(&pixels[..base_bytes]);
            } else {
                cpu_mips[0].fill(0);
                let src_stride = src_row_len as usize * 4;
                let copy_bytes = copy_w as usize * 4;
                for row in 0..copy_h {
                    let src_off = row as usize * src_stride;
                    let dst_off = ((ry + row) as usize * w as usize + rx as usize) * 4;
                    cpu_mips[0][dst_off..dst_off + copy_bytes]
                        .copy_from_slice(&pixels[src_off..src_off + copy_bytes]);
                }
            }
            Self::rebuild_cpu_mips_levels_in_place(cpu_mips, w, h);
        } else {
            // Release old buffers first to avoid a 2x peak when resizing large canvases.
            cpu_mips.clear();
            let base = if full_match {
                pixels[..base_bytes].to_vec()
            } else {
                let mut buf = vec![0u8; base_bytes];
                let src_stride = src_row_len as usize * 4;
                let copy_bytes = copy_w as usize * 4;
                for row in 0..copy_h {
                    let src_off = row as usize * src_stride;
                    let dst_off = ((ry + row) as usize * w as usize + rx as usize) * 4;
                    buf[dst_off..dst_off + copy_bytes]
                        .copy_from_slice(&pixels[src_off..src_off + copy_bytes]);
                }
                buf
            };
            *cpu_mips = Self::build_cpu_mips(w, h, base);
        }
    }

    /// Copy a dirty rectangle into the CPU base mirror and downsample only the
    /// affected rectangles for each deeper mip level. Returns the per-level
    /// rectangles that need a `glTexSubImage2D` upload.
    #[allow(clippy::too_many_arguments)]
    fn update_cpu_mips_dirty(
        cpu_mips: &mut [Vec<u8>],
        w: u32,
        h: u32,
        rx: u32,
        ry: u32,
        copy_w: u32,
        copy_h: u32,
        pixels: &[u8],
        src_row_len: u32,
    ) -> Vec<MipUploadRect> {
        let mut uploads = Vec::new();
        if cpu_mips.is_empty() || w == 0 || h == 0 || copy_w == 0 || copy_h == 0 {
            return uploads;
        }
        let src_stride = src_row_len as usize * 4;
        {
            let base = &mut cpu_mips[0];
            for row in 0..copy_h {
                let src_off = row as usize * src_stride;
                let dst_off = ((ry + row) as usize * w as usize + rx as usize) * 4;
                let len = copy_w as usize * 4;
                base[dst_off..dst_off + len].copy_from_slice(&pixels[src_off..src_off + len]);
            }
        }
        let mut pw = w;
        let mut ph = h;
        let mut cur_x0 = rx;
        let mut cur_x1 = rx + copy_w;
        let mut cur_y0 = ry;
        let mut cur_y1 = ry + copy_h;
        for level in 1..cpu_mips.len() {
            let nw = (pw / 2).max(1);
            let nh = (ph / 2).max(1);
            let next_x0 = if pw > 1 && pw % 2 == 1 {
                (cur_x0.saturating_sub(1) / 2).min(nw.saturating_sub(1))
            } else {
                (cur_x0 / 2).min(nw.saturating_sub(1))
            };
            let next_x1 = cur_x1.div_ceil(2).min(nw);
            let next_y0 = if ph > 1 && ph % 2 == 1 {
                (cur_y0.saturating_sub(1) / 2).min(nh.saturating_sub(1))
            } else {
                (cur_y0 / 2).min(nh.saturating_sub(1))
            };
            let next_y1 = cur_y1.div_ceil(2).min(nh);
            if next_x1 > next_x0 && next_y1 > next_y0 {
                let (prev_all, rest) = cpu_mips.split_at_mut(level);
                Self::downsample_mip_rect(
                    &prev_all[level - 1],
                    pw,
                    ph,
                    &mut rest[0],
                    nw,
                    nh,
                    next_x0,
                    next_y0,
                    next_x1,
                    next_y1,
                );
                uploads.push(MipUploadRect {
                    level,
                    x: next_x0,
                    y: next_y0,
                    w: next_x1 - next_x0,
                    h: next_y1 - next_y0,
                    row_len: nw,
                });
            }
            cur_x0 = next_x0;
            cur_x1 = next_x1;
            cur_y0 = next_y0;
            cur_y1 = next_y1;
            pw = nw;
            ph = nh;
        }
        uploads
    }

    /// Upload a full or partial dirty rectangle of Premultiplied BGRA8 bytes directly
    /// into VRAM via `glTexImage2D` (on resize) or `glTexSubImage2D` (for dirty rects).
    /// All mip levels are authored by the CPU pyramid (never `glGenerateMipmap`) so
    /// initial allocations, full redraws, and localized dirty updates share one source.
    /// Returns `Err` if canvas exceeds GPU limits or GL reports an upload error.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn upload_dirty_bgra_premul(
        &mut self,
        w: u32,
        h: u32,
        rx: u32,
        ry: u32,
        rw: u32,
        rh: u32,
        pixels: &[u8],
        is_full: bool,
    ) -> Result<(), String> {
        if w > self.max_tex_size || h > self.max_tex_size {
            return Err(format!(
                "canvas {}x{} exceeds GL_MAX_TEXTURE_SIZE {}",
                w, h, self.max_tex_size
            ));
        }
        let required = (rw as usize).saturating_mul(rh as usize).saturating_mul(4);
        if rw == 0 || rh == 0 || pixels.len() < required {
            return Ok(());
        }
        let copy_w = rw.min(w.saturating_sub(rx));
        let copy_h = rh.min(h.saturating_sub(ry));
        if copy_w == 0 || copy_h == 0 {
            return Ok(());
        }
        let needs_alloc = self.tex_w != w || self.tex_h != h || !self.has_pixels;
        let full_match = is_full && rx == 0 && ry == 0 && rw == w && rh == h;

        // Keep a CPU mirror of every mip level so localized dirty rects can be
        // downsampled and uploaded without rebuilding the whole chain.
        let mut mip_rects = Vec::new();
        if needs_alloc || full_match {
            Self::update_cpu_mips_full(
                &mut self.cpu_mips,
                w,
                h,
                rx,
                ry,
                copy_w,
                copy_h,
                pixels,
                rw,
                full_match,
            );
        } else {
            if self.cpu_mips.is_empty() {
                return Err("missing CPU mip mirror".to_string());
            }
            mip_rects = Self::update_cpu_mips_dirty(
                &mut self.cpu_mips,
                w,
                h,
                rx,
                ry,
                copy_w,
                copy_h,
                pixels,
                rw,
            );
        }

        let gl = &self.gl;
        unsafe {
            while (gl.get_error)() != GL_NO_ERROR {}
            (gl.active_texture)(GL_TEXTURE0);
            (gl.bind_texture)(GL_TEXTURE_2D, self.tex);
            (gl.pixel_storei)(GL_UNPACK_ALIGNMENT, 4);
            (gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, 0);
            (gl.pixel_storei)(GL_UNPACK_SKIP_ROWS, 0);
            (gl.pixel_storei)(GL_UNPACK_SKIP_PIXELS, 0);

            if needs_alloc {
                let mut lw = w;
                let mut lh = h;
                for (level, buf) in self.cpu_mips.iter().enumerate() {
                    (gl.tex_image_2d)(
                        GL_TEXTURE_2D,
                        level as c_int,
                        GL_RGBA8,
                        lw as c_int,
                        lh as c_int,
                        0,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        buf.as_ptr() as *const c_void,
                    );
                    lw = (lw / 2).max(1);
                    lh = (lh / 2).max(1);
                }
                (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_BASE_LEVEL, 0);
                (gl.tex_parameteri)(
                    GL_TEXTURE_2D,
                    GL_TEXTURE_MAX_LEVEL,
                    self.cpu_mips.len().saturating_sub(1) as c_int,
                );
            } else if full_match {
                let mut lw = w;
                let mut lh = h;
                for (level, buf) in self.cpu_mips.iter().enumerate() {
                    (gl.tex_sub_image_2d)(
                        GL_TEXTURE_2D,
                        level as c_int,
                        0,
                        0,
                        lw as c_int,
                        lh as c_int,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        buf.as_ptr() as *const c_void,
                    );
                    lw = (lw / 2).max(1);
                    lh = (lh / 2).max(1);
                }
            } else {
                if copy_w != rw {
                    (gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, rw as c_int);
                }
                (gl.tex_sub_image_2d)(
                    GL_TEXTURE_2D,
                    0,
                    rx as c_int,
                    ry as c_int,
                    copy_w as c_int,
                    copy_h as c_int,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    pixels.as_ptr() as *const c_void,
                );
                if copy_w != rw {
                    (gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, 0);
                }
                for rect in &mip_rects {
                    let buf = &self.cpu_mips[rect.level];
                    let offset = ((rect.y as usize) * rect.row_len as usize + rect.x as usize) * 4;
                    (gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, rect.row_len as c_int);
                    (gl.tex_sub_image_2d)(
                        GL_TEXTURE_2D,
                        rect.level as c_int,
                        rect.x as c_int,
                        rect.y as c_int,
                        rect.w as c_int,
                        rect.h as c_int,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        buf[offset..].as_ptr() as *const c_void,
                    );
                }
                (gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, 0);
            }
            let err = (gl.get_error)();
            (gl.bind_texture)(GL_TEXTURE_2D, 0);
            if err != GL_NO_ERROR {
                return Err(format!("GL texture upload error 0x{err:X}"));
            }
        }
        if needs_alloc {
            self.tex_w = w;
            self.tex_h = h;
            self.has_pixels = true;
            self.last_filter_tier = 255;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_frame(
        &mut self,
        fb_w: i32,
        fb_h: i32,
        dpr_x: f32,
        dpr_y: f32,
        origin_x: f32,
        origin_y: f32,
        canvas_w: f32,
        canvas_h: f32,
        center_x: f32,
        center_y: f32,
        zoom: f32,
        rot_sin: f32,
        rot_cos: f32,
        backdrop: [f32; 3],
        border: [f32; 3],
        is_dark: bool,
        show_pixel_grid: bool,
        filter_tier: u8,
        cursor_pos: (f32, f32),
        cursor_radius: f32,
        cursor_kind: f32,
    ) {
        if fb_w <= 0 || fb_h <= 0 {
            return;
        }
        unsafe {
            (self.gl.viewport)(0, 0, fb_w, fb_h);
            (self.gl.disable)(GL_DEPTH_TEST);
            (self.gl.disable)(GL_SCISSOR_TEST);
            (self.gl.disable)(GL_CULL_FACE);
            (self.gl.disable)(GL_BLEND);

            (self.gl.use_program)(self.program);
            (self.gl.active_texture)(GL_TEXTURE0);
            (self.gl.bind_texture)(GL_TEXTURE_2D, self.tex);

            if self.has_pixels {
                if filter_tier != self.last_filter_tier {
                    let (min_f, mag_f) = match filter_tier {
                        0 => (GL_NEAREST, GL_NEAREST),
                        2 => (GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR),
                        _ => (GL_LINEAR, GL_LINEAR),
                    };
                    (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, min_f);
                    (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, mag_f);
                    self.last_filter_tier = filter_tier;
                }
            }

            let u = &self.uniforms;
            (self.gl.uniform2f)(u.view_size_px, fb_w as f32, fb_h as f32);
            (self.gl.uniform2f)(u.view_origin, origin_x, origin_y);
            (self.gl.uniform2f)(u.dpr, dpr_x.max(0.5), dpr_y.max(0.5));
            (self.gl.uniform1f)(u.ruler_size, super::RULER_SIZE as f32);
            (self.gl.uniform2f)(u.canvas_size, canvas_w.max(1.0), canvas_h.max(1.0));
            (self.gl.uniform2f)(u.center, center_x, center_y);
            (self.gl.uniform1f)(u.zoom, zoom.max(0.05));
            (self.gl.uniform2f)(u.rot_sin_cos, rot_sin, rot_cos);
            (self.gl.uniform3f)(u.backdrop_color, backdrop[0], backdrop[1], backdrop[2]);
            (self.gl.uniform3f)(u.border_color, border[0], border[1], border[2]);
            (self.gl.uniform1f)(u.is_dark, if is_dark { 1.0 } else { 0.0 });
            (self.gl.uniform1f)(u.show_pixel_grid, if show_pixel_grid { 1.0 } else { 0.0 });
            (self.gl.uniform1f)(u.has_pixels, if self.has_pixels { 1.0 } else { 0.0 });
            (self.gl.uniform2f)(u.cursor_pos, cursor_pos.0, cursor_pos.1);
            (self.gl.uniform1f)(u.cursor_radius, cursor_radius);
            (self.gl.uniform1f)(u.cursor_kind, cursor_kind);
            (self.gl.uniform1i)(u.tex, 0);

            (self.gl.bind_vertex_array)(self.vao);
            (self.gl.draw_arrays)(GL_TRIANGLES, 0, 3);
            (self.gl.bind_vertex_array)(0);
            (self.gl.bind_texture)(GL_TEXTURE_2D, 0);
            (self.gl.use_program)(0);
        }
    }

    pub(super) fn destroy(&mut self) {
        unsafe {
            if self.tex != 0 {
                (self.gl.delete_textures)(1, &self.tex);
                self.tex = 0;
            }
            if self.vao != 0 {
                (self.gl.delete_vertex_arrays)(1, &self.vao);
                self.vao = 0;
            }
            if self.program != 0 {
                (self.gl.delete_program)(self.program);
                self.program = 0;
            }
        }
        self.tex_w = 0;
        self.tex_h = 0;
        self.has_pixels = false;
        self.cpu_mips.clear();
    }
}

#[cfg(test)]
mod gpu_mip_tests {
    use super::*;

    fn pattern_pixel(x: u32, y: u32, seed: u32) -> [u8; 4] {
        [
            ((x * 37 + y * 17 + seed * 11) % 256) as u8,
            ((x * 13 + y * 53 + seed * 7) % 256) as u8,
            ((x * 7 + y * 29 + seed * 5) % 256) as u8,
            ((x * 3 + y * 19 + seed * 23 + 97) % 256) as u8,
        ]
    }

    fn pattern_image(w: u32, h: u32, seed: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h {
            for x in 0..w {
                out.extend_from_slice(&pattern_pixel(x, y, seed));
            }
        }
        out
    }

    fn mip_dimensions(w: u32, h: u32) -> Vec<(u32, u32)> {
        let mut dims = vec![(w, h)];
        let mut pw = w;
        let mut ph = h;
        while pw > 1 || ph > 1 {
            pw = (pw / 2).max(1);
            ph = (ph / 2).max(1);
            dims.push((pw, ph));
        }
        dims
    }

    #[test]
    fn cpu_mip_pyramid_sizes_handle_odd_and_tiny_canvases() {
        let odd = GlCanvasRenderer::build_cpu_mips(17, 13, vec![0u8; 17 * 13 * 4]);
        assert_eq!(
            mip_dimensions(17, 13),
            vec![(17, 13), (8, 6), (4, 3), (2, 1), (1, 1)]
        );
        assert_eq!(
            odd.iter().map(|m| m.len() as u32).collect::<Vec<_>>(),
            vec![
                17 * 13 * 4,
                8 * 6 * 4,
                4 * 3 * 4,
                2 * 1 * 4,
                1 * 1 * 4
            ]
        );

        let tiny = GlCanvasRenderer::build_cpu_mips(1, 1, vec![1, 2, 3, 4]);
        assert_eq!(tiny.len(), 1);
        assert_eq!(tiny[0], vec![1, 2, 3, 4]);
    }

    #[test]
    fn incremental_cpu_mip_updates_match_full_rebuild() {
        let (w, h) = (17u32, 13u32);
        let initial = pattern_image(w, h, 1);
        let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, initial.clone());
        let mut expected = initial;
        let edits = [
            (3u32, 2u32, 5u32, 4u32, 2u32),
            (10, 7, 1, 1, 3),
            (0, 11, 17, 2, 4),
            (15, 0, 2, 3, 5),
        ];

        for (x, y, rw, rh, seed) in edits {
            let copy_w = rw.min(w.saturating_sub(x));
            let copy_h = rh.min(h.saturating_sub(y));
            let mut packed = vec![0u8; (rw * rh * 4) as usize];
            for yy in 0..copy_h {
                for xx in 0..copy_w {
                    let pixel = pattern_pixel(x + xx, y + yy, seed);
                    let src = ((yy * rw + xx) * 4) as usize;
                    packed[src..src + 4].copy_from_slice(&pixel);
                    let dst = (((y + yy) * w + (x + xx)) * 4) as usize;
                    expected[dst..dst + 4].copy_from_slice(&pixel);
                }
            }
            let uploads = GlCanvasRenderer::update_cpu_mips_dirty(
                &mut mips, w, h, x, y, copy_w, copy_h, &packed, rw,
            );
            for rect in uploads {
                let dims = mip_dimensions(w, h);
                let (mw, mh) = dims[rect.level];
                assert!(rect.w > 0 && rect.h > 0);
                assert!(rect.x + rect.w <= mw);
                assert!(rect.y + rect.h <= mh);
                assert_eq!(rect.row_len, mw);
            }
        }

        let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, expected);
        assert_eq!(mips.len(), rebuilt.len());
        for (level, (actual, reference)) in mips.iter().zip(&rebuilt).enumerate() {
            assert_eq!(
                actual, reference,
                "mip level {level} differs from full rebuild"
            );
        }
    }

    #[test]
    fn incremental_cpu_mip_updates_clear_transparent_erasures() {
        let (w, h) = (16u32, 12u32);
        let initial = pattern_image(w, h, 7);
        let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, initial.clone());
        let before = mips.clone();
        let (x, y, rw, rh) = (4u32, 4u32, 5u32, 5u32);
        let erased = vec![0u8; (rw * rh * 4) as usize];

        let uploads = GlCanvasRenderer::update_cpu_mips_dirty(
            &mut mips, w, h, x, y, rw, rh, &erased, rw,
        );
        assert!(!uploads.is_empty());

        let mut expected = initial;
        for yy in y..y + rh {
            for xx in x..x + rw {
                let off = ((yy * w + xx) * 4) as usize;
                expected[off..off + 4].fill(0);
            }
        }
        let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, expected);
        assert_eq!(mips, rebuilt);
        assert_ne!(mips, before);
    }

    #[test]
    fn incremental_cpu_mip_update_honors_source_stride_and_clipping() {
        let (w, h) = (7u32, 5u32);
        let initial = pattern_image(w, h, 11);
        let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, initial.clone());
        let (rx, ry, requested_w, requested_h) = (5u32, 2u32, 4u32, 2u32);
        let copy_w = requested_w.min(w.saturating_sub(rx));
        let copy_h = requested_h.min(h.saturating_sub(ry));
        let mut packed = vec![0u8; (requested_w * requested_h * 4) as usize];
        for yy in 0..requested_h {
            for xx in 0..requested_w {
                let pixel = if xx < copy_w {
                    pattern_pixel(rx + xx, ry + yy, 13)
                } else {
                    [255, 0, 255, 255]
                };
                let off = ((yy * requested_w + xx) * 4) as usize;
                packed[off..off + 4].copy_from_slice(&pixel);
            }
        }

        let uploads = GlCanvasRenderer::update_cpu_mips_dirty(
            &mut mips, w, h, rx, ry, copy_w, copy_h, &packed, requested_w,
        );
        assert!(!uploads.is_empty());

        let mut expected = initial;
        for yy in ry..ry + copy_h {
            for xx in rx..rx + copy_w {
                let off = ((yy * w + xx) * 4) as usize;
                expected[off..off + 4].copy_from_slice(&pattern_pixel(xx, yy, 13));
            }
        }
        let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, expected);
        assert_eq!(mips, rebuilt);
    }

    #[test]
    fn odd_dimensions_preserve_trailing_edge_pixels_and_match_full_rebuild() {
        for (w, h) in [(9u32, 7u32), (5u32, 5u32)] {
            let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, vec![0u8; (w * h * 4) as usize]);
            let mut expected = vec![0u8; (w * h * 4) as usize];

            // Paint only the rightmost column and bottommost row with valid premultiplied BGRA8.
            let right_px = [180u8, 90, 40, 200];
            let mut right_col = Vec::with_capacity((h * 4) as usize);
            for y in 0..h {
                right_col.extend_from_slice(&right_px);
                let off = ((y * w + (w - 1)) * 4) as usize;
                expected[off..off + 4].copy_from_slice(&right_px);
            }
            let uploads_right = GlCanvasRenderer::update_cpu_mips_dirty(
                &mut mips,
                w,
                h,
                w - 1,
                0,
                1,
                h,
                &right_col,
                1,
            );
            assert!(!uploads_right.is_empty());

            // Level 1 rightmost column must reflect the trailing edge pixels (not dropped).
            let l1_w = (w / 2).max(1) as usize;
            let l1_h = (h / 2).max(1) as usize;
            let l1_right_top = ((0 * l1_w) + (l1_w - 1)) * 4;
            assert!(
                mips[1][l1_right_top + 3] > 0,
                "{w}x{h}: rightmost edge pixel was dropped in mip level 1"
            );

            let bottom_px = [60u8, 150, 210, 240];
            let mut bottom_row = Vec::with_capacity((w * 4) as usize);
            for x in 0..w {
                bottom_row.extend_from_slice(&bottom_px);
                let off = (((h - 1) * w + x) * 4) as usize;
                expected[off..off + 4].copy_from_slice(&bottom_px);
            }
            let uploads_bottom = GlCanvasRenderer::update_cpu_mips_dirty(
                &mut mips,
                w,
                h,
                0,
                h - 1,
                w,
                1,
                &bottom_row,
                w,
            );
            assert!(!uploads_bottom.is_empty());

            let l1_bottom_left = ((l1_h - 1) * l1_w) * 4;
            assert!(
                mips[1][l1_bottom_left + 3] > 0,
                "{w}x{h}: bottommost edge pixel was dropped in mip level 1"
            );

            // Also edit an interior even pixel (2, 2) that contributes to two 3-tap neighbors.
            let mid_px = [120u8, 120, 120, 160];
            let mid_off = ((2 * w + 2) * 4) as usize;
            expected[mid_off..mid_off + 4].copy_from_slice(&mid_px);
            let uploads_mid = GlCanvasRenderer::update_cpu_mips_dirty(
                &mut mips, w, h, 2, 2, 1, 1, &mid_px, 1,
            );
            assert!(!uploads_mid.is_empty());

            let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, expected);
            assert_eq!(
                mips, rebuilt,
                "{w}x{h}: incremental odd-size polyphase update diverged from full rebuild"
            );

            // Verify premultiplied C <= A invariant across all mip levels.
            for (level, buf) in mips.iter().enumerate() {
                for px in buf.chunks_exact(4) {
                    assert!(
                        px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3],
                        "{w}x{h} level {level}: premultiplied invariant violated: {px:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn full_match_update_reuses_cpu_mip_buffers_without_reallocation() {
        let (w, h) = (33u32, 25u32);
        let initial = pattern_image(w, h, 3);
        let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, initial);
        let original_ptrs: Vec<*const u8> = mips.iter().map(|buf| buf.as_ptr()).collect();

        let next = pattern_image(w, h, 19);
        GlCanvasRenderer::update_cpu_mips_full(
            &mut mips, w, h, 0, 0, w, h, &next, w, true,
        );

        let updated_ptrs: Vec<*const u8> = mips.iter().map(|buf| buf.as_ptr()).collect();
        assert_eq!(
            original_ptrs, updated_ptrs,
            "full_match update should reuse existing cpu_mips buffers in place"
        );

        let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, next);
        assert_eq!(mips, rebuilt);
    }
}
