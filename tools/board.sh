# Which boards this bench has, whose each one is, and which of them a script
# may touch.
#
# **One list for the whole bench.** Every project here shares one bench: the
# moisture boards, the lightning monitor, the irrigation controller and the
# rest sit on the same hubs and enumerate as the same kind of port. Each project
# kept a `devices.list` of its own, and each said different things about the
# same boards -- one project's list forbade every board of another, the other's
# forbade only one board. This is the one list, `devices.list` beside garden's
# `tools/`, and a project's own `devices.list` is a link to it.
#
# **The MACs are not in the scripts, and not in any repository.** They are this
# bench's identities; the scripts are the part worth sharing. `devices.list` is
# gitignored, `devices.list.example` shows the format, and a clone is somebody
# else's bench rather than a copy of this one.
#
# Sourced by `tools/power.sh`, and by a project's own scripts through the
# wrapper in its `tools/`, which names the project first -- see
# `board_project`. A project carries garden as a submodule, `<project>/garden`,
# so the wrapper reaches this file at `../garden/tools/board.sh`.
#
# Where a MAC comes from, first match wins:
#
#   1. `$BOARD_MAC` in the environment    -- for a one-off or for CI
#   2. the entry named `$BOARD`, or the name passed to `board_mac`
#
# Format: `name  MAC  [hub  port]  [flags]  owner=<project>  [serial=<usb serial>]  [# why]`.
#
# **Hub and port are the fallback that makes a missing board reachable.** While
# a board is plugged in, sysfs is the better answer -- it is live, so it follows
# a replug. But a board that has wedged, gone to sleep with its USB PHY down, or
# stopped enumerating for any other reason is *absent from sysfs entirely*, and
# that is exactly when its power needs cutting. Without a stored location there
# is nothing left to cut.

# The devices file, or failure if there is none.
#
# **One file on the bench, found from either place this script runs:**
#
# * `$DEVICES_LIST`, when set -- for a test, or a bench laid out differently.
# * Beside garden's own checkout, `~/src/dooing/garden/devices.list`: the
#   file itself, where the bench keeps it.
# * At the root of the project this garden is a submodule of --
#   `moisture/devices.list` for `moisture/garden/tools/board.sh`. That is the
#   project's link to the file above, never a copy: copies are what made the
#   lists disagree.
#
# A `-f` test follows the link, so a link pointing nowhere counts as no list.
devices_list() {
    local here
    here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    local candidate
    for candidate in "${DEVICES_LIST:-}" "$here/../devices.list" "$here/../../devices.list"; do
        if [[ -n "$candidate" && -f "$candidate" ]]; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    return 1
}

# Which project is asking, or nothing when it cannot be told.
#
# **Named by the project's wrapper**, `BOARD_PROJECT=moisture` in moisture's
# `tools/board.sh`, because a name written in the project's own repository is
# the one thing here that cannot be wrong about which project it is.
#
# Without it, the repository the command runs in: the basename of its git
# top level, which is the project's directory name -- `moisture`, `lightning`,
# `color_point`. Run from anywhere else, there is no project, and every board
# that has an owner is somebody else's -- see `board_forbidden`.
board_project() {
    if [[ -n "${BOARD_PROJECT:-}" ]]; then
        printf '%s\n' "$BOARD_PROJECT"
        return 0
    fi
    local top
    top="$(git rev-parse --show-toplevel 2>/dev/null)" || return 0
    basename "$top"
}

