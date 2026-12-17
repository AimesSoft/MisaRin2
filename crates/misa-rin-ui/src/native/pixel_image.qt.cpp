// Co-located Qt 6 Quick native Zero-Bilinear Pixel Thumbnail View (`id: pixel_image`).
//
// Features:
// - Reads decoded RGBA8 pixels once per unique `props.src` via `misarin_pixel_image_meta` /
//   `misarin_pixel_image_copy_rgba` and wraps the buffer zero-copy in `QImage::Format_RGBA8888`.
// - Renders crisp checkerboard transparency backdrop + nearest-neighbor scaled image
//   (`QPainter::SmoothPixmapTransform = false`) + 1px dark border (`RGB(62, 62, 72)`).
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
            // Zero-copy QImage view over cached RGBA8888 pixel buffer
            QImage img(
                m_srcRgba.data(),
                static_cast<int>(m_srcW),
                static_cast<int>(m_srcH),
                static_cast<int>(m_srcW * 4u),
                QImage::Format_RGBA8888
            );
            painter->drawImage(dstRect, img);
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
    bool LoadSourceIfNeeded(std::string const& nextSrc) {
        if (nextSrc == m_lastSrc) {
            return false;
        }
        m_lastSrc = nextSrc;
        m_srcW = 0;
        m_srcH = 0;
        m_srcRgba.clear();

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
