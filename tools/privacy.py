#!/usr/bin/env python3

# garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License

"""Fail if anything private has leaked into a project's tracked files.

Written in moisture's tools, extended in color_point's to read `serial=`
entries, and shared here: a project's own `tools/privacy.py` is a few lines
that run this file from its `garden` submodule (see garden's readme).

**What counts as private is defined locally, not here.** This script ships in
the repositories, so a list of secrets inside it would be the leak it is meant
to prevent. It reads two gitignored files at the root of the project it is a
submodule of -- two levels above this file, as `board.sh` finds the list:

    devices.list    the project's boards: their MACs (or die ids), the forms an
                    ESP32's MAC is also written in, and any `serial=`
    private.list    anything else -- a place name, a street, a network

and fails if any of their values appear in a file `git ls-files` knows about.
That inverts the usual arrangement, where a checker carries patterns and hopes
they match: here the local files say exactly what must not appear, so the check
is precise rather than heuristic and needs no updating when a new board or a new
place is added.

It also runs a few shape-based patterns for the cases nobody remembered to list
-- a MAC-shaped string, decimal coordinates -- because the value of a checker is
mostly in the things you did not think of. A template (`*.example`) is spared
the shapes, since placeholders are its job, but never the declared values: a
template is where a real list gets pasted by mistake.

    tools/privacy.py                        # report and exit non-zero on a hit
    tools/privacy.py --quiet                # exit status only -- and a missing list, said on stderr
    tools/privacy.py --recurse-submodules   # the project's submodules too -- garden

**Submodules are not scanned unless asked.** `git ls-files` lists a submodule
as one entry, the commit it is pinned to, so a plain run never reads a file
inside `garden/`. `--recurse-submodules` lists their files too, and they are
checked against the project's own lists: garden carries no list of its own,
so a project's is the only one that can say what must not appear in garden.
A submodule that is not checked out cannot be read, and is a failure in that
mode, not a pass.

    --coordinates prose   look for coordinate-shaped numbers in prose only
                          (.md, .txt, .html), for a project whose code is full
                          of four-decimal pairs that are not places
    --payload PREFIX      report, rather than fail, hits in files under PREFIX:
                          recorded data where an address is evidence and
                          editing it would corrupt the measurement

Findings are printed one per line with the file, the line number and the text,
so each can be judged on its own rather than as a count.

Exit status: 0 clean, 1 a leak, 2 the check could not run -- no git, or not
inside a project -- which is never a pass.
"""

import argparse
import os
import pathlib
import re
import subprocess
import sys

# The project this garden is a submodule of: two levels above this file's
# directory -- `moisture` for `moisture/garden/tools/privacy.py`.
#
# **As the caller reached it, not resolved** (`os.path.abspath`, not
# `Path.resolve()`), for the reason board.sh gives: a garden reached through a
# symbolic link must still read the project's own lists.
ROOT = pathlib.Path(os.path.abspath(__file__)).parent.parent.parent

# Values that look private but are not. Each needs a reason.
ALLOWED = {
    "00:00:00:00:00:00": "the null MAC -- an absence, not an address",
    "AA:BB:CC:DD:EE:FF": "a documented placeholder (garden's devices.list.example)",
    "11:22:33:44:55:66": "a documented placeholder (garden's devices.list.example)",
    "AA:BB:CC:11:22:33": "a documented placeholder (garden's devices.list.example)",
    "11:22:33:AA:BB:CC": "a documented placeholder (garden's devices.list.example)",
    "FF:FF:FF:FF:FF:FF": "the broadcast address",
}

# Files whose job is to show the format -- `devices.list.example` and its kind
# -- and so may carry placeholders of any shape. **Exempt from the shape checks
# only, never from the declared values**: a template is exactly where a real
# list gets pasted by mistake, so every value the project's own lists declare
# is looked for in it like anywhere else.
SHAPE_EXEMPT_SUFFIXES = (".example",)

MAC = re.compile(r"\b(?:[0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}\b")
# Decimal degrees, the shape a pasted coordinate takes.
COORDS = re.compile(r"\b-?\d{1,3}\.\d{4,},\s*-?\d{1,3}\.\d{4,}\b")
# The files `--coordinates prose` looks in. A location pasted by mistake lands
# in a note or a document; in a colour project, pairs of four-decimal numbers
# are everywhere in the code -- matrices, chromaticities, golden data -- and
# every one has the shape of a latitude and longitude: the first run over
# color_point's science crate found 1,688.
PROSE_SUFFIXES = (".md", ".txt", ".html")


