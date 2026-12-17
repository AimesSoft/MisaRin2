// Co-located Qt 6 Quick native Reference Image Viewer (`id: reference_viewer`).
//
// Features:
// - Cached RGBA8 pixel fetch via `misarin_bridge_ref_rgba` (re-fetched ONLY when
//   `card_id` or `misarin_bridge_ref_revision()` / `props.revision` changes),
//   wrapped zero-copy in `QImage::Format_RGBA8888`.
// - Checkerboard transparency backdrop, centered aspect-fit layout, strict nearest-neighbor
//   sampling (`QPainter::SmoothPixmapTransform = false`) at all zoom levels.
// - Independent zoom (`0.35x` - `8.0x`) with cursor-anchored mouse wheel zoom & left-drag pan.
// - Pixel-accurate eyedropper when `eyedropper_active` is true OR `Alt` is held:
//   locks pan/zoom, shows dual-contrast crosshair + live sampled color magnifier ring,
//   calls `misarin_bridge_ref_eyedrop(..., commit=0)` during drag and `commit=1` on release.
//
// Compiled inside `namespace bern::qt::native_reference_viewer`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

extern "C" {
uint64_t misarin_bridge_ref_revision();
int32_t misarin_bridge_ref_rgba(
    uint8_t const* card_id_ptr,
    size_t card_id_len,
    uint8_t* out_buf,
    size_t buf_len,
    uint32_t* out_w,
    uint32_t* out_h,
    uint64_t* out_rev
);
int32_t misarin_bridge_ref_view_update(
    uint8_t const* card_id_ptr,
    size_t card_id_len,
    double zoom,
    double pan_x,
    double pan_y
);
uint32_t misarin_bridge_ref_eyedrop(
    uint8_t const* card_id_ptr,
    size_t card_id_len,
    double u,
    double v,
    int32_t commit
);
}

class ReferenceViewerItem final : public QQuickPaintedItem {
public:
    static constexpr double kMinZoom = 0.35;
    static constexpr double kMaxZoom = 8.0;

    enum class DragMode { None, Pan, Eyedrop };

    struct DrawRect {
        double x = 0.0;
        double y = 0.0;
        double w = 0.0;
        double h = 0.0;
        double effScale = 1.0;
        bool valid = false;
    };

    explicit ReferenceViewerItem(QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent) {
        setAcceptedMouseButtons(Qt::LeftButton);
        setAcceptHoverEvents(true);
        setAntialiasing(true);
        setOpaquePainting(true);
        setClip(true);
        setFocus(true);
        UpdateCursor();

        // Lightweight 30Hz poller for live canvas-linked reference updates & Alt modifier state.
        m_liveTimer = new QTimer(this);
        m_liveTimer->setInterval(33);
        QObject::connect(m_liveTimer, &QTimer::timeout, this, [this]() {
            if (!isVisible()) return;
            bool needUpdate = false;
            if (!m_cardId.empty()) {
                uint64_t curRev = misarin_bridge_ref_revision();
                if (curRev != m_fetchedBridgeRev && RefreshSourcePixelsIfNeeded(false)) {
                    needUpdate = true;
                }
            }
            if (m_hoverActive) {
                bool altNow = QGuiApplication::keyboardModifiers().testFlag(Qt::AltModifier);
                if (altNow != m_altHeld) {
                    m_altHeld = altNow;
                    UpdateCursor();
                    needUpdate = true;
                }
            }
            if (needUpdate) {
                update();
            }
        });
        m_liveTimer->start();
    }

