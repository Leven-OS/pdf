// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Design
import PdfApp.Core

Item {
    id: sidebar
    required property Doc doc
    readonly property bool hasContents: doc.outline.count > 0
    readonly property bool withContents: hasContents && doc.sidebarContents
    signal chosenCount()

    Row {
        id: tabs
        visible: sidebar.hasContents
        x: Tokens.space1; y: Tokens.space1
        width: parent.width - 2 * Tokens.space1; height: visible ? Tokens.sizeControl : 0
        Repeater {
            model: [qsTr("Pages"), qsTr("Contents")]
            delegate: PushButton {
                id: tab1
                required property int index
                required property string modelData
                width: tabs.width / 2; height: Tokens.sizeControl
                chosen: sidebar.withContents === (index === 1); bookmark: true
                hintLabel: modelData
                Accessible.role: Accessible.PageTab
                Accessible.selected: chosen
                onTapped: sidebar.doc.sidebarContents = index === 1
                TextLabel { anchors.centerIn: parent; text: tab1.modelData; styleName: tab1.chosen ? "emphasis" : "text" }
            }
        }
    }
    Loader {
        anchors { left: parent.left; right: parent.right; top: tabs.bottom; bottom: parent.bottom; topMargin: Tokens.space1 }
        sourceComponent: sidebar.withContents ? outline : previews
    }
    Component { id: previews; Previews { doc: sidebar.doc; onChosenCount: sidebar.chosenCount() } }
    Component { id: outline; OutlineList { doc: sidebar.doc; onChosenCount: sidebar.chosenCount() } }
    Rectangle { anchors.fill: parent; z: -1; color: Tokens.card }
}
