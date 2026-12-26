// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#include "doc.h"
#include <QClipboard>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QLoggingCategory>
#include <QStandardPaths>
#include <QThread>
#include <QThreadPool>

using namespace Qt::StringLiterals;
Q_LOGGING_CATEGORY(PDF, "leven.pdf", QtWarningMsg)

namespace {
constexpr quint64 Ceiling = 160ull << 20;
constexpr int RendererCount = 2;
constexpr int MaxHistory = 50;
constexpr int MaxLinkPages = 200;

rust::Str r(const std::string &s) { return {s.data(), s.size()}; }
rust::Slice<const double> r(const std::vector<double> &v) { return {v.data(), v.size()}; }
}

Doc::Doc(QObject *owner)
    : QObject(owner)
{
    m_folder = QStandardPaths::writableLocation(QStandardPaths::GenericStateLocation) + u"/" PROJECT_ID;
    m_options = core::memory_options(r(m_folder.toStdString()));
    Poppler::setDebugErrorFunction([](const QString &text, const QVariant &) { qCDebug(PDF).noquote() << "poppler:" << text; }, {});

    for (int i = 0; i < RendererCount; ++i) {
        Thread v{new QThread(this), new Renderer};
        v.renderer->moveToThread(v.thread);
        connect(v.thread, &QThread::finished, v.renderer, &QObject::deleteLater);
        connect(v.renderer, &Renderer::done, this, [this, i](quint64 id, const QImage &o, bool cancelled) { done(i, id, o, cancelled); }, Qt::QueuedConnection);
        v.thread->setObjectName(u"drawingRenderer"_s);
        v.thread->start(QThread::LowPriority);
        m_renderers.append(v);
    }
    newReader();

    m_longWait.setSingleShot(true);
    connect(&m_longWait, &QTimer::timeout, this, [this] {
        if (++m_waiting == 1)
            m_longWait.start(4700);
        Q_EMIT statusChanged();
    });
    m_texts.setSingleShot(true);
    m_texts.setInterval(60);
    connect(&m_texts, &QTimer::timeout, this, &Doc::readTexts);
    // While zooming with the wheel, sharp pages are not drawn for every step
    m_idleTime.setSingleShot(true);
    m_idleTime.setInterval(70);
    connect(&m_idleTime, &QTimer::timeout, this, &Doc::split);
    m_saveOption.setSingleShot(true);
    m_saveOption.setInterval(3000);
    connect(&m_saveOption, &QTimer::timeout, this, [this] { saveSpot(false); });
    m_listing.setSingleShot(true);
    m_listing.setInterval(40);
    connect(&m_listing, &QTimer::timeout, this, &Doc::dumpStatus);

    m_again.setSingleShot(true);
    connect(&m_again, &QTimer::timeout, this, &Doc::fileChanged);
    const auto change = [this] {
        m_attempts = 0;
        m_again.start(400);
    };
    connect(&m_watching, &QFileSystemWatcher::fileChanged, this, change);
    connect(&m_watching, &QFileSystemWatcher::directoryChanged, this, change);

    connect(&m_printing, &Printing::procedure, this, [this](int done, int total) {
        m_printed = done;
        m_toPrint = total;
        Q_EMIT printingChanged();
    });
    connect(&m_printing, &Printing::end, this, [this](bool succeeded, bool cancelled) {
        m_toPrint = 0;
        Q_EMIT printingChanged();
        qCDebug(PDF) << "printing" << succeeded << cancelled;
        if (!succeeded && !cancelled)
            Q_EMIT notification(tr("The document wasn't printed. Check that the printer is on and connected, then try again."));
    });
}

Doc::~Doc()
{
    m_reader->validLength = -1;
    ++m_reader->validCopy;
    for (const auto &v : m_renderers) {
        v.renderer->cancel = v.renderer->working;
        v.thread->quit();
    }
    m_readingThread->quit();
    bool everything = m_readingThread->wait(1500);
    for (const auto &v : m_renderers)
        everything = v.thread->wait(1500) && everything;
    // Poppler hung on a broken document; state is saved, do not wait for it
    if (!everything)
        std::_Exit(0);
}

