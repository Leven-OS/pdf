// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "renderer.h"
#include "outline.h"
#include "printing.h"
#include <QFileSystemWatcher>
#include <QHash>
#include <QSet>
#include <QTimer>
#include <QUrl>

// Open document as seen by the window; main thread only, never waits on disk or Poppler
class Doc : public QObject
{
    Q_OBJECT
    Q_PROPERTY(Status status READ status NOTIFY statusChanged)
    Q_PROPERTY(QString errorHeading READ errorHeading NOTIFY statusChanged)
    Q_PROPERTY(QString error READ error NOTIFY statusChanged)
    Q_PROPERTY(bool wrongPassword READ wrongPassword NOTIFY statusChanged)
    Q_PROPERTY(QString label READ label NOTIFY statusChanged)
    Q_PROPERTY(bool waitingLong READ waitingLong NOTIFY statusChanged)
    Q_PROPERTY(bool waitingTooLong READ waitingTooLong NOTIFY statusChanged)
    Q_PROPERTY(int pageCount READ pageCount NOTIFY statusChanged)
    Q_PROPERTY(bool mayPrint READ mayPrint NOTIFY statusChanged)
    Q_PROPERTY(Outline *outline READ outline CONSTANT)

    Q_PROPERTY(int side READ side NOTIFY viewChanged)
    Q_PROPERTY(int percent READ percent NOTIFY viewChanged)
    Q_PROPERTY(int mode READ mode NOTIFY viewChanged)
    Q_PROPERTY(int turn_angle READ turn_angle NOTIFY viewChanged)
    Q_PROPERTY(qreal offsetX READ offsetX NOTIFY viewChanged)
    Q_PROPERTY(qreal offsetY READ offsetY NOTIFY viewChanged)
    Q_PROPERTY(qreal contentBreadth READ contentBreadth NOTIFY viewChanged)
    Q_PROPERTY(qreal contentHeight READ contentHeight NOTIFY viewChanged)
    Q_PROPERTY(bool slideshow READ slideshow WRITE setPresentation NOTIFY viewChanged)
    Q_PROPERTY(bool canUndo READ canUndo NOTIFY viewChanged)
    Q_PROPERTY(bool canGoForward READ canGoForward NOTIFY viewChanged)

    Q_PROPERTY(bool hasSelection READ hasSelection NOTIFY selectionChanged)
    Q_PROPERTY(QString query READ query NOTIFY searchChanged)
    Q_PROPERTY(int match_count READ match_count NOTIFY searchChanged)
    Q_PROPERTY(int matchOrder READ matchOrder NOTIFY searchChanged)
    Q_PROPERTY(bool tooManyMatches READ tooManyMatches NOTIFY searchChanged)
    Q_PROPERTY(bool isSearching READ isSearching NOTIFY searchChanged)
    Q_PROPERTY(int searched READ searched NOTIFY searchChanged)

    Q_PROPERTY(bool isPrinting READ isPrinting NOTIFY printingChanged)
    Q_PROPERTY(int printed READ printed NOTIFY printingChanged)
    Q_PROPERTY(int toPrint READ toPrint NOTIFY printingChanged)

    Q_PROPERTY(bool dark_ones READ dark_ones WRITE setDark NOTIFY optionsChanged)
    Q_PROPERTY(bool sidebar READ sidebar WRITE setSidebar NOTIFY optionsChanged)
    Q_PROPERTY(bool sidebarContents READ sidebarContents WRITE setSidebarContents NOTIFY optionsChanged)

public:
    enum Status { NoDocument, Loading, Secret, OpenedItem, Failure };
    Q_ENUM(Status)
    explicit Doc(QObject *owner = nullptr);
    ~Doc() override;

    Status status() const { return m_status; }
    QString errorHeading() const { return m_errorHeading; }
    QString error() const { return m_error; }
    bool wrongPassword() const { return m_wrongPassword; }
    QString label() const;
    bool waitingLong() const { return m_waiting > 0; }
    bool waitingTooLong() const { return m_waiting > 1; }
    int pageCount() const { return m_status == OpenedItem ? int((*m_core)->count()) : 0; }
    bool mayPrint() const { return m_mayPrint; }
    Outline *outline() { return &m_outline; }

    int side() const { return m_status == OpenedItem ? int(m_view.side) + 1 : 0; }
    int percent() const { return qRound(m_view.zoom_level * 100); }
    int mode() const { return m_view.mode; }
    int turn_angle() const { return m_view.turn_angle; }
    qreal offsetX() const { return m_view.x; }
    qreal offsetY() const { return m_view.y; }
    qreal contentBreadth() const { return m_view.breadth; }
    qreal contentHeight() const { return m_view.tallness; }
    bool slideshow() const { return m_slideshow; }
    void setPresentation(bool yes);
    bool canUndo() const { return m_historyPos > 0; }
    bool canGoForward() const { return m_historyPos + 1 < m_history.size(); }

