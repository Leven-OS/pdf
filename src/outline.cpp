// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#include "outline.h"

void Outline::apply(const QList<OutlineEntry> &entries)
{
    beginResetModel();
    m_everything = entries;
    if (m_everything.size() <= 40)
        for (auto &p : m_everything)
            p.expanded = true;
    recompute();
    endResetModel();
    Q_EMIT changed();
    m_current = -1;
    setPage(m_side);
}

void Outline::recompute()
{
    m_shown.clear();
    int hiddenLevel = INT_MAX;
    for (int i = 0; i < m_everything.size(); ++i) {
        if (m_everything[i].level > hiddenLevel)
            continue;
        hiddenLevel = m_everything[i].expanded ? INT_MAX : m_everything[i].level;
        m_shown.append(i);
    }
}

void Outline::toggle(int line)
{
    if (line < 0 || line >= m_shown.size() || !m_everything[m_shown[line]].hasKids)
        return;
    const int i = m_shown[line];
    const auto prior = m_shown;
    m_everything[i].expanded = !m_everything[i].expanded;
    // Rows under an item are contiguous, insert or remove them together
    recompute();
    const auto newer = m_shown;
    const int difference = int(newer.size() - prior.size());
    m_shown = prior;
    if (difference > 0) {
        beginInsertRows({}, line + 1, line + difference);
        m_shown = newer;
        endInsertRows();
    } else if (difference < 0) {
        beginRemoveRows({}, line + 1, line - difference);
        m_shown = newer;
        endRemoveRows();
    }
    Q_EMIT dataChanged(index(line), index(line), {Expanded});
    m_current = -1;
    setPage(m_side);
}

void Outline::setPage(int side)
{
    m_side = side;
    int best = -1, onPage = -1;
    for (int i = 0; i < m_shown.size(); ++i) {
        const int s = m_everything[m_shown[i]].side;
        if (s >= 0 && s <= side && s > onPage) {
            best = i;
            onPage = s;
        }
    }
    if (best != m_current) {
        m_current = best;
        Q_EMIT currentChanged();
    }
}

QVariant Outline::data(const QModelIndex &index, int role) const
{
    const auto *p = line(index.row());
    if (!p)
        return {};
    switch (role) {
    case Label: return p->label;
    case Level: return p->level;
    case Side: return p->side + 1;
    case HasKids: return p->hasKids;
    case Expanded: return p->expanded;
    }
    return {};
}

QHash<int, QByteArray> Outline::roleNames() const
{
    return {{Label, "label"}, {Level, "level"}, {Side, "side"}, {HasKids, "hasKids"}, {Expanded, "expanded"}};
}
