# garden

The crates and tools shared between my projects: the moisture network, the
irrigation controller and whatever grows next to them. Each piece moved here
from the project that grew it, once a second project needed it; until then it
belonged to that project.

MIT-licensed ([license](license)). The few things here that are not my own work
are named in [notice.md](notice.md), with where each came from and its terms; a
piece that moves here brings its notice with it.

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
| `msp` | the Moisture Sensor Protocol: framing, CRC, the payload kinds, the OOK slicer and the 433 capture-window rules; `no_std`, no dependencies, no allocator. Its document is [msp.md](msp/msp.md) | `cargo test` |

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

**`msp` is the moisture network's wire format, and sealed sensors speak it.**
Large sensors are deployed in water-sealed boxes, and reflashing one means
redoing the seal, so the protocol changes only by addition: a new kind or a new
key, never a new meaning for one already sent. It is also the one crate here a
CH32V003 builds -- 16 KB of flash, no hardware multiply -- so a change to it
must pass, besides `cargo test` here, moisture's small-sensor and mailbox
builds (`ss/j4m6` and `mb/j4m6`, nightly) and moisture's
`tools/check-ss-image.sh` on each, which refuses an image that multiplies or
does not fit. A change made here for another project reaches the small sensor
whether or not anyone builds it, so build it. And because it has no
dependencies, the one-hal rule below does not bind it.

**A crate here knows no project.** What differs between projects comes in from
the device: `portal`'s network name and NVS namespace are a
`credentials::Project` the device passes at boot, and a console's commands are
the device's own table, with `terminal` supplying only the ones every device
shares. A project's own commands live in that project -- moisture's 433 `rate`
command is in its `ook433`.

## Device tools: shared code, each project's own boards

**Each project works with its own boards, and only those.** A project keeps its
own `devices.list` at its root -- gitignored, the boards that project uses --
and garden's tools refuse any board that is not on it. The code is shared here
so it is written once; the boards are not, and garden has no list of its own.

| File | What it is |
|---|---|
| `devices.list.example` | the format of a project's `devices.list`: `name MAC [hub port] [flags] [serial=<usb serial>] [path=<by-path name>] [# why]`, and what `forbidden`, `serial=` and `path=` mean |
| `tools/board.sh` | sourced by scripts: a board's MAC, name, location and flags; whether the project may touch it (`board_forbidden`); which board is behind a port, read from sysfs without opening it (`board_of_port`, `board_port_of`); whether the project may open a port (`board_port_forbidden`); and what a script puts together before it opens one -- `board_wanted`, `board_port`, `board_port_stable`, `board_is`, `board_lock_path`, `board_on_socket`, `board_flash_guard`, `board_confirm_mac` |
| `tools/board.py` | the same answers for a Python tool -- it runs `board.sh`'s functions and decides nothing itself, so there is one rule, not two |
| `tools/portlock.py` | one tool per board: `portlock.claim(port)` asks `board.py` whether the project may open the port, then takes the board's lock, before the port is opened; `python3 garden/tools/portlock.py <port>` does the same check for a shell script |
| `tools/power.sh` | cut and restore a board's USB power by MAC; `list` shows the project's boards, where each is, and every other board it can see as not the project's |
| `tools/privacy.py` | fails a release when a value from the project's `devices.list` or `private.list`, or a MAC- or coordinate-shaped string, is in a tracked file -- with `--recurse-submodules`, in its garden too |
| `tools/licences.py` | what a built image carries of other people's work -- the crates it links, the Rust standard library, ESP-IDF and its third-party components -- as a Markdown notice, and with `--collect` the licence texts beside it; flags copyleft, missing and unknown licences |

**Refused, every one failing closed:** a board not on the project's list; one
flagged `forbidden`; no board named at all; no list; and a port whose board
cannot be told -- no such port, no USB serial behind it and no `path=` naming
its socket, or a serial no entry claims. By MAC, so a refusal holds wherever
the board is plugged in. The board that must not be touched is exactly the one
a confused invocation would otherwise reach.

