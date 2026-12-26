// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#include "view-display.h"
#include <QGuiApplication>
#include <QQuickWindow>
#include <QSGImageNode>
#include <QSGRectangleNode>
#include <QStyleHints>
#include <cmath>

namespace {
// Layer with page images; textures kept by image number, nodes rebuilt every frame
class Root : public QSGNode
{
public:
    QHash<quint64, QSGTexture *> textures;
    ~Root() override { qDeleteAll(textures); }
    void emptyOut()
    {
        while (auto *d = firstChild()) {
            removeChildNode(d);
            delete d;
        }
    }
};
QRectF q(const core::Rectangle &o) { return {o.x, o.y, o.w, o.h}; }
constexpr qreal WheelStep = 110;
constexpr qreal ArrowStep = 60;
}

ViewDisplay::ViewDisplay(QQuickItem *owner)
    : QQuickItem(owner)
{
    setFlag(ItemHasContents);
    setFlag(ItemIsFocusScope, false);
    setClip(true);
    setAcceptedMouseButtons(Qt::LeftButton | Qt::RightButton | Qt::MiddleButton);
    setAcceptHoverEvents(true);
    m_offset.setEasingCurve(QEasingCurve::OutCubic);
    connect(&m_offset, &QVariantAnimation::valueChanged, this, [this](const QVariant &v) {
        if (m_doc && m_offset.state() == QAbstractAnimation::Running) {
            const QPointF p = v.toPointF();
            m_doc->shiftTo(p.x(), p.y());
        }
    });
    connect(this, &ViewDisplay::designChanged, this, [this] {
        alignWindow();
        update();
    });
    m_pastEdge.setInterval(16);
    connect(&m_pastEdge, &QTimer::timeout, this, [this] {
        const qreal above = qMin(0.0, m_mouse.y()), pod = qMax(0.0, m_mouse.y() - height());
        if (m_stroke != Text || (above == 0 && pod == 0))
            return m_pastEdge.stop();
        m_doc->shiftTo(m_doc->offsetX(), m_doc->offsetY() + qBound(-40.0, (above + pod) * 0.35, 40.0));
        drag();
    });
}

void ViewDisplay::setDocument(Doc *d)
{
    if (d == m_doc)
        return;
    m_doc = d;
    if (d) {
        connect(d, &Doc::redraw, this, &QQuickItem::update);
        connect(d, &Doc::jumped, this, [this] { m_offset.stop(); });
    }
    alignWindow();
    Q_EMIT documentChanged();
}

void ViewDisplay::setHiding(bool yes)
{
    m_hideLater = yes;
    indicator(m_mouse);
    Q_EMIT designChanged();
}

void ViewDisplay::alignWindow()
{
    if (m_doc && window() && width() > 0 && height() > 0) {
        m_doc->setOrigin(mapToScene({}));
        m_doc->setWindow(size(), window()->effectiveDevicePixelRatio(), m_margin, m_space);
    }
}

void ViewDisplay::geometryChange(const QRectF &freshOne, const QRectF &former)
{
    QQuickItem::geometryChange(freshOne, former);
    alignWindow();
}

void ViewDisplay::itemChange(ItemChange change, const ItemChangeData &data)
{
    QQuickItem::itemChange(change, data);
    if (change == ItemDevicePixelRatioHasChanged || change == ItemSceneChange)
        alignWindow();
}