    void ApplyProps(
        bool dark,
        std::string nextCardId,
        double nextZoom,
        double nextPanX,
        double nextPanY,
        int64_t nextPropRev,
        bool nextEye,
        double rawDb
    ) {
        bool darkChanged = (dark != m_isDark);
        m_isDark = dark;

        double nextDb = std::clamp(std::isfinite(rawDb) ? rawDb : 0.50, 0.0, 1.0);
        bool brightnessChanged = std::fabs(nextDb - m_darkBrightness) > 1e-4;
        m_darkBrightness = nextDb;

        bool cardChanged = (nextCardId != m_cardId);
        bool propRevChanged = (nextPropRev != m_lastPropRev);
        bool eyeChanged = (nextEye != m_eyedropperProp);
        m_cardId = std::move(nextCardId);
        m_eyedropperProp = nextEye;

        bool needRedraw = darkChanged || brightnessChanged || cardChanged || eyeChanged;
        if (RefreshSourcePixelsIfNeeded(cardChanged)) {
            needRedraw = true;
        }

        if (m_dragMode == DragMode::None && (cardChanged || propRevChanged)) {
            m_zoom = std::clamp(nextZoom, kMinZoom, kMaxZoom);
            m_panX = nextPanX;
            m_panY = nextPanY;
            m_lastPropRev = nextPropRev;
            needRedraw = true;
        } else if (propRevChanged) {
            m_lastPropRev = nextPropRev;
        }

        UpdateCursor();
        if (needRedraw) {
            update();
        }
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const vw = width();
        double const vh = height();
        if (vw <= 1.0 || vh <= 1.0) return;

        // 1. Neutral darkroom / light surround background synced with darkBrightness
        double clampedB = std::clamp(std::isfinite(m_darkBrightness) ? m_darkBrightness : 0.50, 0.0, 1.0);
        int darkBgC = static_cast<int>(std::lround(20.0 + clampedB * 40.0));
        int bgC = m_isDark ? darkBgC : 0xEA;
        painter->fillRect(QRectF(0.0, 0.0, vw, vh), QColor(bgC, bgC, bgC));

        // 2. Reference image + transparency checkerboard
        DrawRect dr = ComputeDrawRect();
        size_t expectedBytes = static_cast<size_t>(m_srcW) * static_cast<size_t>(m_srcH) * 4u;
        if (dr.valid && m_srcW > 0 && m_srcH > 0 && m_srcRgba.size() >= expectedBytes) {
            QRectF imgRect(dr.x, dr.y, dr.w, dr.h);
            QRectF visRect = imgRect.intersected(QRectF(0.0, 0.0, vw, vh));

            if (!visRect.isEmpty()) {
                painter->save();
                painter->setClipRect(visRect);

                // Checkerboard behind transparent regions (only across visible intersection)
                constexpr double kTile = 8.0;
                int chkA = m_isDark ? 0x30 : 0xD8;
                int chkB = m_isDark ? 0x26 : 0xEC;
                painter->fillRect(visRect, QColor(chkB, chkB, chkB));
                QColor tileColorA(chkA, chkA, chkA);

                int col0 = static_cast<int>(std::floor(visRect.left() / kTile));
                int col1 = static_cast<int>(std::ceil(visRect.right() / kTile));
                int row0 = static_cast<int>(std::floor(visRect.top() / kTile));
                int row1 = static_cast<int>(std::ceil(visRect.bottom() / kTile));
                for (int r = row0; r < row1; ++r) {
                    for (int c = col0; c < col1; ++c) {
                        if (((r + c) & 1) == 0) {
                            painter->fillRect(QRectF(c * kTile, r * kTile, kTile, kTile), tileColorA);
                        }
                    }
                }

                // Zero-copy QImage view over cached RGBA8888 pixel buffer with strict nearest-neighbor
                painter->setRenderHint(QPainter::SmoothPixmapTransform, false);
                QImage img(
                    m_srcRgba.data(),
                    static_cast<int>(m_srcW),
                    static_cast<int>(m_srcH),
                    static_cast<int>(m_srcW * 4u),
                    QImage::Format_RGBA8888
                );
                painter->drawImage(imgRect, img);
                painter->restore();
            }

            // Subtle 1px hairline border around image frame
            painter->setRenderHint(QPainter::Antialiasing, false);
            painter->setPen(QPen(QColor(255, 255, 255, m_isDark ? 26 : 46), 1.0));
            painter->setBrush(Qt::NoBrush);
            painter->drawRect(QRectF(dr.x + 0.5, dr.y + 0.5, std::max(0.0, dr.w - 1.0), std::max(0.0, dr.h - 1.0)));
        }

        // 3. Eyedropper crosshair & live sampled color magnifier ring
        if (m_hoverActive && IsEyedropperActive() && m_srcW > 0 && m_srcH > 0) {
            painter->setRenderHint(QPainter::Antialiasing, true);
            double x = m_hoverX;
            double y = m_hoverY;
            constexpr double kArm = 9.0;

            double u = 0.0;
            double v = 0.0;
            if (LocalToUv(x, y, u, v, m_dragMode == DragMode::Eyedrop)) {
                uint32_t col = (m_dragMode == DragMode::Eyedrop && m_hasSampledColor)
                    ? m_sampledArgb
                    : SampleLocalArgb(u, v);
                if (col != 0) {
                    int r = static_cast<int>((col >> 16) & 0xFFu);
                    int g = static_cast<int>((col >> 8) & 0xFFu);
                    int b = static_cast<int>(col & 0xFFu);

                    QRectF outerRing(x - 17.0, y - 17.0, 34.0, 34.0);
                    QRectF innerRing(x - 14.5, y - 14.5, 29.0, 29.0);

                    painter->setBrush(Qt::NoBrush);
                    painter->setPen(QPen(QColor(10, 10, 15, 224), 8.0));
                    painter->drawEllipse(outerRing);

                    painter->setPen(QPen(QColor(r, g, b, 255), 5.0));
                    painter->drawEllipse(outerRing);

                    painter->setPen(QPen(QColor(255, 255, 255, 235), 1.2));
                    painter->drawEllipse(innerRing);
                }
            }

            // Dual-contrast crosshair
            painter->setPen(QPen(QColor(10, 10, 15, 224), 3.0));
            painter->drawLine(QPointF(x - kArm, y), QPointF(x + kArm, y));
            painter->drawLine(QPointF(x, y - kArm), QPointF(x, y + kArm));

            painter->setPen(QPen(QColor(255, 255, 255, 245), 1.2));
            painter->drawLine(QPointF(x - kArm, y), QPointF(x + kArm, y));
            painter->drawLine(QPointF(x, y - kArm), QPointF(x, y + kArm));
        }
    }

protected:
    void geometryChange(QRectF const& newGeometry, QRectF const& oldGeometry) override {
        QQuickPaintedItem::geometryChange(newGeometry, oldGeometry);
        if (newGeometry.size() != oldGeometry.size()) {
            update();
        }
    }