**Ask before opening, every time.** Opening a port restarts most of these
boards, so a tool asks `board_port_forbidden` (or `board.port_refusal`) about
the port it is about to open, immediately before opening it -- not once at the
start of a run, while ttyACM numbers move underneath it -- and takes the
board's lock before opening it too, `espflash board-info` included.

**A board with no USB serial** -- a CH340, which sysfs cannot name -- is
reached through `path=`: its entry names the socket under
`/dev/serial/by-path/`, and the port in that socket is taken for that board. A
by-path name identifies the socket, not the board, so a flash script confirms
the board before writing, from the MAC `espflash board-info` reads out of the
chip: `board_flash_guard` refuses a `path=` board without it, and
`board_confirm_mac <name> "<what it printed>"` succeeds only when it is the
entry's. A board that has a serial of its own is always named by that serial,
never by the socket it sits in -- which is why a flash script also names the
board its image is for: one of the project's boards with a serial, plugged
into the socket another's entry names, is taken for itself, and only the name
tells the guard it is the wrong one.

### How a project uses them

A project keeps its list at its root and calls garden's tools from its
submodule; they find the list two levels up from themselves, at the project's
root. **The path as the caller reached it**: a wrapper never resolves the
symbolic links on the way, or a garden reached through one would read the
target project's list.

```
cp garden/devices.list.example devices.list     # then put the project's boards in it
```

```bash
# <project>/tools/power.sh
exec "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../garden/tools/power.sh" "$@"

# <project>/tools/board.sh -- sourced; it may set BOARD_ABSENT_HINT, what that
# project's board being missing usually means
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../garden/tools/board.sh"
```

A Python tool keeps writing `import portlock` and `portlock.claim(port)`, and a
shell script keeps running `python3 tools/portlock.py <port>`; the project's
`tools/portlock.py` is the few lines that load garden's by its path (a plain
`import` could find another module of that name first), hand on the names its
callers use, and run garden's command line when it is run as a script:

```python
# <project>/tools/portlock.py
import importlib.util, os, pathlib, sys
_path = pathlib.Path(os.path.abspath(__file__)).parent.parent / "garden" / "tools" / "portlock.py"
if not _path.is_file():
    raise SystemExit(f"portlock: {_path} is missing -- refusing every port (git submodule update --init)")
_specification = importlib.util.spec_from_file_location("garden_portlock", _path)
_module = importlib.util.module_from_spec(_specification)
_specification.loader.exec_module(_module)
claim = _module.claim
lock_path = _module.lock_path
main = _module.main
if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

`claim` returns a holder: the board stays held while it is open, and a second
claim in the same process -- a console re-attaching after a sleep -- shares the
lock, which goes only when the last holder closes.

**The lock is the board's, not the port's**, in `/tmp` under a name made from
the board's identity (`board_lock_path`), so it follows a board that
re-enumerates under a new ttyACM number, and every project's tools meet at the
same lock. A shell script takes the same file with `flock`. A flash script
calls `board_flash_guard` immediately before it writes, naming the board its
image is for, and gives espflash the stable path it prints. **A board on a
`path=` socket is refused unless the chip's own MAC is passed too**: the
socket names whatever sits in it, so the script reads the MAC with `espflash
board-info`, which writes nothing, and the guard confirms it against the entry
(`board_confirm_mac`).

**Nothing opens the port before it is checked and locked.** `espflash
board-info` opens the port, and opening it resets the chip -- run first, it
resets whatever is there, another project's board included, before any
refusal; run before the lock, it resets a board a console is holding. So the
port is checked against the board meant, then the board's lock is taken, and
only then is board-info run. **Every line's status is checked**, the lock
path's too: `board_lock_path` fails for a port whose board has gone, bash does
not stop on the `exec 9>>""` that would follow, and a script that inherited a
descriptor 9 would flash under its parent's lock instead of the board's.

```bash
. "$here/board.sh" || exit 1
board=display                                              # the board this image is for
chip=esp32
socket="$(board_is "$PORT" "flashing the wrong board replaces its firmware" "$board")" || exit 1
lock="$(board_lock_path "$(board_of_port "$socket")")" || exit 1
exec 9>>"$lock" || exit 1
flock -n 9 || { echo "$socket is held by another tool -- refusing" >&2; exit 1; }
info=""
if board_on_socket "$socket"; then                         # a path= board: only the chip can say which
    info="$(espflash board-info --chip "$chip" --port "$socket" 2>&1)" || exit 1
