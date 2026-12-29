# PDF viewer

Reads PDF documents. Part of [Leven OS](https://github.com/Leven-OS).

![Pdf](docs/screenshot.png)

## What it does
- Page previews and outline, search in the document
- Presentation mode, dark pages, printing
- Password protected files; asks before opening a link

## Layout
| Folder | Contents |
|---|---|
| `qml/` | window, sidebar, search, presentation |
| `src/` | reading, rendering, outline, printing |
| `core/` | Rust: page arrangement, cache, text, memory limits |

Translations are in `translations/` folders; texts in code are English.

## Depends on
[design](https://github.com/Leven-OS/design) (elements and colours), [platform](https://github.com/Leven-OS/platform) (build recipes).

## Install
Ubuntu 26.04. Download `leven-pdf` from [Releases](https://github.com/Leven-OS/pdf/releases) and `leven-design` from [design](https://github.com/Leven-OS/design/releases), then:

```bash
sudo apt install ./leven-design_*.deb ./leven-pdf_*.deb
```

Flatpak: not yet: it would work, but the Poppler library it needs is not in the Flatpak runtime and is not bundled yet.

## Build and test
Ubuntu 26.04 with Qt 6 and KF6.

```bash
cmake -S . -B build -G Ninja && ninja -C build && ctest --test-dir build
```
The shared parts are downloaded from Leven-OS. To use local copies, add `-DPARTS=<folder with design and platform>`.
Click tests that need the whole system are in [leven](https://github.com/Leven-OS/leven).

## Before you change it
Look and behaviour: [9. Design language of the apps](https://github.com/Leven-OS/docs/blob/main/docs/specification/09-app-language.md). Shared elements belong to `design`, no private copies here.
Documents are untrusted input. Never run anything from a file and never open a link without asking.

Licence: GPL-3.0-or-later.
