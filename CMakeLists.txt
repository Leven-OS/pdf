# SPDX-FileCopyrightText: 2026 Project authors
# SPDX-License-Identifier: GPL-3.0-or-later
cmake_minimum_required(VERSION 3.24)
project(pdf VERSION 26.12.9 LANGUAGES C CXX)
if(PROJECT_IS_TOP_LEVEL)
    set(PLATFORM_CASTI "")
    include(cmake/parts.cmake)
    parts(platform design)
    enable_testing()
endif()

# SPDX-FileCopyrightText: 2026 Leven OS contributors
# SPDX-License-Identifier: GPL-3.0-or-later
find_package(PkgConfig REQUIRED)
pkg_check_modules(poppler REQUIRED IMPORTED_TARGET poppler-qt6)
find_package(Qt6 REQUIRED COMPONENTS PrintSupport)
apps(pdf PdfApp
    FILES src/main.cpp src/reader.cpp src/reader.h src/renderer.cpp src/renderer.h src/doc.cpp src/doc.h
        src/view-display.cpp src/view-display.h src/outline.cpp src/outline.h src/printing.cpp src/printing.h
    QML qml/Main.qml qml/ToolRow.qml qml/Sidebar.qml qml/Previews.qml qml/OutlineList.qml qml/Searching.qml qml/LinkQuestion.qml qml/Intro.qml qml/PresentationControls.qml
    LIBRARIES PkgConfig::poppler Qt6::PrintSupport)