fi
port="$(board_flash_guard "$socket" "$chip" "$info" "$board")" || exit 1   # every check again, the MAC, which board
espflash flash --chip "$chip" --port "$port" ...
```

The privacy check runs as the project's own `tools/privacy.py`, with the
options that project needs, before every release:

```python
# <project>/tools/privacy.py
import os, runpy, sys
_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "garden", "tools", "privacy.py")
if not os.path.isfile(_path):
    print(f"privacy: {_path} is missing -- nothing was checked (git submodule update --init)", file=sys.stderr)
    sys.exit(2)
sys.argv[1:1] = ["--recurse-submodules"]                   # and, for example, "--coordinates", "prose"
runpy.run_path(_path, run_name="__main__")
```

`runpy.run_path` runs the file as a script, `__name__ == "__main__"`, with the
project's `sys.argv`; the options inserted at the front come before anything
the caller typed.

**Garden itself is checked through the projects**, because garden has no list:
`git ls-files` lists a submodule as one entry, and `--recurse-submodules` is
what reads garden's files against each project's own list. Before a garden
commit is pushed, move one project's submodule checkout to it and run that
project's check.

**A release regenerates its licence notice** right after it builds each image,
with the same feature options, and puts it beside the image:

```
garden/tools/licences.py src/relay --collect release/relay/default/licences
garden/tools/licences.py src/ls --no-default-features --features espnow --collect release/ls/field/licences
garden/tools/licences.py src/mcp --target riscv32imac-esp-espidf --features chip-c5 --collect release/mcp/c5/licences
```

That writes `licences.md` -- the notice, naming the commit and the `Cargo.lock`
it was made from, and the garden commit the tool ran from -- beside the texts
it names: each linked crate's own licence files under `crates/`, the standard
library's under `rust/`, and under `esp-idf/` ESP-IDF's `LICENSE`, the licence
file of each third-party component the image links (lwIP, newlib,
wpa_supplicant, FreeRTOS, Mbed TLS and the rest its `docs/en/COPYRIGHT.rst`
lists), and in `esp-idf/sources/` the notices in the linked sources' own
headers. Without `--collect` it only prints the notice. The directory is
replaced only once the new notice is complete, so a refused run leaves the
earlier one as it was. A run stopped by a signal removes its half-made copy;
what a run killed outright leaves beside the directory (`.<name>.new-*`,
`.<name>.old-*`) the next run removes, and says so, so none of it is committed
with a release tree.

* **Linked, or only used to build**, from `cargo tree --edges
  normal,no-proc-macro`, which resolves features as the build does and leaves
  out procedural macros. Build scripts, procedural macros and what they use are
  listed apart: none of their code is in the image.
* **The image itself is read**: its ELF symbols decide which ESP-IDF components
  it links, and the bootloader the same build made is read the same way. An
  image in the crate's target directory is checked against cargo's record of
  the features it was built with, and refused if they are not the ones given;
  `--image <elf>` names a released one instead. Either way the rustc the
  image's `.comment` names must be the one the crate's toolchain resolves to,
  and the ESP-IDF version its application description names the tree's, or
  the run is refused; `RUSTUP_TOOLCHAIN` is dropped from the environment so
  that the crate's `rust-toolchain.toml` decides. For an image given by path,
  the notice says that its crate list, lock file and component match are the
  checkout's and the build's as they are now.
* **The sources' own notices**: COPYRIGHT.rst's list misses notices that the
  linked files carry -- lwIP's per-file holders, the MINIX 3 Project's notice
  in lwIP's TCP ISN hook, SiFive's in newlib's RISC-V string functions, the SD/MMC
  driver's ISC notice, Cadence's in the Xtensa port, FreeRTOS's Amazon line.
  So the header of every source whose object the image links is read
  (`compile_commands.json` names each object's source), and every notice that
  is not Espressif's own Apache-2.0 goes with the image, once per distinct
  text, with the sources it covers. A header that only names its licence, or
  points at a file, is matched to the licence file beside it. A prebuilt
  library with no source is matched by its archive (Tensilica's libhal, from
  COPYRIGHT.rst). It cannot see code that reached the image with no global
  symbol of its own, or a notice below a file's first line of code.
* **A managed component** is described as fetched from Espressif's component
  registry, with the version, repository and commit its `idf_component.yml`
  records; only the build's stub `main` is "generated by esp-idf-sys".
* **Nothing it cannot find is made up.** A crate that ships no licence text
  when its licence needs one, an ESP-IDF component with no text in the tree, a
  `COPYRIGHT.rst` entry it has no rule for: each is flagged, exit status 1, and
  **what is flagged has no text beside the image until the project supplies
  it** in its own notice. Three texts ESP-IDF does not ship are carried, and
  the notice says so: FreeBSD's net80211 header, from a named upstream commit;
  SPDX's BSD-3-Clause text for a source the tree names by that identifier only
  (TLSF, lwIP's FreeRTOS port); and SPDX's BSD-2-Clause-Views text for one that
  names only the FreeBSD License (newlib's RISC-V string functions, SiFive's
  and Red Hat's) -- each SPDX text with the holder lines the header gives.
* **Read-only.** `--locked` and `--offline` for cargo, and git asked nothing
  that writes to the checkout. A lock file cargo would change, a feature
  mismatch, an image built by another rustc or against another ESP-IDF, or no
  build to read is exit status 2.
* **The project's own holder** comes from its repository's licence file as the
  main line has it now, so a rebuild in a clone at an older commit names the
  holder as the project does today.

## Using the crates

**A project carries garden as a git submodule**, `<project>/garden`, pinned to
one commit, and names a crate by path inside its own tree:

```
moisture/garden                       the submodule, at the commit moisture's tree records
moisture/src/relay/Cargo.toml:        terminal = { path = "../../garden/terminal" }
irrigation/garden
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

