// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "reader.h"
#include <QAbstractListModel>

class Outline : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(int count READ count NOTIFY changed)
    Q_PROPERTY(int current READ current NOTIFY currentChanged)
public:
    enum Role { Label = Qt::UserRole + 1, Level, Side, HasKids, Expanded };
    using QAbstractListModel::QAbstractListModel;
    void apply(const QList<OutlineEntry> &entries);
    void setPage(int side);
    int count() const { return int(m_everything.size()); }
    int current() const { return m_current; }
    const OutlineEntry *line(int i) const { return i >= 0 && i < m_shown.size() ? &m_everything[m_shown[i]] : nullptr; }
    Q_INVOKABLE void toggle(int line);
    int rowCount(const QModelIndex &owner = {}) const override { return owner.isValid() ? 0 : int(m_shown.size()); }
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

Q_SIGNALS:
    void changed();
    void currentChanged();

private:
    void recompute();
    QList<OutlineEntry> m_everything;
    QList<int> m_shown;
    int m_side = 0;
    int m_current = -1;
};
