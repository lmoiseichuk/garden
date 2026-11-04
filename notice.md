# Notice

garden's own code is MIT-licensed ([license](license)), and it is mine: every commit here, and
every commit each file had in moisture, lightning or color_point before it moved here (checked
2026-11-04). A few things in it are not my own work. This file names each one: where it
came from, its licence, and the attribution it asks for.

**garden ships no firmware image of its own.** Its crates and its C component are compiled into
the projects' firmware, so what in them belongs to someone else travels in those images. The
notice beside a project's images carries garden's part onward, and takes it from this file. Today
that is moisture's `release/notice.md`
(<https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/release/notice.md>) and
irrigation's `notice.md`, whose "A published image" says what goes beside the controller's image
the day one is published
(<https://github.com/lmoiseichuk/smart_solar_irrigation/blob/main/notice.md#a-published-image>).
lightning and color_point build none of garden's code into their images (checked 2026-11-04).
garden's own code in an image is covered by the project's licence file beside it: garden's
`license` and the licence files of all four projects are the same text, with the same holder.

| What | Where here | Source | Licence | In a firmware image |
|---|---|---|---|---|
| The civil-date algorithms | `clock/src/lib.rs`: `civil_from`, `epoch_from` | Howard Hinnant, `civil_from_days` and `days_from_civil` | public domain, by his own dedication | yes, wherever `clock` is used |
| `WIFI_INIT_CONFIG_DEFAULT()`, invoked | `wifi_bootstrap/wifi_bootstrap.c` names the macro; the C preprocessor expands it from ESP-IDF's header when the image is built | ESP-IDF, `components/esp_wifi/include/esp_wifi.h` | Apache-2.0 | the expansion, yes, in every image that links `wifi_bootstrap` |
| One quoted sentence | the comment under the header of `wifi_bootstrap/wifi_bootstrap.c` | the same header: `esp_wifi_init()`'s documentation | Apache-2.0 | no: a comment |
| Three licence texts, for an image's notice | `tools/licences.py`: `NET80211_HEADER`, `BSD_3_CLAUSE` and `BSD_2_CLAUSE_VIEWS` | FreeBSD's `sys/net80211/ieee80211.c`; SPDX's licence list | BSD-2-Clause; the BSD-3-Clause and BSD-2-Clause-Views licences' own texts | no: a host tool, which writes them beside an image |
| The Rust template | `.gitignore`, lines 1-24 | GitHub's gitignore templates, `Rust.gitignore` | CC0 1.0 | no |
| Published test values | `terminal/tests/host/base64.rs`, `terminal/tests/host/crc.rs`, `terminal/src/crc.rs` | RFC 4648; the CRC catalogue | see below | the CRC's four parameters, as numbers; the test values, no |

Further down: what garden uses but does not carry, what a piece brings when it moves here, and
what never moves here.

## Howard Hinnant's date algorithms

- **Source:** Howard Hinnant, "chrono-Compatible Low-Level Date Algorithms",
  <https://howardhinnant.github.io/date_algorithms.html>: the functions `days_from_civil` and
  `civil_from_days`.
- **Licence:** public domain. The page says of its algorithms: "Consider these donated to the
  public domain."
- **Attribution:** none is required. It is given anyway, in the header of `clock/src/lib.rs` and
  here: *civil-date arithmetic after Howard Hinnant's `days_from_civil` and `civil_from_days`.*
- **What was done to them:** rewritten in Rust for a count of seconds since 1970 held in a `u32`,
  with Euclidean division (`div_euclid`, `rem_euclid`) where the C++ adjusts its signs by hand.
  The era shift that makes March the first month, and so the leap day the last day of the year, is
  his and is kept as he wrote it.

## ESP-IDF

ESP-IDF itself is not in this repository. garden's ESP crates (`machine`, `nvs`, `portal`,
`restart`, `terminal`) call it through `esp-idf-sys`, and `wifi_bootstrap` is an ESP-IDF
component. One piece of ESP-IDF is in garden's source, and one more reaches the compiled
component:

- **In the source: one quoted sentence.** The comment under `wifi_bootstrap.c`'s header quotes
  `esp_wifi_init()`'s documentation in `esp_wifi.h`, word for word, to explain why the macro is
  used rather than copied. That header's notice reads
  `SPDX-FileCopyrightText: 2015-2025 Espressif Systems (Shanghai) CO LTD` and
  `SPDX-License-Identifier: Apache-2.0` (ESP-IDF v5.5; other versions give other years).