QSGNode *ViewDisplay::updatePaintNode(QSGNode *old, UpdatePaintNodeData *)
{
    auto *root = static_cast<Root *>(old);
    if (!root)
        root = new Root;
    root->emptyOut();
    auto *j = m_doc ? m_doc->core() : nullptr;
    if (!j) {
        qDeleteAll(root->textures);
        root->textures.clear();
        return root;
    }
    const auto rectangle = [&](const QRectF &kde, const QColor &tint) {
        auto *u = window()->createRectangleNode();
        u->setRect(kde);
        u->setColor(tint);
        root->appendChildNode(u);
    };
    const QColor paperApp = Renderer::paperApp(m_doc->dark_ones());
    const bool slideshow = m_doc->slideshow();
    for (quint32 s = j->on_screen_from(); s < j->on_screen_to(); ++s) {
        const QRectF kde = q(j->where_page(s));
        if (!slideshow)
            rectangle(kde.adjusted(-1, -1, 1, 1), m_outlineColor);
        rectangle(kde, paperApp);
    }
    QSet<quint64> used;
    for (const auto &o : j->images()) {
        auto *&t = root->textures[o.id];
        if (!t) {
            const QImage image = m_doc->image(o.id);
            if (!image.isNull())
                t = window()->createTextureFromImage(image, QQuickWindow::TextureIsOpaque);
        }
        if (!t) {
            root->textures.remove(o.id);
            continue;
        }
        used.insert(o.id);
        auto *u = window()->createImageNode();
        u->setTexture(t);
        u->setOwnsTexture(false);
        u->setFiltering(QSGTexture::Linear);
        u->setRect(q(o.destination));
        root->appendChildNode(u);
    }
    for (auto it = root->textures.begin(); it != root->textures.end();) {
        if (used.contains(it.key())) {
            ++it;
        } else {
            delete it.value();
            it = root->textures.erase(it);
        }
    }
    const auto makeTransparent = [](QColor c, float a) {
        c.setAlphaF(a);
        return c;
    };
    for (const auto &v : j->highlight()) {
        const QRectF kde = q(v.kde);
        if (v.kind == 0) {
            rectangle(kde, makeTransparent(m_selectionColor, 0.35f));
        } else {
            const QRectF wider = kde.adjusted(-1, -1, 1, 1);
            rectangle(wider, makeTransparent(m_matchColor, 0.35f));
            // The current match also gets a frame, color alone is not enough
            if (v.kind == 2) {
                const QRectF r = kde.adjusted(-3, -3, 3, 3);
                rectangle({r.left(), r.top(), r.width(), 2}, m_selectionColor);
                rectangle({r.left(), r.bottom() - 2, r.width(), 2}, m_selectionColor);
                rectangle({r.left(), r.top(), 2, r.height()}, m_selectionColor);
                rectangle({r.right() - 2, r.top(), 2, r.height()}, m_selectionColor);
            }
        }
    }
    return root;
}

void ViewDisplay::smoothly(qreal x, qreal y)
{
    if (!m_doc)
        return;
    m_goal = {qBound(0.0, x, qMax(0.0, m_doc->contentBreadth() - width())), qBound(0.0, y, qMax(0.0, m_doc->contentHeight() - height()))};
    m_offset.stop();
    if (m_offsetDuration <= 0)
        return m_doc->shiftTo(m_goal.x(), m_goal.y());
    m_offset.setDuration(m_offsetDuration);
    m_offset.setStartValue(QPointF(m_doc->offsetX(), m_doc->offsetY()));
    m_offset.setEndValue(m_goal);
    m_offset.start();
}

void ViewDisplay::shiftBy(qreal x, qreal y)
{
    // The next step builds on the target of the running scroll
    const QPointF od = m_offset.state() == QAbstractAnimation::Running ? m_goal : QPointF(m_doc->offsetX(), m_doc->offsetY());
    smoothly(od.x() + x, od.y() + y);
}

void ViewDisplay::wheelEvent(QWheelEvent *u)
{
    if (!m_doc || !m_doc->core())
        return;
    u->accept();
    Q_EMIT mouseMotion();
    const QPoint angle = u->angleDelta(), body = u->pixelDelta();
    if (m_doc->slideshow()) {
        m_wheelTurn += angle.y();
        if (std::abs(m_wheelTurn) >= 120) {
            m_doc->byPage(m_wheelTurn > 0 ? -1 : 1);
            m_wheelTurn = 0;
        }
    } else if (u->modifiers() & Qt::ControlModifier) {
        if (angle.y())
            m_doc->zoomToward(std::pow(1.15, angle.y() / 120.0), u->position());
    } else if (!body.isNull()) {
        m_offset.stop();
        m_doc->shiftTo(m_doc->offsetX() - body.x(), m_doc->offsetY() - body.y());
    } else {
        const bool horizontal = u->modifiers() & Qt::ShiftModifier;
        const QPointF o = QPointF(angle) / -120.0 * WheelStep;
        shiftBy(horizontal ? o.x() + o.y() : o.x(), horizontal ? 0 : o.y());
    }
}

