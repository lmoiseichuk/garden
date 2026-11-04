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
component_dirs = ["../../garden/wifi_bootstrap"]
```
```toml
[env]
EXTRA_COMPONENT_DIRS = { value = "../../garden/wifi_bootstrap", relative = true }
```

**A crate here knows no project.** What differs between projects comes in from
the device: `portal`'s network name and NVS namespace are a
`credentials::Project` the device passes at boot, and a console's commands are
the device's own table, with `terminal` supplying only the ones every device
shares. A project's own commands live in that project -- moisture's 433 `rate`
command is in its `ook433`.

## The bench: one device list, and the tools that read it

Every project here shares one bench -- the same hubs, the same kind of port --
and each project used to keep its own `devices.list`, saying different things
about the same boards. Now there is one:

| File | What it is |
|---|---|
| `devices.list` | **the bench's boards, every project's**: `name MAC [hub port] [flags] owner=<project> [# why]`. Gitignored: the MACs are this bench's, never a repository's |
| `devices.list.example` | the format, and what `owner=` and `forbidden` mean |
| `tools/board.sh` | sourced by scripts: a board's MAC, name, location, flags and owner; whether the asking project may touch it (`board_forbidden`); which board is behind a port, read from sysfs without opening it (`board_of_port`, `board_port_of`); and whether the project may open a port (`board_port_forbidden`) |
| `tools/board.py` | the same answers for a Python tool -- it runs `board.sh`'s functions and decides nothing itself, so there is one rule, not two |
| `tools/power.sh` | cut and restore a board's USB power by MAC; `list` shows every board, its owner and whether it is present |

**Refused, every one failing closed:** a board flagged `forbidden`; another
project's; one whose entry has no owner (a list in the old format); one not on
the list; no board named at all; and a port whose board cannot be told -- no
such port, no USB serial behind it, or a serial no entry claims. By MAC, so a
refusal holds wherever the board is plugged in, and run from no project at all
everything is refused. The board that must not be touched is exactly the one a
confused invocation would otherwise reach.

**Ask before opening, every time.** Opening a port restarts most of these
boards, so a tool asks `board_port_forbidden` (or `board.port_refusal`) about
the port it is about to open, immediately before opening it -- not once at the
start of a run, while ttyACM numbers move underneath it.

A project links its `devices.list` to this one and keeps its `tools/power.sh`
and `tools/board.sh` as two-line wrappers that name the project and run
garden's, from its submodule:

```
cd ~/src/dooing/<project> && ln -s ../garden/devices.list devices.list
```

```bash
# <project>/tools/power.sh
BOARD_PROJECT=<project> exec "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../garden/tools/power.sh" "$@"
```

**The list itself stays here**, in this checkout (`~/src/dooing/garden/devices.list`),
and each project's `devices.list` links to it. A submodule checkout carries
garden's tools but never a list of its own: `board.sh` looks beside its
checkout, then at the root of the project it is a submodule of.

Every project on this bench runs this way, or is moving over: moisture and
irrigation first, then lightning, color_point and wren-rs.

## Using the crates

**A project carries garden as a git submodule**, `<project>/garden`, pinned to
one commit, and names a crate by path inside its own tree:

```
~/src/dooing/moisture/garden          the submodule, at the commit moisture's tree records
~/src/dooing/moisture/src/relay/Cargo.toml:   terminal = { path = "../../garden/terminal" }
~/src/dooing/irrigation/garden
```

Clone a project with its submodule, or fetch it afterwards:

```
git clone --recurse-submodules <project url>
git submodule update --init
```

**A submodule, not a cargo git dependency**, because the pin has to be a
path: `wifi_bootstrap` is a C component that esp-idf-sys finds through
`EXTRA_COMPONENT_DIRS`, which is a directory, and a git dependency's checkout
lives wherever cargo puts it. A submodule gives both a fixed path and a pin,
and the pin is part of the project's own commit -- so a project's image is
stamped with one commit that names garden's too.

**Garden is edited in its own checkout**, `~/src/dooing/garden`, and only
there. A change reaches a project when that project's pin moves:

```
cd ~/src/dooing/<project>/garden && git fetch && git checkout <commit>
cd .. && git add garden && git commit
```

The submodule checkouts inside the projects are pins, not workspaces: a commit
made in one would belong to no branch anyone pushes.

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
