// Co-located WinUI 3 (`BERN_WINUI == 1`) / XAML Islands (`BERN_WINUI == 0`) native
// Zero-Bilinear Pixel Thumbnail View (`id: pixel_image`).
//
// Features:
// - Reads decoded RGBA8 pixels once per unique `props.src` via `misarin_pixel_image_meta` /
//   `misarin_pixel_image_copy_rgba` and caches the source buffer locally.
// - Allocates a `WriteableBitmap` whose pixel dimensions match the exact physical pixel size
//   (`lround(viewW * RasterizationScale)` x `lround(viewH * RasterizationScale)`) and renders
//   with `Stretch::Fill` + `UseLayoutRounding(true)` so XAML's compositor passes pixels 1:1
//   with 0% bilinear interpolation.
// - Performs exact premultiplied-alpha Box/Area averaging when downscaling (`srcW > dstW ||
//   srcH > dstH`) so fine lines never fragment, and strict CPU nearest-neighbor rasterization
//   when upscaling or 1:1 (`dstW >= srcW && dstH >= srcH`), with integer-aligned physical
//   checkerboard tiles and a crisp 1-physical-pixel border (`RGB(62, 62, 72)`).
//
// Compiled inside `namespace bern::winui::native_pixel_image` (and `bern::islands::native_pixel_image`);
// do NOT add `#include <...>` directives here.

extern "C" {
uint8_t misarin_pixel_image_meta(
    uint8_t const* url_ptr,
    size_t url_len,
    uint32_t* out_w,
    uint32_t* out_h
);
uint8_t misarin_pixel_image_copy_rgba(
    uint8_t const* url_ptr,
    size_t url_len,
    uint8_t* dst_ptr,
    size_t dst_cap,
    uint32_t* out_w,
    uint32_t* out_h
);
}

struct PixelImageState : std::enable_shared_from_this<PixelImageState> {
    static constexpr int32_t kMaxPhysicalDim = 1024;
    static constexpr int32_t kFallbackMaxDim = 256;
    static constexpr double kFallbackCheckerW = 34.0;
    static constexpr double kFallbackCheckerH = 26.0;
    static constexpr uint32_t kMaxSourceDim = 16384u;

    controls::Grid root;
    controls::Image viewImage;
    media::RectangleGeometry rootClip;
    bool clipAttached = false;
    winrt::weak_ref<xaml::XamlRoot> xamlRootWeak{nullptr};
    winrt::event_token xamlRootChangedToken{};
    double lastRasterScale = 0.0;

    media::Imaging::WriteableBitmap bitmap{nullptr};
    int32_t bmpW = 0;
    int32_t bmpH = 0;

    struct BoxSpan {
        uint32_t start;
        uint32_t end;
        uint64_t wFirst;
        uint64_t wLast;
    };

    static void BuildBoxSpans(uint32_t srcLen, int32_t dstLen, std::vector<BoxSpan>& out) {
        out.clear();
        out.reserve(static_cast<size_t>(dstLen));
        uint64_t sw = static_cast<uint64_t>(srcLen);
        uint64_t dw = static_cast<uint64_t>(dstLen);
        for (int32_t d = 0; d < dstLen; ++d) {
            uint64_t p0 = static_cast<uint64_t>(d) * sw;
            uint64_t p1 = static_cast<uint64_t>(d + 1) * sw;
            uint32_t start = static_cast<uint32_t>(p0 / dw);
            uint32_t end = static_cast<uint32_t>((p1 - 1u) / dw);
            if (start == end) {
                out.push_back(BoxSpan{start, end, p1 - p0, 0u});
            } else {
                uint64_t wFirst = (static_cast<uint64_t>(start) + 1u) * dw - p0;
                uint64_t wLast = p1 - static_cast<uint64_t>(end) * dw;
                out.push_back(BoxSpan{start, end, wFirst, wLast});
            }
        }
    }

    std::string lastSrc;
    uint32_t srcW = 0;
    uint32_t srcH = 0;
    std::vector<uint8_t> srcRgba;
    std::vector<uint32_t> sxTable;
    std::vector<BoxSpan> xSpans;
    std::vector<BoxSpan> ySpans;
    std::vector<uint64_t> accR;
    std::vector<uint64_t> accG;
    std::vector<uint64_t> accB;
    std::vector<uint64_t> accA;
    uint64_t srcGeneration = 0;

    bool checker = true;
    int64_t checkerCell = 4;