void ViewDisplay::indicator(QPointF kde)
{
    auto *j = m_doc ? m_doc->core() : nullptr;
    if (m_hideLater)
        setCursor(Qt::BlankCursor);
    else if (m_stroke == Hand)
        setCursor(Qt::ClosedHandCursor);
    else if (j && m_stroke == Nothing && m_doc->linkAt(kde))
        setCursor(Qt::PointingHandCursor);
    else if (j && !m_doc->slideshow() && (m_stroke == Text || j->above_text(kde.x(), kde.y())))
        setCursor(Qt::IBeamCursor);
    else
        unsetCursor();
}

void ViewDisplay::hoverMoveEvent(QHoverEvent *u)
{
    if (u->position() != m_mouse)
        Q_EMIT mouseMotion();
    m_mouse = u->position();
    indicator(m_mouse);
}

void ViewDisplay::mousePressEvent(QMouseEvent *u)
{
    forceActiveFocus(Qt::MouseFocusReason);
    auto *j = m_doc ? m_doc->core() : nullptr;
    if (!j)
        return u->ignore();
    m_offset.stop();
    m_keystroke = m_mouse = u->position();
    m_hasMoved = false;
    m_pressOffset = {m_doc->offsetX(), m_doc->offsetY()};
    if (u->button() == Qt::RightButton) {
        Q_EMIT rightClick(m_mouse.x(), m_mouse.y());
    } else if (u->button() == Qt::MiddleButton) {
        m_stroke = Hand;
    } else if (m_sinceDoubleClick.isValid() && m_sinceDoubleClick.elapsed() < QGuiApplication::styleHints()->mouseDoubleClickInterval()) {
        m_sinceDoubleClick.invalidate();
        j->select_line(m_mouse.x(), m_mouse.y());
        m_doc->selectionWasChanged(true);
        m_hasMoved = true;
    } else {
        m_stroke = Text;
        // A page without text (scanned) is panned by dragging
        if (m_doc->slideshow() || !j->begin_selection(m_mouse.x(), m_mouse.y()))
            m_stroke = Hand;
        m_doc->selectionWasChanged(false);
    }
    indicator(m_mouse);
}

void ViewDisplay::drag()
{
    m_doc->core()->drag_selection(m_mouse.x(), m_mouse.y());
    m_doc->selectionWasChanged(false);
}

void ViewDisplay::mouseMoveEvent(QMouseEvent *u)
{
    if (!m_doc || !m_doc->core() || m_stroke == Nothing)
        return;
    m_mouse = u->position();
    if (!m_hasMoved && (m_mouse - m_keystroke).manhattanLength() < QGuiApplication::styleHints()->startDragDistance() / 2)
        return;
    m_hasMoved = true;
    if (m_stroke == Hand) {
        if (!m_doc->slideshow())
            m_doc->shiftTo(m_pressOffset.x() + m_keystroke.x() - m_mouse.x(), m_pressOffset.y() + m_keystroke.y() - m_mouse.y());
    } else {
        drag();
        if ((m_mouse.y() < 0 || m_mouse.y() > height()) && !m_pastEdge.isActive())
            m_pastEdge.start();
    }
}

void ViewDisplay::mouseReleaseEvent(QMouseEvent *u)
{
    if (!m_doc || !m_doc->core())
        return;
    const auto stroke = m_stroke;
    m_stroke = Nothing;
    m_pastEdge.stop();
    if (u->button() == Qt::LeftButton && !m_hasMoved) {
        if (const auto *o = m_doc->linkAt(m_keystroke)) {
            const LinkItem link = *o;
            m_doc->core()->cancel_selection();
            m_doc->selectionWasChanged(false);
            m_doc->goToLink(link);
        } else if (m_doc->slideshow()) {
            m_doc->byPage(1);
        } else {
            m_doc->core()->cancel_selection();
            m_doc->selectionWasChanged(false);
        }
    } else if (stroke == Text && m_hasMoved) {
        m_doc->selectionWasChanged(true);
    }
    indicator(u->position());
}

void ViewDisplay::mouseDoubleClickEvent(QMouseEvent *u)
{
    if (!m_doc || !m_doc->core() || u->button() != Qt::LeftButton || m_doc->slideshow())
        return;
    m_doc->core()->select_word(u->position().x(), u->position().y());
    m_doc->selectionWasChanged(true);
    m_sinceDoubleClick.start();
    m_stroke = Nothing;
    m_hasMoved = true;
}

