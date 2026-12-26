// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "doc.h"
#include <QElapsedTimer>
#include <QPointer>
#include <QQuickItem>
#include <QVariantAnimation>

class ViewDisplay : public QQuickItem
{
    Q_OBJECT
    Q_PROPERTY(Doc *doc READ doc WRITE setDocument NOTIFY documentChanged)
    Q_PROPERTY(QColor selectionColor MEMBER m_selectionColor NOTIFY designChanged)
    Q_PROPERTY(QColor matchColor MEMBER m_matchColor NOTIFY designChanged)
    Q_PROPERTY(QColor outlineColor MEMBER m_outlineColor NOTIFY designChanged)
    Q_PROPERTY(int margin MEMBER m_margin NOTIFY designChanged)
    Q_PROPERTY(int space MEMBER m_space NOTIFY designChanged)
    // Smooth scroll duration, 0 = instant
    Q_PROPERTY(int offsetDuration MEMBER m_offsetDuration NOTIFY designChanged)
    Q_PROPERTY(bool hideIndicator MEMBER m_hideLater WRITE setHiding NOTIFY designChanged)
public:
    explicit ViewDisplay(QQuickItem *owner = nullptr);
    Doc *doc() const { return m_doc; }
    void setDocument(Doc *d);
    void setHiding(bool yes);

Q_SIGNALS:
    void documentChanged();
    void designChanged();
    void rightClick(qreal x, qreal y);
    void mouseMotion();

protected:
    QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override;
    void geometryChange(const QRectF &freshOne, const QRectF &former) override;
    void itemChange(ItemChange change, const ItemChangeData &data) override;
    void wheelEvent(QWheelEvent *u) override;
    void mousePressEvent(QMouseEvent *u) override;
    void mouseMoveEvent(QMouseEvent *u) override;
    void mouseReleaseEvent(QMouseEvent *u) override;
    void mouseDoubleClickEvent(QMouseEvent *u) override;
    void mouseUngrabEvent() override;
    void hoverMoveEvent(QHoverEvent *u) override;
    void keyPressEvent(QKeyEvent *u) override;

private:
    void alignWindow();
    void smoothly(qreal x, qreal y);
    void shiftBy(qreal x, qreal y);
    void indicator(QPointF kde);
    void drag();

    QPointer<Doc> m_doc;
    QColor m_selectionColor, m_matchColor, m_outlineColor;
    int m_margin = 0, m_space = 0, m_offsetDuration = 0;
    bool m_hideLater = false;

    QVariantAnimation m_offset;
    QPointF m_goal;
    enum Tah { Nothing, Text, Hand } m_stroke = Nothing;
    bool m_hasMoved = false;
    QPointF m_keystroke, m_mouse, m_pressOffset;
    QElapsedTimer m_sinceDoubleClick;
    QTimer m_pastEdge;
    qreal m_wheelTurn = 0;
};

class PagePreview : public QQuickItem
{
    Q_OBJECT
    Q_PROPERTY(Doc *doc READ doc WRITE setDocument NOTIFY changed)
    Q_PROPERTY(int side READ side WRITE setPage NOTIFY changed) // from zero
    Q_PROPERTY(qreal ratio READ ratio NOTIFY proportionChanged) // height to width
public:
    explicit PagePreview(QQuickItem *owner = nullptr);
    Doc *doc() const { return m_doc; }
    void setDocument(Doc *d);
    int side() const { return m_side; }
    void setPage(int s);
    qreal ratio() const { return m_ratio; }

Q_SIGNALS:
    void changed();
    void proportionChanged();

protected:
    QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override;

private:
    void over();
    QPointer<Doc> m_doc;
    int m_side = -1;
    quint64 m_id = 0;
    qreal m_ratio = 1.414;
    bool m_freshOne = false;
};