void Doc::newReader()
{
    if (m_readingThread) {
        disconnect(m_reader, nullptr, this, nullptr);
        m_reader->validLength = -1;
        m_readingThread->setParent(nullptr);
        connect(m_readingThread, &QThread::finished, m_readingThread, &QObject::deleteLater);
        m_readingThread->quit();
    }
    m_readingThread = new QThread(this);
    m_readingThread->setObjectName(u"reading"_s);
    m_reader = new Reader;
    m_reader->moveToThread(m_readingThread);
    connect(m_readingThread, &QThread::finished, m_reader, &QObject::deleteLater);
    connect(m_reader, &Reader::loaded, this, &Doc::loaded);
    connect(m_reader, &Reader::textDone, this, [this](int version, int side, const LettersPtr &text, const QList<LinkItem> &links) {
        if (!m_originSource || version != m_originSource->version || !m_core)
            return;
        m_textsBeingRead.remove(side);
        if (m_links.size() >= MaxLinkPages)
            m_links.clear();
        m_links.insert(side, links);
        (*m_core)->insert_text(quint32(side), std::move(*text));
        Q_EMIT redraw();
        m_listing.start();
    });
    connect(m_reader, &Reader::matches, this, [this](int searching, const MatchesPtr &newer, int walked) {
        if (searching != m_reader->validLength || !m_core)
            return;
        m_searched = walked;
        if ((*m_core)->add_matches(std::move(*newer))) {
            (*m_core)->reveal_match();
            Q_EMIT jumped();
            afterMove();
        }
        m_isSearching = walked < pageCount() && !tooManyMatches();
        if (!m_isSearching)
            m_reader->validLength = -1;
        Q_EMIT searchChanged();
        Q_EMIT redraw();
        m_listing.start();
    });
    connect(m_reader, &Reader::copied, this, [this](int version, const QString &text) {
        if (!m_originSource || version != m_originSource->version || text.isEmpty())
            return;
        QGuiApplication::clipboard()->setText(text, m_toSelectionClipboard ? QClipboard::Selection : QClipboard::Clipboard);
        qCDebug(PDF).noquote() << "clipboard" << m_toSelectionClipboard << text.left(200).replace(u'\n', u'|');
    });
    m_readingThread->start();
}

QString Doc::label() const
{
    const auto &sourceRef = m_loadingSource ? m_loadingSource : m_originSource;
    return sourceRef ? QFileInfo(sourceRef->path).fileName() : QString();
}

void Doc::setStatus(Status s)
{
    m_status = s;
    if (s != Loading) {
        m_longWait.stop();
        m_waiting = 0;
    }
    Q_EMIT statusChanged();
    Q_EMIT redraw();
    m_listing.start();
}

void Doc::open_up(const QUrl &address)
{
    if (!address.isLocalFile() && !address.scheme().isEmpty()) {
        Q_EMIT notification(tr("Only documents on this computer can be opened. Download the file first."));
        return;
    }
    const QString path = address.isLocalFile() ? address.toLocalFile() : address.path();
    if (path.isEmpty())
        return;
    const QString permissions = QFileInfo(path).canonicalFilePath();
    saveSpot(false);
    loadSource(std::make_shared<OriginSource>(OriginSource{permissions.isEmpty() ? QFileInfo(path).absoluteFilePath() : permissions, {}, ++m_version, false}));
}

void Doc::unlock(const QString &secret)
{
    if (m_loadingSource && !secret.isEmpty())
        loadSource(std::make_shared<OriginSource>(OriginSource{m_loadingSource->path, secret, ++m_version, m_loadingSource->again}));
}

void Doc::loadSource(const SourcePtr &sourceRef)
{
    m_loadingSource = sourceRef;
    const QFileInfo info(sourceRef->path);
    m_fileChangeTime = info.lastModified();
    m_fileSize = info.size();
    if (!sourceRef->again) {
        m_wrongPassword = false;
        m_waiting = 0;
        m_longWait.start(300);
        setStatus(Loading);
    }
    m_reader->validLength = -1;
    ++m_reader->validCopy;
    QMetaObject::invokeMethod(m_reader, [c = m_reader, sourceRef] { c->load(sourceRef); }, Qt::QueuedConnection);
}

void Doc::cancelOpening()
{
    if (m_status != Loading && m_status != Secret)
        return;
    ++m_version;
    m_loadingSource.reset();
    if (m_status == Loading) {
        newReader();
        m_originSource.reset();
    }
    m_originSource.reset();
    setStatus(NoDocument);
}

