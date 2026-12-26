// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#include "reader.h"
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <poppler-link.h>

using namespace Qt::StringLiterals;

namespace {
constexpr int MaxOutline = 20000;
constexpr int MaxOutlineDepth = 32;

std::string utf8(const QString &s) { return s.toStdString(); }
rust::Slice<const core::Letter> slice(const LettersPtr &p) { return {p->data(), p->size()}; }
}

std::unique_ptr<Poppler::Document> openPoppler(const OriginSource &sourceRef)
{
    auto d = Poppler::Document::load(sourceRef.path);
    if (d && d->isLocked() && !sourceRef.secret.isEmpty()) {
        // Older documents use Latin-1 passwords, newer ones UTF-8
        for (const QByteArray &h : {sourceRef.secret.toUtf8(), sourceRef.secret.toLatin1()})
            if (!d->unlock(h, h))
                break;
    }
    if (d && !d->isLocked()) {
        d->setRenderHint(Poppler::Document::Antialiasing);
        d->setRenderHint(Poppler::Document::TextAntialiasing);
    }
    return d;
}

void Reader::load(const SourcePtr &sourceRef)
{
    auto ven = std::make_shared<Loaded>();
    const auto end = [&](Loaded::Outcome v) {
        ven->result = v;
        Q_EMIT loaded(sourceRef, ven);
    };
    const QFileInfo info(sourceRef->path);
    if (!info.exists())
        return end(Loaded::Missing);
    QFile file(sourceRef->path);
    if (!info.isFile() || !file.open(QIODevice::ReadOnly))
        return end(Loaded::Inaccessible);
    if (file.size() == 0)
        return end(Loaded::Blank);
    // By convention the header may be anywhere in the first kilobyte
    const bool header = file.read(1024).contains("%PDF-");
    file.close();
    auto d = openPoppler(*sourceRef);
    if (!d)
        return end(header ? Loaded::Damaged : Loaded::NotPdf);
    if (d->isLocked())
        return end(sourceRef->secret.isEmpty() ? Loaded::IsLocked : Loaded::WrongPassword);
    const int pageCount = d->numPages();
    if (pageCount <= 0)
        return end(Loaded::Damaged);

    m_doc = std::move(d);
    m_version = sourceRef->version;
    m_pageCount = pageCount;
    m_textLookup = core::new_text_lookup();
    ven->widths.reserve(pageCount);
    ven->heights.reserve(pageCount);
    bool atLeast = false;
    for (int i = 0; i < pageCount; ++i) {
        const auto s = m_doc->page(i);
        atLeast |= bool(s);
        const QSizeF v = s ? s->pageSizeF() : QSizeF(595, 842);
        ven->widths.push_back(v.width());
        ven->heights.push_back(v.height());
    }
    if (!atLeast)
        return end(Loaded::Damaged);
    ven->docTitle = m_doc->title().simplified();
    ven->mayCopy = m_doc->okToCopy();
    ven->mayPrint = m_doc->okToPrint();
    outline(m_doc->outline(), 0, ven->outline);
    end(Loaded::Success);
}

void Reader::goal(const Poppler::LinkDestination &spot, int &side, double &ratio) const
{
    int s = spot.pageNumber();
    double top = spot.isChangeTop() ? spot.top() : 0;
    if (s <= 0 && !spot.destinationName().isEmpty()) {
        if (const auto byName = m_doc->linkDestination(spot.destinationName())) {
            s = byName->pageNumber();
            top = byName->isChangeTop() ? byName->top() : 0;
        }
    }
    side = s >= 1 && s <= m_pageCount ? s - 1 : -1;
    ratio = qBound(0.0, top, 1.0);
}

void Reader::outline(const QList<Poppler::OutlineItem> &entries, int level, QList<OutlineEntry> &destination) const
{
    if (level >= MaxOutlineDepth)
        return;
    for (const auto &p : entries) {
        if (p.isNull() || destination.size() >= MaxOutline)
            continue;
        OutlineEntry o;
        o.label = p.name().simplified();
        o.level = level;
        o.expanded = p.isOpen();
        o.hasKids = p.hasChildren();
        o.address = p.uri();
        if (const auto spot = p.destination(); spot && p.externalFileName().isEmpty())
            goal(*spot, o.side, o.ratio);
        destination.append(o);
        if (o.hasKids)
            outline(p.children(), level + 1, destination);
    }
}

