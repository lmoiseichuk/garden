# Notice

garden is under the MIT License -- see [license](license) -- except the parts listed below, which keep their own.

| Part | Where | Licence |
|---|---|---|
| Howard Hinnant's `days_from_civil` and `civil_from_days`, from his "chrono-Compatible Low-Level Date Algorithms", reworked in Rust | `clock/src/lib.rs` | public domain, by his own dedication |
| `WIFI_INIT_CONFIG_DEFAULT()`, ESP-IDF's macro, which the preprocessor expands from ESP-IDF's `esp_wifi.h` at build time, and one sentence quoted from that header's documentation | `wifi_bootstrap/wifi_bootstrap.c` | Apache-2.0, Espressif Systems |
| FreeBSD's net80211 licence header (`sys/net80211/ieee80211.c`), and SPDX's texts of the BSD-3-Clause and BSD-2-Clause-Views licences | `tools/licences.py`: `NET80211_HEADER`, `BSD_3_CLAUSE`, `BSD_2_CLAUSE_VIEWS` | BSD-2-Clause; the two licences' own texts |
| GitHub's Rust template for `.gitignore`, from github/gitignore | `.gitignore`, lines 1-24 | CC0 1.0 |
| RFC 4648's base64 test vectors, and CRC-16/IBM-3740's parameters and check value from Greg Cook's catalogue of CRC algorithms | `terminal/tests/host/base64.rs`, `terminal/tests/host/crc.rs`, `terminal/src/crc.rs`, `msp/src/lib.rs`, `msp/msp.md` | the IETF's terms for RFCs (BCP 78); a published definition, no licence |

Firmware built from this repository's crates also contains third-party libraries -- ESP-IDF and its components, the Rust standard library and the Rust crates it depends on -- each under its own licence, as its source states.