    bool hasSelection() const { return m_core && (*m_core)->has_selection(); }
    QString query() const { return m_query; }
    int match_count() const { return m_core ? int((*m_core)->match_count()) : 0; }
    int matchOrder() const { return m_core ? int((*m_core)->match_order()) : 0; }
    bool tooManyMatches() const { return match_count() >= int(core::max_matches()); }
    bool isSearching() const { return m_isSearching; }
    int searched() const { return m_searched; }
    bool isPrinting() const { return m_toPrint > 0; }
    int printed() const { return m_printed; }
    int toPrint() const { return m_toPrint; }

    bool dark_ones() const { return m_options.dark_ones; }
    void setDark(bool yes);
    bool sidebar() const { return m_options.sidebar; }
    void setSidebar(bool yes);
    bool sidebarContents() const { return m_options.contents; }
    void setSidebarContents(bool yes);

    Q_INVOKABLE void open_up(const QUrl &address);
    Q_INVOKABLE void unlock(const QString &secret);
    Q_INVOKABLE void cancelOpening();
    Q_INVOKABLE void toPageTop(int side); // from one
    Q_INVOKABLE void byPage(int how_many);
    Q_INVOKABLE void toOutlineRow(int line);
    Q_INVOKABLE void shiftTo(qreal x, qreal y);
    Q_INVOKABLE void zoom_in(int direction);
    Q_INVOKABLE void setPercent(int percent);
    Q_INVOKABLE void setMode(int mode);
    Q_INVOKABLE void turn(int byHowMany);
    Q_INVOKABLE void back() { history(-1); }
    Q_INVOKABLE void forward() { history(1); }
    Q_INVOKABLE void search(const QString &query);
    Q_INVOKABLE void followingMatch(bool ahead);
    Q_INVOKABLE void copy();
    Q_INVOKABLE void selectAll();
    Q_INVOKABLE void previewsFromTo(int od, int po);
    Q_INVOKABLE void printDocument(QWindow *window);
    Q_INVOKABLE void cancelPrinting() { m_printing.cancel(); }
    Q_INVOKABLE void openOnWeb(const QString &address);
    Q_INVOKABLE void toClipboard(const QString &text);
    Q_INVOKABLE void save();

    core::Core *core() { return m_core && m_status == OpenedItem ? &**m_core : nullptr; }
    QImage image(quint64 id) const { return m_images.value(id); }
    void setWindow(QSizeF window, qreal dpr, qreal margin, qreal space);
    void zoomToward(qreal multiple, QPointF kde);
    const LinkItem *linkAt(QPointF kde) const;
    void goToLink(const LinkItem &link);
    void selectionWasChanged(bool completed);
    void setOrigin(QPointF p) { m_startPoint = p; }

Q_SIGNALS:
    void statusChanged();
    void viewChanged();
    void selectionChanged();
    void searchChanged();
    void printingChanged();
    void optionsChanged();
    void redraw();
    void previewDone(int side);
    // The window jumped elsewhere, a running smooth scroll is void
    void jumped();
    void webLink(const QString &address);
    void notification(const QString &text);
    void opened();

private:
    void newReader();
    void loadSource(const SourcePtr &sourceRef);
    void loaded(const SourcePtr &sourceRef, const std::shared_ptr<Loaded> &co);
    void setStatus(Status s);
    void afterMove();
    void split();
    void done(int who, quint64 id, const QImage &image, bool cancelled);
    void readTexts();
    void remind();
    void history(int direction);
    void toSpot(int side, double ratio);
    void track();
    void fileChanged();
    void saveSpot(bool immediateLimit);
    void dumpStatus();

    struct Thread {
        QThread *thread = nullptr;
        Renderer *renderer = nullptr;
    };
    QList<Thread> m_renderers;
    QThread *m_readingThread = nullptr;
    Reader *m_reader = nullptr;

    std::optional<rust::Box<core::Core>> m_core;
    core::View m_view{};
    QHash<quint64, QImage> m_images;
    SourcePtr m_originSource;
    SourcePtr m_loadingSource;
    int m_version = 0;
    Status m_status = NoDocument;
    int m_waiting = 0;
    QString m_errorHeading, m_error, m_docTitle;
    bool m_wrongPassword = false, m_mayCopy = true, m_mayPrint = true, m_slideshow = false;
    Outline m_outline;
    Printing m_printing;
    int m_printed = 0, m_toPrint = 0;

    QSizeF m_window{1, 1};
    qreal m_dpr = 1, m_margin = 0, m_space = 0;
    QPointF m_startPoint;

    QSet<int> m_textsBeingRead;
    QHash<int, QList<LinkItem>> m_links;
    QString m_query;
    bool m_isSearching = false;
    int m_searched = 0;
    bool m_toSelectionClipboard = false;

    QList<core::Record> m_history;
    int m_historyPos = 0;

    core::Options m_options{};
    QString m_folder;
    QFileSystemWatcher m_watching;
    QDateTime m_fileChangeTime;
    qint64 m_fileSize = 0;
    int m_attempts = 0;
    QTimer m_longWait, m_texts, m_idleTime, m_saveOption, m_again, m_listing;
};
