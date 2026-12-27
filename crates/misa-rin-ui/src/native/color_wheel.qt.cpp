// Co-located Qt 6 Quick native professional HSV Color Wheel + inscribed SV square (`id: color_wheel`).
//
// Features:
// - CPU-generated high-DPI (2x oversampled) anti-aliased HSV outer Hue ring and inscribed
//   Saturation/Value square cached as `QImage::Format_ARGB32_Premultiplied`.
// - Direct low-latency drag updates via `misarin_bridge_set_hsv(h, s, v)`.
// - Synchronized bottom-left overlapping primary / secondary color swatches; clicking the
//   swatches or right-clicking anywhere on the wheel invokes `actions.swap_colors`.
//
// Compiled inside `namespace bern::qt::native_color_wheel`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

extern "C" {
int32_t misarin_bridge_set_hsv(double h, double s, double v);
}

class ColorWheelItem final : public QQuickPaintedItem {
public:
    enum class DragTarget { None, HueRing, SvSquare };

    struct Geometry {
        double cx = 90.0;
        double cy = 92.0;
        double outerR = 84.0;
        double innerR = 66.0;
        double ringW = 18.0;
        double svLeft = 47.0;
        double svTop = 49.0;
        double svSide = 86.0;

        double swSize = 14.0;
        double fgX = 6.0;
        double fgY = 158.0;
        double bgX = 14.0;
        double bgY = 164.0;
        QRectF swatchHitRect;
    };

    explicit ColorWheelItem(Actions actions, QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent), m_actions(std::move(actions)) {
        setAcceptedMouseButtons(Qt::LeftButton | Qt::RightButton);
        setKeepMouseGrab(true);
        setKeepTouchGrab(true);
        setAcceptHoverEvents(true);
        setAntialiasing(true);
        setOpaquePainting(false);
        setClip(true);
        setImplicitWidth(180.0);
        setImplicitHeight(184.0);
    }