def secrets():
    """Every literal that must not appear, with where it was declared."""
    found = {}

    # **The project's own boards.** devices.list is in garden's format (`name
    # MAC [hub port] [flags] [serial=<usb serial>] [path=<by-path name>] [#
    # note]`). The identity column and any `serial=` field are read; the `#`
    # note is cut off first, so a note's words are never declared private, and
    # a note with no fields before it is skipped like a comment. Another
    # project's boards are not on it -- a MAC of theirs pasted here is still
    # caught by its shape, below. A `path=` names a USB socket, not a board,
    # and is not private.
    devices = ROOT / "devices.list"
    if devices.exists():
        for line in devices.read_text().splitlines():
            line = line.split("#")[0].strip()
            if not line:
                continue
            parts = line.split()
            if len(parts) < 2:
                continue
            identity = parts[1].upper()
            found.setdefault(identity, "devices.list")
            # **The derived forms count too.** An ESP32 machine id is the last
            # four octets of the MAC with the colons removed, so
            # `AA:BB:CC:DD:EE:FF` and `CCDDEEFF` are the same identity written
            # two ways -- and only one of them looks like a MAC to a grep. The
            # bare-hex form is the one that slips through, because it reads as
            # an arbitrary serial number.
            octets = identity.split(":")
            if len(octets) == 6:
                found.setdefault("".join(octets[2:]), "devices.list (last four octets)")
                found.setdefault("".join(octets), "devices.list (MAC, no colons)")
            # **A bridge's own USB serial is an identity too.** A board reached
            # through a CH343 enumerates under the CH343's serial, not its MAC,
            # and garden's format records it as `serial=` so a port can be
            # traced to its board. It is the by-id name that board's console
            # has, and as private as a MAC.
            for part in parts[2:]:
                if part.startswith("serial="):
                    value = part[len("serial="):].upper()
                    if value:
                        found.setdefault(value, "devices.list (serial=)")

    private = ROOT / "private.list"
    if private.exists():
        for line in private.read_text().splitlines():
            line = line.split("#")[0].strip()
            if line:
                found.setdefault(line.upper(), "private.list")

    return found


def cannot_check(message):
    """Stop with exit status 2 and say why: the check could not run, which is never a pass."""
    print(message, file=sys.stderr)
    raise SystemExit(2)


def git(*arguments):
    """Run git in the project; (exit status, stdout, stderr)."""
    try:
        result = subprocess.run(["git", *arguments], cwd=ROOT, capture_output=True, text=True)
    except OSError as error:
        return 127, "", str(error)
    return result.returncode, result.stdout, result.stderr.strip()


def tracked(recurse):
    """The tracked files to read, as paths relative to the project; exits 2 when git cannot say.

    **A list git could not give is a failure, not an empty list.** Read as
    "no files", it would report a clean project after checking nothing.
    `-z` ends each name with a NUL instead of a newline, so a name with a space
    or a newline in it stays one name.
    """
    status, top, error = git("rev-parse", "--show-toplevel")
    if status != 0:
        cannot_check(f"privacy: {ROOT} is not inside a git checkout ({error or 'git failed'}) -- nothing was checked.")
    # The project's root must be the top of its own checkout: run from garden's
    # own checkout, two levels up is the directory holding the projects, and a
    # repository above that would be some other repository entirely.
    if not os.path.samefile(top.strip(), ROOT):
        cannot_check(
            f"privacy: {ROOT} is not the top of a git checkout -- run this from a project's\n"
            "  garden submodule, where two levels up is the project. Nothing was checked."
        )

    arguments = ["ls-files", "-z"]
    if recurse:
        arguments.append("--recurse-submodules")
        # A submodule that is not checked out has no files to list, and would
        # leave its part of the project silently unread. `git submodule
        # status` marks one with a leading `-`.
        status, out, error = git("submodule", "status", "--recursive")
        if status != 0:
            cannot_check(f"privacy: git submodule status failed ({error}) -- nothing was checked.")
        for line in out.splitlines():
            if line.startswith("-"):
                path = line[1:].split()[1]
                cannot_check(
                    f"privacy: the submodule {path} is not checked out, so it cannot be read -- refusing\n"
                    "  to call the project clean. Fetch it: git submodule update --init"
                )
    status, out, error = git(*arguments)
    if status != 0:
        cannot_check(f"privacy: git ls-files failed ({error}) -- nothing was checked.")
    names = []
    for name in out.split("\0"):
        if not name:
            continue
        names.append(name)
    return names


