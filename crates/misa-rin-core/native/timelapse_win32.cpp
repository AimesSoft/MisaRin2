// MisaRin2 Native Windows H.264 MP4 Encoder via Media Foundation (IMFSinkWriter).
// Zero third-party dependencies (~45 KB compiled).

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif

#include <windows.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <mferror.h>
#include <codecapi.h>
#include <stdint.h>
#include <string.h>
#include <string>
#include <vector>

struct MisaRinWin32Mp4Writer {
    IMFSinkWriter *sink_writer = nullptr;
    DWORD stream_index = 0;
    uint32_t width = 0;
    uint32_t height = 0;
    uint32_t fps = 30;
    int64_t frame_index = 0;
    bool mf_started = false;
    bool com_inited = false;
};

static void win_copy_err(char *err_buf, size_t err_cap, const char *msg) {
    if (!err_buf || err_cap == 0) return;
    if (!msg) msg = "Media Foundation encoder error";
    strncpy(err_buf, msg, err_cap - 1);
    err_buf[err_cap - 1] = '\0';
}

static std::wstring utf8_to_wide(const char *utf8) {
    if (!utf8 || !*utf8) return L"";
    int n = MultiByteToWideChar(CP_UTF8, 0, utf8, -1, nullptr, 0);
    if (n <= 1) return L"";
    std::wstring out((size_t)(n - 1), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, utf8, -1, &out[0], n);
    return out;
}

extern "C" void *misarin_win32_mp4_create(
    const char *output_path_utf8,
    uint32_t width,
    uint32_t height,
    uint32_t fps,
    uint32_t bitrate,
    char *err_buf,
    size_t err_cap
) {
    if (!output_path_utf8 || width < 2 || height < 2 || fps == 0) {
        win_copy_err(err_buf, err_cap, "Invalid MP4 encoder parameters");
        return nullptr;
    }
    auto *ctx = new MisaRinWin32Mp4Writer();
    ctx->width = width;
    ctx->height = height;
    ctx->fps = fps;

    HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    if (SUCCEEDED(hr)) {
        ctx->com_inited = true;
    } else if (hr != RPC_E_CHANGED_MODE) {
        win_copy_err(err_buf, err_cap, "CoInitializeEx failed");
        delete ctx;
        return nullptr;
    }

    hr = MFStartup(MF_VERSION, MFSTARTUP_LITE);
    if (FAILED(hr)) {
        win_copy_err(err_buf, err_cap, "MFStartup failed");
        if (ctx->com_inited) CoUninitialize();
        delete ctx;
        return nullptr;
    }
    ctx->mf_started = true;

    std::wstring wpath = utf8_to_wide(output_path_utf8);
    IMFAttributes *attrs = nullptr;
    hr = MFCreateAttributes(&attrs, 2);
    if (SUCCEEDED(hr) && attrs) {
        attrs->SetUINT32(MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, TRUE);
        attrs->SetGUID(MF_TRANSCODE_CONTAINERTYPE, MFTranscodeContainerType_MPEG4);
    }

    hr = MFCreateSinkWriterFromURL(wpath.c_str(), nullptr, attrs, &ctx->sink_writer);
    if (attrs) attrs->Release();
    if (FAILED(hr) || !ctx->sink_writer) {
        win_copy_err(err_buf, err_cap, "MFCreateSinkWriterFromURL failed");
        MFShutdown();
        if (ctx->com_inited) CoUninitialize();
        delete ctx;
        return nullptr;
    }

    // Output H.264 stream type
    IMFMediaType *out_type = nullptr;
    hr = MFCreateMediaType(&out_type);
    if (SUCCEEDED(hr)) hr = out_type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
    if (SUCCEEDED(hr)) hr = out_type->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_H264);
    if (SUCCEEDED(hr)) {
        uint32_t br = bitrate > 0 ? bitrate : (width * height * 4);
        hr = out_type->SetUINT32(MF_MT_AVG_BITRATE, br);
    }
    if (SUCCEEDED(hr)) hr = out_type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive);
    if (SUCCEEDED(hr)) hr = MFSetAttributeSize(out_type, MF_MT_FRAME_SIZE, width, height);
    if (SUCCEEDED(hr)) hr = MFSetAttributeRatio(out_type, MF_MT_FRAME_RATE, fps, 1);
    if (SUCCEEDED(hr)) hr = MFSetAttributeRatio(out_type, MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
    if (SUCCEEDED(hr)) hr = ctx->sink_writer->AddStream(out_type, &ctx->stream_index);
    if (out_type) out_type->Release();
    if (FAILED(hr)) {
        win_copy_err(err_buf, err_cap, "Failed to configure H.264 output stream");
        ctx->sink_writer->Release();
        MFShutdown();
        if (ctx->com_inited) CoUninitialize();
        delete ctx;
        return nullptr;
    }

    // Input RGB32 (BGRA bottom-up / top-down handled via positive stride)
    IMFMediaType *in_type = nullptr;
    hr = MFCreateMediaType(&in_type);
    if (SUCCEEDED(hr)) hr = in_type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
    if (SUCCEEDED(hr)) hr = in_type->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_RGB32);
    if (SUCCEEDED(hr)) hr = in_type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive);
    if (SUCCEEDED(hr)) hr = MFSetAttributeSize(in_type, MF_MT_FRAME_SIZE, width, height);
    if (SUCCEEDED(hr)) hr = MFSetAttributeRatio(in_type, MF_MT_FRAME_RATE, fps, 1);
    if (SUCCEEDED(hr)) hr = MFSetAttributeRatio(in_type, MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
    if (SUCCEEDED(hr)) hr = in_type->SetUINT32(MF_MT_DEFAULT_STRIDE, (UINT32)(width * 4));
    if (SUCCEEDED(hr)) hr = ctx->sink_writer->SetInputMediaType(ctx->stream_index, in_type, nullptr);
    if (in_type) in_type->Release();
    if (FAILED(hr)) {
        win_copy_err(err_buf, err_cap, "Failed to configure RGB32 input media type");
        ctx->sink_writer->Release();
        MFShutdown();
        if (ctx->com_inited) CoUninitialize();
        delete ctx;
        return nullptr;
    }

    hr = ctx->sink_writer->BeginWriting();
    if (FAILED(hr)) {
        win_copy_err(err_buf, err_cap, "IMFSinkWriter::BeginWriting failed");
        ctx->sink_writer->Release();
        MFShutdown();
        if (ctx->com_inited) CoUninitialize();
        delete ctx;
        return nullptr;
    }
    return ctx;
}