LettersPtr Reader::letters(int side) const
{
    auto ven = std::make_shared<rust::Vec<core::Letter>>();
    const auto s = m_doc->page(side);
    if (!s)
        return ven;
    const auto words = s->textList();
    for (size_t i = 0; i < words.size(); ++i) {
        const auto &word = words[i];
        const auto chars = word->text().toUcs4();
        const quint8 za = !word->nextWord() || i + 1 == words.size() || word->nextWord() != words[i + 1].get() ? 2 : word->hasSpaceAfter() ? 1 : 0;
        const QRectF whole = word->boundingBox();
        for (qsizetype z = 0; z < chars.size(); ++z) {
            const QRectF o = word->charBoundingBox(int(z));
            ven->push_back({chars[z], float(o.x()), float(whole.y()), float(o.width()), float(whole.height()), z + 1 == chars.size() ? za : quint8(0)});
        }
    }
    return ven;
}

void Reader::text(int version, int side)
{
    if (version != m_version)
        return;
    const auto t = letters(side);
    (*m_textLookup)->insert(side, slice(t));
    QList<LinkItem> links;
    if (const auto s = m_doc->page(side)) {
        const QSizeF v = s->pageSizeF();
        for (const auto &l : s->links()) {
            LinkItem o;
            const QRectF r = l->linkArea().normalized();
            o.kde = QRectF(r.x() * v.width(), r.y() * v.height(), r.width() * v.width(), r.height() * v.height());
            if (l->linkType() == Poppler::Link::Goto) {
                const auto *g = static_cast<const Poppler::LinkGoto *>(l.get());
                if (g->isExternal()) {
                    o.kind = LinkItem::OtherFile;
                    o.address = g->fileName();
                } else {
                    goal(g->destination(), o.side, o.ratio);
                    if (o.side < 0)
                        continue;
                }
            } else if (l->linkType() == Poppler::Link::Browse) {
                o.kind = LinkItem::Web;
                o.address = static_cast<const Poppler::LinkBrowse *>(l.get())->url();
            } else if (l->linkType() == Poppler::Link::Execute) {
                o.kind = LinkItem::Program;
                o.address = static_cast<const Poppler::LinkExecute *>(l.get())->fileName();
            } else if (l->linkType() == Poppler::Link::Action) {
                switch (static_cast<const Poppler::LinkAction *>(l.get())->actionType()) {
                case Poppler::LinkAction::PageFirst: o.side = 0; break;
                case Poppler::LinkAction::PagePrev: o.side = qMax(0, side - 1); break;
                case Poppler::LinkAction::PageNext: o.side = qMin(m_pageCount - 1, side + 1); break;
                case Poppler::LinkAction::PageLast: o.side = m_pageCount - 1; break;
                default: continue;
                }
            } else {
                continue;
            }
            links.append(o);
        }
    }
    Q_EMIT textDone(version, side, t, links);
}

void Reader::search(int version, int searching, const QString &query, int fromPage)
{
    if (version != m_version || searching != validLength)
        return;
    m_query = utf8(query);
    m_since = fromPage;
    m_walked = 0;
    step(searching);
}

void Reader::step(int searching)
{
    if (searching != validLength || !m_doc)
        return;
    QElapsedTimer time;
    time.start();
    auto newer = std::make_shared<rust::Vec<core::FoundMatch>>();
    while (m_walked < m_pageCount && time.elapsed() < 30 && searching == validLength) {
        const int side = (m_since + m_walked++) % m_pageCount;
        if (!(*m_textLookup)->maybe(side, m_query))
            continue;
        const auto t = letters(side);
        (*m_textLookup)->insert(side, slice(t));
        for (auto &n : core::find(side, slice(t), m_query))
            newer->push_back(std::move(n));
    }
    if (searching != validLength)
        return;
    Q_EMIT matches(searching, newer, m_walked);
    if (m_walked < m_pageCount)
        QMetaObject::invokeMethod(this, [this, searching] { step(searching); }, Qt::QueuedConnection);
}

void Reader::copy(int version, const core::Bounds &bounds)
{
    const int duplicate = validCopy;
    QString ven;
    for (quint32 s = bounds.from_page; version == m_version && s <= bounds.to_page && s < quint32(m_pageCount); ++s) {
        if (duplicate != validCopy)
            return;
        const auto t = letters(int(s));
        const quint32 od = s == bounds.from_page ? bounds.od : 0;
        const quint32 po = s == bounds.to_page ? bounds.po : quint32(t->size());
        if (od >= po)
            continue;
        const rust::String cast = core::bare_text(slice(t), od, po);
        if (!ven.isEmpty())
            ven += u'\n';
        ven += QString::fromUtf8(cast.data(), qsizetype(cast.size()));
    }
    Q_EMIT copied(version, ven);
}
