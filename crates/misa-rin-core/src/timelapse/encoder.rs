//! 全六端原生 H.264 MP4 视频流式导出器（零重型第三方编解码器体积膨胀）：
//! - macOS / iOS：`AVAssetWriter` + `VideoToolbox` 硬件 H.264（`native/timelapse_apple.m`）
//! - Windows：`Media Foundation` `IMFSinkWriter` 硬件/系统 H.264（`native/timelapse_win32.cpp`）
//! - Android：通过全局注册回调桥接 Kotlin `MediaCodec` + `MediaMuxer`
//! - Linux：动态探测系统自带 `ffmpeg`（`h264_vaapi` / `libx264` / `libopenh264`）或 `gst-launch-1.0`
//! - Web (WASM)：浏览器原生 `WebCodecs` `VideoEncoder` + 轻量纯 JS MP4 Box Muxer

use std::path::Path;

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod apple_ffi {
    use std::ffi::{CString, c_char, c_void};

    unsafe extern "C" {
        fn misarin_apple_mp4_create(
            output_path_utf8: *const c_char,
            width: u32,
            height: u32,
            fps: u32,
            bitrate: u32,
            err_buf: *mut c_char,
            err_cap: usize,
        ) -> *mut c_void;
        fn misarin_apple_mp4_push_rgba(
            handle: *mut c_void,
            rgba_ptr: *const u8,
            rgba_len: usize,
            err_buf: *mut c_char,
            err_cap: usize,
        ) -> i32;
        fn misarin_apple_mp4_finish(
            handle: *mut c_void,
            err_buf: *mut c_char,
            err_cap: usize,
        ) -> i32;
        fn misarin_apple_mp4_abort(handle: *mut c_void);
    }

    pub struct AppleMp4Writer {
        handle: *mut c_void,
    }

    fn read_err(buf: &[c_char]) -> String {
        let bytes: Vec<u8> = buf
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    impl AppleMp4Writer {
        pub fn create(
            path: &str,
            width: u32,
            height: u32,
            fps: u32,
            bitrate: u32,
        ) -> Result<Self, String> {
            let c_path = CString::new(path).map_err(|_| "输出路径包含非法空字符".to_string())?;
            let mut err_buf = [0 as c_char; 512];
            let handle = unsafe {
                misarin_apple_mp4_create(
                    c_path.as_ptr(),
                    width,
                    height,
                    fps,
                    bitrate,
                    err_buf.as_mut_ptr(),
                    err_buf.len(),
                )
            };
            if handle.is_null() {
                return Err(format!(
                    "Apple VideoToolbox 初始化失败: {}",
                    read_err(&err_buf)
                ));
            }
            Ok(Self { handle })
        }

        pub fn push_rgba(&mut self, rgba: &[u8]) -> Result<(), String> {
            let mut err_buf = [0 as c_char; 512];
            let rc = unsafe {
                misarin_apple_mp4_push_rgba(
                    self.handle,
                    rgba.as_ptr(),
                    rgba.len(),
                    err_buf.as_mut_ptr(),
                    err_buf.len(),
                )
            };
            if rc != 0 {
                return Err(format!(
                    "Apple VideoToolbox 写入帧失败: {}",
                    read_err(&err_buf)
                ));
            }
            Ok(())
        }

        #[allow(unused_mut)]
        pub fn finish(mut self) -> Result<(), String> {
            let mut err_buf = [0 as c_char; 512];
            let h = std::mem::replace(&mut self.handle, std::ptr::null_mut());
            if h.is_null() {
                return Ok(());
            }
            let rc = unsafe { misarin_apple_mp4_finish(h, err_buf.as_mut_ptr(), err_buf.len()) };
            if rc != 0 {
                return Err(format!(
                    "Apple VideoToolbox 封包失败: {}",
                    read_err(&err_buf)
                ));
            }
            Ok(())
        }
    }

    impl Drop for AppleMp4Writer {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe { misarin_apple_mp4_abort(self.handle) };
                self.handle = std::ptr::null_mut();
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod win32_ffi {
    use std::ffi::{CString, c_char, c_void};

    unsafe extern "C" {
        fn misarin_win32_mp4_create(
            output_path_utf8: *const c_char,
            width: u32,
            height: u32,
            fps: u32,
            bitrate: u32,
            err_buf: *mut c_char,
            err_cap: usize,
        ) -> *mut c_void;
        fn misarin_win32_mp4_push_rgba(
            handle: *mut c_void,
            rgba_ptr: *const u8,
            rgba_len: usize,
            err_buf: *mut c_char,
            err_cap: usize,
        ) -> i32;
        fn misarin_win32_mp4_finish(
            handle: *mut c_void,
            err_buf: *mut c_char,
            err_cap: usize,
        ) -> i32;
        fn misarin_win32_mp4_abort(handle: *mut c_void);
    }

    pub struct Win32Mp4Writer {
        handle: *mut c_void,
    }

    fn read_err(buf: &[c_char]) -> String {
        let bytes: Vec<u8> = buf
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    impl Win32Mp4Writer {
        pub fn create(
            path: &str,
            width: u32,
            height: u32,
            fps: u32,
            bitrate: u32,
        ) -> Result<Self, String> {
            let c_path = CString::new(path).map_err(|_| "输出路径包含非法空字符".to_string())?;
            let mut err_buf = [0 as c_char; 512];
            let handle = unsafe {
                misarin_win32_mp4_create(
                    c_path.as_ptr(),
                    width,
                    height,
                    fps,
                    bitrate,
                    err_buf.as_mut_ptr(),
                    err_buf.len(),
                )
            };
            if handle.is_null() {
                return Err(format!(
                    "Windows Media Foundation 初始化失败: {}",
                    read_err(&err_buf)
                ));
            }
            Ok(Self { handle })
        }

        pub fn push_rgba(&mut self, rgba: &[u8]) -> Result<(), String> {
            let mut err_buf = [0 as c_char; 512];
            let rc = unsafe {
                misarin_win32_mp4_push_rgba(
                    self.handle,
                    rgba.as_ptr(),
                    rgba.len(),
                    err_buf.as_mut_ptr(),
                    err_buf.len(),
                )
            };
            if rc != 0 {
                return Err(format!(
                    "Windows Media Foundation 写入帧失败: {}",
                    read_err(&err_buf)
                ));
            }
            Ok(())
        }

        #[allow(unused_mut)]
        pub fn finish(mut self) -> Result<(), String> {
            let mut err_buf = [0 as c_char; 512];
            let h = std::mem::replace(&mut self.handle, std::ptr::null_mut());
            if h.is_null() {
                return Ok(());
            }
            let rc = unsafe { misarin_win32_mp4_finish(h, err_buf.as_mut_ptr(), err_buf.len()) };
            if rc != 0 {
                return Err(format!(
                    "Windows Media Foundation 封包失败: {}",
                    read_err(&err_buf)
                ));
            }
            Ok(())
        }
    }

    impl Drop for Win32Mp4Writer {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe { misarin_win32_mp4_abort(self.handle) };
                self.handle = std::ptr::null_mut();
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_pipe {
    use std::io::Write;
    use std::process::{Child, ChildStdin, Command, Stdio};

    pub struct LinuxPipeMp4Writer {
        child: Option<Child>,
        stdin: Option<ChildStdin>,
    }

    impl LinuxPipeMp4Writer {
        pub fn create(
            path: &str,
            width: u32,
            height: u32,
            fps: u32,
            _bitrate: u32,
        ) -> Result<Self, String> {
            let size_arg = format!("{width}x{height}");
            let fps_arg = fps.to_string();

            // 1. 优先尝试系统自带 ffmpeg
            if let Ok(mut child) = Command::new("ffmpeg")
                .args([
                    "-y",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-s",
                    &size_arg,
                    "-r",
                    &fps_arg,
                    "-i",
                    "-",
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-preset",
                    "veryfast",
                    "-movflags",
                    "+faststart",
                    path,
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                let stdin = child.stdin.take();
                return Ok(Self {
                    child: Some(child),
                    stdin,
                });
            }

            // 2. 尝试 GStreamer (gst-launch-1.0)
            let caps =
                format!("video/x-raw,format=RGBA,width={width},height={height},framerate={fps}/1");
            if let Ok(mut child) = Command::new("gst-launch-1.0")
                .args([
                    "-q",
                    "fdsrc",
                    "!",
                    "rawvideoparse",
                    "format=rgba",
                    &format!("width={width}"),
                    &format!("height={height}"),
                    &format!("framerate={fps}/1"),
                    "!",
                    "videoconvert",
                    "!",
                    &caps,
                    "!",
                    "videoconvert",
                    "!",
                    "x264enc",
                    "!",
                    "mp4mux",
                    "!",
                    "filesink",
                    &format!("location={path}"),
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                let stdin = child.stdin.take();
                return Ok(Self {
                    child: Some(child),
                    stdin,
                });
            }

            Err(
                "Linux 导出 MP4 需要系统安装 ffmpeg 或 GStreamer（如 sudo apt install ffmpeg）"
                    .to_string(),
            )
        }

        pub fn push_rgba(&mut self, rgba: &[u8]) -> Result<(), String> {
            let Some(stdin) = self.stdin.as_mut() else {
                return Err("Linux 视频编码管道已关闭".to_string());
            };
            stdin
                .write_all(rgba)
                .map_err(|e| format!("写入 Linux 编码器管道失败: {e}"))
        }

        #[allow(unused_mut)]
        pub fn finish(mut self) -> Result<(), String> {
            drop(self.stdin.take());
            if let Some(mut child) = self.child.take() {
                let status = child
                    .wait()
                    .map_err(|e| format!("等待 Linux 编码器结束失败: {e}"))?;
                if !status.success() {
                    return Err(format!("Linux 视频编码器退出失败: {status}"));
                }
            }
            Ok(())
        }
    }

    impl Drop for LinuxPipeMp4Writer {
        fn drop(&mut self) {
            drop(self.stdin.take());
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

#[cfg(target_os = "android")]
mod android_bridge {
    use std::sync::{Mutex, OnceLock};

    /// Android Kotlin 宿主通过 JNI 注册的编码回调槽，对接 `MediaCodec` + `MediaMuxer`。
    pub type AndroidBeginFn =
        Box<dyn Fn(&str, u32, u32, u32, u32) -> Result<i64, String> + Send + Sync>;
    pub type AndroidPushFn = Box<dyn Fn(i64, &[u8]) -> Result<(), String> + Send + Sync>;
    pub type AndroidFinishFn = Box<dyn Fn(i64) -> Result<(), String> + Send + Sync>;
    pub type AndroidAbortFn = Box<dyn Fn(i64) + Send + Sync>;

    pub struct AndroidEncoderCallbacks {
        pub begin: AndroidBeginFn,
        pub push: AndroidPushFn,
        pub finish: AndroidFinishFn,
        pub abort: AndroidAbortFn,
    }

    static CALLBACKS: OnceLock<Mutex<Option<AndroidEncoderCallbacks>>> = OnceLock::new();

    pub fn register_android_callbacks(cb: AndroidEncoderCallbacks) {
        let cell = CALLBACKS.get_or_init(|| Mutex::new(None));
        *cell.lock().unwrap_or_else(|e| e.into_inner()) = Some(cb);
    }

    pub struct AndroidMp4Writer {
        handle: i64,
    }

    impl AndroidMp4Writer {
        pub fn create(
            path: &str,
            width: u32,
            height: u32,
            fps: u32,
            bitrate: u32,
        ) -> Result<Self, String> {
            let cell = CALLBACKS.get_or_init(|| Mutex::new(None));
            let guard = cell.lock().unwrap_or_else(|e| e.into_inner());
            let Some(cb) = guard.as_ref() else {
                return Err("Android MediaCodec 编码桥接尚未初始化".to_string());
            };
            let handle = (cb.begin)(path, width, height, fps, bitrate)?;
            Ok(Self { handle })
        }

        pub fn push_rgba(&mut self, rgba: &[u8]) -> Result<(), String> {
            let cell = CALLBACKS.get_or_init(|| Mutex::new(None));
            let guard = cell.lock().unwrap_or_else(|e| e.into_inner());
            let Some(cb) = guard.as_ref() else {
                return Err("Android MediaCodec 编码桥接不可用".to_string());
            };
            (cb.push)(self.handle, rgba)
        }

        #[allow(unused_mut)]
        pub fn finish(mut self) -> Result<(), String> {
            let h = std::mem::replace(&mut self.handle, 0);
            if h == 0 {
                return Ok(());
            }
            let cell = CALLBACKS.get_or_init(|| Mutex::new(None));
            let guard = cell.lock().unwrap_or_else(|e| e.into_inner());
            let Some(cb) = guard.as_ref() else {
                return Ok(());
            };
            (cb.finish)(h)
        }
    }

    impl Drop for AndroidMp4Writer {
        fn drop(&mut self) {
            if self.handle != 0 {
                let h = std::mem::replace(&mut self.handle, 0);
                if let Some(cell) = CALLBACKS.get() {
                    if let Some(cb) = cell.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                        (cb.abort)(h);
                    }
                }
            }
        }
    }
}

/// 跨六端统一流式 MP4 视频导出器。
pub struct PlatformMp4Writer {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    inner: apple_ffi::AppleMp4Writer,
    #[cfg(target_os = "windows")]
    inner: win32_ffi::Win32Mp4Writer,
    #[cfg(target_os = "linux")]
    inner: linux_pipe::LinuxPipeMp4Writer,
    #[cfg(target_os = "android")]
    inner: android_bridge::AndroidMp4Writer,
    #[cfg(target_family = "wasm")]
    active: bool,
}

impl PlatformMp4Writer {
    pub fn create(output_path: &Path, width: u32, height: u32, fps: u32) -> Result<Self, String> {
        let bitrate = ((width as u64) * (height as u64) * 5).clamp(2_000_000, 18_000_000) as u32;
        #[allow(unused_variables)]
        let path_str = output_path.to_string_lossy().into_owned();
        #[cfg(not(target_family = "wasm"))]
        if let Some(parent) = output_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            Ok(Self {
                inner: apple_ffi::AppleMp4Writer::create(&path_str, width, height, fps, bitrate)?,
            })
        }
        #[cfg(target_os = "windows")]
        {
            Ok(Self {
                inner: win32_ffi::Win32Mp4Writer::create(&path_str, width, height, fps, bitrate)?,
            })
        }
        #[cfg(target_os = "linux")]
        {
            Ok(Self {
                inner: linux_pipe::LinuxPipeMp4Writer::create(
                    &path_str, width, height, fps, bitrate,
                )?,
            })
        }
        #[cfg(target_os = "android")]
        {
            Ok(Self {
                inner: android_bridge::AndroidMp4Writer::create(
                    &path_str, width, height, fps, bitrate,
                )?,
            })
        }
        #[cfg(target_family = "wasm")]
        {
            let filename = output_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("timelapse.mp4");
            super::web_host::web_begin_mp4_export(filename, width, height, fps, bitrate)?;
            Ok(Self { active: true })
        }
    }

    pub fn push_rgba_frame(&mut self, rgba: &[u8]) -> Result<(), String> {
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        ))]
        {
            self.inner.push_rgba(rgba)
        }
        #[cfg(target_family = "wasm")]
        {
            if !self.active {
                return Err("Web MP4 编码会话未启动".to_string());
            }
            super::web_host::web_push_rgba_frame(rgba)
        }
    }

    #[allow(unused_mut)]
    pub fn finish(mut self) -> Result<(), String> {
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        ))]
        {
            self.inner.finish()
        }
        #[cfg(target_family = "wasm")]
        {
            self.active = false;
            super::web_host::web_finish_mp4_export();
            Ok(())
        }
    }
}

#[cfg(target_family = "wasm")]
impl Drop for PlatformMp4Writer {
    fn drop(&mut self) {
        if self.active {
            self.active = false;
            super::web_host::web_abort_mp4_export();
        }
    }
}
