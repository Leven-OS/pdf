// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Design
import PdfApp.Core

ToolbarRow {
    id: toolRow
    required property Doc doc
    property bool sidebarOpened: false
    signal sidebar()
    signal searching()
    signal following(Item u)
    signal scaleFactor(Item u)
    signal done()
    readonly property bool hasDocument: doc.status === Doc.OpenedItem
    function toPageTop() { number.takeFocus(); number.input.selectAll() }

    component Divider: Rectangle { width: 1; height: Tokens.space5; color: Tokens.line; anchors.verticalCenter: parent.verticalCenter }

    Row {
        height: parent.height
        spacing: Tokens.space1
        IconButton { character: "sidebar"; hintLabel: toolRow.sidebarOpened ? qsTr("Hide side panel") : qsTr("Show side panel"); enabled: toolRow.hasDocument; anchors.verticalCenter: parent.verticalCenter; onTapped: toolRow.sidebar() }
        Item { width: Tokens.space1; height: 1 }
        Divider {}
        Item { width: Tokens.space1; height: 1 }
        Row {
            anchors.verticalCenter: parent.verticalCenter
            spacing: Tokens.space2
            opacity: toolRow.hasDocument ? 1 : 0.4
            TextLabel { anchors.verticalCenter: parent.verticalCenter; text: qsTr("Page") }
            Field {
                id: number
                width: Math.max(Tokens.space7, len.advanceWidth + 2 * Tokens.space3)
                enabled: toolRow.hasDocument
                input.horizontalAlignment: TextInput.AlignHCenter
                input.inputMethodHints: Qt.ImhDigitsOnly
                input.validator: IntValidator { bottom: 1; top: 9999999 }
                input.font.features: ({ "tnum": 1 })
                input.Accessible.name: qsTr("Page number")
                function restore() { text = toolRow.doc.side > 0 ? toolRow.doc.side : "" }
                onConfirmed: t => { toolRow.doc.toPageTop(parseInt(t)); restore(); toolRow.done() }
                onCancelled: { restore(); toolRow.done() }
                TextMetrics { id: len; font: number.input.font; text: String(toolRow.doc.pageCount) }
                Connections { target: toolRow.doc; function onViewChanged() { if (!number.input.activeFocus) number.restore() } function onStatusChanged() { number.restore() } }
                Connections { target: number.input; function onActiveFocusChanged() { if (number.input.activeFocus) number.input.selectAll(); else number.restore() } }
            }
            TextLabel { anchors.verticalCenter: parent.verticalCenter; text: qsTr("of %1").arg(toolRow.doc.pageCount); color: Tokens.text2; font.features: ({ "tnum": 1 }); visible: toolRow.hasDocument }
        }
        Item { width: Tokens.space1; height: 1 }
        Divider {}
        Item { width: Tokens.space1; height: 1 }
        IconButton { character: "minus"; hintLabel: qsTr("Zoom out"); enabled: toolRow.hasDocument; anchors.verticalCenter: parent.verticalCenter; onTapped: toolRow.doc.zoom_in(-1) }
        PushButton {
            id: percentLabel
            anchors.verticalCenter: parent.verticalCenter
            width: Tokens.sizeToggle + Tokens.space2; height: Tokens.sizeControl
            enabled: toolRow.hasDocument; opacity: enabled ? 1 : 0.4
            hintLabel: qsTr("Choose zoom"); tooltip: true
            onTapped: toolRow.scaleFactor(percentLabel)
            TextLabel { anchors.centerIn: parent; text: toolRow.hasDocument ? qsTr("%1 %").arg(toolRow.doc.percent) : "–"; font.features: ({ "tnum": 1 }) }
        }
        IconButton { character: "plus"; hintLabel: qsTr("Zoom in"); enabled: toolRow.hasDocument; anchors.verticalCenter: parent.verticalCenter; onTapped: toolRow.doc.zoom_in(1) }
        IconButton { character: "fitWidth"; hintLabel: qsTr("Fit to width"); chosen: toolRow.hasDocument && toolRow.doc.mode === 1; enabled: toolRow.hasDocument; anchors.verticalCenter: parent.verticalCenter; onTapped: toolRow.doc.setMode(1) }
    }
    Row {
        anchors.right: parent.right
        height: parent.height
        spacing: Tokens.space1
        IconButton { character: "searchField"; hintLabel: qsTr("Find in document"); enabled: toolRow.hasDocument; anchors.verticalCenter: parent.verticalCenter; onTapped: toolRow.searching() }
        IconButton { id: tri; character: "following"; hintLabel: qsTr("More"); anchors.verticalCenter: parent.verticalCenter; onTapped: toolRow.following(tri) }
    }
}
