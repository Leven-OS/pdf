// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#include "printing.h"
#include <QDir>
#include <QFileInfo>
#include <QPainter>
#include <QPrintDialog>
#include <QPrinter>
#include <QPrinterInfo>
#include <QStandardPaths>
#include <QThread>
#include <QWindow>

Printing::~Printing()
{
    m_cancel = true;
    if (m_thread)
        m_thread->wait();
}

void Printing::ask(const SourcePtr &sourceRef, const QString &label, int pageCount, int side, int turn_angle, QWindow *window)
{
    if (m_thread)
        return;
    auto printer = std::make_shared<QPrinter>(QPrinter::HighResolution);
    printer->setDocName(label);
    // Without a printer only file output works; suggest a name that keeps the open document
    if (QPrinterInfo::availablePrinterNames().isEmpty()) {
        const QDir destination(QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation));
        printer->setOutputFileName((destination.exists() ? destination : QDir::home()).filePath(tr("%1 (printed).pdf").arg(QFileInfo(label).completeBaseName())));
    }
    auto *dialog = new QPrintDialog(printer.get());
    dialog->setAttribute(Qt::WA_DeleteOnClose);
    dialog->setOption(QAbstractPrintDialog::PrintPageRange);
    dialog->setOption(QAbstractPrintDialog::PrintCurrentPage);
    dialog->setMinMax(1, pageCount);
    dialog->setFromTo(1, pageCount);
    dialog->setWindowModality(Qt::WindowModal);
    dialog->winId();
    dialog->windowHandle()->setTransientParent(window);
    // The printer must outlive the dialog, so closing holds it too
    connect(dialog, &QDialog::finished, this, [=, this](int result) {
        if (result == QDialog::Accepted)
            printDocument(sourceRef, printer, pageCount, side, turn_angle);
    });
    dialog->show();
}

void Printing::printDocument(const SourcePtr &sourceRef, const std::shared_ptr<QPrinter> &printer, int pageCount, int side, int turn_angle)
{
    QList<int> whichOnes;
    const auto add = [&](int od, int po) {
        for (int i = qMax(1, od); i <= qMin(pageCount, po); ++i)
            whichOnes.append(i - 1);
    };
    if (printer->printRange() == QPrinter::CurrentPage) {
        whichOnes.append(side);
    } else if (const auto spans = printer->pageRanges().toRangeList(); printer->printRange() == QPrinter::PageRange && !spans.isEmpty()) {
        for (const auto &r : spans)
            add(r.from, r.to);
    } else if (printer->printRange() == QPrinter::PageRange && printer->fromPage() > 0) {
        add(printer->fromPage(), printer->toPage());
    } else {
        add(1, pageCount);
    }
    if (printer->pageOrder() == QPrinter::LastPageFirst)
        std::reverse(whichOnes.begin(), whichOnes.end());

    m_cancel = false;
    m_thread = QThread::create([=, this] {
        const auto d = openPoppler(*sourceRef);
        printer->setFullPage(true);
        QPainter painter;
        bool success = d && !d->isLocked() && painter.begin(printer.get());
        const int dpi = qMin(printer->resolution(), 300);
        const int copies = printer->supportsMultipleCopies() ? 1 : qMax(1, printer->copyCount());
        const int total = int(whichOnes.size()) * copies;
        for (int n = 0; success && n < total && !m_cancel; ++n) {
            Q_EMIT procedure(n, total);
            // Collated copies go whole one after another, otherwise each page repeats
            const auto s = d->page(whichOnes[printer->collateCopies() ? n % whichOnes.size() : n / copies]);
            if (n && !printer->newPage())
                success = false;
            if (!s || !success)
                continue;
            const QRectF paperApp(printer->paperRect(QPrinter::DevicePixel));
            QSizeF v = s->pageSizeF();
            if (turn_angle % 2)
                v.transpose();
            // Rotate a landscape page on portrait paper to avoid shrinking it
            int o = turn_angle;
            if ((v.width() > v.height()) != (paperApp.width() > paperApp.height()) && v.width() != v.height()) {
                o = (o + 1) % 4;
                v.transpose();
            }
            const double perPoint = printer->resolution() / 72.0;
            const double scaleFactor = qMin(1.0, qMin(paperApp.width() / (v.width() * perPoint), paperApp.height() / (v.height() * perPoint)));
            const QImage image = s->renderToImage(dpi * scaleFactor, dpi * scaleFactor, -1, -1, -1, -1, Poppler::Page::Rotation(o));
            if (image.isNull()) {
                success = false;
                break;
            }
            const QSizeF na = v * perPoint * scaleFactor;
            painter.drawImage(QRectF(QPointF((paperApp.width() - na.width()) / 2, (paperApp.height() - na.height()) / 2), na), image);
        }
        if (m_cancel)
            printer->abort();
        if (painter.isActive())
            success = painter.end() && success;
        QMetaObject::invokeMethod(this, [this, success] {
            m_thread = nullptr;
            Q_EMIT end(success, m_cancel);
        }, Qt::QueuedConnection);
    });
    connect(m_thread, &QThread::finished, m_thread, &QObject::deleteLater);
    m_thread->start();
    Q_EMIT procedure(0, int(whichOnes.size()));
}