- **In the compiled component: the macro's expansion.** The file invokes the macro,
  `wifi_init_config_t defaults = WIFI_INIT_CONFIG_DEFAULT();`, and the C preprocessor fills in
  ESP-IDF's values at build time, from the `esp_wifi.h` of the ESP-IDF the image is built with.
  Those values, and the macro's references to two ESP-IDF tables -- `g_wifi_osi_funcs`, the
  Wi-Fi driver's adapter to the operating system, and `g_wifi_default_wpa_crypto_funcs`, the
  supplicant's cryptography -- are ESP-IDF's, and they end up in the object file. So an image
  that links `wifi_bootstrap` links those tables and the code they reach.

### What an image that links wifi_bootstrap owes ESP-IDF

ESP-IDF is not under one licence, and an image owes each part it carries that part's notice:

- **ESP-IDF's own code, and its Wi-Fi, PHY and coexistence libraries, are Apache-2.0.** Its
  `docs/en/COPYRIGHT.rst`: "All original source code in this repository is Copyright (C)
  2015-2023 Espressif Systems. This source code is licensed under the Apache License 2.0 as
  described in the file LICENSE." The README beside each set of binary libraries
  (`components/esp_wifi/lib`, `esp_phy/lib` and `esp_coex/lib`; checked in v5.3.4 and v5.5)
  says: "These binary libraries are provided under the same license as the parent esp-idf
  project - the Apache License 2.0 as provided in the file LICENSE. (The license text refers to
  this as "Object" form.)" The licence's section 4(a) reads "You must give any other recipients
  of the Work or Derivative Works a copy of this License", so the licence text goes beside every
  image: ESP-IDF's `LICENSE`, as at <https://github.com/espressif/esp-idf/blob/v5.5/LICENSE>
  (the same path at the version the image was built with).
- **Other people's code inside ESP-IDF is under its own licences** -- BSD, MIT, Apache-2.0, CC0
  and more -- listed under "Firmware Components" in `COPYRIGHT.rst`
  (<https://github.com/espressif/esp-idf/blob/v5.5/docs/en/COPYRIGHT.rst>, and the same path at
  the version an image was built with). Each one an image links owes its copyright notice and
  licence text. lwIP's `COPYING`, for one: "Redistributions in binary form must reproduce the
  above copyright notice, this list of conditions and the following disclaimer in the
  documentation and/or other materials provided with the distribution."
- **Which of them an image links depends on the image** -- its chip, its configuration, what its
  firmware calls -- so it is read from each image by `tools/licences.py`, never listed by hand.
  On the two images that link `wifi_bootstrap` and were measured on 2026-11-04, moisture's gate
  (ESP32-C3) and irrigation's controller (ESP32-C6), both built with ESP-IDF v5.3.4, they were:
  newlib, FreeRTOS, lwIP, wpa_supplicant and its Fast PBKDF2, FreeBSD's net80211 (inside the
  binary `libnet80211.a`), Mbed TLS and the UBSAN runtime; TLSF on the gate as well, and the
  HTTP Parser on the controller. ESP-IDF holds no licence text for net80211 or for TLSF, so
  `licences.py` carries both texts (below).
- **The linked sources carry notices of their own**, which `COPYRIGHT.rst` does not list, and it
  says itself that "where source code headers specify Copyright & License information, this
  information takes precedence over the summaries made here." lwIP's files name holders its
  `COPYING` does not (Inico Technologies, Leon Woestenberg and Axon Digital Design, Adam Dunkels'
  uIP line, CITEL Technologies with a BSD text of its own), ESP-IDF's lwIP TCP ISN hook carries
  the MINIX 3 Project's BSD notice, and FreeRTOS's sources say "Copyright (C) 2021 Amazon.com,
  Inc. or its affiliates", which its `LICENSE.md` lacks. `licences.py` reads the header of every
  source an image links and carries each such notice beside the image.

garden has no images, so all of this is met beside the projects' images, in the notices named at
the top of this file.

## Three licence texts in `tools/licences.py`

`licences.py` copies licence texts out of the crates, the toolchain and the ESP-IDF tree, and
writes them beside an image. Three that the ESP-IDF tree does not hold are written into the tool
itself, to be reproduced with an image, which is what each of them asks of a binary:

