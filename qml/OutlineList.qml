// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Design
import PdfApp.Core

ListView {
    id: list
    required property Doc doc
    signal chosenCount()
    model: doc.outline
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    reuseItems: true
    Connections { target: list.doc.outline; function onCurrentChanged() { list.reveal() } }
    Component.onCompleted: Qt.callLater(reveal)
    function reveal() { if (doc.outline.current >= 0) positionViewAtIndex(doc.outline.current, ListView.Contain) }
    delegate: Item {
        id: line
        required property int index
        required property string label
        required property int level
        required property int side
        required property bool hasKids
        required property bool expanded
        readonly property int indent: Math.min(level, 4) * Tokens.space3
        width: ListView.view.width; height: Tokens.sizeControl
        PushButton {
            id: button
            anchors { fill: parent; leftMargin: Tokens.space1; rightMargin: Tokens.space1 }
            chosen: list.doc.outline.current === line.index
            hintLabel: line.label
            tooltip: text.truncated
            Accessible.role: Accessible.TreeItem
            onTapped: { list.doc.toOutlineRow(line.index); if (line.side > 0) list.chosenCount() }
            Keys.onRightPressed: if (line.hasKids && !line.expanded) list.doc.outline.toggle(line.index)
            Keys.onLeftPressed: if (line.hasKids && line.expanded) list.doc.outline.toggle(line.index)
            TextLabel {
                id: text
                anchors { left: parent.left; right: number.left; leftMargin: Tokens.space5 + line.indent; rightMargin: Tokens.space2; verticalCenter: parent.verticalCenter }
                text: line.label; elide: Text.ElideRight
                styleName: button.chosen ? "emphasis" : "text"
            }
            TextLabel { id: number; anchors { right: parent.right; rightMargin: Tokens.space2; verticalCenter: parent.verticalCenter } styleName: "male"; text: line.side > 0 ? line.side : ""; font.features: ({ "tnum": 1 }) }
        }
        // Separate from the row so it gets its own click
        PushButton {
            visible: line.hasKids
            x: Tokens.space1 + line.indent; width: Tokens.space5; height: parent.height; corner: Tokens.radiusXs
            activeFocusOnTab: false
            hintLabel: line.expanded ? qsTr("Collapse") : qsTr("Expand")
            onTapped: list.doc.outline.toggle(line.index)
            Character { anchors.centerIn: parent; name: line.expanded ? "down" : "toRight"; extent: 14; tint: Tokens.text2 }
        }
    }
    Offset {
        parent: list
        anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
        place: list.contentY - list.originY; total: list.contentHeight; window: list.height
        onTo: p => list.contentY = list.originY + Math.max(0, Math.min(p, list.contentHeight - list.height))
    }
}
