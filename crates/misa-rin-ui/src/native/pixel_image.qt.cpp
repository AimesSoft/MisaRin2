// Co-located Qt 6 Quick native Pixel Thumbnail View (`id: pixel_image`).
//
// Features:
// - Reads decoded RGBA8 pixels once per unique `props.src` via `misarin_pixel_image_meta` /
//   `misarin_pixel_image_copy_rgba` and caches the source buffer locally.
// - Uses exact premultiplied-alpha Box/Area averaging when downscaling (`srcW > physDstW ||
//   srcH > physDstH`) so 1px fine lines remain continuous without fragmentation, and crisp
//   nearest-neighbor (`QPainter::SmoothPixmapTransform = false`) when upscaling or 1:1.
// - Renders crisp checkerboard transparency backdrop + 1px dark border (`RGB(62, 62, 72)`).
// - Mouse-transparent (`Qt::NoButton`) so parent controls (e.g. layer rows) handle pointer input.
//
// Compiled inside `namespace bern::qt::native_pixel_image`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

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

class PixelImageItem final : public QQuickPaintedItem {
public:
    static constexpr int kMaxPhysicalDim = 1024;
    static constexpr uint32_t kMaxSourceDim = 16384u;

    explicit PixelImageItem(QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent) {
        setAcceptedMouseButtons(Qt::NoButton);
        setAcceptHoverEvents(false);
        setAntialiasing(false);
        setOpaquePainting(false);
        setClip(true);
    }

    void ApplyProps(std::string const& nextSrc, bool nextChecker, int64_t nextCell) {
        bool srcChanged = LoadSourceIfNeeded(nextSrc);
        bool optChanged = (nextChecker != m_checker) || (nextCell != m_checkerCell);
        m_checker = nextChecker;
        m_checkerCell = nextCell;
        if (srcChanged || optChanged) {
            update();
        }
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const w = width();
        double const h = height();
        if (w <= 0.0 || h <= 0.0) return;

        size_t expectedBytes = static_cast<size_t>(m_srcW) * static_cast<size_t>(m_srcH) * 4u;
        bool hasSource = (m_srcW > 0 && m_srcH > 0 && m_srcRgba.size() >= expectedBytes);
        if (!hasSource && !m_checker) {
            return;
        }

        painter->setRenderHint(QPainter::Antialiasing, false);
        painter->setRenderHint(QPainter::SmoothPixmapTransform, false);

        QRectF dstRect;
        if (hasSource) {
            double fitScale = std::min(w / static_cast<double>(m_srcW), h / static_cast<double>(m_srcH));
            double dw = std::clamp(std::round(static_cast<double>(m_srcW) * fitScale), 1.0, w);
            double dh = std::clamp(std::round(static_cast<double>(m_srcH) * fitScale), 1.0, h);
            double dx = std::floor((w - dw) * 0.5);
            double dy = std::floor((h - dh) * 0.5);
            dstRect = QRectF(dx, dy, dw, dh);
        } else {
            dstRect = QRectF(0.0, 0.0, w, h);
        }

        painter->save();
        painter->setClipRect(dstRect);

        if (m_checker) {
            double const cell = std::max(2.0, static_cast<double>(m_checkerCell));
            painter->fillRect(dstRect, QColor(252, 252, 252));
            QColor const darkCell(200, 200, 206);
            int const cols = static_cast<int>(std::ceil(dstRect.width() / cell));
            int const rows = static_cast<int>(std::ceil(dstRect.height() / cell));
            for (int r = 0; r < rows; ++r) {
                for (int c = 0; c < cols; ++c) {
                    if (((r + c) & 1) != 0) {
                        painter->fillRect(
                            QRectF(dstRect.x() + c * cell, dstRect.y() + r * cell, cell, cell),
                            darkCell
                        );
                    }
                }
            }
        }

        if (hasSource) {
            double dpr = 1.0;
            if (QQuickWindow* win = window()) {
                double r = win->effectiveDevicePixelRatio();
                if (std::isfinite(r) && r > 0.0) {
                    dpr = r;
                }
            }
            int const physDstW = std::clamp(
                static_cast<int>(std::lround(dstRect.width() * dpr)),
                1,
                kMaxPhysicalDim
            );
            int const physDstH = std::clamp(
                static_cast<int>(std::lround(dstRect.height() * dpr)),
                1,
                kMaxPhysicalDim
            );

            bool const useBoxDownscale =
                (static_cast<int>(m_srcW) > physDstW) || (static_cast<int>(m_srcH) > physDstH);

            if (useBoxDownscale) {
                EnsureBoxDownscaled(physDstW, physDstH);
                QImage img(
                    m_downscaledRgba.data(),
                    m_downscaledW,
                    m_downscaledH,
                    m_downscaledW * 4,
                    QImage::Format_RGBA8888
                );
                painter->drawImage(dstRect, img);
            } else {
                // Zero-copy QImage view over cached RGBA8888 pixel buffer (crisp nearest upscale/1:1)
                QImage img(
                    m_srcRgba.data(),
                    static_cast<int>(m_srcW),
                    static_cast<int>(m_srcH),
                    static_cast<int>(m_srcW * 4u),
                    QImage::Format_RGBA8888
                );
                painter->drawImage(dstRect, img);
            }
        }

        painter->restore();

        if (m_checker && dstRect.width() >= 4.0 && dstRect.height() >= 4.0) {
            QColor const border(62, 62, 72);
            painter->fillRect(QRectF(dstRect.left(), dstRect.top(), dstRect.width(), 1.0), border);
            painter->fillRect(QRectF(dstRect.left(), dstRect.bottom() - 1.0, dstRect.width(), 1.0), border);
            painter->fillRect(QRectF(dstRect.left(), dstRect.top(), 1.0, dstRect.height()), border);
            painter->fillRect(QRectF(dstRect.right() - 1.0, dstRect.top(), 1.0, dstRect.height()), border);
        }
    }

private:
    struct BoxSpan {
        uint32_t start;
        uint32_t end;
        uint64_t wFirst;
        uint64_t wLast;
    };

