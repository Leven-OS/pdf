// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Design

Dialog {
    id: question
    property string address
    signal openButton(string address)
    signal copy(string address)
    function reveal(a) { address = a; visible = true }
    headline: question.address.startsWith("mailto:") ? qsTr("Write to this e-mail address?") : qsTr("Open this address in the web browser?")
    focusedIndex: 2
    buttonList: [
        { text: qsTr("Copy address"), action: () => question.copy(question.address) },
        { text: qsTr("Cancel"), action: () => {} },
        { text: qsTr("Open"), main: true, action: () => question.openButton(question.address) }]
    Rectangle {
        width: parent.width; height: Math.min(160, whole_word.implicitHeight + 2 * Tokens.space3)
        radius: Tokens.radiusM; color: Tokens.lowered
        Flickable {
            anchors { fill: parent; margins: Tokens.space3 }
            contentHeight: whole_word.implicitHeight; clip: true; boundsBehavior: Flickable.StopAtBounds
            TextLabel { id: whole_word; width: parent.width; wrapMode: Text.WrapAnywhere; text: question.address }
        }
    }
}