void Doc::loaded(const SourcePtr &sourceRef, const std::shared_ptr<Loaded> &co)
{
    if (sourceRef->version != m_version)
        return;
    if (co->result != Loaded::Success && sourceRef->again) {
        // The file is probably still being written: retry, keep the old version on screen
        m_loadingSource.reset();
        if (++m_attempts < 8) {
            m_fileChangeTime = {};
            m_again.start(1000);
        }
        // The reader still holds the old document, just under an older number
        return;
    }
    if (co->result == Loaded::IsLocked || co->result == Loaded::WrongPassword) {
        m_wrongPassword = co->result == Loaded::WrongPassword;
        return setStatus(Secret);
    }
    if (co->result != Loaded::Success) {
        m_errorHeading = tr("“%1” can't be opened").arg(label());
        switch (co->result) {
        case Loaded::Missing: m_error = tr("The file isn't there anymore. It may have been moved, renamed or deleted."); break;
        case Loaded::Inaccessible: m_error = tr("You don't have permission to read this file. Ask its owner for access."); break;
        case Loaded::Blank: m_error = tr("The file is empty. It may not have finished downloading. Try to get it again."); break;
        case Loaded::NotPdf: m_error = tr("The file isn't a PDF document, even if its name says so. Open it in another application."); break;
        default: m_error = tr("The file is damaged. It may not have finished downloading. Try to get it again."); break;
        }
        m_originSource.reset();
        return setStatus(Failure);
    }

    const bool again = sourceRef->again && m_core;
    m_originSource = sourceRef;
    m_loadingSource.reset();
    m_mayCopy = co->mayCopy;
    m_mayPrint = co->mayPrint;
    m_textsBeingRead.clear();
    m_links.clear();
    const QString wanted = m_query;
    m_query.clear();
    m_isSearching = false;
    if (again) {
        (*m_core)->swap_contents(r(co->widths), r(co->heights));
    } else {
        for (const auto &v : m_renderers)
            v.renderer->cancel = v.renderer->working;
        m_images.clear();
        m_core = core::newer(r(co->widths), r(co->heights), Ceiling);
        m_history.clear();
        m_historyPos = 0;
        (*m_core)->set_dark(m_options.dark_ones);
        (*m_core)->set_window(m_window.width(), m_window.height(), m_dpr, m_margin, m_space);
        const auto lastTime = core::memory_document(r(m_folder.toStdString()), r(sourceRef->path.toStdString()));
        if (!lastTime.path.empty())
            (*m_core)->restore(lastTime);
        if (m_slideshow)
            (*m_core)->set_presentation(true);
        m_history.append((*m_core)->record(""));
    }
    m_outline.apply(co->outline);
    setStatus(OpenedItem);
    Q_EMIT jumped();
    Q_EMIT searchChanged();
    Q_EMIT selectionChanged();
    afterMove();
    track();
    if (again && !wanted.isEmpty())
        search(wanted);
    if (!again)
        Q_EMIT opened();
    qCDebug(PDF) << (again ? "reloaded" : "loaded") << pageCount();
}

void Doc::track()
{
    if (const auto prior = m_watching.files() + m_watching.directories(); !prior.isEmpty())
        m_watching.removePaths(prior);
    if (m_originSource)
        m_watching.addPaths({m_originSource->path, QFileInfo(m_originSource->path).absolutePath()});
}

void Doc::fileChanged()
{
    if (!m_originSource || m_status != OpenedItem || m_loadingSource)
        return;
    const QFileInfo info(m_originSource->path);
    if (!info.exists() || (info.lastModified() == m_fileChangeTime && info.size() == m_fileSize))
        return;
    loadSource(std::make_shared<OriginSource>(OriginSource{m_originSource->path, m_originSource->secret, ++m_version, true}));
}

void Doc::afterMove()
{
    if (!core())
        return;
    const int before = int(m_view.side);
    m_view = (*m_core)->view();
    for (const auto &v : m_renderers)
        if (v.renderer->working && !(*m_core)->is_needed(v.renderer->working))
            v.renderer->cancel = v.renderer->working;
    split();
    m_texts.start();
    m_saveOption.start();
    if (int(m_view.side) != before)
        m_outline.setPage(int(m_view.side));
    Q_EMIT viewChanged();
    Q_EMIT redraw();
    m_listing.start();
}

