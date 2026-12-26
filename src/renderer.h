// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "reader.h"
#include <QColor>
#include <QImage>

struct Assignment {
    quint64 id = 0;
    int side = 0;
    QSize whole_word;
    QRect cutout;
    int turn_angle = 0;
    bool dark_ones = false;
};

class Renderer : public QObject
{
    Q_OBJECT
public:
    void draw(const SourcePtr &sourceRef, const Assignment &z);
    void forget();
    std::atomic<quint64> cancel = 0;
    // Window only: what the renderer is working on, 0 = nothing
    quint64 working = 0;

    static QColor paperApp(bool dark_ones);

Q_SIGNALS:
    void done(quint64 id, const QImage &image, bool cancelled);

private:
    SourcePtr m_originSource;
    std::unique_ptr<Poppler::Document> m_doc;
};