**Garden is edited in its own checkout** -- a clone of garden itself, not a
project's submodule -- and only there. A change reaches a project when that
project's pin moves:

```
cd <project>/garden && git fetch && git checkout <commit>
cd .. && git add garden && git commit
```

The submodule checkouts inside the projects are pins, not workspaces: a commit
made in one would belong to no branch anyone pushes.

**A change here changes every project's next build.** Before changing a crate,
build the projects that use it; the list is in each project's manifests (`grep
-r garden */Cargo.toml`).

**One `esp-idf-sys` in a firmware, and the ESP crates here say which they
accept.** `esp-idf-sys` declares `links = "esp_idf"`, so one firmware can link
only one version of it. `nvs`, `machine`, `restart` and `portal` ask for
`esp-idf-hal` 0.46 exactly, which brings `esp-idf-sys` 0.37; a project on
`esp-idf-svc` 0.53 -- which needs `esp-idf-sys` 0.38 -- cannot use them yet.
`terminal` accepts a range, `>=0.46, <0.48`: 0.46 where a project is on it,
0.47 (sys 0.38) under `esp-idf-svc` 0.53, measured by a color_point build with
it linked in. Each of the others gets the same range when a project on 0.53
first needs it, after the same build.

**Not a workspace**, for the reason moisture gives: each crate is built from
inside the project that uses it, with that project's toolchain and
`.cargo/config.toml`, and a workspace root would impose one toolchain on all of
them. The host-tested crates are tested from their own directories:

```
cd clock && cargo test
cd terminal/tests/host && for t in *.rs; do rustc --edition 2021 -o /tmp/${t%.rs} "$t" && /tmp/${t%.rs}; done
```
