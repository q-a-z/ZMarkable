# ZMarkable

<p align="center">
  <img src="docs/screenshots/fold.gif" width="270" height="360" alt="ZMarkable Fold startup animation. Vertical lines grow from their midpoints into a double wave beneath the Z logo.">
</p>

An experimental operating system for the **reMarkable Paper Pro**. Write on a canvas that expands in every direction, annotate a PDF without changing the original, or send a book from a browser over USB or Wi-Fi.

[Download the Apple Silicon installer](https://github.com/q-a-z/ZMarkable/releases/tag/v0.7.0) · [Installation and recovery](installer/README.txt) · [Build requirements](#build-requirements)

> [!WARNING]
> Back up your documents before enabling Developer mode. Enabling it erases local files. ZMarkable installs in slot B and changes the power button handler in stock A. A stock update can overwrite B. The installer backs up boot images only. It does not back up your documents.

## ZMarkable in motion

| Write with the pen | Pinch to zoom | Swipe through a PDF |
|:---:|:---:|:---:|
| [![Writing Hello and sketching a sailboat in colour](docs/screenshots/pen.gif)](docs/screenshots/pen.gif) | [![Two fingers zoom the same drawing from 100% to 400%, out to 50% and back](docs/screenshots/zoom.gif)](docs/screenshots/zoom.gif) | [![Swiping forward and back through three illustrated pages of a coastal field guide](docs/screenshots/pages.gif)](docs/screenshots/pages.gif) |

These demos use the ZMarkable pen engine, canvas and PDF renderer on a Mac with synthetic input and an original sample document. The pen pointer and touch circles illustrate gestures. Playback timing and colours are approximate.

## A look around

| [Home](docs/screenshots/home.png) | [Library](docs/screenshots/library.png) | [Planner](docs/screenshots/planner.png) |
|:---:|:---:|:---:|
| [![Home with shortcuts, tasks and a weekly calendar](docs/screenshots/home.png)](docs/screenshots/home.png) | [![Library folders and books sorted by name](docs/screenshots/library.png)](docs/screenshots/library.png) | [![Day view with appointments, tasks and notes](docs/screenshots/planner.png)](docs/screenshots/planner.png) |
| **Writing** | **Paper templates** | **Settings** |
| [![Floating pen palette and undo controls](docs/screenshots/writing.png)](docs/screenshots/writing.png) | [![Landscape planner templates in Note](docs/screenshots/templates.png)](docs/screenshots/templates.png) | [![Settings including writing, reading and remote access](docs/screenshots/settings.png)](docs/screenshots/settings.png) |

Select an image to see it at 1620 × 2160. These grayscale screenshots come from the native Rust renderer running on a Mac with synthetic data. Device status is simulated. The images do not reproduce the panel’s colour or refresh behaviour.

## What you can do

- **Write and sketch.** Start a draft from Home. Choose a pen, width, colour and paper template. Pan and zoom with two fingers. Undo or redo up to 20 steps in the active session. Drafts autosave locally. **Save to Library** moves a draft into Local notes and frees a draft slot.
- **Read full screen.** Swipe to turn pages, pinch to zoom and tap the centre to show controls. Add bookmarks and keep handwritten PDF annotations in a separate layer. The reader supports PDF, EPUB, FB2, FB2.ZIP, TXT, unencrypted MOBI, HTML, CBZ and selected DjVu variants.
- **Organize the day.** Choose which widgets appear on Home, reorder them and save different layouts for work or reading. Open a day in Planner to manage appointments, tasks and quick notes.
- **Use a browser.** Turn on Web in quick settings and pair with the code displayed on the tablet. Upload books, organize folders, export notes as PDF or ZIP, and mirror the screen. Remote control requires a separate switch.
- **Connect on your terms.** Work offline, set up key-based SSH or pair with a self-hosted rmfakecloud server. The v0.7.0 installer builds with **read-only cloud access**. Local changes stay on the tablet.
- **Customize the interface.** Preview UI packages before applying them, change layouts without rebuilding firmware and pick defaults for writing, reading and sleep.

## Quick controls

| Action | Gesture |
| --- | --- |
| Open navigation | Tap Z or swipe in from the left edge |
| Open quick settings | Swipe down from the top right |
| Show reading controls | Tap the centre of the page |
| Pan or zoom a note | Drag with two fingers or pinch |
| Undo or redo in Note | Hold one finger still, then tap with one more finger to undo or two more to redo |

## Install and switch systems

1. Read the [compatibility and backup checklist](installer/README.txt). The installer requires an Apple Silicon Mac running macOS 13 or later, Apple Command Line Tools and USB access to an unlocked Paper Pro.
2. Download the ZIP and checksum from the [release page](https://github.com/q-a-z/ZMarkable/releases/tag/v0.7.0). Run `shasum -a 256 -c ZMarkable-Installer-0.7.0-arm64.zip.sha256` in the download folder before extracting the app.
3. Follow the [first connection guide](installer/README.txt). The installer reads matching display components and device trees from stock A, reconstructs the firmware on the Mac and verifies it before installation. Stop if compatibility checks fail.
4. Choose the default OS. Triple-press the power button to switch systems for one boot. This replaces the XOVI shortcut where present. See [power button and recovery](installer/README.txt) for rollback.

The app is ad hoc signed and has not been notarized. The stock extraction path was verified with local stock inputs. A complete installation on a factory-reset tablet remains unverified.

## Source layout

| Directory | Contents |
| --- | --- |
| app, boards, fit | Zephyr application, hardware integration and boot packaging |
| rust | Rendering, input, navigation and application logic |
| assets, content | Fonts, interface artwork and declarative packages |
| installer | macOS app, provisioning backend and power switch |
| tests, tools | Local tests, asset generation and development utilities |

The repository excludes hardware dumps, device-specific configuration, private libraries, personal credentials and working build directories.

## Build requirements

The source checkout alone cannot reproduce a signed installer or run all display tests. Keep the following dependencies outside Git.

- A sibling Zephyr workspace at `../zephyrproject` with west, the Zephyr modules, a Python virtual environment and the AArch64 Zephyr SDK. The local build used SDK 1.0.1. See [tools/build.sh](tools/build.sh) for paths and overrides. Rust requires the aarch64-unknown-none target and support for edition 2024.
- Compatible stock boot inputs at `../stock/boot`, including fitImage for reference hashing and ferrari-rev-c.dtb through ferrari-rev-f.dtb for image packaging. Supply these from an authorized matching system. The application also needs `firmware/cumulus_bridge.bit` and `firmware/waveform.eink` locally. The Rust display tests require the waveform.
- NXP NW61x radio firmware from the Zephyr HAL manifest. [tools/radio-firmware.sh](tools/radio-firmware.sh) downloads and verifies the two blobs if needed. Review vendor distribution terms before redistributing binaries.
- MuPDF with its required dependencies at `build/desk/mupdf` and DjVuLibre at `build/desk/djvulibre`. Exact revisions are enforced by [build-reader.sh](tools/build-reader.sh) and [build-djvu.sh](tools/build-djvu.sh). MuPDF is available under AGPL or commercial terms. DjVuLibre is GPL software. Preserve upstream notices and review the distribution terms before shipping a build.
- macOS with Apple Command Line Tools, CMake, Ninja, U-Boot tools, Python 3 and standard shell utilities. Fonts are distributed with [their license](assets/fonts/OFL.txt).
- The local upgrade test uses `build/desk/installer/ZMarkable-Installer-0.6-arm64.zip` from the previous development build. It is not part of this release. The legacy owner migration check also requires a private local fixture.

The installer contains a partial firmware payload. It obtains display firmware and device trees from stock A over USB. Local installer tests require matching copies in ../stock/firmware and ../stock/waveforms. The source repository does not include raw stock partitions or external toolchains. This experimental release is ad hoc signed and has not been notarized.

## Local development

Run commands from the repository root.

```sh
bash tools/test.sh
bash tools/build-reader.sh
bash installer/firmware.sh
bash installer/build.sh
/usr/bin/python3 -B -m unittest discover -s installer -p 'test_*.py' -v
bash installer/release.sh
```

The installer tests simulate device operations with temporary files. The migration test expects the prior development ZIP as described above. Only distribute the reviewed installer archive and checksum. Keep the adjacent ZMarkable Data directory private.

## Credits and licenses

ZMarkable runs on **[Zephyr OS](https://www.zephyrproject.org/)**. Its kernel schedules pen input, display updates and background work. Zephyr also provides the device drivers, power management and networking that connect the tablet to ZMarkable Web.

The tables below cover the components shipped in [ZMarkable Installer v0.7.0 for Apple Silicon](https://github.com/q-a-z/ZMarkable/releases/tag/v0.7.0), including the firmware payload. See [Build requirements](#build-requirements) for development tools and files supplied by the tablet.

### System and connectivity

| Component | Role | License or notice |
| --- | --- | --- |
| Zephyr OS 4.5.0 | Kernel, drivers, USB, Bluetooth, TCP/IP and SSH | [Apache-2.0](https://github.com/zephyrproject-rtos/zephyr/blob/41d10b59730406bbab4ca9f1fbbe9e96aafb4966/LICENSE) with [per-file exceptions](https://docs.zephyrproject.org/latest/LICENSING.html) |
| Zephyr HTTP parser | HTTP messages and URLs | [MIT](https://github.com/zephyrproject-rtos/zephyr/blob/41d10b59730406bbab4ca9f1fbbe9e96aafb4966/subsys/net/lib/http/http_parser.c) |
| NetBSD getopt and fnmatch | Option parsing and filename matching | [BSD-3-Clause](https://github.com/zephyrproject-rtos/zephyr/blob/41d10b59730406bbab4ca9f1fbbe9e96aafb4966/lib/utils/getopt/getopt.c) |
| xoshiro128 | Non-cryptographic random numbers | [CC0-1.0](https://github.com/zephyrproject-rtos/zephyr/blob/41d10b59730406bbab4ca9f1fbbe9e96aafb4966/subsys/random/random_xoshiro128.c) |
| NXP MCUXpresso SDK and Zephyr NXP HAL | Board support, SDIO, USB and Wi-Fi drivers | [BSD-3-Clause](https://github.com/zephyrproject-rtos/hal_nxp/blob/a8b437ef366ff9a6f9bee3377dc189c4d2623f5b/LICENSE.BSD-3) and Apache-2.0 where marked |
| [NXP NW61x firmware](https://github.com/NXP/wifi_nb_fw/tree/nxp-v4.4.3/nw61x) | Wi-Fi and Bluetooth radio images | [NXP Software License Agreement, LA_OPT v56](https://github.com/zephyrproject-rtos/hal_nxp/blob/a8b437ef366ff9a6f9bee3377dc189c4d2623f5b/zephyr/blobs/license/LA_OPT_NXP_Software_License.txt) |
| [Mbed TLS](https://github.com/zephyrproject-rtos/mbedtls/blob/c43f34b93797e81fd0257c30004dcd0ae332ae51/LICENSE) and [TF-PSA-Crypto](https://github.com/zephyrproject-rtos/tf-psa-crypto/blob/765af96a20a2b408474dcd950372ba9af4d26b62/LICENSE) | TLS, X.509 certificates and cryptographic operations | Apache-2.0 OR GPL-2.0-or-later for each |
| Rust core | Embedded Rust runtime support | [MIT OR Apache-2.0](https://github.com/rust-lang/rust#license) |
| Picolibc 1.8.10 | C runtime | [Multiple licenses by source file](https://github.com/picolibc/picolibc/blob/main/COPYING.picolibc) |
| GCC runtime libraries | libgcc and libstdc++ | [GPL-3.0-or-later with the GCC Runtime Library Exception 3.1](https://gcc.gnu.org/onlinedocs/libstdc++/manual/license.html) |

### Reading, graphics and typography

| Component | Role | License or notice |
| --- | --- | --- |
| MuPDF 1.26.3 | PDF and EPUB layout and rendering | [AGPL-3.0-or-later](https://github.com/ArtifexSoftware/mupdf/blob/ccf690fdf943bfbf9d568d097fc540306bf5b8fe/COPYING) |
| DjVuLibre | DjVu decoding | [GPL-2.0-or-later](https://github.com/DjVuLibre/djvulibre/blob/5fb9bfc934cb153ff9babe34073d0683dcab5d9a/COPYING) |
| Gumbo | HTML parsing | [Apache-2.0](https://github.com/ArtifexSoftware/thirdparty-gumbo-parser/blob/61bd4e736c3b342e592f65be0d65ec6a0acd8dcb/COPYING) |
| FreeType | Font rasterization | [FreeType License OR GPL-2.0-or-later](https://github.com/ArtifexSoftware/thirdparty-freetype2/blob/42608f77f20749dd6ddc9e0536788eaad70ea4b5/LICENSE.TXT) |
| HarfBuzz | Text shaping | [Old MIT](https://github.com/ArtifexSoftware/thirdparty-harfbuzz/blob/07c4f02f8c39f4227887249afbd193859da34a68/COPYING) |
| UCDN and the ASMUS Unicode Bidi Reference Implementation | Unicode properties and bidirectional text | [ISC](https://github.com/ArtifexSoftware/mupdf/blob/ccf690fdf943bfbf9d568d097fc540306bf5b8fe/source/fitz/ucdn.c) and [Unicode terms of use](https://github.com/ArtifexSoftware/mupdf/blob/ccf690fdf943bfbf9d568d097fc540306bf5b8fe/source/fitz/bidi-imp.h) |
| Adobe CMaps | PDF character mappings | [BSD-3-Clause](https://github.com/ArtifexSoftware/mupdf/blob/ccf690fdf943bfbf9d568d097fc540306bf5b8fe/resources/cmaps/Adobe-GB1-UCS2) |
| URW Base 35 | The 14 standard PDF fonts | [AGPL-3.0 with a document embedding exception](https://github.com/ArtifexSoftware/urw-base35-fonts/blob/master/LICENSE) |
| Montserrat Medium and Bold | Interface glyphs | [SIL Open Font License 1.1](assets/fonts/OFL.txt) |
| IJG libjpeg 9f | JPEG images | [IJG](https://github.com/ArtifexSoftware/thirdparty-libjpeg/blob/7fe42a89507fac623fadf0c68fd1b10ebef66a23/README) |
| OpenJPEG | JPEG 2000 images | [BSD-2-Clause](https://github.com/ArtifexSoftware/thirdparty-openjpeg/blob/1ce59616cf705fc31b7d1d8a32f78aac6ebbdb0b/LICENSE) |
| jbig2dec | JBIG2 images | [AGPL-3.0-or-later](https://github.com/ArtifexSoftware/jbig2dec/blob/1d1347e38a55e657dcc4c8f1c77bb3a26bfc9ff3/LICENSE) |
| zlib | Deflate compression and decompression | [zlib](https://github.com/ArtifexSoftware/thirdparty-zlib/blob/51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf/LICENSE) |

This software is based in part on the work of the Independent JPEG Group.
Portions of this software are copyright © 1996–2024 [The FreeType Project](https://freetype.org/). All rights reserved.

### License

Copyright (c) 2026 q-a-z. Original ZMarkable work is available under the [MIT + No Capture License 1.1](LICENSE) (`LicenseRef-MITNC-1.1`), a source-available license. [Upstream license text](https://github.com/the-shop/mitnc/blob/main/LICENSE).

Third-party components and files with explicit license notices, including those marked Apache-2.0, retain their own terms.