    void hoverMoveEvent(QHoverEvent* event) override {
        if (!event) return;
        QPointF pos = event->position();
        m_hoverActive = true;
        m_hoverX = pos.x();
        m_hoverY = pos.y();
        bool alt = event->modifiers().testFlag(Qt::AltModifier)
            || QGuiApplication::keyboardModifiers().testFlag(Qt::AltModifier);
        bool altChanged = (alt != m_altHeld);
        m_altHeld = alt;
        if (altChanged) {
            UpdateCursor();
        }
        if (IsEyedropperActive() || altChanged) {
            update();
        }
    }

    void hoverLeaveEvent(QHoverEvent* event) override {
        (void)event;
        if (m_dragMode == DragMode::None) {
            m_hoverActive = false;
            update();
        }
    }

    void keyPressEvent(QKeyEvent* event) override {
        if (event && event->key() == Qt::Key_Alt) {
            if (!m_altHeld) {
                m_altHeld = true;
                UpdateCursor();
                update();
            }
        }
        QQuickPaintedItem::keyPressEvent(event);
    }

    void keyReleaseEvent(QKeyEvent* event) override {
        if (event && event->key() == Qt::Key_Alt) {
            if (m_altHeld) {
                m_altHeld = false;
                UpdateCursor();
                update();
            }
        }
        QQuickPaintedItem::keyReleaseEvent(event);
    }

    void wheelEvent(QWheelEvent* event) override {
        if (!event) return;
        m_altHeld = event->modifiers().testFlag(Qt::AltModifier)
            || QGuiApplication::keyboardModifiers().testFlag(Qt::AltModifier);
        if (IsEyedropperActive() || m_dragMode == DragMode::Eyedrop) {
            event->accept();
            return;
        }
        QPoint ad = event->angleDelta();
        double delta = (ad.y() != 0) ? static_cast<double>(ad.y())
            : (ad.x() != 0 ? static_cast<double>(ad.x()) : static_cast<double>(event->pixelDelta().y()));
        if (std::fabs(delta) < 1e-6) {
            event->ignore();
            return;
        }
        double steps = std::clamp(delta / 120.0, -6.0, 6.0);
        double factor = std::pow(1.12, steps);
        double oldZoom = m_zoom;
        double newZoom = std::clamp(oldZoom * factor, kMinZoom, kMaxZoom);
        if (std::fabs(newZoom - oldZoom) > 1e-6) {
            double ratio = newZoom / oldZoom;
            double cx = width() * 0.5;
            double cy = height() * 0.5;
            QPointF pos = event->position();
            m_panX = (pos.x() - cx) - ((pos.x() - cx) - m_panX) * ratio;
            m_panY = (pos.y() - cy) - ((pos.y() - cy) - m_panY) * ratio;
            m_zoom = newZoom;
            SyncViewToBridge();
            update();
        }
        event->accept();
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickPaintedItem::mousePressEvent(event);
            return;
        }
        forceActiveFocus();
        m_altHeld = event->modifiers().testFlag(Qt::AltModifier)
            || QGuiApplication::keyboardModifiers().testFlag(Qt::AltModifier);
        QPointF pos = event->position();
        m_hoverActive = true;
        m_hoverX = pos.x();
        m_hoverY = pos.y();
        m_lastPtrX = pos.x();
        m_lastPtrY = pos.y();

