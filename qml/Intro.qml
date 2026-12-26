// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Design
import PdfApp.Core

Column {
    id: intro
    required property Doc doc
    signal openButton()
    readonly property int status: doc.status
    visible: status !== Doc.OpenedItem
    x: Tokens.space5; y: Tokens.space5
    width: Math.min(480, (parent ? parent.width : 480) - 2 * Tokens.space5)
    spacing: Tokens.space4
    onStatusChanged: if (status === Doc.Secret) { secret.text = ""; secret.takeFocus() }

    TextLabel {
        width: parent.width; wrapMode: Text.Wrap
        visible: text !== ""
        styleName: intro.status === Doc.Failure || intro.status === Doc.Secret ? "headline" : "text"
        text: intro.status === Doc.NoDocument ? qsTr("Open a PDF document, or drag it here.")
            : intro.status === Doc.Loading ? (intro.doc.waitingLong ? qsTr("Opening “%1”…").arg(intro.doc.label) : "")
            : intro.status === Doc.Secret ? qsTr("“%1” is protected with a password").arg(intro.doc.label)
            : intro.doc.errorHeading
    }
    TextLabel { visible: intro.status === Doc.Failure; width: parent.width; wrapMode: Text.Wrap; text: intro.doc.error }
    Field {
        id: secret
        visible: intro.status === Doc.Secret
        width: Math.min(320, parent.width)
        hint: qsTr("Password"); error: intro.doc.wrongPassword
        input.echoMode: TextInput.Password
        onConfirmed: t => intro.doc.unlock(t)
        onCancelled: intro.doc.cancelOpening()
    }
    TextLabel { visible: intro.status === Doc.Secret && intro.doc.wrongPassword; width: parent.width; wrapMode: Text.Wrap; color: Tokens.error; text: qsTr("That password isn't right. Check capital letters and the keyboard layout.") }
    TextButton { visible: intro.status === Doc.Secret; main: true; enabled: secret.text !== ""; hintLabel: qsTr("Unlock"); onTapped: intro.doc.unlock(secret.text) }
    TextButton { visible: intro.status === Doc.NoDocument; main: true; hintLabel: qsTr("Open…"); onTapped: intro.openButton() }
    TextButton { visible: intro.status === Doc.Failure; hintLabel: qsTr("Open another document…"); onTapped: intro.openButton() }
    TextButton { visible: intro.status === Doc.Loading && intro.doc.waitingTooLong; hintLabel: qsTr("Cancel"); onTapped: intro.doc.cancelOpening() }
}
