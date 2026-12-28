// Co-located Qt 6 Quick native Interactive 3D Viewport (`id: viewport_3d`).
//
// Features:
// - Reads premultiplied BGRA8 frames via `misarin_bridge_viewport3d_copy_bgra_premul`
//   and wraps them zero-copy in `QImage::Format_ARGB32_Premultiplied`.
// - Lightweight 60Hz `QTimer` polls `misarin_bridge_viewport3d_revision` and only copies
//   pixels + repaints when the published revision advances.
// - Left-drag orbit (`0.45 deg/px`, disabled in six-view mode), scroll-wheel zoom,
//   double-click camera reset (`misarin_bridge_viewport3d_reset` + `actions.reset_camera`),
//   and DPI-aware `geometryChange` resize sync (`misarin_bridge_viewport3d_resize`).
// - Optional 2x3 six-view translucent corner badges aligned to the fitted viewport rect
//   in exact `bedrock_renderer.rs` order: 正 / 底 / 背 / 左 / 顶 / 右.
//
// Compiled inside `namespace bern::qt::native_viewport_3d`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

extern "C" {
uint64_t misarin_bridge_viewport3d_revision(
    uint8_t const* id_ptr,
    size_t id_len
);
int32_t misarin_bridge_viewport3d_copy_bgra_premul(
    uint8_t const* id_ptr,
    size_t id_len,
    uint8_t* out_ptr,
    size_t out_cap,
    uint32_t* out_w,
    uint32_t* out_h
);
int32_t misarin_bridge_viewport3d_orbit(
    uint8_t const* id_ptr,
    size_t id_len,
    double dyaw_deg,
    double dpitch_deg
);
int32_t misarin_bridge_viewport3d_pan(
    uint8_t const* id_ptr,
    size_t id_len,
    double dx_norm,
    double dy_norm
);
int32_t misarin_bridge_viewport3d_roll(
    uint8_t const* id_ptr,
    size_t id_len,
    double droll_deg
);
int32_t misarin_bridge_viewport3d_zoom(
    uint8_t const* id_ptr,
    size_t id_len,
    double factor
);
int32_t misarin_bridge_viewport3d_reset(
    uint8_t const* id_ptr,
    size_t id_len
);
int32_t misarin_bridge_viewport3d_resize(
    uint8_t const* id_ptr,
    size_t id_len,
    uint32_t width,
    uint32_t height
);
int32_t misarin_bridge_viewport3d_pointer(
    uint8_t const* id_ptr,
    size_t id_len,
    uint32_t phase,
    double u,
    double v,
    uint32_t button,
    uint32_t modifiers
);
}

class Viewport3dItem final : public QQuickPaintedItem {
public:
    static constexpr double kOrbitDegPerDip = 0.45;

    explicit Viewport3dItem(Actions actions, QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent), m_actions(std::move(actions)) {
        setAcceptedMouseButtons(Qt::LeftButton | Qt::RightButton | Qt::MiddleButton);
        setAcceptTouchEvents(true);
        setAntialiasing(true);
        setOpaquePainting(true);
        setClip(true);
        UpdateCursor();

        m_liveTimer = new QTimer(this);
        m_liveTimer->setInterval(16);
        QObject::connect(m_liveTimer, &QTimer::timeout, this, [this]() {
            if (!isVisible() || m_viewportId.empty()) return;
            PollAndUpdate(false);
        });
        m_liveTimer->start();
    }

