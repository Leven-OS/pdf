// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Design
import PdfApp.Core

// Full screen controls, hidden after two seconds without mouse movement
Rectangle {
    id: bar
    required property Doc doc
    property bool shown: false
    signal end()
    function wake() { shown = true; sleepTimer.restart() }
    Timer { id: sleepTimer; interval: 2000; onTriggered: if (above.hovered) restart(); else bar.shown = false }
    HoverHandler { id: above }
    width: series.width + 2 * Tokens.space1; height: Tokens.sizeControl + 2 * Tokens.space1
    radius: Tokens.radiusL; color: Tokens.raised
    opacity: shown ? 1 : 0
    // Visible at once, else a click right after mouse movement falls through the bar
    visible: shown || opacity > 0
    Behavior on opacity { NumberAnimation { duration: Tokens.durationMedium } }
    Row {
        id: series
        x: Tokens.space1; y: Tokens.space1
        spacing: Tokens.space1
        IconButton { character: "toLeft"; hintLabel: qsTr("Previous page"); enabled: bar.doc.side > 1; onTapped: bar.doc.byPage(-1) }
        TextLabel { anchors.verticalCenter: parent.verticalCenter; leftPadding: Tokens.space2; rightPadding: Tokens.space2; text: qsTr("%1 of %2").arg(bar.doc.side).arg(bar.doc.pageCount); font.features: ({ "tnum": 1 }) }
        IconButton { character: "toRight"; hintLabel: qsTr("Next page"); enabled: bar.doc.side < bar.doc.pageCount; onTapped: bar.doc.byPage(1) }
        IconButton { character: "shrinkScreen"; hintLabel: qsTr("Exit presentation"); onTapped: bar.end() }
    }
}