    void ApplyProps(bool dark, double h, double s, double v, int64_t primaryArgb, int64_t secondaryArgb) {
        bool changed = (dark != m_isDark);
        m_isDark = dark;

        uint32_t nextPrimary = static_cast<uint32_t>(primaryArgb);
        uint32_t nextSecondary = static_cast<uint32_t>(secondaryArgb);
        if (nextPrimary != m_primaryArgb || nextSecondary != m_secondaryArgb) {
            m_primaryArgb = nextPrimary;
            m_secondaryArgb = nextSecondary;
            changed = true;
        }

        if (m_dragTarget == DragTarget::None) {
            double nh = std::isfinite(h) ? WrapDeg(h) : m_hue;
            double ns = std::isfinite(s) ? std::clamp(s, 0.0, 1.0) : m_saturation;
            double nv = std::isfinite(v) ? std::clamp(v, 0.0, 1.0) : m_value;
            if (std::fabs(nh - m_hue) > 1e-4
                || std::fabs(ns - m_saturation) > 1e-4
                || std::fabs(nv - m_value) > 1e-4) {
                m_hue = nh;
                m_saturation = ns;
                m_value = nv;
                changed = true;
            }
        }

        if (changed) {
            update();
        }
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const w = width();
        double const h = height();
        if (w <= 4.0 || h <= 4.0) return;

        painter->setRenderHint(QPainter::Antialiasing, true);
        painter->setRenderHint(QPainter::SmoothPixmapTransform, true);

        Geometry g = ComputeGeometry(w, h);
        double dpr = 2.0;
        if (QQuickWindow* win = window()) {
            double r = win->effectiveDevicePixelRatio();
            if (std::isfinite(r) && r > 0.0) {
                dpr = std::clamp(std::max(2.0, r), 2.0, 3.0);
            }
        }

        EnsureRingImage(g.outerR, g.innerR, dpr);
        EnsureSvImage(g.svSide, dpr);

        // 1. High-DPI anti-aliased 360-degree rainbow Hue ring
        if (!m_ringImage.isNull()) {
            double logicalSide = static_cast<double>(m_ringImage.width()) / m_ringScale;
            QRectF ringRect(
                g.cx - logicalSide * 0.5,
                g.cy - logicalSide * 0.5,
                logicalSide,
                logicalSide
            );
            painter->drawImage(ringRect, m_ringImage);
        }

        // Subtle outer & inner ring hairlines
        painter->setBrush(Qt::NoBrush);
        painter->setPen(QPen(QColor(255, 255, 255, m_isDark ? 20 : 36), 1.0));
        painter->drawEllipse(QPointF(g.cx, g.cy), g.outerR, g.outerR);
        painter->setPen(QPen(QColor(0, 0, 0, m_isDark ? 115 : 46), 1.0));
        painter->drawEllipse(QPointF(g.cx, g.cy), g.innerR, g.innerR);

        // 2. Inscribed SV square
        QRectF svRect(g.svLeft, g.svTop, g.svSide, g.svSide);
        if (!m_svImage.isNull()) {
            painter->drawImage(svRect, m_svImage);
        }
        painter->setBrush(Qt::NoBrush);
        painter->setPen(QPen(QColor(255, 255, 255, m_isDark ? 41 : 61), 1.0));
        painter->drawRect(svRect.adjusted(0.5, 0.5, -0.5, -0.5));

        // 3. Outer Hue Ring Cursor (dual contrast stroke)
        constexpr double kPi = 3.14159265358979323846;
        double hueRad = m_hue * kPi / 180.0;
        double rMid = (g.innerR + g.outerR) * 0.5;
        double hx = g.cx + std::cos(hueRad) * rMid;
        double hy = g.cy + std::sin(hueRad) * rMid;
        double hr = 1.0, hg = 0.0, hb = 0.0;
        HsvToRgb(m_hue, 1.0, 1.0, hr, hg, hb);
        DrawDualCursor(painter, hx, hy, std::max(5.5, g.ringW * 0.42), hr, hg, hb);

        // 4. Central SV Square Cursor (dual contrast stroke)
        double sx = g.svLeft + m_saturation * g.svSide;
        double sy = g.svTop + (1.0 - m_value) * g.svSide;
        double cr = 0.0, cg = 0.0, cb = 0.0;
        HsvToRgb(m_hue, m_saturation, m_value, cr, cg, cb);
        DrawDualCursor(painter, sx, sy, 5.5, cr, cg, cb);

        // 5. Bottom-left overlapping foreground / background swatches (click to swap)
        QColor activeColor = QColor::fromRgbF(
            static_cast<float>(cr),
            static_cast<float>(cg),
            static_cast<float>(cb)
        );
        QColor fgColor = (m_dragTarget != DragTarget::None || m_primaryArgb == 0)
            ? activeColor
            : ArgbToColor(m_primaryArgb);
        QColor bgColor = ArgbToColor(m_secondaryArgb);

        QColor borderOuter = m_isDark ? QColor(0, 0, 0, 184) : QColor(0, 0, 0, 90);
        QColor borderInner = m_hoverSwatch ? QColor(255, 255, 255, 250) : QColor(255, 255, 255, 199);

        painter->setRenderHint(QPainter::Antialiasing, false);
        auto drawSwatch = [&](double x, double y, QColor const& fill) {
            QRectF r(x, y, g.swSize, g.swSize);
            painter->fillRect(r, fill);
            painter->setBrush(Qt::NoBrush);
            painter->setPen(QPen(borderOuter, 2.0));
            painter->drawRect(r);
            painter->setPen(QPen(borderInner, 1.0));
            painter->drawRect(r.adjusted(0.5, 0.5, -0.5, -0.5));
        };
        drawSwatch(g.bgX, g.bgY, bgColor);
        drawSwatch(g.fgX, g.fgY, fgColor);
    }

protected:
    void hoverMoveEvent(QHoverEvent* event) override {
        if (!event) return;
        Geometry g = ComputeGeometry(width(), height());
        bool overSwatch = g.swatchHitRect.contains(event->position());
        if (overSwatch != m_hoverSwatch) {
            m_hoverSwatch = overSwatch;
            setCursor(m_hoverSwatch ? Qt::PointingHandCursor : Qt::ArrowCursor);
            update();
        }
    }