    static void BuildBoxSpans(uint32_t srcLen, int dstLen, std::vector<BoxSpan>& out) {
        out.clear();
        out.reserve(static_cast<size_t>(dstLen));
        uint64_t const sw = static_cast<uint64_t>(srcLen);
        uint64_t const dw = static_cast<uint64_t>(dstLen);
        for (int d = 0; d < dstLen; ++d) {
            uint64_t const p0 = static_cast<uint64_t>(d) * sw;
            uint64_t const p1 = static_cast<uint64_t>(d + 1) * sw;
            uint32_t const start = static_cast<uint32_t>(p0 / dw);
            uint32_t const end = static_cast<uint32_t>((p1 - 1u) / dw);
            if (start == end) {
                out.push_back(BoxSpan{start, end, p1 - p0, 0u});
            } else {
                uint64_t const wFirst = (static_cast<uint64_t>(start) + 1u) * dw - p0;
                uint64_t const wLast = p1 - static_cast<uint64_t>(end) * dw;
                out.push_back(BoxSpan{start, end, wFirst, wLast});
            }
        }
    }

    void EnsureBoxDownscaled(int dstW, int dstH) {
        if (m_downscaledGen == m_srcGen
            && m_downscaledW == dstW
            && m_downscaledH == dstH
            && m_downscaledRgba.size() == static_cast<size_t>(dstW) * static_cast<size_t>(dstH) * 4u) {
            return;
        }

        BuildBoxSpans(m_srcW, dstW, m_xSpans);
        BuildBoxSpans(m_srcH, dstH, m_ySpans);

        uint64_t const dw64 = static_cast<uint64_t>(dstW);
        uint64_t const dh64 = static_cast<uint64_t>(dstH);
        uint64_t const totalW = static_cast<uint64_t>(m_srcW) * static_cast<uint64_t>(m_srcH);
        uint64_t const halfTotalW = totalW / 2u;

        m_accR.resize(static_cast<size_t>(dstW));
        m_accG.resize(static_cast<size_t>(dstW));
        m_accB.resize(static_cast<size_t>(dstW));
        m_accA.resize(static_cast<size_t>(dstW));
        m_downscaledRgba.resize(static_cast<size_t>(dstW) * static_cast<size_t>(dstH) * 4u);

        uint8_t const* srcData = m_srcRgba.data();
        uint8_t* dstData = m_downscaledRgba.data();

        for (int ly = 0; ly < dstH; ++ly) {
            std::fill(m_accR.begin(), m_accR.end(), 0u);
            std::fill(m_accG.begin(), m_accG.end(), 0u);
            std::fill(m_accB.begin(), m_accB.end(), 0u);
            std::fill(m_accA.begin(), m_accA.end(), 0u);

            BoxSpan const& ys = m_ySpans[static_cast<size_t>(ly)];
            for (uint32_t sy = ys.start; sy <= ys.end; ++sy) {
                uint64_t const wy = (sy == ys.start)
                    ? ys.wFirst
                    : ((sy == ys.end) ? ys.wLast : dh64);
                uint8_t const* srcRow = srcData
                    + static_cast<size_t>(sy) * static_cast<size_t>(m_srcW) * 4u;

                for (int lx = 0; lx < dstW; ++lx) {
                    BoxSpan const& xs = m_xSpans[static_cast<size_t>(lx)];
                    uint64_t hr = 0u;
                    uint64_t hg = 0u;
                    uint64_t hb = 0u;
                    uint64_t ha = 0u;

                    size_t const o0 = static_cast<size_t>(xs.start) * 4u;
                    uint64_t const a0 = srcRow[o0 + 3u];
                    if (a0 != 0u) {
                        uint64_t const wa = a0 * xs.wFirst;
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
                                size_t const om = static_cast<size_t>(sx) * 4u;
                                uint64_t const am = srcRow[om + 3u];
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
                        size_t const o1 = static_cast<size_t>(xs.end) * 4u;
                        uint64_t const a1 = srcRow[o1 + 3u];
                        if (a1 != 0u) {
                            uint64_t const wa = a1 * xs.wLast;
                            hr += static_cast<uint64_t>(srcRow[o1]) * wa;
                            hg += static_cast<uint64_t>(srcRow[o1 + 1u]) * wa;
                            hb += static_cast<uint64_t>(srcRow[o1 + 2u]) * wa;
                            ha += wa;
                        }
                    }

                    size_t const ux = static_cast<size_t>(lx);
                    m_accR[ux] += hr * wy;
                    m_accG[ux] += hg * wy;
                    m_accB[ux] += hb * wy;
                    m_accA[ux] += ha * wy;
                }
            }

            uint8_t* dstRow = dstData + static_cast<size_t>(ly) * static_cast<size_t>(dstW) * 4u;
            for (int lx = 0; lx < dstW; ++lx) {
                size_t const ux = static_cast<size_t>(lx);
                size_t const dOff = ux * 4u;
                uint64_t const sumA = m_accA[ux];
                uint8_t const outA = static_cast<uint8_t>(
                    std::min<uint64_t>(255u, (sumA + halfTotalW) / totalW)
                );
                if (outA == 0u || sumA == 0u) {
                    dstRow[dOff] = 0u;
                    dstRow[dOff + 1u] = 0u;
                    dstRow[dOff + 2u] = 0u;
                    dstRow[dOff + 3u] = 0u;
                } else {
                    uint64_t const halfA = sumA / 2u;
                    dstRow[dOff] = static_cast<uint8_t>(
                        std::min<uint64_t>(255u, (m_accR[ux] + halfA) / sumA)
                    );
                    dstRow[dOff + 1u] = static_cast<uint8_t>(
                        std::min<uint64_t>(255u, (m_accG[ux] + halfA) / sumA)
                    );
                    dstRow[dOff + 2u] = static_cast<uint8_t>(
                        std::min<uint64_t>(255u, (m_accB[ux] + halfA) / sumA)
                    );
                    dstRow[dOff + 3u] = outA;
                }
            }
        }

        m_downscaledGen = m_srcGen;
        m_downscaledW = dstW;
        m_downscaledH = dstH;
    }