        if (IsEyedropperActive()) {
            double u = 0.0;
            double v = 0.0;
            if (LocalToUv(pos.x(), pos.y(), u, v, false)) {
                m_dragMode = DragMode::Eyedrop;
                PerformEyedrop(pos.x(), pos.y(), false, false);
            } else {
                m_dragMode = DragMode::None;
            }
        } else {
            m_dragMode = DragMode::Pan;
        }
        UpdateCursor();
        update();
        event->accept();
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event) return;
        m_altHeld = event->modifiers().testFlag(Qt::AltModifier)
            || QGuiApplication::keyboardModifiers().testFlag(Qt::AltModifier);
        QPointF pos = event->position();
        m_hoverActive = true;
        m_hoverX = pos.x();
        m_hoverY = pos.y();

        if (m_dragMode == DragMode::Eyedrop) {
            PerformEyedrop(pos.x(), pos.y(), false, true);
            update();
            event->accept();
            return;
        }
        if (m_dragMode == DragMode::Pan) {
            if (IsEyedropperActive()) {
                UpdateCursor();
                update();
                event->accept();
                return;
            }
            double dx = pos.x() - m_lastPtrX;
            double dy = pos.y() - m_lastPtrY;
            m_lastPtrX = pos.x();
            m_lastPtrY = pos.y();
            m_panX += dx;
            m_panY += dy;
            SyncViewToBridge();
            update();
            event->accept();
            return;
        }
        update();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickPaintedItem::mouseReleaseEvent(event);
            return;
        }
        QPointF pos = event->position();
        m_hoverX = pos.x();
        m_hoverY = pos.y();
        if (m_dragMode == DragMode::Eyedrop) {
            PerformEyedrop(pos.x(), pos.y(), true, true);
        } else if (m_dragMode == DragMode::Pan) {
            SyncViewToBridge();
        }
        m_dragMode = DragMode::None;
        UpdateCursor();
        update();
        event->accept();
    }

    void mouseUngrabEvent() override {
        m_dragMode = DragMode::None;
        UpdateCursor();
        update();
        QQuickPaintedItem::mouseUngrabEvent();
    }

