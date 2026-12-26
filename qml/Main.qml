// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Dialogs
import Design
import PdfApp.Core

AppWindow {
    id: window
    property url file
    title: dock.status !== Doc.NoDocument && dock.label ? qsTr("%1 – PDF").arg(dock.label) : qsTr("PDF Viewer")
    defaults: Qt.size(1000, 800)
    minimumWidth: 640; minimumHeight: 420
    visible: true

    readonly property bool hasDocument: dock.status === Doc.OpenedItem
    readonly property bool slideshow: dock.slideshow
    readonly property bool narrow: width < 720
    property bool sidebarOverContents: false
    readonly property bool sidebarShown: hasDocument && !slideshow && (narrow ? sidebarOverContents : dock.sidebar)
    readonly property bool typingNow: activeFocusItem instanceof TextInput
    property int beforePresentation: Window.Windowed
    onNarrowChanged: sidebarOverContents = false
    onClosing: dock.save()
    Component.onCompleted: { pages.forceActiveFocus(); if (file.toString() !== "") dock.open_up(file) }

    function toggleSidebar() { if (narrow) sidebarOverContents = !sidebarOverContents; else dock.sidebar = !dock.sidebar }
    function toggleSlideshow() {
        if (slideshow) { dock.slideshow = false; visibility = beforePresentation }
        else if (hasDocument) { beforePresentation = visibility; searching.closeUp(); dock.slideshow = true; visibility = Window.FullScreen; controls.wake(); pages.forceActiveFocus() }
    }

    Doc {
        id: dock
        onWebLink: a => question.reveal(a)
        onNotification: t => message.error(t)
        onOpened: { message.closeUp(); pages.forceActiveFocus() }
    }

    Shortcut { sequences: ["Ctrl+O"]; onActivated: selection.open() }
    Shortcut { sequences: ["Ctrl+W", "Ctrl+Q"]; onActivated: window.close() }
    Shortcut { sequences: ["Ctrl+P"]; enabled: window.hasDocument && !dock.isPrinting; onActivated: dock.printDocument(window) }
    Shortcut { sequences: ["Ctrl+F"]; enabled: window.hasDocument && !window.slideshow; onActivated: searching.open_up() }
    Shortcut { sequences: ["F3", "Ctrl+G"]; enabled: searching.visible; onActivated: searching.following(true) }
    Shortcut { sequences: ["Shift+F3", "Ctrl+Shift+G", "Shift+Return"]; enabled: searching.visible; onActivated: searching.following(false) }
    Shortcut { sequences: ["Ctrl++", "Ctrl+=", "Ctrl+Num++"]; enabled: window.hasDocument; onActivated: dock.zoom_in(1) }
    Shortcut { sequences: ["Ctrl+-", "Ctrl+Num+-"]; enabled: window.hasDocument; onActivated: dock.zoom_in(-1) }
    Shortcut { sequences: ["Ctrl+0"]; enabled: window.hasDocument; onActivated: dock.setMode(1) }
    Shortcut { sequences: ["Ctrl+L"]; enabled: window.hasDocument && !window.slideshow; onActivated: toolRow.toPageTop() }
    Shortcut { sequences: ["F9"]; enabled: window.hasDocument && !window.slideshow; onActivated: window.toggleSidebar() }
    Shortcut { sequences: ["F11", "F5"]; enabled: window.hasDocument; onActivated: window.toggleSlideshow() }
    Shortcut { sequences: ["Alt+Left"]; enabled: dock.canUndo; onActivated: dock.back() }
    Shortcut { sequences: ["Alt+Right"]; enabled: dock.canGoForward; onActivated: dock.forward() }
    Shortcut { sequences: ["Ctrl+C"]; enabled: !window.typingNow && dock.hasSelection; onActivated: dock.copy() }
    Shortcut { sequences: ["Ctrl+A"]; enabled: !window.typingNow && window.hasDocument; onActivated: dock.selectAll() }
    Shortcut { sequences: ["Menu", "Shift+F10"]; enabled: window.hasDocument && !window.typingNow; onActivated: pages.menu(pages.width / 2, pages.height / 3) }
    Shortcut {
        sequences: ["Escape"]
        enabled: menu.visible || question.visible || window.slideshow || searching.visible || window.sidebarOverContents
        onActivated: menu.visible ? menu.closeUp() : question.visible ? question.closeUp() : window.slideshow ? window.toggleSlideshow() : searching.visible ? searching.closeUp() : window.sidebarOverContents = false
    }

    FileDialog {
        id: selection
        title: qsTr("Open a document")
        nameFilters: [qsTr("PDF documents") + " (*.pdf *.PDF)", qsTr("All files") + " (*)"]
        onAccepted: dock.open_up(selectedFile)
    }

    ToolRow {
        id: toolRow
        doc: dock
        visible: !window.slideshow
        sidebarOpened: window.sidebarShown
        onSidebar: { window.tooltip(null); window.toggleSidebar() }
        onSearching: searching.visible ? searching.closeUp() : searching.open_up()
        onDone: pages.forceActiveFocus()
        onFollowing: u => { window.tooltip(null); menu.entries = window.mainMenu(); menu.reveal(u, u.width - menu.breadth, u.height + Tokens.space1, "") }
        onScaleFactor: u => { window.tooltip(null); menu.entries = window.scaleMenu(); menu.reveal(u, 0, u.height + Tokens.space1, "") }
    }

    Item {
        id: center
        anchors { left: parent.left; right: parent.right; top: window.slideshow ? parent.top : toolRow.bottom; bottom: statusBar.visible ? statusBar.top : parent.bottom }
        Rectangle {
            id: area
            anchors { fill: parent; leftMargin: window.sidebarShown && !window.narrow ? Tokens.sizeSidebarWidth : 0 }
            color: Tokens.backdrop
            ViewDisplay {
                id: pages
                anchors.fill: parent
                doc: dock
                visible: window.hasDocument
                focus: true
                margin: Tokens.space4; space: Tokens.space3
                selectionColor: Tokens.fill; matchColor: Tokens.warning; outlineColor: Tokens.outline
                offsetDuration: Tokens.reduceMotion ? 0 : Tokens.durationSmall
                hideIndicator: window.slideshow && !controls.shown
                activeFocusOnTab: true
                Accessible.role: Accessible.Document
                Accessible.name: qsTr("Page %1 of %2").arg(dock.side).arg(dock.pageCount)
                function menu(x, y) { window.pageMenu(x, y) }
                onRightClick: (x, y) => window.pageMenu(x, y)
                onMouseMotion: if (window.slideshow) controls.wake()
            }
            Offset {
                visible: pages.visible && !window.slideshow && total > window_ + 1
                readonly property real window_: pages.height
                anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
                place: dock.offsetY; total: dock.contentHeight; window: pages.height
                onTo: p => dock.shiftTo(dock.offsetX, p)
            }
            Offset {
                vertical: false
                visible: pages.visible && !window.slideshow && dock.contentBreadth > pages.width + 1
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; rightMargin: Tokens.space3 }
                place: dock.offsetX; total: dock.contentBreadth; window: pages.width
                onTo: p => dock.shiftTo(p, dock.offsetY)
            }
            Intro { doc: dock; onOpenButton: selection.open() }
            Searching { id: searching; doc: dock; anchors { right: parent.right; top: parent.top; rightMargin: Tokens.space4; topMargin: Tokens.space3 } onClosed: pages.forceActiveFocus() }
            Message { id: message; anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: Tokens.space4 } }
            PresentationControls { id: controls; doc: dock; visible: window.slideshow && opacity > 0; anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: Tokens.space5 } onEnd: window.toggleSlideshow() }
            DropArea {
                anchors.fill: parent
                onEntered: u => u.accepted = u.hasUrls
                onDropped: u => { if (u.hasUrls && u.urls.length > 0) { dock.open_up(u.urls[0]); u.accept(Qt.CopyAction) } }
                Rectangle { anchors.fill: parent; visible: parent.containsDrag; color: "transparent"; border { width: Tokens.focusWidth; color: Tokens.accent } }
            }
        }
        MouseArea { anchors.fill: parent; enabled: window.sidebarOverContents; visible: enabled; onClicked: window.sidebarOverContents = false }
        Loader {
            active: window.sidebarShown
            width: Tokens.sizeSidebarWidth; height: parent.height
            sourceComponent: Item {
                Rectangle { anchors.fill: parent; visible: window.narrow; color: Tokens.raised }
                Sidebar { anchors.fill: parent; doc: dock; onChosenCount: { window.sidebarOverContents = false; pages.forceActiveFocus() } }
            }
        }
    }

    StatusLine {
        id: statusBar
        anchors.bottom: parent.bottom
        visible: !window.slideshow && (dock.isPrinting || (dock.isSearching && longWait.uz))
        text: dock.isPrinting ? qsTr("Printing page %1 of %2").arg(Math.min(dock.printed + 1, dock.toPrint)).arg(dock.toPrint) : qsTr("Searched %1 of %2 pages").arg(dock.searched).arg(dock.pageCount)
        // A short search does not flash the line
        Timer { id: longWait; property bool uz: false; interval: 300; running: dock.isSearching; onRunningChanged: if (!dock.isSearching) uz = false; onTriggered: uz = true }
    }

    function mainMenu() {
        const m = hasDocument
        return [
            { text: qsTr("Open…"), hotkey: "Ctrl+O", action: () => selection.open() },
            dock.isPrinting ? { text: qsTr("Cancel printing"), action: () => dock.cancelPrinting() } : { text: qsTr("Print…"), hotkey: "Ctrl+P", is_off: !m, action: () => dock.printDocument(window) },
            { text: qsTr("Fit whole page"), separated: true, is_off: !m, isChecked: m && dock.mode === 2, action: () => dock.setMode(2) },
            { text: qsTr("Rotate right"), is_off: !m, action: () => dock.turn(1) },
            { text: qsTr("Rotate left"), is_off: !m, action: () => dock.turn(-1) },
            { text: qsTr("Dark pages"), isChecked: dock.dark_ones, action: () => dock.dark_ones = !dock.dark_ones },
            { text: qsTr("Presentation"), hotkey: "F11", is_off: !m, action: () => window.toggleSlideshow() },
            { text: qsTr("Back to previous place"), hotkey: qsTr("Alt+Left"), separated: true, is_off: !dock.canUndo, action: () => dock.back() }
        ]
    }
    function scaleMenu() {
        const percentLabel = p => ({ text: qsTr("%1 %").arg(p), isChecked: dock.mode === 0 && dock.percent === p, action: () => dock.setPercent(p) })
        return [
            { text: qsTr("Fit to width"), isChecked: dock.mode === 1, action: () => dock.setMode(1) },
            { text: qsTr("Fit whole page"), isChecked: dock.mode === 2, action: () => dock.setMode(2) },
            Object.assign(percentLabel(50), { separated: true }), percentLabel(75), percentLabel(100), percentLabel(125), percentLabel(150), percentLabel(200), percentLabel(400)
        ]
    }
    function pageMenu(x, y) {
        menu.entries = slideshow ? [{ text: qsTr("Exit presentation"), hotkey: "Esc", action: () => window.toggleSlideshow() }] : [
            { text: qsTr("Copy"), hotkey: "Ctrl+C", is_off: !dock.hasSelection, action: () => dock.copy() },
            { text: qsTr("Select all"), hotkey: "Ctrl+A", action: () => dock.selectAll() },
            { text: qsTr("Find in document"), hotkey: "Ctrl+F", separated: true, action: () => searching.open_up() },
            { text: qsTr("Back to previous place"), hotkey: qsTr("Alt+Left"), is_off: !dock.canUndo, action: () => dock.back() }
        ]
        menu.reveal(pages, x, y, "")
    }

    LinkQuestion { id: question; onOpenButton: a => dock.openOnWeb(a); onCopy: a => dock.toClipboard(a); onClosed: pages.forceActiveFocus() }
    PopupMenu { id: menu; breadth: 288 }
}