    void hoverLeaveEvent(QHoverEvent* event) override {
        (void)event;
        if (m_hoverSwatch) {
            m_hoverSwatch = false;
            setCursor(Qt::ArrowCursor);
            update();
        }
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event) return;
        QPointF pos = event->position();
        Geometry g = ComputeGeometry(width(), height());

        if (event->button() == Qt::RightButton
            || (event->button() == Qt::LeftButton && g.swatchHitRect.contains(pos))) {
            if (m_actions.swap_colors) {
                m_actions.swap_colors();
            }
            event->accept();
            return;
        }
        if (event->button() != Qt::LeftButton) {
            QQuickPaintedItem::mousePressEvent(event);
            return;
        }

        if (ApplyPointer(pos.x(), pos.y(), true)) {
            update();
        }
        event->accept();
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event || m_dragTarget == DragTarget::None) {
            QQuickPaintedItem::mouseMoveEvent(event);
            return;
        }
        QPointF pos = event->position();
        if (ApplyPointer(pos.x(), pos.y(), false)) {
            update();
        }
        event->accept();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickPaintedItem::mouseReleaseEvent(event);
            return;
        }
        m_dragTarget = DragTarget::None;
        update();
        event->accept();
    }

    void mouseUngrabEvent() override {
        m_dragTarget = DragTarget::None;
        update();
        QQuickPaintedItem::mouseUngrabEvent();
    }

