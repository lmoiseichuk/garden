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
| `portal` | the access point a button raises: its credentials, its 60 s window, the web server and the captive portal at 192.168.4.1; the same server on a network the board has joined, and who may send it commands there | `tests/host/` |
| `nvs` | ESP-IDF non-volatile storage -- `Namespace` closes its handle on drop | |
| `clock` | civil dates and the `[[[YYYY]MM]DD]HHMM` grammar | `cargo test` |
| `channels` | channels between threads, with the interface of std's `mpsc`, in which nobody spins; nothing but `std` | `cargo test` |
| `settings` | a device's settings in one table: what each may be, its default, how a typed value is checked and tidied, and what the console's `get` prints; nothing but `std` | `cargo test` |
| `controls` | a push button, a rotary knob, a hand over a gesture sensor and a finger on a touch screen: what their contacts, light meters or panel say in, what the user did out -- short or held, so many clicks this way, a swipe to the left, a push, a tap at this place; nothing but `std` | `cargo test` |
| `threads` | starting a thread with its name, its priority and its stack, and how much of the stack it never used | |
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

**On an ESP32 a channel between two threads is one of `channels`', never one of
`std::sync::mpsc`'s.** With std's, a thread can wait for ever for a less urgent
one on the same core, and the board stands still; the crate's own notes say how.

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
| `tools/usb_console.py` | the computer's side of a console: `UsbConsole(board).ask("status")` gives the answer's lines, without restarting the board, for a firmware that ends every answer with `ok` or `error: ` and why |
| `tools/power.sh` | cut and restore a board's USB power by MAC; `list` shows the project's boards, where each is, and every other board it can see as not the project's |
| `tools/privacy.py` | fails a release when a value from the project's `devices.list` or `private.list`, or a MAC- or coordinate-shaped string, is in a tracked file -- with `--recurse-submodules`, in its garden too |
| `tools/licences.py` | optional, not a release step: what a built image carries of other people's work -- the crates it links, the Rust standard library, ESP-IDF and its third-party components -- as a Markdown notice, and with `--collect` the licence texts beside it, for a project that wants the full list; flags copyleft, missing and unknown licences |
| `tools/wiring.py` | the drawings of a project's wiring page: reads the pins and the wires from the tables of `doc/pinmap.md`, stops where the two differ, finds every wire's way and writes `wiring*.svg`; the project's own `tools/wiring.py` loads it and says only how its parts look and where they stand |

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
only one version of it. `terminal`, `nvs`, `machine`, `restart` and `portal`
accept a range, `>=0.46, <0.48`: 0.46 where a project is on it, 0.47 (sys 0.38)
under `esp-idf-svc` 0.53, measured by builds with them linked in, color_point's
for `terminal`, propeller_prober's for the next three and plane_radar's for
`portal`.

**Not a workspace**, for the reason moisture gives: each crate is built from
inside the project that uses it, with that project's toolchain and
`.cargo/config.toml`, and a workspace root would impose one toolchain on all of
them. The host-tested crates are tested from their own directories:

```
cd clock && cargo test
cd terminal/tests/host && for t in *.rs; do rustc --edition 2021 -o /tmp/${t%.rs} "$t" && /tmp/${t%.rs}; done
cd portal/tests/host && rustc --edition 2021 -o /tmp/visitor visitor.rs && /tmp/visitor
```