- **FreeBSD's net80211 licence header**, `NET80211_HEADER`: the comment that opens
  `sys/net80211/ieee80211.c` in FreeBSD at commit `1f76551e1a5e`
  (<https://github.com/freebsd/freebsd-src/blob/1f76551e1a5e98673f31043d11366ca41d4f56fe/sys/net80211/ieee80211.c>),
  byte for byte (compared 2026-11-04). It reads "Copyright (c) 2001 Atsushi Onoe" and "Copyright
  (c) 2002-2009 Sam Leffler, Errno Consulting", under `SPDX-License-Identifier: BSD-2-Clause`.
  ESP-IDF v5.5's `COPYRIGHT.rst` says only "FreeBSD net80211, Copyright (C) 2004-2008 Sam
  Leffler, Errno Consulting and licensed under the BSD License" (v5.3.4's: "Copyright (c) ...
  licensed under the BSD license."), and links FreeBSD's `sys/net80211` directory with no
  version (`tree/master`). **Which FreeBSD files, at which version, Espressif's
  `libnet80211.a` derives from is not recorded there**, and the notice the tool writes says so
  beside the text.
- **The BSD-3-Clause licence**, `BSD_3_CLAUSE`: its text as SPDX's licence list gives it
  (<https://spdx.org/licenses/BSD-3-Clause.html>), word for word apart from the copyright line,
  which SPDX marks as the part to replace (compared 2026-11-04). The tool fills that line in
  from the source file's own `SPDX-FileCopyrightText` -- for TLSF, "2006-2016 Matthew Conte".
  TLSF's `tlsf.c` names its licence only by the identifier `BSD-3-Clause`, and its `README.md`
  says only "Released under the BSD license." The tool does the same for any other linked source
  that names its licence only as `BSD-3-Clause` and has no licence file beside it -- lwIP's
  FreeRTOS port, `sys_arch.c` ("2001-2003 Swedish Institute of Computer Science"), for one --
  and says so beside each. The text is the licence's own wording, which its clause 2 asks every
  binary to reproduce. What SPDX says of its own copy is only the page's
  footer, "© 2018 SPDX Workgroup a Linux Foundation Project. All Rights Reserved."; its
  licence-list repositories carry no licence file (checked 2026-11-04).
- **The BSD-2-Clause-Views licence**, `BSD_2_CLAUSE_VIEWS`: its text as SPDX's licence list
  gives it (<https://spdx.org/licenses/BSD-2-Clause-Views.html>), word for word apart from the
  copyright line's `<year> <owner>`, which the tool fills in the same way (compared
  2026-11-04). It is for a linked source that names only the FreeBSD License: newlib's RISC-V
  `memcpy.c`, `strcpy.c` and `strcmp.S` in ESP-IDF say "subject to the terms and conditions of
  the FreeBSD License ... A copy of this license is available at
  http://www.opensource.org/licenses" (SiFive's), and `memmove.c`, `memcmp.c`, `strncmp.c` and
  `strncpy.c` carry only `SPDX-License-Identifier: BSD-2-Clause-FreeBSD AND Apache-2.0` (Red
  Hat's); neither ESP-IDF's `COPYING.NEWLIB` nor its `COPYING.picolibc` holds that licence's
  conditions. SPDX has deprecated `BSD-2-Clause-FreeBSD` and names BSD-2-Clause-Views as its
  general form -- the same conditions, disclaimer and closing sentence, with "the copyright
  holders" where FreeBSD's own text says "the FreeBSD Project" -- so that is the text filled in,
  and the notice says so beside it.

## The `.gitignore` template

- **Source:** lines 1-24 of `.gitignore` are GitHub's Rust template,
  <https://github.com/github/gitignore/blob/main/Rust.gitignore>, word for word (compared on
  2026-11-04). The lines after them are mine.
- **Licence:** CC0 1.0 Universal, the licence of the whole `github/gitignore` repository: a
  public-domain dedication. No attribution is required; this entry is for completeness.

## Values from published standards

These are values a correct implementation has to reproduce, used to prove that garden's own code
is correct. No code was copied.

- **RFC 4648, section 10** (<https://www.rfc-editor.org/rfc/rfc4648>, "Copyright (C) The
  Internet Society (2006)"; the document is subject to the IETF's BCP 78): the seven base64 test
  vectors, from `""` to `"foobar"`, in `terminal/tests/host/base64.rs`. A host test, in no image.
  The encoder they test, `terminal/src/base64.rs`, is mine.
- **CRC-16/CCITT-FALSE**, listed as CRC-16/IBM-3740 in Greg Cook's "Catalogue of parametrised
  CRC algorithms" (<https://reveng.sourceforge.io/crc-catalogue/16.htm>): its definition (poly
  `0x1021`, init `0xFFFF`, no reflection, no final XOR) is written out in `terminal/src/crc.rs`,
  and its check value `0x29B1` is tested in `terminal/tests/host/crc.rs`. The function itself is
  mine.
- **The DNS message layout** of RFC 1035, which `portal/src/server.rs` follows to answer a phone's
  questions. The responder is my own code; what it shares with every other DNS implementation is
  the byte layout of a message.

## Used, not carried

Nothing below is in this repository, and nothing of it is copied here.

- **Rust crates.** garden's manifests name one crate from outside: `esp-idf-hal` 0.46,
  "MIT OR Apache-2.0" (its `Cargo.toml`). It brings `esp-idf-sys` (also "MIT OR Apache-2.0"),
  ESP-IDF, and the crates they need. `clock` and `buildstamp` depend on nothing. The list of
  the crates an image links goes beside the image, and so do their licence texts, with each
  crate's copyright lines -- the texts, not only the names, since MIT and BSD ask for the notice
  itself to travel with a binary. The project puts them there with `tools/licences.py`, run
  straight after the release builds the image, with the same options:

  ```
  garden/tools/licences.py <firmware crate> <the release's feature options> --collect <directory>
  ```

  That writes the notice, `licences.md`, and beside it each linked crate's own licence files, the
  standard library's and ESP-IDF's; [readme.md](readme.md) shows the step for moisture's images.
  garden's crates are listed in it among the project's own, under garden's `license`. Run on one
  of garden's ESP crates it refuses, since a library has no image to read.

  **What `licences.py` flags still has to be supplied by the project.** `--collect` copies only
  texts that exist; a crate it flags (exit status 1) has no text beside the image until the
  project's own notice adds one. One such crate comes in through garden's manifests and so
  reaches every image that links garden's ESP crates: `void` 1.0.2, MIT, which ships no licence
  file, brought by `esp-idf-hal` 0.46.2 through `embedded-hal` 0.2.7 (`cargo tree -i void` on
  irrigation's controller, 2026-11-04).
- **uhubctl**, which `tools/power.sh` runs to cut and restore a hub port's power. It is Vadim
  Mikhailov's (<https://github.com/mvp/uhubctl>), and its source says it "can be distributed
  under the terms and conditions of the GNU General Public License version 2". It is installed
  separately and run as a separate program.

## Contributed by other people

Nothing. Every commit in garden is mine, and so is every commit each file had in moisture,
lightning or color_point before it moved here (checked 2026-11-04).

## coludo

**Nothing in garden comes from coludo** (checked 2026-11-04). coludo is Alexander Moiseichuk's
project. Its `LICENSE` is the MIT License, "Copyright (c) 2026 alexander-moiseichuk". garden takes
from it by copying, never by depending on it, and never the other way round. When something is
taken:

- **An idea written afresh** names coludo, and the file it came from, in the new module's
  documentation. It needs no entry here.
- **Code copied or closely followed** gets the header line `Reworked from coludo's <path>,
  Copyright (c) 2026 alexander-moiseichuk (MIT)`, and a section in this file that names the files
  and holds the whole MIT notice exactly as coludo's `LICENSE` gives it. The MIT licence's one
  condition is that the notice goes with every copy, and a firmware image is a copy.
- **coludo's INA3221 driver** (`src/avionics/crates/drivers/src/ina3221.rs`) names, as one of its
  sources, the Linux kernel's hwmon driver `drivers/hwmon/ina3221.c`, which is
  `GPL-2.0-only`. Before any of it comes here, every register value it uses is checked against
  TI's datasheet (SBOS576), so that nothing here rests on GPL code.

## When a piece moves here, its notice moves with it

garden grows by taking pieces from the projects once a second project needs them. A piece that
carries someone else's work brings two things with it: its header line, and its entry in its
project's `notice.md`, which moves into this file. These carry notices in the projects today, as
each file's header and its project's notice state them; they are listed so that a move does not
leave the notice behind. Each project's `notice.md` is the full list, and a piece not named here
is checked there before it moves.

| Piece | Project, file | Its terms |
|---|---|---|
| u8g2's `helv*` fonts (X11 Helvetica), through the `u8g2-fonts` crate | moisture (the panel's, the large sensor's and the wingman's screens), lightning | "Copyright 1984-1989, 1994 Adobe Systems Incorporated. Copyright 1988, 1994 Digital Equipment Corporation.": the copyright notices in all copies, and they and the permission notice in u8g2's `LICENSE` in the supporting documentation |
| u8g2's FreeUniversal fonts: `fub*` (bold) and `fur*` (regular) | `fub*` in moisture, lightning and color_point; `fur*` in color_point | the SIL Open Font License: "FreeUniveral (c) Stephen Wilson 2009 Original Font Sil-Sophia Copyright (c) SIL International, 1994-2008." (spelling as u8g2's wiki gives it). The licence goes with every copy |
| The 7.5-inch e-paper driver and its partial-refresh table | moisture, `src/mcp/src/display.rs` | reworked from Waveshare's `EPD_7in5_V2.c` (V3.0) and `EPD_7in5_V2_old.c` (V1.0); MIT, by the Waveshare team (the files name an author, no copyright holder) |
| The wingman's SD card set-up | moisture, `src/wingman/src/sdcard.rs` | reworked in part from ESP-IDF v5.5: the `SDSPI_HOST_DEFAULT()` and `SDSPI_DEVICE_CONFIG_DEFAULT()` macros of `sdspi_host.h`, Copyright 2015-2025 Espressif Systems (Shanghai) CO LTD, Apache-2.0; and the SPI bus set-up of the `sdspi` example, public domain or CC0 |
| The AS3935 lightning-sensor driver | lightning, `src/as3935.rs` | reworked from DFRobot's MicroPython driver `DFRobot_AS3935_Lib.py` and its example `DFRobot_AS3935_detailed.py`: Copyright (c) 2020 DFRobot, MIT License; the example's own header says Copyright DFRobot 2018, GNU Lesser General Public License |
| `WIFI_INIT_CONFIG_DEFAULT()`'s fields, filled in by hand | lightning, `src/portal.rs`, `default_wifi_init_config` | ESP-IDF v5.3.4's `esp_wifi.h`, Apache-2.0 |
| `qrcodegen` and `qrcodegen-no-heap`, should the access point's QR code come here | `qrcodegen` in moisture's C5 panel and in lightning; `qrcodegen-no-heap` in color_point (as dependencies) | MIT, "Copyright (c) Project Nayuki" (each crate's `src/lib.rs`); neither crate ships a licence file |
| The C6 reflash over SDIO | lightning, `station/c6_reflash/main.c` | reworked from Espressif's `esp-serial-flasher`, `examples/esp32_sdio_example/main/main.c` at `ddf3cdd8fa87`: Copyright 2026 Espressif Systems (Shanghai) CO LTD, Unlicense OR CC0-1.0 |
| Colour data: the CIE 1931 observer, Machado's matrices, the colour-name lists, the cards' values | color_point | their terms go in color_point's `notice.md`, each with its source |
| Alexander Moiseichuk's circuit boards and enclosure | moisture: `doc/large_sensor/pcb.net`, `doc/large_sensor/pcb.zip`, `doc/large_sensor/body.stl`, `doc/large_sensor/cover.stl`, `doc/small_sensor/small_sensor.net` and `doc/small_sensor/small_sensor.zip`; the rest of both folders is mine | his, MIT as he committed them. Design files, not code: not a garden piece |

**Two things never move here.**

- **The DFRobot MicroPython files** in lightning's `doc/experiments/`: `DFRobot_AS3935_Lib.py`,
  and `deep_demo.py`, whose header names it DFRobot's `DFRobot_AS3935_detailed.py`. Their headers
  read `Copyright    [DFRobot](http://www.dfrobot.com), 2018` and
  `Copyright    GNU Lesser General Public License`, in an MIT repository with no LGPL text beside
  them (checked 2026-11-04). What becomes of them is mine to decide; whatever it is, they stay in
  lightning.
- **The old logo.** Until 2026-11-04 the boot logo of moisture's panel, large sensor and wingman,
  and of lightning, was a cartoon dog in a hat with a cane, whose author and terms were never
  recorded. That day both projects replaced it, in all four files, with a picture their commits
  (moisture `c7f7aeaa1416`, lightning `d3e2f16b67b3`) describe as "an original drawing made for
  these projects", "under the project's MIT licence". The dog is still in their history, and in
  the images built before then; their notices are where that is said. garden holds no logo, and
  one comes here only with the record of who drew it and on what terms.