private:
    static double WrapDeg(double deg) {
        double h = std::fmod(deg, 360.0);
        if (h < 0.0) h += 360.0;
        return h;
    }

    static void HsvToRgb(double hDeg, double s, double v, double& rOut, double& gOut, double& bOut) {
        double h = WrapDeg(hDeg);
        double sc = std::clamp(s, 0.0, 1.0);
        double vc = std::clamp(v, 0.0, 1.0);
        double c = vc * sc;
        double x = c * (1.0 - std::fabs(std::fmod(h / 60.0, 2.0) - 1.0));
        double m = vc - c;
        double r1 = 0.0, g1 = 0.0, b1 = 0.0;
        if (h < 60.0) { r1 = c; g1 = x; }
        else if (h < 120.0) { r1 = x; g1 = c; }
        else if (h < 180.0) { g1 = c; b1 = x; }
        else if (h < 240.0) { g1 = x; b1 = c; }
        else if (h < 300.0) { r1 = x; b1 = c; }
        else { r1 = c; b1 = x; }
        rOut = r1 + m;
        gOut = g1 + m;
        bOut = b1 + m;
    }

    static QColor ArgbToColor(uint32_t argb) {
        int r = static_cast<int>((argb >> 16) & 0xFFu);
        int g = static_cast<int>((argb >> 8) & 0xFFu);
        int b = static_cast<int>(argb & 0xFFu);
        return QColor(r, g, b, 255);
    }

    static Geometry ComputeGeometry(double w, double h) {
        Geometry g;
        double minSide = std::min(w, h);
        double diam = std::clamp(minSide - 12.0, 84.0, 168.0);
        g.outerR = diam * 0.5;
        g.ringW = std::clamp(diam * (18.0 / 168.0), 12.0, 18.0);
        g.innerR = std::max(24.0, g.outerR - g.ringW);
        double halfSv = std::floor(std::max(16.0, g.innerR - 5.0) * 0.7071067811865475);
        g.cx = w * 0.5;
        g.cy = h * 0.5;
        g.svLeft = g.cx - halfSv;
        g.svTop = g.cy - halfSv;
        g.svSide = halfSv * 2.0;

        g.swSize = std::clamp(std::round(minSide * 0.085), 13.0, 16.0);
        double swOffX = std::round(g.swSize * 0.56);
        double swOffY = std::round(g.swSize * 0.44);
        constexpr double swPad = 6.0;
        g.fgX = swPad;
        g.fgY = std::max(swPad, h - swPad - g.swSize - swOffY);
        g.bgX = g.fgX + swOffX;
        g.bgY = g.fgY + swOffY;
        g.swatchHitRect = QRectF(
            g.fgX - 3.0,
            g.fgY - 3.0,
            g.swSize + swOffX + 6.0,
            g.swSize + swOffY + 6.0
        );
        return g;
    }

    static void DrawDualCursor(QPainter* painter, double x, double y, double radius, double r, double g, double b) {
        painter->setBrush(QColor::fromRgbF(
            static_cast<float>(r),
            static_cast<float>(g),
            static_cast<float>(b)
        ));
        painter->setPen(QPen(QColor(13, 13, 18, 217), 3.2));
        painter->drawEllipse(QPointF(x, y), radius, radius);
        painter->setBrush(Qt::NoBrush);
        painter->setPen(QPen(QColor(255, 255, 255, 250), 1.6));
        painter->drawEllipse(QPointF(x, y), radius, radius);
    }

    void EnsureRingImage(double outerR, double innerR, double dpr) {
        int outerPx = std::max(16, static_cast<int>(std::lround(outerR * dpr)));
        int innerPx = std::max(8, static_cast<int>(std::lround(innerR * dpr)));
        int side = (outerPx + 2) * 2;
        if (!m_ringImage.isNull()
            && m_ringSidePx == side
            && m_ringOuterPx == outerPx
            && m_ringInnerPx == innerPx
            && std::fabs(m_ringScale - dpr) < 1e-4) {
            return;
        }

        QImage img(side, side, QImage::Format_ARGB32_Premultiplied);
        img.fill(Qt::transparent);

        double center = static_cast<double>(side) * 0.5;
        double rOut = static_cast<double>(outerPx);
        double rIn = static_cast<double>(innerPx);
        constexpr double kRadToDeg = 180.0 / 3.14159265358979323846;

        for (int y = 0; y < side; ++y) {
            uint32_t* row = reinterpret_cast<uint32_t*>(img.scanLine(y));
            double dy = (static_cast<double>(y) + 0.5) - center;
            for (int x = 0; x < side; ++x) {
                double dx = (static_cast<double>(x) + 0.5) - center;
                double dist = std::hypot(dx, dy);
                if (dist < rIn - 1.5 || dist > rOut + 1.5) continue;
                double outerCov = std::clamp(rOut + 0.5 - dist, 0.0, 1.0);
                double innerCov = std::clamp(dist - (rIn - 0.5), 0.0, 1.0);
                double a = outerCov * innerCov;
                if (a <= 0.0) continue;

                double deg = WrapDeg(std::atan2(dy, dx) * kRadToDeg);
                double r = 0.0, g = 0.0, b = 0.0;
                HsvToRgb(deg, 1.0, 1.0, r, g, b);
                uint32_t pa = static_cast<uint32_t>(std::clamp<long>(std::lround(a * 255.0), 0L, 255L));
                uint32_t pr = static_cast<uint32_t>(std::clamp<long>(std::lround(r * a * 255.0), 0L, 255L));
                uint32_t pg = static_cast<uint32_t>(std::clamp<long>(std::lround(g * a * 255.0), 0L, 255L));
                uint32_t pb = static_cast<uint32_t>(std::clamp<long>(std::lround(b * a * 255.0), 0L, 255L));
                row[x] = (pa << 24) | (pr << 16) | (pg << 8) | pb;
            }
        }

        m_ringImage = std::move(img);
        m_ringSidePx = side;
        m_ringOuterPx = outerPx;
        m_ringInnerPx = innerPx;
        m_ringScale = dpr;
    }

    void EnsureSvImage(double svSide, double dpr) {
        int side = std::max(16, static_cast<int>(std::lround(svSide * dpr)));
        if (!m_svImage.isNull()
            && m_svSidePx == side
            && std::fabs(m_svHue - m_hue) < 0.05) {
            return;
        }

        QImage img(side, side, QImage::Format_ARGB32_Premultiplied);
        double hr = 1.0, hg = 0.0, hb = 0.0;
        HsvToRgb(m_hue, 1.0, 1.0, hr, hg, hb);
        double denom = static_cast<double>(std::max(1, side - 1));

        for (int y = 0; y < side; ++y) {
            uint32_t* row = reinterpret_cast<uint32_t*>(img.scanLine(y));
            double v = 1.0 - (static_cast<double>(y) / denom);
            for (int x = 0; x < side; ++x) {
                double s = static_cast<double>(x) / denom;
                double r = ((1.0 - s) + s * hr) * v;
                double g = ((1.0 - s) + s * hg) * v;
                double b = ((1.0 - s) + s * hb) * v;
                uint32_t pr = static_cast<uint32_t>(std::clamp<long>(std::lround(r * 255.0), 0L, 255L));
                uint32_t pg = static_cast<uint32_t>(std::clamp<long>(std::lround(g * 255.0), 0L, 255L));
                uint32_t pb = static_cast<uint32_t>(std::clamp<long>(std::lround(b * 255.0), 0L, 255L));
                row[x] = 0xFF000000u | (pr << 16) | (pg << 8) | pb;
            }
        }

        m_svImage = std::move(img);
        m_svSidePx = side;
        m_svHue = m_hue;
    }

    bool ApplyPointer(double px, double py, bool isDown) {
        Geometry g = ComputeGeometry(width(), height());
        if (isDown) {
            if (px >= g.svLeft - 4.0 && px <= g.svLeft + g.svSide + 4.0
                && py >= g.svTop - 4.0 && py <= g.svTop + g.svSide + 4.0) {
                m_dragTarget = DragTarget::SvSquare;
            } else {
                double dist = std::hypot(px - g.cx, py - g.cy);
                if (dist >= g.innerR - 6.0 && dist <= g.outerR + 10.0) {
                    m_dragTarget = DragTarget::HueRing;
                } else {
                    m_dragTarget = DragTarget::None;
                    return false;
                }
            }
        }
        if (m_dragTarget == DragTarget::HueRing) {
            constexpr double kRadToDeg = 180.0 / 3.14159265358979323846;
            m_hue = WrapDeg(std::atan2(py - g.cy, px - g.cx) * kRadToDeg);
            misarin_bridge_set_hsv(m_hue, m_saturation, m_value);
            return true;
        }
        if (m_dragTarget == DragTarget::SvSquare) {
            m_saturation = std::clamp((px - g.svLeft) / std::max(1.0, g.svSide), 0.0, 1.0);
            m_value = 1.0 - std::clamp((py - g.svTop) / std::max(1.0, g.svSide), 0.0, 1.0);
            misarin_bridge_set_hsv(m_hue, m_saturation, m_value);
            return true;
        }
        return false;
    }

    Actions m_actions;
    double m_hue = 346.0;
    double m_saturation = 0.67;
    double m_value = 0.91;
    uint32_t m_primaryArgb = 0xFFE84C6Fu;
    uint32_t m_secondaryArgb = 0xFFFFFFFFu;
    bool m_isDark = true;
    bool m_hoverSwatch = false;

    DragTarget m_dragTarget = DragTarget::None;

    QImage m_ringImage;
    int m_ringSidePx = 0;
    int m_ringOuterPx = 0;
    int m_ringInnerPx = 0;
    double m_ringScale = 0.0;

    QImage m_svImage;
    int m_svSidePx = 0;
    double m_svHue = -999.0;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    auto* item = new ColorWheelItem(actions);
    QPointer<ColorWheelItem> weak(item);

    bern::Reactive::Run([weak, props, theme]() {
        bool dark = theme.is_dark();
        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        double h = props.hue();
        double s = props.saturation();
        double v = props.value();
        int64_t primaryRgb = props.primary_rgb();
        int64_t secondaryRgb = props.secondary_rgb();
        (void)props.dark_brightness();
        if (!weak) return;
        weak->ApplyProps(dark, h, s, v, primaryRgb, secondaryRgb);
    });

    return item;
}