    void ApplyProps(bool dark, std::string nextId, int64_t nextPropRev, bool nextSixView) {
        bool darkChanged = (dark != m_isDark);
        bool idChanged = (nextId != m_viewportId);
        bool propRevChanged = (nextPropRev != m_lastPropRev);
        bool sixChanged = (nextSixView != m_sixView);

        m_isDark = dark;
        if (idChanged) {
            m_viewportId = std::move(nextId);
            m_fetchedBridgeRev = 0;
            m_srcW = 0;
            m_srcH = 0;
            m_lastNotifiedW = 0;
            m_lastNotifiedH = 0;
        }
        m_lastPropRev = nextPropRev;
        m_sixView = nextSixView;

        UpdateCursor();
        if (idChanged) {
            NotifyResize();
        }
        bool updated = PollAndUpdate(idChanged || propRevChanged);
        if (!updated && (darkChanged || sixChanged || idChanged)) {
            update();
        }
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const vw = width();
        double const vh = height();
        if (vw <= 1.0 || vh <= 1.0) return;

        // 1. Neutral dark / light backdrop
        QColor bg = m_isDark ? QColor(0x1E, 0x1F, 0x23) : QColor(0xE8, 0xEA, 0xEE);
        painter->fillRect(QRectF(0.0, 0.0, vw, vh), bg);

        QRectF fitRect(0.0, 0.0, vw, vh);
        size_t expectedBytes = static_cast<size_t>(m_srcW) * static_cast<size_t>(m_srcH) * 4u;
        if (m_srcW > 0 && m_srcH > 0 && m_bgraScratch.size() >= expectedBytes) {
            double fw = static_cast<double>(m_srcW);
            double fh = static_cast<double>(m_srcH);
            double scale = std::min(vw / fw, vh / fh);
            double dw = std::max(1.0, fw * scale);
            double dh = std::max(1.0, fh * scale);
            double dx = (vw - dw) * 0.5;
            double dy = (vh - dh) * 0.5;
            fitRect = QRectF(dx, dy, dw, dh);

            // Subtle checkerboard behind transparent 3D background
            painter->save();
            painter->setClipRect(fitRect);
            constexpr double kTile = 8.0;
            int chkA = m_isDark ? 42 : 218;
            int chkB = m_isDark ? 34 : 236;
            painter->fillRect(fitRect, QColor(chkB, chkB, chkB));
            QColor tileColorA(chkA, chkA, chkA);
            int col0 = static_cast<int>(std::floor(fitRect.left() / kTile));
            int col1 = static_cast<int>(std::ceil(fitRect.right() / kTile));
            int row0 = static_cast<int>(std::floor(fitRect.top() / kTile));
            int row1 = static_cast<int>(std::ceil(fitRect.bottom() / kTile));
            for (int r = row0; r < row1; ++r) {
                for (int c = col0; c < col1; ++c) {
                    if (((r + c) & 1) == 0) {
                        painter->fillRect(QRectF(c * kTile, r * kTile, kTile, kTile), tileColorA);
                    }
                }
            }

            // Zero-copy premultiplied BGRA8888 (`Format_ARGB32_Premultiplied` on little-endian)
            painter->setRenderHint(QPainter::SmoothPixmapTransform, false);
            QImage frame(
                m_bgraScratch.data(),
                static_cast<int>(m_srcW),
                static_cast<int>(m_srcH),
                static_cast<int>(m_srcW * 4u),
                QImage::Format_ARGB32_Premultiplied
            );
            painter->drawImage(fitRect, frame);
            painter->restore();
        }

        // 2. Optional 2x3 six-view translucent corner badges aligned to `bedrock_renderer.rs` order:
        //    row 0: [正, 底], row 1: [背, 左], row 2: [顶, 右]
        if (m_sixView && fitRect.width() > 24.0 && fitRect.height() > 24.0) {
            static char const* const kLabels[6] = {
                "\xE6\xAD\xA3", // 正 (Front)
                "\xE5\xBA\x95", // 底 (Bottom)
                "\xE8\x83\x8C", // 背 (Back)
                "\xE5\xB7\xA6", // 左 (Left)
                "\xE9\xA1\xB6", // 顶 (Top)
                "\xE5\x8F\xB3", // 右 (Right)
            };
            painter->setRenderHint(QPainter::Antialiasing, true);
            QFont font = painter->font();
            font.setPixelSize(11);
            font.setWeight(QFont::DemiBold);
            painter->setFont(font);
            QFontMetricsF fm(font);

            double cellW = fitRect.width() / 2.0;
            double cellH = fitRect.height() / 3.0;
            QColor pillBg(18, 20, 26, 184);
            QColor pillBorder(255, 255, 255, 44);
            QColor pillFg(255, 255, 255, 242);

            for (int idx = 0; idx < 6; ++idx) {
                int col = idx % 2;
                int row = idx / 2;
                QString txt = QString::fromUtf8(kLabels[idx]);
                double tw = fm.horizontalAdvance(txt);
                double th = fm.height();
                double pw = tw + 10.0;
                double ph = th + 2.0;
                double px = fitRect.left() + col * cellW + 5.0;
                double py = fitRect.top() + row * cellH + 5.0;

                QRectF pillRect(px, py, pw, ph);
                painter->setPen(QPen(pillBorder, 1.0));
                painter->setBrush(pillBg);
                painter->drawRoundedRect(pillRect, 4.0, 4.0);

                painter->setPen(pillFg);
                painter->drawText(pillRect, Qt::AlignCenter, txt);
            }
        }
    }

protected:
    void geometryChange(QRectF const& newGeometry, QRectF const& oldGeometry) override {
        QQuickPaintedItem::geometryChange(newGeometry, oldGeometry);
        if (newGeometry.size() != oldGeometry.size()) {
            NotifyResize();
            update();
        }
    }