# The MAC for a name, uppercased. With no name, the asking project's first
# entry.
#
# **The project's first, not the file's.** The first entry used to be the
# default because the list was one project's; in the bench's list the first
# line may be another project's board, and a bare `power.sh cycle` would have
# reached for it.
board_mac() {
    if [[ -n "${BOARD_MAC:-}" ]]; then
        printf '%s\n' "${BOARD_MAC^^}"
        return 0
    fi
    local want="${1:-${BOARD:-}}" list project
    list="$(devices_list)" || return 1
    project="$(board_project)"
    awk -v want="${want,,}" -v project="$project" '
        /^[[:space:]]*(#|$)/ { next }
        { name = tolower($1) }
        want != "" && name == want { print toupper($2); found = 1; exit }
        want == "" && !first {
            for (i = 3; i <= NF; i++) {
                if ($i ~ /^#/) break
                if ($i == "owner=" project) { first = toupper($2); break }
            }
        }
        END { if (!found && want == "" && first) print first }
    ' "$list"
}

# Which name a MAC belongs to, so a message can say more than the hex.
board_name_of() {
    local mac="${1^^}" list
    list="$(devices_list)" || return 1
    awk -v mac="$mac" '
        /^[[:space:]]*(#|$)/ { next }
        toupper($2) == mac { print $1; exit }
    ' "$list"
}

# The stored `hub port` for a name or MAC, if the entry has one.
#
# The fallback for a board sysfs cannot see. Empty when the entry does not say,
# which is the honest answer for a board on a root port or one whose location
# was never recorded.
board_location() {
    local want="$1" list
    list="$(devices_list)" || return 1
    awk -v want="${want,,}" '
        /^[[:space:]]*(#|$)/ { next }
        (tolower($1) == want || toupper($2) == toupper(want)) {
            # hub is like 5-1; port is the bare number after it
            for (i = 3; i < NF; i++) {
                if ($i ~ /^#/) break
                if ($i ~ /^[0-9]+-[0-9.]+$/ && $(i+1) ~ /^[0-9]+$/) {
                    print $i, $(i+1)
                    exit
                }
            }
            exit 1
        }
    ' "$list"
}

# Every flag on the entry owning `$1` (a MAC), space separated.
#
# Flags are any bare words after the MAC that are not a hub/port pair and not
# the owner, so the columns stay optional without needing placeholders.
board_flags() {
    local mac="${1^^}" list
    list="$(devices_list)" || return 1
    awk -v mac="$mac" '
        /^[[:space:]]*(#|$)/ { next }
        toupper($2) != mac { next }
        {
            out = ""
            for (i = 3; i <= NF; i++) {
                if ($i ~ /^#/) break
                # A hub is like 5-1 or 1-1.2; a port is a bare number.
                if ($i ~ /^[0-9]+-[0-9.]+$/ || $i ~ /^[0-9]+$/) continue
                if ($i ~ /^owner=/ || $i ~ /^serial=/) continue
                out = out (out == "" ? "" : " ") $i
            }
            print out
            exit
        }
    ' "$list"
}

# The project that owns the entry for `$1` (a MAC), or nothing.
#
# An entry with no owner is the bench's own -- a hub, a probe every project
# uses -- and is any project's to touch unless a flag says otherwise.
board_owner() {
    local mac="${1^^}" list
    list="$(devices_list)" || return 1
    awk -v mac="$mac" '
        /^[[:space:]]*(#|$)/ { next }
        toupper($2) != mac { next }
        {
            for (i = 3; i <= NF; i++) {
                if ($i ~ /^#/) break
                if ($i ~ /^owner=/) { print substr($i, 7); exit }
            }
            exit
        }
    ' "$list"
}

# Why a script here must not write to or power-cycle this board -- printed, with
# success -- or nothing and failure when it may.
#
# **The one place the decision is made**, so `board_forbidden` and
# `board_forbidden_why` cannot disagree: both are this, one keeping the answer
# and the other the reason. A board is refused, wherever it is plugged in, when:
#
# * **nothing names it** -- an empty argument. A guard handed no board cannot
#   say which board it is guarding, so it says no.
# * **there is no list.** The list is where the refusals live; without it there
#   is nothing to check against, and "nothing to refuse" is the wrong answer.
# * **the list does not have it.** An unlisted board may be a project's not yet
#   entered, and the bench cannot tell.
# * **it is flagged `forbidden`**: nobody's scripts touch it, its owner's
#   included -- a live device whose interruption costs more than the
#   convenience of reaching it.
# * **its entry has no owner.** Every board on the bench has one; an entry
#   without is a list in the old format, and an old list must not open every
#   board on it.
# * **another project owns it.** One project's bench work has no business on
#   another's board. And **a project that cannot be told is no project**: run
#   from outside every repository with no `BOARD_PROJECT`, every board is
#   somebody else's.
#
# Failing closed is the point: the board that must not be touched is exactly
# the one a confused invocation would otherwise reach.
#
# **The argument is the identity column** -- a MAC, or a small sensor's die id
# -- never a name. `board_mac` turns a name into one.
board_refusal() {
    local identity="${1^^}" list owner project note
    if [[ -z "$identity" ]]; then
        echo "no board given -- this cannot tell which board it is guarding"
        return 0
    fi
    if ! list="$(devices_list)"; then
        echo "there is no devices.list, so nothing can be checked"
        return 0
    fi
    if [[ -z "$(board_name_of "$identity")" ]]; then
        echo "$identity is not in devices.list -- add it, with its owner, first"
        return 0
    fi

    # The entry's own note: what the board is says more about why to keep away
    # than whose it is.
    note="$(awk -v mac="$identity" '
        /^[[:space:]]*(#|$)/ { next }
        toupper($2) == mac && index($0, "#") { print substr($0, index($0, "#") + 1); exit }
    ' "$list" | sed 's/^ *//')"

    if [[ " $(board_flags "$identity") " == *" forbidden "* ]]; then
        echo "${note:-flagged forbidden in devices.list}"
        return 0
    fi
    owner="$(board_owner "$identity")"
    if [[ -z "$owner" ]]; then
        echo "its entry in devices.list has no owner= -- give it one"
        return 0
    fi
    project="$(board_project)"
    if [[ "$owner" != "$project" ]]; then
        echo "${owner}'s board${note:+ ($note)}, and this is ${project:-no project -- run it from a project, or set BOARD_PROJECT}"
        return 0
    fi
    return 1
}

# True when a script here must not write to or power-cycle this board. See
# `board_refusal`, which decides.
#
# **The flag travels with the board, not with the port.** Port numbers and
# ttyACM<n> both move; the MAC is printed on the chip. A guard keyed to anything
# else is one replug away from protecting the wrong device.
board_forbidden() {
    board_refusal "$1" >/dev/null
}

# Why it is refused, for a message. Prints nothing for a board that is not.
board_forbidden_why() {
    board_refusal "$1" || true
}

# --- ports ------------------------------------------------------------------
#
# **Which board is behind a port, asked without opening it.** Opening the port
# is what restarts most of these boards, so the moment a script opens one is
# already too late to find out it was the wrong one. The kernel says which USB
# device a port belongs to, and that device's serial number says which board:
# all of it is in sysfs, and reading sysfs touches no port.

# The USB serial number of the device behind a port, or nothing.
#
# `/sys/class/tty/<tty>/device` points into the USB interface the port belongs
# to (an ACM port) or at the port of a USB-serial bridge below it (a CH340's
# ttyUSB). The **first** directory above it with an `idVendor` is the USB device
# itself; its `serial`, if it has one, is the answer. The walk stops there and
# never climbs into a hub: hubs have `idVendor` too, and a root hub even has a
# `serial` (its PCI address), which would name the wrong thing entirely.
#
# An Espressif chip's own USB-Serial/JTAG uses the MAC as its serial number; a
# CH343 has a serial of its own; a CH340 has none, and gets nothing here.
board_serial_of_port() {
    local tty device
    tty="$(basename -- "$(readlink -f -- "$1" 2>/dev/null)")"
    [[ -n "$tty" && -e "/sys/class/tty/$tty/device" ]] || return 0
    device="$(readlink -f -- "/sys/class/tty/$tty/device")"
    while [[ "$device" == /sys/devices/* ]]; do
        if [[ -f "$device/idVendor" ]]; then
            if [[ -f "$device/serial" ]]; then
                tr -d '[:space:]' <"$device/serial"
                echo
            fi
            return 0
        fi
        device="$(dirname -- "$device")"
    done
}

# The identity column of the entry whose `serial=` is `$1`, or nothing.
#
# For a board reached through a USB bridge with a serial number of its own -- a
# CH343 console -- whose USB serial is not its MAC.
board_of_serial() {
    local serial="${1^^}" list
    [[ -n "$serial" ]] || return 0
    list="$(devices_list)" || return 0
    awk -v serial="$serial" '
        /^[[:space:]]*(#|$)/ { next }
        {
            for (i = 3; i <= NF; i++) {
                if ($i ~ /^#/) break
                if (toupper($i) == "SERIAL=" serial) { print toupper($2); exit }
            }
        }
    ' "$list"
}

# The identity of the board behind a port -- its MAC, or the identity of the
# entry its bridge's serial names -- or nothing when it cannot be told.
board_of_port() {
    local serial
    serial="$(board_serial_of_port "$1")"
    [[ -n "$serial" ]] || return 0
    if [[ "$serial" =~ ^([0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}$ ]]; then
        printf '%s\n' "${serial^^}"
        return 0
    fi
    board_of_serial "$serial"
}

# The stable path of a board's port, found by its identity, or nothing.
#
# The `/dev/serial/by-id` name, which follows the board across replugs where a
# ttyACM number does not. Found by asking each by-id link which board is behind
# it, so a CH343 console with a `serial=` entry is found as surely as an
# Espressif chip's own port.
board_port_of() {
    local want="${1^^}" link
    [[ -n "$want" ]] || return 0
    for link in /dev/serial/by-id/*; do
        [[ -e "$link" ]] || continue
        if [[ "$(board_of_port "$link")" == "$want" ]]; then
            printf '%s\n' "$link"
            return 0
        fi
    done
}

# Why a script here must not open this port -- printed, with success -- or
# nothing and failure when it may. Asked before the port is opened, every time.
#
# A port whose board cannot be told -- no such port, no USB serial behind it,
# a serial no entry claims -- is refused: an unknown device on a shared bench
# is somebody's, and opening it restarts it.
board_port_refusal() {
    local port="$1" identity serial
    if [[ -z "$port" ]]; then
        echo "no port given"
        return 0
    fi
    if [[ ! -e "$port" ]]; then
        echo "$port does not exist now -- refusing rather than waiting for whatever appears there"
        return 0
    fi
    identity="$(board_of_port "$port")"
    if [[ -z "$identity" ]]; then
        serial="$(board_serial_of_port "$port")"
        if [[ -n "$serial" ]]; then
            echo "$port is a USB device with a serial no entry in devices.list claims -- add serial=<it> to its board's entry"
        else
            echo "$port has no USB serial behind it, so this cannot tell which board it is"
        fi
        return 0
    fi
    board_refusal "$identity"
}

# True when a script here must not open this port. See `board_port_refusal`.
board_port_forbidden() {
    board_port_refusal "$1" >/dev/null
}

# Why the port is refused, for a message. Prints nothing for one that is not.
board_port_forbidden_why() {
    board_port_refusal "$1" || true
}

# Explain how to configure one, when a script needs the list and has none.
board_list_missing() {
    cat >&2 <<'EOF'
No devices.list, so this cannot tell one board from another.

Every script that can write to or power-cycle a device looks the board up there
first -- including the one board on this bench that must never be touched.
It is the bench's one list, in garden; create it there and link each project
to it:

    cd ~/src/dooing/garden && cp devices.list.example devices.list
    $EDITOR devices.list
    cd ~/src/dooing/<project> && ln -s ../garden/devices.list devices.list

Find the MACs with:

    tools/power.sh list
EOF
}