void Doc::split()
{
    if (!core())
        return;
    for (int i = 0; i < m_renderers.size(); ++i) {
        auto *k = m_renderers[i].renderer;
        if (k->working)
            continue;
        const auto u = (*m_core)->following_todo(m_idleTime.isActive());
        for (const auto id : u.to_discard)
            m_images.remove(id);
        if (!u.id)
            break;
        k->working = u.id;
        const Assignment assignment{u.id, int(u.side), QSize(int(u.breadth), int(u.tallness)), QRect(int(u.x), int(u.y), int(u.w), int(u.h)), u.turn_angle, u.dark_ones};
        QMetaObject::invokeMethod(k, [k, sourceRef = m_originSource, assignment] { k->draw(sourceRef, assignment); }, Qt::QueuedConnection);
    }
}

void Doc::done(int who, quint64 id, const QImage &image, bool cancelled)
{
    m_renderers[who].renderer->working = 0;
    if (!m_core)
        return;
    if (cancelled) {
        (*m_core)->cancelled(id);
    } else if (image.isNull()) {
        (*m_core)->failed(id);
    } else if ((*m_core)->done(id)) {
        m_images.insert(id, image);
        Q_EMIT redraw();
        Q_EMIT previewDone(-1);
    }
    split();
    m_listing.start();
}

void Doc::readTexts()
{
    auto *j = core();
    if (!j)
        return;
    const quint32 od = j->on_screen_from(), po = qMin(j->on_screen_to(), od + 12);
    for (quint32 s = od; s < po; ++s) {
        if (m_textsBeingRead.contains(int(s)) || (j->has_text(s) && m_links.contains(int(s))))
            continue;
        m_textsBeingRead.insert(int(s));
        QMetaObject::invokeMethod(m_reader, [c = m_reader, version = m_originSource->version, s] { c->text(version, int(s)); }, Qt::QueuedConnection);
    }
}

void Doc::setWindow(QSizeF window, qreal dpr, qreal margin, qreal space)
{
    m_window = window;
    m_dpr = dpr;
    m_margin = margin;
    m_space = space;
    if (auto *j = core()) {
        j->set_window(window.width(), window.height(), dpr, margin, space);
        afterMove();
    }
}

void Doc::shiftTo(qreal x, qreal y)
{
    if (auto *j = core()) {
        j->shift_to(x, y);
        afterMove();
    }
}

void Doc::remind()
{
    m_history.resize(qMin(m_historyPos + 1, int(m_history.size())));
    if (!m_history.isEmpty())
        m_history.last() = (*m_core)->record("");
    if (m_history.size() >= MaxHistory)
        m_history.removeFirst();
}

void Doc::toSpot(int side, double ratio)
{
    auto *j = core();
    if (!j || side < 0)
        return;
    remind();
    j->to_spot(quint32(side), ratio);
    m_history.append(j->record(""));
    m_historyPos = int(m_history.size()) - 1;
    Q_EMIT jumped();
    afterMove();
}

void Doc::history(int direction)
{
    auto *j = core();
    if (!j || m_historyPos + direction < 0 || m_historyPos + direction >= m_history.size())
        return;
    m_history[m_historyPos] = j->record("");
    m_historyPos += direction;
    j->to_spot(m_history[m_historyPos].side, m_history[m_historyPos].ratio);
    Q_EMIT jumped();
    afterMove();
}

void Doc::toPageTop(int side)
{
    if (core())
        toSpot(qBound(1, side, pageCount()) - 1, 0);
}

void Doc::byPage(int how_many)
{
    if (auto *j = core()) {
        j->to_page_top(quint32(qBound(0, int(m_view.side) + how_many, pageCount() - 1)));
        Q_EMIT jumped();
        afterMove();
    }
}

void Doc::toOutlineRow(int line)
{
    const auto *p = m_outline.line(line);
    if (!p)
        return;
    if (p->side >= 0)
        toSpot(p->side, p->ratio);
    else if (!p->address.isEmpty())
        goToLink({{}, -1, 0, p->address, LinkItem::Web});
    else if (p->hasKids)
        m_outline.toggle(line);
}