def main(argv=None):
    parser = argparse.ArgumentParser(description="Fail if anything private has leaked into a tracked file.")
    parser.add_argument("--quiet", action="store_true", help="exit status only")
    parser.add_argument("--recurse-submodules", action="store_true", help="read the files of the project's submodules too")
    parser.add_argument(
        "--coordinates",
        choices=("everywhere", "prose"),
        default="everywhere",
        help="where to look for coordinate-shaped numbers (default: everywhere)",
    )
    parser.add_argument(
        "--payload",
        action="append",
        default=[],
        metavar="PREFIX",
        help="report, rather than fail, hits in files under PREFIX (repeatable)",
    )
    options = parser.parse_args(argv)
    payload = tuple(options.payload)

    # The files first: when this is not inside a project there is nothing to
    # say about the project's lists.
    names = tracked(options.recurse_submodules)

    declared = secrets()
    # **Said even under --quiet**, on stderr: a release script runs this with
    # --quiet, and a missing list silently drops the one check that catches a
    # bare-hex machine id, which has no shape of its own to find.
    if not declared:
        print(
            "privacy: no devices.list and no private.list -- nothing declared "
            "private, so only the shapes are checked.",
            file=sys.stderr,
        )

    hits = []
    advisory = []
    read = 0
    for name in names:
        path = ROOT / name
        try:
            text = path.read_text()
        except (UnicodeDecodeError, OSError):
            # A binary, or something unreadable, has no text to leak in; a
            # submodule's own entry -- in a plain run -- is a directory.
            continue
        read += 1
        # Where a hit in this file goes: a payload file's are reported only.
        if payload and name.startswith(payload):
            bucket = advisory
        else:
            bucket = hits
        # **Underscores taken out before comparing.** Rust lets a number be
        # written `0x1234_ABCD` for readability, and that is how ids end up in
        # tests -- a form the bare-hex comparison never saw. Removing them
        # cannot make a match where there was none in any form a reader would
        # take for the id.
        upper = text.upper().replace("_", "")

        for value, source in declared.items():
            if value in upper:
                for number, line in enumerate(text.splitlines(), 1):
                    if value in line.upper().replace("_", ""):
                        bucket.append((name, number, value, f"declared in {source}", line.strip()))

        # A template shows the format; its placeholders are not checked by
        # shape. It was checked for the declared values above.
        if name.endswith(SHAPE_EXEMPT_SUFFIXES):
            continue

        for number, line in enumerate(text.splitlines(), 1):
            for match in MAC.finditer(line):
                if match.group(0).upper() in ALLOWED:
                    continue
                if match.group(0).upper() in declared:
                    continue  # already reported, with a better reason
                bucket.append((name, number, match.group(0), "MAC-shaped", line.strip()))
            if options.coordinates == "prose" and not name.endswith(PROSE_SUFFIXES):
                continue
            for match in COORDS.finditer(line):
                bucket.append((name, number, match.group(0), "coordinate-shaped", line.strip()))

    if advisory and not options.quiet:
        files = sorted({name for name, *_ in advisory})
        print(
            f"privacy: {len(advisory)} occurrence(s) inside captured data, "
            f"in {len(files)} file(s) -- not a failure:"
        )
        for name in files:
            count = sum(1 for hit in advisory if hit[0] == name)
            print(f"    {name}  ({count})")
        print(
            "  These are addresses carried inside recorded frames, not printed. "
            "Editing them would corrupt the measurement the file exists to be.\n"
        )

    if not hits:
        if not options.quiet:
            print(
                f"privacy: clean -- {len(declared)} declared value(s), none shown in "
                f"{read} tracked file(s) read"
            )
        return 0

    if not options.quiet:
        print(f"privacy: {len(hits)} leak(s) in tracked files\n", file=sys.stderr)
        for name, number, value, why, line in hits:
            print(f"  {name}:{number}", file=sys.stderr)
            print(f"    {value}   ({why})", file=sys.stderr)
            print(f"    {line[:100]}", file=sys.stderr)
            print(file=sys.stderr)
        print(
            "Each is listed on its own so it can be judged on its own: replace it "
            "with the board's name from devices.list, a placeholder, or nothing.",
            file=sys.stderr,
        )
    return 1


if __name__ == "__main__":
    sys.exit(main())