    bool LoadSourceIfNeeded(std::string const& nextSrc) {
        if (nextSrc == m_lastSrc) {
            return false;
        }
        m_lastSrc = nextSrc;
        m_srcW = 0;
        m_srcH = 0;
        m_srcRgba.clear();
        m_downscaledRgba.clear();
        m_downscaledW = 0;
        m_downscaledH = 0;
        ++m_srcGen;

        if (m_lastSrc.empty()) {
            return true;
        }

        auto const* urlPtr = reinterpret_cast<uint8_t const*>(m_lastSrc.data());
        size_t urlLen = m_lastSrc.size();
        uint32_t w = 0;
        uint32_t h = 0;
        if (misarin_pixel_image_meta(urlPtr, urlLen, &w, &h) == 0 || w == 0 || h == 0) {
            return true;
        }
        if (w > kMaxSourceDim || h > kMaxSourceDim) {
            return true;
        }

        size_t need = static_cast<size_t>(w) * static_cast<size_t>(h) * 4u;
        m_srcRgba.resize(need);
        uint32_t outW = 0;
        uint32_t outH = 0;
        uint8_t ok = misarin_pixel_image_copy_rgba(
            urlPtr,
            urlLen,
            m_srcRgba.data(),
            m_srcRgba.size(),
            &outW,
            &outH
        );
        if (ok != 0 && outW > 0 && outH > 0) {
            size_t actual = static_cast<size_t>(outW) * static_cast<size_t>(outH) * 4u;
            if (m_srcRgba.size() >= actual) {
                m_srcW = outW;
                m_srcH = outH;
                return true;
            }
        }
        m_srcRgba.clear();
        return true;
    }

    std::string m_lastSrc;
    uint32_t m_srcW = 0;
    uint32_t m_srcH = 0;
    std::vector<uint8_t> m_srcRgba;
    uint64_t m_srcGen = 0;
    uint64_t m_downscaledGen = 0;
    int m_downscaledW = 0;
    int m_downscaledH = 0;
    std::vector<uint8_t> m_downscaledRgba;
    std::vector<BoxSpan> m_xSpans;
    std::vector<BoxSpan> m_ySpans;
    std::vector<uint64_t> m_accR;
    std::vector<uint64_t> m_accG;
    std::vector<uint64_t> m_accB;
    std::vector<uint64_t> m_accA;
    bool m_checker = true;
    int64_t m_checkerCell = 4;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    (void)actions;
    (void)theme;
    auto* item = new PixelImageItem();
    QPointer<PixelImageItem> weak(item);

    bern::Reactive::Run([weak, props]() {
        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        std::string nextSrc = bern::Utf8(props.src());
        bool nextChecker = props.checker();
        int64_t nextCell = props.checker_cell();
        if (!weak) return;
        weak->ApplyProps(nextSrc, nextChecker, nextCell);
    });

    return item;
}
