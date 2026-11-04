# garden

The crates and tools shared between LM's projects: the moisture network, the
irrigation controller and whatever grows next to them. Each piece moved here
from the project that grew it, once a second project needed it; until then it
belonged to that project.

## Crates

| Crate | What it owns | Host-tested |
|---|---|---|
| `terminal` | the serial console: line reader, command table, `say!` and its copy to a web page, backup/restore, base64 | `tests/host/` |
| `portal` | the access point a button raises: its credentials, its 60 s window, the web server and the captive portal at 192.168.4.1 | |
| `nvs` | ESP-IDF non-volatile storage -- `Namespace` closes its handle on drop | |
| `clock` | civil dates and the `[[[YYYY]MM]DD]HHMM` grammar | `cargo test` |
| `machine` | the machine id an ESP32 derives from its MAC, and how a MAC is printed | |
| `restart` | why the board last restarted, by name, and the task watchdog on a main loop | |
| `buildstamp` | the firmware version string, `<major>.<minor>.<commit>`, for a build script | |

One piece is not a crate:

| Component | What it owns |
|---|---|
| `wifi_bootstrap` | an ESP-IDF C component exposing `WIFI_INIT_CONFIG_DEFAULT()` as `garden_wifi_init_config_default`: the macro has no symbol the Rust bindings can reach, and four lines of C call it instead of copying its two dozen Kconfig-derived values into Rust |

A firmware pulls it in from its manifest, and -- because esp-idf-sys has been
seen not to act on the metadata alone -- from its `.cargo/config.toml` too:

```toml
[[package.metadata.esp-idf-sys.extra_components]]
component_dirs = ["../../../garden/wifi_bootstrap"]
```
```toml
[env]
EXTRA_COMPONENT_DIRS = { value = "../../../garden/wifi_bootstrap", relative = true }
```

**A crate here knows no project.** What differs between projects comes in from
the device: `portal`'s network name and NVS namespace are a
`credentials::Project` the device passes at boot, and a console's commands are
the device's own table, with `terminal` supplying only the ones every device
shares. A project's own commands live in that project -- moisture's 433 `rate`
command is in its `ook433`.

## Using them

A project depends on a crate by path, with this repository checked out beside
it:

```
~/src/dooing/garden        this repository
~/src/dooing/moisture      src/relay/Cargo.toml:  terminal = { path = "../../../garden/terminal" }
~/src/dooing/irrigation
```

**By path, not as a git dependency.** The repository is private and pushes are
LM's, so a git dependency would hold every build of every project until the
commit it names had been pushed. A path takes the checkout as it is. What a pin
would have recorded -- which garden commit an image was built from -- a
project's release tooling records instead, beside its own commit; moisture's
`tools/release.sh` refuses a dirty garden for the same reason it refuses a dirty
moisture.

**A change here changes every project's next build.** Before changing a crate,
build the projects that use it; the list is in each project's manifests (`grep
-r garden */Cargo.toml`).

**One `esp-idf-hal` for all of them: 0.46**, which brings `esp-idf-sys` 0.37.
`esp-idf-sys` declares `links = "esp_idf"`, so one firmware can link only one
version of it, and every ESP crate here has to move to a new one together. A
project on `esp-idf-svc` 0.53 -- which needs `esp-idf-sys` 0.38 -- cannot use
these until they do.

**Not a workspace**, for the reason moisture gives: each crate is built from
inside the project that uses it, with that project's toolchain and
`.cargo/config.toml`, and a workspace root would impose one toolchain on all of
them. The host-tested crates are tested from their own directories:

```
cd clock && cargo test
cd terminal/tests/host && for t in *.rs; do rustc --edition 2021 -o /tmp/${t%.rs} "$t" && /tmp/${t%.rs}; done
```
