// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Design
import PdfApp.Core

Rectangle {
    id: card
    required property Doc doc
    signal closed()
    readonly property bool nothing: doc.query !== "" && !doc.isSearching && doc.match_count === 0
    width: Math.min(400, parent ? parent.width - 2 * Tokens.space4 : 400)
    height: Tokens.sizeControl + 2 * Tokens.space1
    radius: Tokens.radiusL
    color: Tokens.raised
    visible: false
    function open_up() { visible = true; pole.takeFocus(); pole.input.selectAll(); if (pole.text) doc.search(pole.text) }
    function closeUp() { if (!visible) return; visible = false; waiting.stop(); doc.search(""); closed() }
    function following(ahead) {
        if (waiting.running || doc.query === "") { waiting.stop(); doc.search(pole.text) }
        else doc.followingMatch(ahead)
    }
    Connections { target: card.doc; function onOpened() { card.closeUp() } }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: u => u.accepted = true }
    Field {
        id: pole
        anchors { left: parent.left; right: controls.left; leftMargin: Tokens.space1; rightMargin: Tokens.space1; verticalCenter: parent.verticalCenter }
        character: "searchField"; hint: qsTr("Find in document"); error: card.nothing
        input.anchors.rightMargin: count.width + 2 * Tokens.space2
        input.onTextEdited: waiting.restart()
        onConfirmed: card.following(true)
        onCancelled: card.closeUp()
        Timer { id: waiting; interval: 200; onTriggered: card.doc.search(pole.text) }
        TextLabel {
            id: count
            anchors { right: parent.right; rightMargin: Tokens.space2; verticalCenter: parent.verticalCenter }
            styleName: "male"; font.features: ({ "tnum": 1 })
            text: card.doc.query === "" ? "" : card.doc.match_count > 0
                ? qsTr("%1 of %2").arg(card.doc.matchOrder).arg(card.doc.match_count + (card.doc.tooManyMatches || card.doc.isSearching ? "+" : ""))
                : card.doc.isSearching ? qsTr("Searching…") : qsTr("Not found")
        }
    }
    Row {
        id: controls
        anchors { right: parent.right; rightMargin: Tokens.space1; verticalCenter: parent.verticalCenter }
        IconButton { character: "up"; hintLabel: qsTr("Previous match"); enabled: card.doc.match_count > 0; onTapped: card.following(false) }
        IconButton { character: "down"; hintLabel: qsTr("Next match"); enabled: card.doc.match_count > 0; onTapped: card.following(true) }
        IconButton { character: "closeAction"; hintLabel: qsTr("Close search"); extent: 16; onTapped: card.closeUp() }
    }
}