    double viewW = 0.0;
    double viewH = 0.0;

    uint64_t renderedGeneration = 0;
    double renderedScale = 0.0;
    bool renderedChecker = false;
    int64_t renderedCheckerCell = -1;

    void ClearBitmap() {
        if (bitmap) {
            bitmap = nullptr;
            bmpW = 0;
            bmpH = 0;
            viewImage.Source(nullptr);
        }
    }

    void UpdateClip(double w, double h) {
        if (w > 0.0 && h > 0.0) {
            rootClip.Rect(winrt::Windows::Foundation::Rect{
                0.0f,
                0.0f,
                static_cast<float>(w),
                static_cast<float>(h)
            });
            if (!clipAttached) {
                root.Clip(rootClip);
                clipAttached = true;
            }
        }
    }

    void AttachXamlRootHook() {
        DetachXamlRootHook();
        auto xr = root.XamlRoot();
        if (!xr) return;
        xamlRootWeak = winrt::make_weak(xr);
        double s = xr.RasterizationScale();
        lastRasterScale = (std::isfinite(s) && s > 0.0) ? s : 1.0;
        std::weak_ptr<PixelImageState> weak = shared_from_this();
        xamlRootChangedToken = xr.Changed([weak](auto const&, auto const&) {
            auto st = weak.lock();
            if (!st) return;
            auto curXr = st->root.XamlRoot();
            if (!curXr) return;
            double curScale = curXr.RasterizationScale();
            if (!std::isfinite(curScale) || curScale <= 0.0) {
                curScale = 1.0;
            }
            if (std::fabs(curScale - st->lastRasterScale) > 1e-4) {
                st->lastRasterScale = curScale;
                st->Render(false);
            }
        });
    }

    void DetachXamlRootHook() {
        if (xamlRootChangedToken.value != 0) {
            if (auto xr = xamlRootWeak.get()) {
                xr.Changed(xamlRootChangedToken);
            }
            xamlRootChangedToken = {};
        }
        xamlRootWeak = nullptr;
    }

    bool LoadSourceIfNeeded(std::string const& nextSrc) {
        if (nextSrc == lastSrc) {
            return false;
        }
        lastSrc = nextSrc;
        srcW = 0;
        srcH = 0;
        srcRgba.clear();
        ++srcGeneration;

        if (lastSrc.empty()) {
            return true;
        }

        auto const* urlPtr = reinterpret_cast<uint8_t const*>(lastSrc.data());
        size_t urlLen = lastSrc.size();
        uint32_t w = 0;
        uint32_t h = 0;
        if (misarin_pixel_image_meta(urlPtr, urlLen, &w, &h) == 0 || w == 0 || h == 0) {
            return true;
        }
        if (w > kMaxSourceDim || h > kMaxSourceDim) {
            return true;
        }

        size_t need = static_cast<size_t>(w) * static_cast<size_t>(h) * 4u;
        srcRgba.resize(need);
        uint32_t outW = 0;
        uint32_t outH = 0;
        uint8_t ok = misarin_pixel_image_copy_rgba(
            urlPtr,
            urlLen,
            srcRgba.data(),
            srcRgba.size(),
            &outW,
            &outH
        );
        if (ok != 0 && outW > 0 && outH > 0) {
            size_t actualBytes = static_cast<size_t>(outW) * static_cast<size_t>(outH) * 4u;
            if (srcRgba.size() >= actualBytes) {
                srcW = outW;
                srcH = outH;
                return true;
            }
        }

        srcRgba.clear();
        return true;
    }

    bool ComputePhysicalSize(bool hasSource, int32_t& outW, int32_t& outH, double& outScale) const {
        double scale = 1.0;
        if (auto xr = root.XamlRoot()) {
            double s = xr.RasterizationScale();
            if (std::isfinite(s) && s > 0.0) {
                scale = s;
            }
        } else if (std::isfinite(lastRasterScale) && lastRasterScale > 0.0) {
            scale = lastRasterScale;
        }

        double w = viewW;
        double h = viewH;
        if (w <= 0.0 || h <= 0.0) {
            w = root.ActualWidth();
            h = root.ActualHeight();
        }
        if (!std::isfinite(w) || !std::isfinite(h) || w <= 0.0 || h <= 0.0) {
            if (hasSource) {
                double sw = static_cast<double>(srcW);
                double sh = static_cast<double>(srcH);
                double maxSide = (std::max)(sw, sh);
                if (maxSide > static_cast<double>(kFallbackMaxDim)) {
                    double k = static_cast<double>(kFallbackMaxDim) / maxSide;
                    sw *= k;
                    sh *= k;
                }
                w = (std::max)(1.0, sw);
                h = (std::max)(1.0, sh);
            } else if (checker) {
                w = kFallbackCheckerW;
                h = kFallbackCheckerH;
            } else {
                return false;
            }
        }

        outW = (std::clamp)(
            static_cast<int32_t>(std::lround(w * scale)),
            1,
            kMaxPhysicalDim
        );
        outH = (std::clamp)(
            static_cast<int32_t>(std::lround(h * scale)),
            1,
            kMaxPhysicalDim
        );
        outScale = scale;
        return true;
    }