void ViewDisplay::mouseUngrabEvent()
{
    m_stroke = Nothing;
    m_pastEdge.stop();
}

void ViewDisplay::keyPressEvent(QKeyEvent *u)
{
    if (!m_doc || !m_doc->core() || (u->modifiers() & (Qt::AltModifier | Qt::MetaModifier)))
        return u->ignore();
    const bool ctrl = u->modifiers() & Qt::ControlModifier;
    const bool back = u->modifiers() & Qt::ShiftModifier;
    const qreal screen = qMax(40.0, height() - 60);
    if (m_doc->slideshow()) {
        switch (u->key()) {
        case Qt::Key_Space: m_doc->byPage(back ? -1 : 1); break;
        case Qt::Key_Right: case Qt::Key_Down: case Qt::Key_PageDown: case Qt::Key_Return: case Qt::Key_Enter: m_doc->byPage(1); break;
        case Qt::Key_Left: case Qt::Key_Up: case Qt::Key_PageUp: case Qt::Key_Backspace: m_doc->byPage(-1); break;
        case Qt::Key_Home: m_doc->toPageTop(1); break;
        case Qt::Key_End: m_doc->toPageTop(m_doc->pageCount()); break;
        default: return u->ignore();
        }
        return;
    }
    switch (u->key()) {
    case Qt::Key_Down: shiftBy(0, ArrowStep); break;
    case Qt::Key_Up: shiftBy(0, -ArrowStep); break;
    case Qt::Key_Left: shiftBy(-ArrowStep, 0); break;
    case Qt::Key_Right: shiftBy(ArrowStep, 0); break;
    case Qt::Key_Space: shiftBy(0, back ? -screen : screen); break;
    case Qt::Key_PageDown: ctrl ? m_doc->byPage(1) : shiftBy(0, screen); break;
    case Qt::Key_PageUp: ctrl ? m_doc->byPage(-1) : shiftBy(0, -screen); break;
    case Qt::Key_Home: m_doc->toPageTop(1); break;
    case Qt::Key_End: m_doc->toPageTop(m_doc->pageCount()); break;
    default: u->ignore();
    }
}

PagePreview::PagePreview(QQuickItem *owner)
    : QQuickItem(owner)
{
    setFlag(ItemHasContents);
}

void PagePreview::setDocument(Doc *d)
{
    if (d == m_doc)
        return;
    m_doc = d;
    if (d) {
        connect(d, &Doc::previewDone, this, &PagePreview::over);
        connect(d, &Doc::statusChanged, this, &PagePreview::over);
    }
    over();
    Q_EMIT changed();
}

void PagePreview::setPage(int s)
{
    if (s == m_side)
        return;
    m_side = s;
    over();
    Q_EMIT changed();
}

void PagePreview::over()
{
    auto *j = m_doc ? m_doc->core() : nullptr;
    if (!j || m_side < 0)
        return;
    const auto o = j->where_page(quint32(m_side));
    if (o.w > 0 && !qFuzzyCompare(m_ratio, o.h / o.w)) {
        m_ratio = o.h / o.w;
        Q_EMIT proportionChanged();
    }
    const quint64 id = j->preview(quint32(m_side));
    if (id != m_id) {
        m_id = id;
        m_freshOne = true;
        update();
    }
}

QSGNode *PagePreview::updatePaintNode(QSGNode *old, UpdatePaintNodeData *)
{
    if (!m_freshOne && old) {
        if (auto *u = dynamic_cast<QSGImageNode *>(old))
            u->setRect(boundingRect());
        else
            static_cast<QSGRectangleNode *>(old)->setRect(boundingRect());
        return old;
    }
    m_freshOne = false;
    delete old;
    const QImage image = m_doc && m_id ? m_doc->image(m_id) : QImage();
    if (image.isNull()) {
        auto *u = window()->createRectangleNode();
        u->setRect(boundingRect());
        u->setColor(Renderer::paperApp(m_doc && m_doc->dark_ones()));
        return u;
    }
    auto *u = window()->createImageNode();
    u->setTexture(window()->createTextureFromImage(image, QQuickWindow::TextureIsOpaque));
    u->setOwnsTexture(true);
    u->setFiltering(QSGTexture::Linear);
    u->setMipmapFiltering(QSGTexture::None);
    u->setRect(boundingRect());
    return u;
}