extern "C" int32_t misarin_win32_mp4_push_rgba(
    void *handle,
    const uint8_t *rgba_ptr,
    size_t rgba_len,
    char *err_buf,
    size_t err_cap
) {
    if (!handle || !rgba_ptr) {
        win_copy_err(err_buf, err_cap, "Null handle or pixel buffer");
        return -1;
    }
    auto *ctx = static_cast<MisaRinWin32Mp4Writer *>(handle);
    const size_t stride = (size_t)ctx->width * 4;
    const size_t total = stride * (size_t)ctx->height;
    if (rgba_len < total) {
        win_copy_err(err_buf, err_cap, "RGBA buffer too small");
        return -2;
    }

    IMFMediaBuffer *buf = nullptr;
    HRESULT hr = MFCreateMemoryBuffer((DWORD)total, &buf);
    if (FAILED(hr) || !buf) {
        win_copy_err(err_buf, err_cap, "MFCreateMemoryBuffer failed");
        return -3;
    }

    BYTE *dst = nullptr;
    hr = buf->Lock(&dst, nullptr, nullptr);
    if (FAILED(hr) || !dst) {
        buf->Release();
        win_copy_err(err_buf, err_cap, "IMFMediaBuffer::Lock failed");
        return -4;
    }

    // MFVideoFormat_RGB32 expects bottom-up BGRA on some transforms; copy top-down BGRA
    // (matched with positive MF_MT_DEFAULT_STRIDE).
    for (uint32_t y = 0; y < ctx->height; ++y) {
        const uint8_t *s = rgba_ptr + (size_t)y * stride;
        uint8_t *d = dst + (size_t)y * stride;
        for (uint32_t x = 0; x < ctx->width; ++x) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = 255;
            s += 4;
            d += 4;
        }
    }
    buf->Unlock();
    buf->SetCurrentLength((DWORD)total);

    IMFSample *sample = nullptr;
    hr = MFCreateSample(&sample);
    if (SUCCEEDED(hr) && sample) {
        hr = sample->AddBuffer(buf);
        const LONGLONG dur = 10000000LL / (LONGLONG)ctx->fps;
        const LONGLONG pts = ctx->frame_index * dur;
        if (SUCCEEDED(hr)) hr = sample->SetSampleTime(pts);
        if (SUCCEEDED(hr)) hr = sample->SetSampleDuration(dur);
        if (SUCCEEDED(hr)) hr = ctx->sink_writer->WriteSample(ctx->stream_index, sample);
        sample->Release();
    }
    buf->Release();
    if (FAILED(hr)) {
        win_copy_err(err_buf, err_cap, "IMFSinkWriter::WriteSample failed");
        return -5;
    }
    ctx->frame_index += 1;
    return 0;
}

extern "C" int32_t misarin_win32_mp4_finish(void *handle, char *err_buf, size_t err_cap) {
    if (!handle) return 0;
    auto *ctx = static_cast<MisaRinWin32Mp4Writer *>(handle);
    HRESULT hr = ctx->sink_writer ? ctx->sink_writer->Finalize() : S_OK;
    if (ctx->sink_writer) ctx->sink_writer->Release();
    if (ctx->mf_started) MFShutdown();
    if (ctx->com_inited) CoUninitialize();
    delete ctx;
    if (FAILED(hr)) {
        win_copy_err(err_buf, err_cap, "IMFSinkWriter::Finalize failed");
        return -1;
    }
    return 0;
}

extern "C" void misarin_win32_mp4_abort(void *handle) {
    if (!handle) return;
    auto *ctx = static_cast<MisaRinWin32Mp4Writer *>(handle);
    if (ctx->sink_writer) ctx->sink_writer->Release();
    if (ctx->mf_started) MFShutdown();
    if (ctx->com_inited) CoUninitialize();
    delete ctx;
}
