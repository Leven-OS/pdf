// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "leven-pdf-core/src/lib.rs.h"
#include <QObject>
#include <QRectF>
#include <atomic>
#include <memory>
#include <poppler-qt6.h>

// Document source; version rises on every open and reload to detect stale replies
struct OriginSource {
    QString path;
    QString secret;
    int version = 0;
    // Reload after a file change: on failure the old version stays
    bool again = false;
};
using SourcePtr = std::shared_ptr<const OriginSource>;

// Each thread opens its own document, Poppler cannot share one between threads
std::unique_ptr<Poppler::Document> openPoppler(const OriginSource &sourceRef);

struct LinkItem {
    QRectF kde; // in page points
    int side = -1;
    double ratio = 0;
    QString address;
    // The viewer deliberately does not launch programs or open other files
    enum Kind { Inside, Web, OtherFile, Program } kind = Inside;
};
struct OutlineEntry {
    QString label;
    int level = 0;
    int side = -1;
    double ratio = 0;
    QString address;
    bool hasKids = false;
    bool expanded = false;
};
struct Loaded {
    enum Outcome { Success, IsLocked, WrongPassword, Missing, Inaccessible, Blank, NotPdf, Damaged } result = Damaged;
    std::vector<double> widths, heights;
    QString docTitle;
    QList<OutlineEntry> outline;
    bool mayCopy = true;
    bool mayPrint = true;
};
using LettersPtr = std::shared_ptr<rust::Vec<core::Letter>>;
using MatchesPtr = std::shared_ptr<rust::Vec<core::FoundMatch>>;

// Reads the document in its own thread; call methods only via invokeMethod
class Reader : public QObject
{
    Q_OBJECT
public:
    void load(const SourcePtr &sourceRef);
    void text(int version, int side);
    void search(int version, int searching, const QString &query, int fromPage);
    void copy(int version, const core::Bounds &bounds);
    std::atomic<int> validLength = 0;
    std::atomic<int> validCopy = 0;

Q_SIGNALS:
    void loaded(const SourcePtr &sourceRef, const std::shared_ptr<Loaded> &co);
    void textDone(int version, int side, const LettersPtr &text, const QList<LinkItem> &links);
    void matches(int searching, const MatchesPtr &newer, int walked);
    void copied(int version, const QString &text);

private:
    LettersPtr letters(int side) const;
    void step(int searching);
    void goal(const Poppler::LinkDestination &spot, int &side, double &ratio) const;
    void outline(const QList<Poppler::OutlineItem> &entries, int level, QList<OutlineEntry> &destination) const;

    std::unique_ptr<Poppler::Document> m_doc;
    std::optional<rust::Box<core::TextLookup>> m_textLookup;
    int m_version = -1;
    int m_pageCount = 0;
    std::string m_query;
    int m_since = 0;
    int m_walked = 0;
};
