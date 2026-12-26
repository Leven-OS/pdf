// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#include "renderer.h"

namespace {
// Inverts lightness keeping hue; paper is not fully black
QRgb darkPixel(QRgb b)
{
    const int r = qRed(b), g = qGreen(b), m = qBlue(b);
    const int offset = 255 - std::max({r, g, m}) - std::min({r, g, m});
    const auto z = [=](int c) { return 30 + (c + offset) * 210 / 255; };
    return qRgb(z(r), z(g), z(m));
}

struct Interruption {
    const std::atomic<quint64> *cancel;
    quint64 id;
    bool yes() const { return *cancel == id; }
};
bool interrupt(const QVariant &v)
{
    return static_cast<const Interruption *>(v.value<void *>())->yes();
}
}

QColor Renderer::paperApp(bool dark_ones)
{
    const QColor white(Qt::white);
    return dark_ones ? QColor(darkPixel(white.rgb())) : white;
}

void Renderer::forget()
{
    m_doc.reset();
    m_originSource.reset();
}

void Renderer::draw(const SourcePtr &sourceRef, const Assignment &z)
{
    Interruption p{&cancel, z.id};
    if (p.yes())
        return Q_EMIT done(z.id, {}, true);
    if (m_originSource != sourceRef) {
        m_doc = openPoppler(*sourceRef);
        if (m_doc && m_doc->isLocked())
            m_doc.reset();
        m_originSource = sourceRef;
    }
    const auto side = m_doc ? m_doc->page(z.side) : nullptr;
    if (!side)
        return Q_EMIT done(z.id, {}, false);
    QSizeF body = side->pageSizeF();
    if (z.turn_angle % 2)
        body.transpose();
    const double dx = 72.0 * z.whole_word.width() / qMax(1.0, body.width()), dy = 72.0 * z.whole_word.height() / qMax(1.0, body.height());
    QImage o = side->renderToImage(dx, dy, z.cutout.x(), z.cutout.y(), z.cutout.width(), z.cutout.height(), Poppler::Page::Rotation(z.turn_angle), nullptr, nullptr, interrupt,
                                     QVariant::fromValue(static_cast<void *>(&p)));
    if (p.yes())
        return Q_EMIT done(z.id, {}, true);
    o.convertTo(QImage::Format_RGB32);
    if (z.dark_ones)
        for (int y = 0; y < o.height(); ++y) {
            auto *r = reinterpret_cast<QRgb *>(o.scanLine(y));
            std::transform(r, r + o.width(), r, darkPixel);
        }
    Q_EMIT done(z.id, o, false);
}