    void itemChange(ItemChange change, ItemChangeData const& value) override {
        QQuickPaintedItem::itemChange(change, value);
        if (change == ItemSceneChange || change == ItemDevicePixelRatioHasChanged) {
            NotifyResize();
            PollAndUpdate(false);
        }
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event) {
            QQuickPaintedItem::mousePressEvent(event);
            return;
        }
        bool isLeft = (event->button() == Qt::LeftButton);
        bool isPanBtn = (event->button() == Qt::RightButton || event->button() == Qt::MiddleButton);
        uint32_t mods = ModifierMask(event->modifiers());
        bool isRollTrigger = !m_sixView && isLeft && (mods & 4u) != 0;
        bool isPanTrigger = !m_sixView && (isPanBtn || (isLeft && (mods & 1u) != 0));
        if (!isRollTrigger && !isPanTrigger && !isLeft) {
            QQuickPaintedItem::mousePressEvent(event);
            return;
        }
        QPointF pos = event->position();
        if (isRollTrigger) {
            m_pointerCaptured = false;
            m_isDragging = false;
            m_isPanning = false;
            m_isRolling = true;
            m_lastRollAngleRad = std::atan2(pos.y() - height() * 0.5, pos.x() - width() * 0.5);
            UpdateCursor();
            event->accept();
            return;
        }
        if (isPanTrigger) {
            m_pointerCaptured = false;
            m_isDragging = false;
            m_isRolling = false;
            m_isPanning = true;
            m_lastPtrPos = pos;
            UpdateCursor();
            event->accept();
            return;
        }
        double u = 0.5;
        double v = 0.5;
        ComputeNormalizedUV(pos, u, v);
        if (!m_sixView && !m_viewportId.empty()) {
            if (misarin_bridge_viewport3d_pointer(IdPtr(), IdLen(), 0u, u, v, 0u, mods) != 0) {
                m_pointerCaptured = true;
                m_isDragging = false;
                m_isPanning = false;
                m_isRolling = false;
                m_lastPtrPos = pos;
                m_lastPtrU = u;
                m_lastPtrV = v;
                PollAndUpdate(false);
                UpdateCursor();
                event->accept();
                return;
            }
        }
        m_pointerCaptured = false;
        m_isPanning = false;
        m_isRolling = false;
        m_isDragging = true;
        m_lastPtrPos = pos;
        UpdateCursor();
        event->accept();
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event) {
            QQuickPaintedItem::mouseMoveEvent(event);
            return;
        }
        if (m_isRolling) {
            QPointF pos = event->position();
            double angle = std::atan2(pos.y() - height() * 0.5, pos.x() - width() * 0.5);
            double dRad = WrapAngleRad(angle - m_lastRollAngleRad);
            m_lastRollAngleRad = angle;
            if (!m_sixView && !m_viewportId.empty() && std::fabs(dRad) > 1e-5) {
                constexpr double kRadToDeg = 57.29577951308232;
                if (misarin_bridge_viewport3d_roll(IdPtr(), IdLen(), dRad * kRadToDeg) != 0) {
                    PollAndUpdate(false);
                }
            }
            event->accept();
            return;
        }
        if (m_isPanning) {
            QPointF pos = event->position();
            double dx = pos.x() - m_lastPtrPos.x();
            double dy = pos.y() - m_lastPtrPos.y();
            m_lastPtrPos = pos;
            if (!m_sixView
                && !m_viewportId.empty()
                && (std::fabs(dx) > 1e-6 || std::fabs(dy) > 1e-6)) {
                double dw = 1.0;
                double dh = 1.0;
                ComputeDrawSize(dw, dh);
                if (misarin_bridge_viewport3d_pan(
                        IdPtr(),
                        IdLen(),
                        dx / dw,
                        dy / dh
                    ) != 0) {
                    PollAndUpdate(false);
                }
            }
            event->accept();
            return;
        }
        if (m_pointerCaptured) {
            QPointF pos = event->position();
            double u = 0.5;
            double v = 0.5;
            ComputeNormalizedUV(pos, u, v);
            m_lastPtrPos = pos;
            m_lastPtrU = u;
            m_lastPtrV = v;
            uint32_t mods = ModifierMask(event->modifiers());
            if (!m_viewportId.empty()) {
                if (misarin_bridge_viewport3d_pointer(IdPtr(), IdLen(), 1u, u, v, 0u, mods) != 0) {
                    PollAndUpdate(false);
                }
            }
            event->accept();
            return;
        }
        if (!m_isDragging) {
            QQuickPaintedItem::mouseMoveEvent(event);
            return;
        }
        QPointF pos = event->position();
        double dx = pos.x() - m_lastPtrPos.x();
        double dy = pos.y() - m_lastPtrPos.y();
        m_lastPtrPos = pos;
        if (!m_sixView
            && !m_viewportId.empty()
            && (std::fabs(dx) > 1e-6 || std::fabs(dy) > 1e-6)) {
            if (misarin_bridge_viewport3d_orbit(
                    IdPtr(),
                    IdLen(),
                    dx * kOrbitDegPerDip,
                    dy * kOrbitDegPerDip
                ) != 0) {
                PollAndUpdate(false);
            }
        }
        event->accept();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event) {
            QQuickPaintedItem::mouseReleaseEvent(event);
            return;
        }
        if (m_isRolling) {
            m_isRolling = false;
            UpdateCursor();
            event->accept();
            return;
        }
        if (m_isPanning) {
            m_isPanning = false;
            UpdateCursor();
            event->accept();
            return;
        }
        if (m_pointerCaptured) {
            QPointF pos = event->position();
            double u = 0.5;
            double v = 0.5;
            ComputeNormalizedUV(pos, u, v);
            m_lastPtrU = u;
            m_lastPtrV = v;
            uint32_t mods = ModifierMask(event->modifiers());
            m_pointerCaptured = false;
            if (!m_viewportId.empty()) {
                if (misarin_bridge_viewport3d_pointer(IdPtr(), IdLen(), 2u, u, v, 0u, mods) != 0) {
                    PollAndUpdate(false);
                }
            }
            UpdateCursor();
            event->accept();
            return;
        }
        if (!m_isDragging) {
            QQuickPaintedItem::mouseReleaseEvent(event);
            return;
        }
        m_isDragging = false;
        UpdateCursor();
        event->accept();
    }

    void mouseUngrabEvent() override {
        if (m_pointerCaptured) {
            m_pointerCaptured = false;
            if (!m_viewportId.empty()) {
                if (misarin_bridge_viewport3d_pointer(
                        IdPtr(), IdLen(), 3u, m_lastPtrU, m_lastPtrV, 0u, 0u
                    ) != 0) {
                    PollAndUpdate(false);
                }
            }
        }
        m_isDragging = false;
        m_isPanning = false;
        m_isRolling = false;
        m_multiTouchActive = false;
        UpdateCursor();
        QQuickPaintedItem::mouseUngrabEvent();
    }

    void touchEvent(QTouchEvent* event) override {
        if (!event) return;
        if (event->type() == QEvent::TouchCancel || event->type() == QEvent::TouchEnd) {
            m_multiTouchActive = false;
            event->ignore();
            return;
        }
        std::vector<QPointF> active;
        for (auto const& pt : event->points()) {
            if (pt.state() != QEventPoint::State::Released) {
                active.push_back(pt.position());
            }
        }
        if (active.size() < 2) {
            m_multiTouchActive = false;
            event->ignore();
            return;
        }
        QPointF const& a = active[0];
        QPointF const& b = active[1];
        double cx = (a.x() + b.x()) * 0.5;
        double cy = (a.y() + b.y()) * 0.5;
        double dist = std::hypot(b.x() - a.x(), b.y() - a.y());
        double angle = std::atan2(b.y() - a.y(), b.x() - a.x());
        if (!m_multiTouchActive) {
            if (m_pointerCaptured && !m_viewportId.empty()) {
                misarin_bridge_viewport3d_pointer(
                    IdPtr(), IdLen(), 3u, m_lastPtrU, m_lastPtrV, 0u, 0u
                );
            }
            m_pointerCaptured = false;
            m_isDragging = false;
            m_isPanning = false;
            m_isRolling = false;
            m_prevTouchCx = cx;
            m_prevTouchCy = cy;
            m_prevTouchDist = dist;
            m_prevTouchAngle = angle;
            m_multiTouchActive = true;
            event->accept();
            return;
        }
        double dx = cx - m_prevTouchCx;
        double dy = cy - m_prevTouchCy;
        double dAngleRad = WrapAngleRad(angle - m_prevTouchAngle);
        double factor = (m_prevTouchDist > 4.0 && dist > 4.0) ? (dist / m_prevTouchDist) : 1.0;
        m_prevTouchCx = cx;
        m_prevTouchCy = cy;
        m_prevTouchDist = dist;
        m_prevTouchAngle = angle;

        bool changed = false;
        if (!m_viewportId.empty()) {
            if (std::fabs(factor - 1.0) > 1e-4) {
                changed |= (misarin_bridge_viewport3d_zoom(IdPtr(), IdLen(), factor) != 0);
            }
            if (!m_sixView && (std::fabs(dx) > 1e-4 || std::fabs(dy) > 1e-4)) {
                double dw = 1.0;
                double dh = 1.0;
                ComputeDrawSize(dw, dh);
                changed |= (misarin_bridge_viewport3d_pan(IdPtr(), IdLen(), dx / dw, dy / dh) != 0);
            }
            if (!m_sixView && std::fabs(dAngleRad) > 1e-4) {
                constexpr double kRadToDeg = 57.29577951308232;
                changed |= (misarin_bridge_viewport3d_roll(IdPtr(), IdLen(), dAngleRad * kRadToDeg) != 0);
            }
        }
        if (changed) {
            PollAndUpdate(false);
        }
        event->accept();
    }

    void wheelEvent(QWheelEvent* event) override {
        if (!event || m_viewportId.empty()) {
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
        if (misarin_bridge_viewport3d_zoom(IdPtr(), IdLen(), factor) != 0) {
            PollAndUpdate(false);
        }
        event->accept();
    }

    void mouseDoubleClickEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickPaintedItem::mouseDoubleClickEvent(event);
            return;
        }
        if (!m_sixView && !m_viewportId.empty()) {
            QPointF pos = event->position();
            double u = 0.5;
            double v = 0.5;
            ComputeNormalizedUV(pos, u, v);
            uint32_t mods = ModifierMask(event->modifiers());
            if (misarin_bridge_viewport3d_pointer(IdPtr(), IdLen(), 0u, u, v, 0u, mods) != 0) {
                m_pointerCaptured = true;
                m_isDragging = false;
                m_lastPtrPos = pos;
                m_lastPtrU = u;
                m_lastPtrV = v;
                PollAndUpdate(false);
                UpdateCursor();
                event->accept();
                return;
            }
        }
        m_pointerCaptured = false;
        m_isDragging = false;
        UpdateCursor();
        if (!m_viewportId.empty()) {
            if (misarin_bridge_viewport3d_reset(IdPtr(), IdLen()) != 0) {
                PollAndUpdate(false);
            }
        }
        if (m_actions.reset_camera) {
            m_actions.reset_camera();
        }
        event->accept();
    }

