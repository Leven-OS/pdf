// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "reader.h"
class QPrinter;
class QThread;
class QWindow;

class Printing : public QObject
{
    Q_OBJECT
public:
    using QObject::QObject;
    ~Printing() override;
    void ask(const SourcePtr &sourceRef, const QString &label, int pageCount, int side, int turn_angle, QWindow *window);
    void cancel() { m_cancel = true; }
    bool is_running() const { return m_thread; }

Q_SIGNALS:
    void procedure(int done, int total);
    void end(bool succeeded, bool cancelled);

private:
    void printDocument(const SourcePtr &sourceRef, const std::shared_ptr<QPrinter> &printer, int pageCount, int side, int turn_angle);
    QThread *m_thread = nullptr;
    std::atomic<bool> m_cancel = false;
};