void Doc::zoom_in(int direction)
{
    if (auto *j = core()) {
        j->zoom_in(j->degree(direction), m_window.width() / 2, m_window.height() / 2);
        Q_EMIT jumped();
        afterMove();
    }
}

void Doc::zoomToward(qreal multiple, QPointF kde)
{
    if (auto *j = core()) {
        m_idleTime.start();
        j->zoom_in(m_view.zoom_level * multiple, kde.x(), kde.y());
        Q_EMIT jumped();
        afterMove();
    }
}

void Doc::setPercent(int percent)
{
    if (auto *j = core()) {
        j->zoom_in(percent / 100.0, m_window.width() / 2, m_window.height() / 2);
        Q_EMIT jumped();
        afterMove();
    }
}

void Doc::setMode(int mode)
{
    if (auto *j = core()) {
        j->set_mode(quint8(mode));
        Q_EMIT jumped();
        afterMove();
    }
}

void Doc::turn(int byHowMany)
{
    if (auto *j = core()) {
        j->turn(quint8((m_view.turn_angle + byHowMany + 4) % 4));
        Q_EMIT jumped();
        Q_EMIT previewDone(-1);
        afterMove();
    }
}

void Doc::setPresentation(bool yes)
{
    if (yes == m_slideshow)
        return;
    m_slideshow = yes;
    if (auto *j = core()) {
        j->set_presentation(yes);
        Q_EMIT jumped();
        afterMove();
    }
    Q_EMIT viewChanged();
}

void Doc::setDark(bool yes)
{
    if (yes == m_options.dark_ones)
        return;
    m_options.dark_ones = yes;
    if (auto *j = core()) {
        j->set_dark(yes);
        afterMove();
    }
    Q_EMIT optionsChanged();
}

void Doc::setSidebar(bool yes)
{
    m_options.sidebar = yes;
    if (!yes)
        previewsFromTo(0, 0);
    Q_EMIT optionsChanged();
}

void Doc::setSidebarContents(bool yes)
{
    m_options.contents = yes;
    Q_EMIT optionsChanged();
}

void Doc::previewsFromTo(int od, int po)
{
    if (auto *j = core()) {
        j->set_sidebar(quint32(qMax(0, od)), quint32(qMax(0, po)));
        split();
    }
}

void Doc::search(const QString &query)
{
    auto *j = core();
    if (!j)
        return;
    j->cancel_search();
    m_query = query.simplified();
    m_searched = 0;
    m_isSearching = !m_query.isEmpty();
    static int latest = 0;
    m_reader->validLength = m_isSearching ? ++latest : -1;
    if (m_isSearching)
        QMetaObject::invokeMethod(m_reader, [c = m_reader, version = m_originSource->version, h = latest, d = m_query, s = int(m_view.side)] { c->search(version, h, d, s); }, Qt::QueuedConnection);
    Q_EMIT searchChanged();
    Q_EMIT redraw();
    m_listing.start();
}

void Doc::followingMatch(bool ahead)
{
    auto *j = core();
    if (!j || !j->match_count())
        return;
    j->following_match(ahead);
    j->reveal_match();
    Q_EMIT jumped();
    afterMove();
    Q_EMIT searchChanged();
}

void Doc::selectAll()
{
    if (auto *j = core()) {
        j->select_all();
        selectionWasChanged(false);
    }
}

void Doc::selectionWasChanged(bool completed)
{
    Q_EMIT selectionChanged();
    Q_EMIT redraw();
    m_listing.start();
    // Middle button pastes the last selection, expected on Linux
    if (completed && hasSelection() && m_mayCopy && QGuiApplication::clipboard()->supportsSelection()) {
        m_toSelectionClipboard = true;
        QMetaObject::invokeMethod(m_reader, [c = m_reader, version = m_originSource->version, m = (*m_core)->selection_bounds()] { c->copy(version, m); }, Qt::QueuedConnection);
    }
}

void Doc::copy()
{
    auto *j = core();
    if (!j || !j->has_selection())
        return;
    if (!m_mayCopy) {
        Q_EMIT notification(tr("The author of this document doesn't allow copying its text."));
        return;
    }
    ++m_reader->validCopy;
    m_toSelectionClipboard = false;
    QMetaObject::invokeMethod(m_reader, [c = m_reader, version = m_originSource->version, m = j->selection_bounds()] { c->copy(version, m); }, Qt::QueuedConnection);
}