    void Render(bool force) {
        size_t expectedSrcBytes = static_cast<size_t>(srcW) * static_cast<size_t>(srcH) * 4u;
        bool hasSource = (srcW > 0 && srcH > 0 && srcRgba.size() >= expectedSrcBytes);
        if (!hasSource && !checker) {
            ClearBitmap();
            return;
        }

        int32_t physW = 0;
        int32_t physH = 0;
        double scale = 1.0;
        if (!ComputePhysicalSize(hasSource, physW, physH, scale)) {
            return;
        }

        bool sizeChanged = (!bitmap || bmpW != physW || bmpH != physH);
        if (!force
            && !sizeChanged
            && renderedGeneration == srcGeneration
            && std::fabs(renderedScale - scale) <= 1e-4
            && renderedChecker == checker
            && renderedCheckerCell == checkerCell) {
            return;
        }

        if (sizeChanged) {
            bitmap = media::Imaging::WriteableBitmap(physW, physH);
            bmpW = physW;
            bmpH = physH;
            viewImage.Source(bitmap);
        }

        auto pixelBuf = bitmap.PixelBuffer();
        uint8_t* dst = pixelBuf.data();
        size_t dstBytes = static_cast<size_t>(physW) * static_cast<size_t>(physH) * 4u;
        if (!dst || pixelBuf.Length() < dstBytes) {
            return;
        }

        // Clear surround to fully transparent (0, 0, 0, 0).
        std::memset(dst, 0, dstBytes);

        int64_t baseCell = checkerCell > 2 ? checkerCell : int64_t{2};
        int32_t cell = (std::max)(
            2,
            static_cast<int32_t>(std::lround(static_cast<double>(baseCell) * scale))
        );

        uint32_t* dstPixels = reinterpret_cast<uint32_t*>(dst);

        // Premultiplied BGRA8 little-endian constants:
        // Border: RGB(62, 62, 72), A=255 -> 0xFF3E3E48
        // Light checker: RGB(252, 252, 252), A=255 -> 0xFFFCFCFC
        // Dark checker: RGB(200, 200, 206), A=255 -> 0xFFC8C8CE
        constexpr uint32_t kBorderBgra = 0xFF3E3E48u;
        constexpr uint32_t kLightCheckerBgra = 0xFFFCFCFCu;
        constexpr uint32_t kDarkCheckerBgra = 0xFFC8C8CEu;

        if (!hasSource) {
            bool drawBorder = physW >= 4 && physH >= 4;
            for (int32_t ly = 0; ly < physH; ++ly) {
                uint32_t* dstRow = dstPixels + static_cast<size_t>(ly) * static_cast<size_t>(physW);
                bool rowIsBorder = drawBorder && (ly == 0 || ly == physH - 1);
                int32_t cy = ly / cell;
                for (int32_t lx = 0; lx < physW; ++lx) {
                    if (rowIsBorder || (drawBorder && (lx == 0 || lx == physW - 1))) {
                        dstRow[lx] = kBorderBgra;
                    } else {
                        bool even = (((lx / cell) + cy) & 1) == 0;
                        dstRow[lx] = even ? kLightCheckerBgra : kDarkCheckerBgra;
                    }
                }
            }
            bitmap.Invalidate();
            renderedGeneration = srcGeneration;
            renderedScale = scale;
            renderedChecker = checker;
            renderedCheckerCell = checkerCell;
            return;
        }

        double fitScale = (std::min)(
            static_cast<double>(physW) / static_cast<double>(srcW),
            static_cast<double>(physH) / static_cast<double>(srcH)
        );
        int32_t dstW = (std::clamp)(
            static_cast<int32_t>(std::lround(static_cast<double>(srcW) * fitScale)),
            1,
            physW
        );
        int32_t dstH = (std::clamp)(
            static_cast<int32_t>(std::lround(static_cast<double>(srcH) * fitScale)),
            1,
            physH
        );
        int32_t dstX = (physW - dstW) / 2;
        int32_t dstY = (physH - dstH) / 2;

        uint8_t const* srcData = srcRgba.data();
        bool drawBorder = checker && dstW >= 4 && dstH >= 4;
        bool useBoxDownscale = (static_cast<int32_t>(srcW) > dstW)
            || (static_cast<int32_t>(srcH) > dstH);

        if (useBoxDownscale) {
            BuildBoxSpans(srcW, dstW, xSpans);
            BuildBoxSpans(srcH, dstH, ySpans);
            uint64_t dw64 = static_cast<uint64_t>(dstW);
            uint64_t dh64 = static_cast<uint64_t>(dstH);
            uint64_t totalW = static_cast<uint64_t>(srcW) * static_cast<uint64_t>(srcH);
            uint64_t halfTotalW = totalW / 2u;

            accR.resize(static_cast<size_t>(dstW));
            accG.resize(static_cast<size_t>(dstW));
            accB.resize(static_cast<size_t>(dstW));
            accA.resize(static_cast<size_t>(dstW));

            for (int32_t ly = 0; ly < dstH; ++ly) {
                uint32_t* dstRow = dstPixels
                    + static_cast<size_t>(dstY + ly) * static_cast<size_t>(physW)
                    + static_cast<size_t>(dstX);
                bool rowIsBorder = drawBorder && (ly == 0 || ly == dstH - 1);
                if (rowIsBorder) {
                    for (int32_t lx = 0; lx < dstW; ++lx) {
                        dstRow[lx] = kBorderBgra;
                    }
                    continue;
                }

                std::fill(accR.begin(), accR.end(), 0u);
                std::fill(accG.begin(), accG.end(), 0u);
                std::fill(accB.begin(), accB.end(), 0u);
                std::fill(accA.begin(), accA.end(), 0u);

                BoxSpan const& ys = ySpans[static_cast<size_t>(ly)];
                for (uint32_t sy = ys.start; sy <= ys.end; ++sy) {
                    uint64_t wy = (sy == ys.start)
                        ? ys.wFirst
                        : ((sy == ys.end) ? ys.wLast : dh64);
                    uint8_t const* srcRow = srcData
                        + static_cast<size_t>(sy) * static_cast<size_t>(srcW) * 4u;

                    for (int32_t lx = 0; lx < dstW; ++lx) {
                        BoxSpan const& xs = xSpans[static_cast<size_t>(lx)];
                        uint64_t hr = 0u;
                        uint64_t hg = 0u;
                        uint64_t hb = 0u;
                        uint64_t ha = 0u;

                        size_t o0 = static_cast<size_t>(xs.start) * 4u;
                        uint64_t a0 = srcRow[o0 + 3u];
                        if (a0 != 0u) {
                            uint64_t wa = a0 * xs.wFirst;
                            hr += static_cast<uint64_t>(srcRow[o0]) * wa;
                            hg += static_cast<uint64_t>(srcRow[o0 + 1u]) * wa;
                            hb += static_cast<uint64_t>(srcRow[o0 + 2u]) * wa;
                            ha += wa;
                        }

                        if (xs.end > xs.start) {
                            if (xs.end > xs.start + 1u) {
                                uint64_t mr = 0u;
                                uint64_t mg = 0u;
                                uint64_t mb = 0u;
                                uint64_t ma = 0u;
                                for (uint32_t sx = xs.start + 1u; sx < xs.end; ++sx) {
                                    size_t om = static_cast<size_t>(sx) * 4u;
                                    uint64_t am = srcRow[om + 3u];
                                    if (am != 0u) {
                                        mr += static_cast<uint64_t>(srcRow[om]) * am;
                                        mg += static_cast<uint64_t>(srcRow[om + 1u]) * am;
                                        mb += static_cast<uint64_t>(srcRow[om + 2u]) * am;
                                        ma += am;
                                    }
                                }
                                hr += mr * dw64;
                                hg += mg * dw64;
                                hb += mb * dw64;
                                ha += ma * dw64;
                            }
                            size_t o1 = static_cast<size_t>(xs.end) * 4u;
                            uint64_t a1 = srcRow[o1 + 3u];
                            if (a1 != 0u) {
                                uint64_t wa = a1 * xs.wLast;
                                hr += static_cast<uint64_t>(srcRow[o1]) * wa;
                                hg += static_cast<uint64_t>(srcRow[o1 + 1u]) * wa;
                                hb += static_cast<uint64_t>(srcRow[o1 + 2u]) * wa;
                                ha += wa;
                            }
                        }

                        size_t ux = static_cast<size_t>(lx);
                        accR[ux] += hr * wy;
                        accG[ux] += hg * wy;
                        accB[ux] += hb * wy;
                        accA[ux] += ha * wy;
                    }
                }

                int32_t cy = ly / cell;
                for (int32_t lx = 0; lx < dstW; ++lx) {
                    if (drawBorder && (lx == 0 || lx == dstW - 1)) {
                        dstRow[lx] = kBorderBgra;
                        continue;
                    }
                    size_t ux = static_cast<size_t>(lx);
                    uint64_t sumA = accA[ux];
                    uint32_t a = static_cast<uint32_t>(
                        (std::min)(uint64_t{255u}, (sumA + halfTotalW) / totalW)
                    );
                    if (a == 0u || sumA == 0u) {
                        if (checker) {
                            bool even = (((lx / cell) + cy) & 1) == 0;
                            dstRow[lx] = even ? kLightCheckerBgra : kDarkCheckerBgra;
                        } else {
                            dstRow[lx] = 0u;
                        }
                    } else {
                        uint64_t halfA = sumA / 2u;
                        uint32_t r = static_cast<uint32_t>(
                            (std::min)(uint64_t{255u}, (accR[ux] + halfA) / sumA)
                        );
                        uint32_t g = static_cast<uint32_t>(
                            (std::min)(uint64_t{255u}, (accG[ux] + halfA) / sumA)
                        );
                        uint32_t b = static_cast<uint32_t>(
                            (std::min)(uint64_t{255u}, (accB[ux] + halfA) / sumA)
                        );
                        if (a == 255u) {
                            dstRow[lx] = (0xFFu << 24) | (r << 16) | (g << 8) | b;
                        } else if (checker) {
                            bool even = (((lx / cell) + cy) & 1) == 0;
                            uint32_t bgR = even ? 252u : 200u;
                            uint32_t bgG = even ? 252u : 200u;
                            uint32_t bgB = even ? 252u : 206u;
                            uint32_t invA = 255u - a;
                            uint32_t outR = (r * a + bgR * invA + 127u) / 255u;
                            uint32_t outG = (g * a + bgG * invA + 127u) / 255u;
                            uint32_t outB = (b * a + bgB * invA + 127u) / 255u;
                            dstRow[lx] = (0xFFu << 24) | (outR << 16) | (outG << 8) | outB;
                        } else {
                            uint32_t outR = (r * a + 127u) / 255u;
                            uint32_t outG = (g * a + 127u) / 255u;
                            uint32_t outB = (b * a + 127u) / 255u;
                            dstRow[lx] = (a << 24) | (outR << 16) | (outG << 8) | outB;
                        }
                    }
                }
            }
        } else {
            sxTable.resize(static_cast<size_t>(dstW));
            uint64_t denomW = static_cast<uint64_t>(dstW) * 2u;
            for (int32_t lx = 0; lx < dstW; ++lx) {
                uint64_t sx = ((static_cast<uint64_t>(lx) * 2u + 1u) * static_cast<uint64_t>(srcW)) / denomW;
                if (sx >= srcW) sx = srcW - 1u;
                sxTable[static_cast<size_t>(lx)] = static_cast<uint32_t>(sx);
            }

            uint64_t denomH = static_cast<uint64_t>(dstH) * 2u;

            for (int32_t ly = 0; ly < dstH; ++ly) {
                uint64_t sy = ((static_cast<uint64_t>(ly) * 2u + 1u) * static_cast<uint64_t>(srcH)) / denomH;
                if (sy >= srcH) sy = srcH - 1u;
                uint8_t const* srcRow = srcData + static_cast<size_t>(sy) * static_cast<size_t>(srcW) * 4u;
                uint32_t* dstRow = dstPixels
                    + static_cast<size_t>(dstY + ly) * static_cast<size_t>(physW)
                    + static_cast<size_t>(dstX);
                bool rowIsBorder = drawBorder && (ly == 0 || ly == dstH - 1);
                int32_t cy = ly / cell;

                for (int32_t lx = 0; lx < dstW; ++lx) {
                    if (rowIsBorder || (drawBorder && (lx == 0 || lx == dstW - 1))) {
                        dstRow[lx] = kBorderBgra;
                        continue;
                    }

                    size_t sOff = static_cast<size_t>(sxTable[static_cast<size_t>(lx)]) * 4u;
                    uint32_t r = srcRow[sOff];
                    uint32_t g = srcRow[sOff + 1u];
                    uint32_t b = srcRow[sOff + 2u];
                    uint32_t a = srcRow[sOff + 3u];

                    if (a == 255u) {
                        dstRow[lx] = (0xFFu << 24) | (r << 16) | (g << 8) | b;
                    } else if (a == 0u) {
                        if (checker) {
                            bool even = (((lx / cell) + cy) & 1) == 0;
                            dstRow[lx] = even ? kLightCheckerBgra : kDarkCheckerBgra;
                        } else {
                            dstRow[lx] = 0u;
                        }
                    } else {
                        if (checker) {
                            bool even = (((lx / cell) + cy) & 1) == 0;
                            uint32_t bgR = even ? 252u : 200u;
                            uint32_t bgG = even ? 252u : 200u;
                            uint32_t bgB = even ? 252u : 206u;
                            uint32_t invA = 255u - a;
                            uint32_t outR = (r * a + bgR * invA + 127u) / 255u;
                            uint32_t outG = (g * a + bgG * invA + 127u) / 255u;
                            uint32_t outB = (b * a + bgB * invA + 127u) / 255u;
                            dstRow[lx] = (0xFFu << 24) | (outR << 16) | (outG << 8) | outB;
                        } else {
                            uint32_t outR = (r * a + 127u) / 255u;
                            uint32_t outG = (g * a + 127u) / 255u;
                            uint32_t outB = (b * a + 127u) / 255u;
                            dstRow[lx] = (a << 24) | (outR << 16) | (outG << 8) | outB;
                        }
                    }
                }
            }
        }

        bitmap.Invalidate();
        renderedGeneration = srcGeneration;
        renderedScale = scale;
        renderedChecker = checker;
        renderedCheckerCell = checkerCell;
    }
};

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const& theme) {
    (void)actions;
    (void)theme;

    auto state = std::make_shared<PixelImageState>();

    state->root.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->root.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->root.UseLayoutRounding(true);
    state->root.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
    state->root.IsHitTestVisible(false);

    state->viewImage.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->viewImage.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->viewImage.UseLayoutRounding(true);
    state->viewImage.Stretch(media::Stretch::Fill);
    state->viewImage.IsHitTestVisible(false);

    state->root.Children().Append(state->viewImage);

    std::weak_ptr<PixelImageState> weakState = state;

    state->root.SizeChanged([weakState](auto const&, xaml::SizeChangedEventArgs const& e) {
        auto st = weakState.lock();
        if (!st) return;
        auto sz = e.NewSize();
        if (sz.Width > 0.0f && sz.Height > 0.0f) {
            st->viewW = static_cast<double>(sz.Width);
            st->viewH = static_cast<double>(sz.Height);
            st->UpdateClip(st->viewW, st->viewH);
            st->Render(false);
        }
    });

    state->root.Loaded([weakState](auto const&, auto const&) {
        auto st = weakState.lock();
        if (!st) return;
        if (st->viewW <= 0.0 || st->viewH <= 0.0) {
            double aw = st->root.ActualWidth();
            double ah = st->root.ActualHeight();
            if (aw > 0.0 && ah > 0.0) {
                st->viewW = aw;
                st->viewH = ah;
                st->UpdateClip(aw, ah);
            }
        }
        st->AttachXamlRootHook();
        st->Render(false);
    });

    state->root.Unloaded([weakState](auto const&, auto const&) {
        if (auto st = weakState.lock()) {
            st->DetachXamlRootHook();
        }
    });

    Reactive::Run([state, props]() mutable {
        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        std::string nextSrc = winrt::to_string(props.src());
        bool nextChecker = props.checker();
        int64_t nextCell = props.checker_cell();

        bool srcChanged = state->LoadSourceIfNeeded(nextSrc);
        bool optChanged = (nextChecker != state->checker) || (nextCell != state->checkerCell);
        state->checker = nextChecker;
        state->checkerCell = nextCell;

        if (srcChanged || optChanged || !state->bitmap) {
            state->Render(true);
        }
    });

    return state->root;
}