private:
    bool IsEyedropperActive() const {
        return m_eyedropperProp || m_altHeld;
    }

    void UpdateCursor() {
        if (IsEyedropperActive()) {
            setCursor(Qt::CrossCursor);
        } else if (m_dragMode == DragMode::Pan) {
            setCursor(Qt::ClosedHandCursor);
        } else {
            setCursor(Qt::OpenHandCursor);
        }
    }

    DrawRect ComputeDrawRect() const {
        DrawRect r;
        double vw = width();
        double vh = height();
        if (m_srcW == 0 || m_srcH == 0 || vw <= 1.0 || vh <= 1.0) {
            return r;
        }
        double iw = static_cast<double>(m_srcW);
        double ih = static_cast<double>(m_srcH);
        double baseScale = std::min(vw / iw, vh / ih);
        double eff = baseScale * m_zoom;
        r.w = iw * eff;
        r.h = ih * eff;
        r.x = (vw - r.w) * 0.5 + m_panX;
        r.y = (vh - r.h) * 0.5 + m_panY;
        r.effScale = eff;
        r.valid = (r.w > 0.5 && r.h > 0.5);
        return r;
    }

    bool LocalToUv(double px, double py, double& uOut, double& vOut, bool clampToImage) const {
        DrawRect dr = ComputeDrawRect();
        if (!dr.valid) return false;
        double u = (px - dr.x) / dr.w;
        double v = (py - dr.y) / dr.h;
        if (!clampToImage && (u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0)) {
            return false;
        }
        uOut = std::clamp(u, 0.0, 1.0);
        vOut = std::clamp(v, 0.0, 1.0);
        return true;
    }

    uint32_t SampleLocalArgb(double u, double v) const {
        if (m_srcW == 0 || m_srcH == 0 || m_srcRgba.size() < static_cast<size_t>(m_srcW) * m_srcH * 4u) {
            return 0;
        }
        uint32_t sx = std::min(m_srcW - 1u, static_cast<uint32_t>(std::floor(std::clamp(u, 0.0, 1.0) * m_srcW)));
        uint32_t sy = std::min(m_srcH - 1u, static_cast<uint32_t>(std::floor(std::clamp(v, 0.0, 1.0) * m_srcH)));
        size_t off = (static_cast<size_t>(sy) * m_srcW + sx) * 4u;
        return (0xFFu << 24)
            | (static_cast<uint32_t>(m_srcRgba[off + 0]) << 16)
            | (static_cast<uint32_t>(m_srcRgba[off + 1]) << 8)
            | static_cast<uint32_t>(m_srcRgba[off + 2]);
    }

    bool RefreshSourcePixelsIfNeeded(bool force) {
        uint64_t curBridgeRev = misarin_bridge_ref_revision();
        if (!force && curBridgeRev == m_fetchedBridgeRev && m_srcW > 0 && m_srcH > 0) {
            return false;
        }
        uint32_t w = 0;
        uint32_t h = 0;
        uint64_t rev = 0;
        uint8_t const* idPtr = m_cardId.empty() ? nullptr : reinterpret_cast<uint8_t const*>(m_cardId.data());
        size_t idLen = m_cardId.size();

        int32_t res = misarin_bridge_ref_rgba(
            idPtr, idLen,
            m_srcRgba.empty() ? nullptr : m_srcRgba.data(),
            m_srcRgba.size(),
            &w, &h, &rev
        );
        if (res < 0) {
            size_t required = static_cast<size_t>(-res);
            m_srcRgba.resize(required);
            res = misarin_bridge_ref_rgba(
                idPtr, idLen,
                m_srcRgba.data(),
                m_srcRgba.size(),
                &w, &h, &rev
            );
        }
        if (res > 0 && w > 0 && h > 0) {
            m_srcW = w;
            m_srcH = h;
            m_fetchedBridgeRev = rev;
            return true;
        }
        m_srcW = 0;
        m_srcH = 0;
        m_srcRgba.clear();
        m_fetchedBridgeRev = curBridgeRev;
        return true;
    }

    void SyncViewToBridge() {
        uint8_t const* idPtr = m_cardId.empty() ? nullptr : reinterpret_cast<uint8_t const*>(m_cardId.data());
        misarin_bridge_ref_view_update(idPtr, m_cardId.size(), m_zoom, m_panX, m_panY);
    }

    void PerformEyedrop(double px, double py, bool commit, bool clampToImage) {
        double u = 0.0;
        double v = 0.0;
        if (!LocalToUv(px, py, u, v, clampToImage)) {
            return;
        }
        uint8_t const* idPtr = m_cardId.empty() ? nullptr : reinterpret_cast<uint8_t const*>(m_cardId.data());
        uint32_t argb = misarin_bridge_ref_eyedrop(idPtr, m_cardId.size(), u, v, commit ? 1 : 0);
        if (argb != 0) {
            m_sampledArgb = argb;
            m_hasSampledColor = true;
        }
    }

    std::string m_cardId;
    uint64_t m_fetchedBridgeRev = 0;
    int64_t m_lastPropRev = -1;
    uint32_t m_srcW = 0;
    uint32_t m_srcH = 0;
    std::vector<uint8_t> m_srcRgba;

    double m_zoom = 1.0;
    double m_panX = 0.0;
    double m_panY = 0.0;
    bool m_isDark = true;
    double m_darkBrightness = 0.50;
    bool m_eyedropperProp = false;
    bool m_altHeld = false;

    DragMode m_dragMode = DragMode::None;
    double m_lastPtrX = 0.0;
    double m_lastPtrY = 0.0;
    bool m_hoverActive = false;
    double m_hoverX = 0.0;
    double m_hoverY = 0.0;
    uint32_t m_sampledArgb = 0;
    bool m_hasSampledColor = false;

    QPointer<QTimer> m_liveTimer;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    (void)actions;
    auto* item = new ReferenceViewerItem();
    QPointer<ReferenceViewerItem> weak(item);

    bern::Reactive::Run([weak, props, theme]() {
        bool dark = theme.is_dark();
        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        std::string nextCardId = bern::Utf8(props.card_id());
        double nextZoom = props.zoom();
        double nextPanX = props.pan_x();
        double nextPanY = props.pan_y();
        int64_t nextPropRev = props.revision();
        (void)props.img_width();
        (void)props.img_height();
        bool nextEye = props.eyedropper_active();
        double rawDb = props.dark_brightness();
        if (!weak) return;
        weak->ApplyProps(dark, std::move(nextCardId), nextZoom, nextPanX, nextPanY, nextPropRev, nextEye, rawDb);
    });

    return item;
}
