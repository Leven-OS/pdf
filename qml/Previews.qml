// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Design
import PdfApp.Core

ListView {
    id: list
    required property Doc doc
    signal chosenCount()
    readonly property int rowHeight: 160
    model: doc.pageCount
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    reuseItems: true
    currentIndex: -1
    function span() {
        if (doc.pageCount > 0)
            doc.previewsFromTo(Math.floor(contentY / rowHeight) - 1, Math.ceil((contentY + height) / rowHeight) + 1)
    }
    onContentYChanged: Qt.callLater(span)
    onHeightChanged: Qt.callLater(span)
    onCountChanged: Qt.callLater(reveal)
    Component.onCompleted: Qt.callLater(reveal)
    Component.onDestruction: doc.previewsFromTo(0, 0)
    function reveal() { if (doc.side > 0) positionViewAtIndex(doc.side - 1, ListView.Contain); span() }
    Connections {
        target: list.doc
        property int lastTime: 0
        function onViewChanged() { if (list.doc.side !== lastTime) { lastTime = list.doc.side; if (!offset.holds) list.reveal() } }
    }
    delegate: Item {
        id: line
        required property int index
        width: ListView.view.width; height: list.rowHeight
        PushButton {
            anchors { fill: parent; leftMargin: Tokens.space1; rightMargin: Tokens.space3; topMargin: 1; bottomMargin: 1 }
            chosen: list.doc.side === line.index + 1
            hintLabel: qsTr("Page %1").arg(line.index + 1)
            activeFocusOnTab: chosen
            onTapped: { list.doc.toPageTop(line.index + 1); list.chosenCount() }
            TextLabel {
                x: Tokens.space1; width: Tokens.space6; y: Tokens.space2
                horizontalAlignment: Text.AlignRight
                styleName: "male"; text: line.index + 1
                color: parent.parent.chosen ? Tokens.text : Tokens.text2
                font.features: ({ "tnum": 1 })
            }
            Item {
                id: decoration
                anchors { fill: parent; leftMargin: Tokens.space1 + Tokens.space6 + Tokens.space2; rightMargin: Tokens.space2; topMargin: Tokens.space2; bottomMargin: Tokens.space2 }
                PagePreview {
                    id: preview
                    doc: list.doc; side: line.index
                    width: Math.round(Math.min(decoration.width, decoration.height / ratio)); height: Math.round(width * ratio)
                    Rectangle { anchors { fill: parent; margins: -1 } color: "transparent"; border { width: 1; color: Tokens.outline } }
                }
            }
        }
    }
    Offset {
        id: offset
        parent: list
        anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
        place: list.contentY - list.originY; total: list.contentHeight; window: list.height
        onTo: p => list.contentY = list.originY + Math.max(0, Math.min(p, list.contentHeight - list.height))
    }
}