private:
    static double WrapAngleRad(double delta) {
        constexpr double kPi = 3.14159265358979323846;
        while (delta > kPi) delta -= 2.0 * kPi;
        while (delta < -kPi) delta += 2.0 * kPi;
        return delta;
    }

    static uint32_t ModifierMask(Qt::KeyboardModifiers mods) {
        uint32_t mask = 0u;
        if (mods.testFlag(Qt::ShiftModifier)) mask |= 1u;
        if (mods.testFlag(Qt::ControlModifier)) mask |= 2u;
        if (mods.testFlag(Qt::AltModifier)) mask |= 4u;
        if (mods.testFlag(Qt::MetaModifier)) mask |= 8u;
        return mask;
    }

    void ComputeDrawSize(double& outW, double& outH) const {
        double vw = std::max(1.0, width());
        double vh = std::max(1.0, height());
        if (m_srcW > 0 && m_srcH > 0) {
            double fw = static_cast<double>(m_srcW);
            double fh = static_cast<double>(m_srcH);
            double scale = std::min(vw / fw, vh / fh);
            outW = std::max(1.0, fw * scale);
            outH = std::max(1.0, fh * scale);
        } else {
            outW = vw;
            outH = vh;
        }
    }

    void ComputeNormalizedUV(QPointF const& pos, double& outU, double& outV) const {
        double vw = std::max(1.0, width());
        double vh = std::max(1.0, height());
        double dx = 0.0;
        double dy = 0.0;
        double dw = vw;
        double dh = vh;
        if (m_srcW > 0 && m_srcH > 0) {
            double fw = static_cast<double>(m_srcW);
            double fh = static_cast<double>(m_srcH);
            double scale = std::min(vw / fw, vh / fh);
            dw = std::max(1.0, fw * scale);
            dh = std::max(1.0, fh * scale);
            dx = (vw - dw) * 0.5;
            dy = (vh - dh) * 0.5;
        }
        outU = std::clamp((pos.x() - dx) / dw, 0.0, 1.0);
        outV = std::clamp((pos.y() - dy) / dh, 0.0, 1.0);
    }

    uint8_t const* IdPtr() const {
        return m_viewportId.empty() ? nullptr : reinterpret_cast<uint8_t const*>(m_viewportId.data());
    }

    size_t IdLen() const {
        return m_viewportId.size();
    }

    void UpdateCursor() {
        if (m_sixView) {
            setCursor(Qt::ArrowCursor);
        } else if (m_isDragging || m_isPanning || m_isRolling || m_pointerCaptured) {
            setCursor(Qt::ClosedHandCursor);
        } else {
            setCursor(Qt::OpenHandCursor);
        }
    }

    bool PollAndUpdate(bool force) {
        if (m_viewportId.empty()) {
            if (m_srcW > 0 || m_srcH > 0 || m_fetchedBridgeRev != 0) {
                m_srcW = 0;
                m_srcH = 0;
                m_fetchedBridgeRev = 0;
                update();
                return true;
            }
            return false;
        }

        uint64_t curRev = misarin_bridge_viewport3d_revision(IdPtr(), IdLen());
        if (!force && curRev == m_fetchedBridgeRev && (curRev == 0 || (m_srcW > 0 && m_srcH > 0))) {
            return false;
        }

        uint32_t w = 0;
        uint32_t h = 0;
        int32_t res = misarin_bridge_viewport3d_copy_bgra_premul(
            IdPtr(),
            IdLen(),
            m_bgraScratch.empty() ? nullptr : m_bgraScratch.data(),
            m_bgraScratch.size(),
            &w,
            &h
        );
        if (res < 0) {
            size_t required = static_cast<size_t>(-res);
            if (required > 0) {
                m_bgraScratch.resize(required);
                res = misarin_bridge_viewport3d_copy_bgra_premul(
                    IdPtr(),
                    IdLen(),
                    m_bgraScratch.data(),
                    m_bgraScratch.size(),
                    &w,
                    &h
                );
            }
        }

        if (res > 0 && w > 0 && h > 0) {
            size_t byteCount = static_cast<size_t>(w) * static_cast<size_t>(h) * 4u;
            if (m_bgraScratch.size() >= byteCount) {
                m_srcW = w;
                m_srcH = h;
                m_fetchedBridgeRev = curRev;
                update();
                return true;
            }
        }

        m_fetchedBridgeRev = curRev;
        return false;
    }

    void NotifyResize() {
        double vw = width();
        double vh = height();
        if (m_viewportId.empty() || vw <= 1.0 || vh <= 1.0) {
            return;
        }
        double dpr = 1.0;
        if (QQuickWindow* win = window()) {
            double r = win->effectiveDevicePixelRatio();
            if (std::isfinite(r) && r > 0.0) {
                dpr = std::clamp(r, 1.0, 3.0);
            }
        }
        uint32_t pw = static_cast<uint32_t>(std::clamp<long>(std::lround(vw * dpr), 64L, 1600L));
        uint32_t ph = static_cast<uint32_t>(std::clamp<long>(std::lround(vh * dpr), 64L, 1600L));
        if (pw == m_lastNotifiedW && ph == m_lastNotifiedH) {
            return;
        }
        m_lastNotifiedW = pw;
        m_lastNotifiedH = ph;
        if (misarin_bridge_viewport3d_resize(IdPtr(), IdLen(), pw, ph) != 0) {
            PollAndUpdate(false);
        }
    }

    Actions m_actions;
    std::string m_viewportId;
    uint64_t m_fetchedBridgeRev = 0;
    int64_t m_lastPropRev = -1;
    bool m_sixView = false;
    bool m_isDark = true;

    uint32_t m_srcW = 0;
    uint32_t m_srcH = 0;
    std::vector<uint8_t> m_bgraScratch;

    uint32_t m_lastNotifiedW = 0;
    uint32_t m_lastNotifiedH = 0;

    bool m_isDragging = false;
    bool m_isPanning = false;
    bool m_isRolling = false;
    bool m_pointerCaptured = false;
    QPointF m_lastPtrPos;
    double m_lastPtrU = 0.5;
    double m_lastPtrV = 0.5;
    double m_lastRollAngleRad = 0.0;
    bool m_multiTouchActive = false;
    double m_prevTouchCx = 0.0;
    double m_prevTouchCy = 0.0;
    double m_prevTouchDist = 0.0;
    double m_prevTouchAngle = 0.0;
    QPointer<QTimer> m_liveTimer;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    auto* item = new Viewport3dItem(actions);
    QPointer<Viewport3dItem> weak(item);

    bern::Reactive::Run([weak, props, theme]() {
        bool dark = theme.is_dark();
        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        std::string nextId = bern::Utf8(props.viewport_id());
        int64_t nextPropRev = props.revision();
        bool nextSixView = props.six_view();
        if (!weak) return;
        weak->ApplyProps(dark, std::move(nextId), nextPropRev, nextSixView);
    });

    return item;
}
