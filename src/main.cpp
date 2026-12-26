// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
#include "launches.h"
#include "view-display.h"
#include <QDir>
#include <QLibraryInfo>
#include <QTranslator>

int main(int argc, char **argv)
{
    return runApp(argc, argv, "pdf", "PdfApp", [](QApplication &app, QQmlApplicationEngine &engine) {
        // Texts of Qt system dialogs (print) come from Qt's translation
        auto *qt = new QTranslator(&app);
        if (qt->load(QLocale(), QStringLiteral("qtbase"), QStringLiteral("_"), QLibraryInfo::path(QLibraryInfo::TranslationsPath)))
            app.installTranslator(qt);
        qmlRegisterType<Doc>("PdfApp.Core", 1, 0, "Doc");
        qmlRegisterType<ViewDisplay>("PdfApp.Core", 1, 0, "ViewDisplay");
        qmlRegisterType<PagePreview>("PdfApp.Core", 1, 0, "PagePreview");
        qmlRegisterUncreatableType<Outline>("PdfApp.Core", 1, 0, "Outline", QStringLiteral("Provided by Dokument"));
        const auto arguments = app.arguments().mid(1);
        const QUrl file = arguments.isEmpty() ? QUrl() : QUrl::fromUserInput(arguments.first(), QDir::currentPath(), QUrl::AssumeLocalFile);
        engine.setInitialProperties({{QStringLiteral("file"), file}});
    });
}