const LinkItem *Doc::linkAt(QPointF kde) const
{
    if (!m_core || m_status != OpenedItem)
        return nullptr;
    const auto b = (*m_core)->from_window(kde.x(), kde.y());
    if (!b.applies || !b.inside)
        return nullptr;
    const auto it = m_links.constFind(int(b.side));
    if (it != m_links.cend())
        for (const auto &o : *it)
            if (o.kde.contains(b.x, b.y))
                return &o;
    return nullptr;
}

void Doc::goToLink(const LinkItem &link)
{
    switch (link.kind) {
    case LinkItem::Inside:
        return toSpot(link.side, link.ratio);
    case LinkItem::OtherFile:
        Q_EMIT notification(tr("This link leads to another file: %1. Open it from Files.").arg(link.address));
        return;
    case LinkItem::Program:
        Q_EMIT notification(tr("This link would start a program: %1. For your safety, it was blocked.").arg(link.address));
        return;
    case LinkItem::Web:
        break;
    }
    const QUrl u(link.address.trimmed(), QUrl::TolerantMode);
    static const QStringList allowed{u"http"_s, u"https"_s, u"mailto"_s};
    if (!u.isValid() || !allowed.contains(u.scheme().toLower())) {
        Q_EMIT notification(tr("This link was blocked because it doesn't lead to a web page: %1").arg(link.address.left(300)));
        return;
    }
    // Full encoded address, so spoofed lookalike letters in the domain show
    Q_EMIT webLink(QString::fromLatin1(u.toEncoded()));
    qCDebug(PDF).noquote() << "link" << u.toEncoded();
}

void Doc::openOnWeb(const QString &address)
{
    qCDebug(PDF).noquote() << "opening" << address;
    if (!QDesktopServices::openUrl(QUrl(address)))
        Q_EMIT notification(tr("The link couldn't be opened. Set a default web browser and try again."));
}

void Doc::toClipboard(const QString &text)
{
    QGuiApplication::clipboard()->setText(text);
}

void Doc::printDocument(QWindow *window)
{
    if (!core())
        return;
    if (!m_mayPrint) {
        Q_EMIT notification(tr("The author of this document doesn't allow printing it."));
        return;
    }
    m_printing.ask(m_originSource, label(), pageCount(), int(m_view.side), m_view.turn_angle, window);
}

void Doc::saveSpot(bool immediateLimit)
{
    m_saveOption.stop();
    if (!core() || !m_originSource)
        return;
    const std::string folder = m_folder.toStdString();
    auto record = (*m_core)->record(r(m_originSource->path.toStdString()));
    if (m_slideshow) {
        record.mode = 1;
    }
    if (immediateLimit)
        core::memory_save_document(r(folder), std::move(record));
    else
        QThreadPool::globalInstance()->start([folder, record = std::make_shared<core::Record>(std::move(record))] { core::memory_save_document(r(folder), std::move(*record)); });
}

void Doc::save()
{
    QThreadPool::globalInstance()->waitForDone();
    saveSpot(true);
    if (!core::memory_save_options(r(m_folder.toStdString()), m_options))
        qCWarning(PDF) << "Could not save settings to" << m_folder;
}

void Doc::dumpStatus()
{
    if (!PDF().isDebugEnabled())
        return;
    const auto o = m_core ? (*m_core)->where_page(m_view.side) : core::Rectangle{};
    qCDebug(PDF).noquote().nospace() << "status=" << m_status << " side=" << side() << " z=" << pageCount() << " percent=" << percent() << " mode=" << mode() << " turn_angle=" << turn_angle()
                                     << " y=" << qRound(offsetY()) << " found_match=" << matchOrder() << "/" << match_count() << " isSearching=" << m_isSearching << " selection=" << hasSelection()
                                     << " images=" << m_images.size() << " memory=" << (m_core ? (*m_core)->taken() >> 20 : 0) << " sharp=" << (core() && (*m_core)->all_sharp())
                                     << " text=" << (core() && (*m_core)->has_text(m_view.side)) << " kde=" << qRound(m_startPoint.x() + o.x) << "," << qRound(m_startPoint.y() + o.y) << ","
                                     << qRound(o.w) << "," << qRound(o.h) << " query=" << m_query;
}
