#!/usr/bin/env python3

# garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License

"""What a firmware image carries of other people's work, and the licence texts that go with it.

    garden/tools/licences.py <crate directory>                                  # print the notice
    garden/tools/licences.py <crate directory> --collect <directory>            # and gather the texts
    garden/tools/licences.py src/ls --no-default-features --features espnow --collect <directory>

**Optional, not a release step.** Each project states its licences in its
notice.md; this is for whoever wants the full list. An image is our code and
other people's: the Rust crates it links, the Rust standard library, and on an
ESP32 all of ESP-IDF underneath. Their licences are permissive, but permissive is not "nothing to
do": MIT, BSD, ISC and Apache-2.0 all ask that the licence text and its
copyright lines go with every copy, binaries included. That list changes with
every lock file and every ESP-IDF version, so it is generated, not typed.

**Build the image first, exactly as the release does** -- the same features,
the same target. This reads what the build left; it never builds, never
rewrites `Cargo.lock` (`--locked`), never reaches the network (`--offline`),
and asks git nothing that would write to the project's checkout.

It prints a Markdown notice, grouped, naming the commit and lock file it was
made from and the garden commit this file ran from ("with uncommitted
changes" when garden's tree has any). With `--collect <directory>` it also
writes that notice there as `licences.md`, beside the licence texts it names:

    crates/<name>-<version>/   each linked crate's LICENSE*, COPYING*, NOTICE*, COPYRIGHT*
    rust/                      the standard library's
    esp-idf/                   ESP-IDF's LICENSE and its third-party components'
    esp-idf/sources/           the notices in the linked sources' own headers

**The directory is replaced whole, or not at all.** The collection is made in
a fresh directory beside it, which takes its place only once the notice is
complete (exit status 0 or 1); a run refused with 2, or stopped any other way,
leaves the earlier collection exactly as it was. A run stopped by SIGINT,
SIGTERM or SIGHUP removes its half-made directory, and a signal that arrives
during the swap waits until the swap is done. What a run killed outright
leaves -- a `.<name>.new-*` or `.<name>.old-*` beside the collection -- the
next run removes, putting an `.old-` one back if the collection itself is
gone, and says so on stderr; a lock on the directory the collection sits in
keeps two runs from collecting there at once (the second is refused, 2).

**Five parts, each read from where it lives:**

* **The crates the image links** -- `cargo tree --edges normal,no-proc-macro
  --target <triple>`, with the release's feature options passed through.
  `cargo tree` rather than `cargo metadata`, because cargo tree resolves
  features the way the build does (a feature turned on only for a build script
  or a procedural macro does not leak into the image's graph, which metadata's
  single feature set lets it do) and can leave out procedural macros, which
  run inside the compiler and are not linked. Measured on color_point's
  firmware, whose linker map is its image's: the list holds every `.rlib` the
  linker loaded, apart from the standard library's (part three), and four
  crates more with no code of their own to link (num_enum, serde, serde_core,
  stable_deref_trait), which rustc did not pass on -- listed anyway, the safe
  direction. `cargo metadata` supplies what tree does not print: where each
  crate's files are, and its declared licence.
* **Used only to build** -- the rest of `cargo tree --edges normal,build`:
  procedural macros, build scripts and what they use. Listed, never shipped.
* **The Rust standard library** -- built from source (`[unstable] build-std`
  in `.cargo/config.toml`) out of the pinned toolchain's `rust-src`: its own
  `cargo tree`, in the toolchain's `library/` workspace, for the crates the
  build asks for and the features cargo builds them with (`panic-unwind` and
  `backtrace` unless the config names others). The in-tree exceptions come from
  the toolchain's `COPYRIGHT-library.html` -- core's Unicode tables are
  Unicode-3.0 -- and `compiler_builtins` carries libm, which is MIT only and
  ported from musl; its `LICENSE.txt` names musl's holders.
* **ESP-IDF**, when the image links `esp-idf-sys` -- the tree esp-idf-sys built
  with, named by its build script's output (`EMBUILD_ESP_IDF_PATH`) and by the
  build's `project_description.json`. Its own code and the Wi-Fi, PHY and
  coexistence libraries are Apache-2.0. The third-party components its
  `docs/en/COPYRIGHT.rst` lists are matched against the image: a component
  counts as linked when a global symbol one of its object files defines is
  defined in the image's ELF. Each linked one's licence file is copied. The
  bootloader the same build made is read the same way. **Not the linker map**:
  the map lists the archive members the linker pulled in before it dropped
  the sections nothing used, and color_point's lists SPIFFS and MQTT members
  of which nothing reached the image. Code that reached it with none of its
  object's global symbols -- a constructor the linker script keeps -- would be
  missed; on two images every such object was Espressif's own. A component
  under `managed_components/` is named as fetched from Espressif's component
  registry, with the version, repository and commit its `idf_component.yml`
  records.
* **The notices in the linked sources' own headers.** COPYRIGHT.rst says
  that the headers take precedence over its summaries, and they hold notices
  it does not: lwIP files whose holders are not the one its COPYING names
  (Inico Technologies, Leon Woestenberg and Axon Digital Design, the uIP
  line in dns.c, CITEL Technologies' own BSD text in igmp.c), the MINIX 3
  Project's BSD notice inside an Espressif file (lwIP's TCP ISN hook),
  SiFive's in newlib's RISC-V string functions, Uwe Stuehler's ISC notice in
  the SD/MMC driver, Cadence's MIT notice in the Xtensa port, and FreeRTOS's
  "Copyright (C) 2021 Amazon.com" line, which its LICENSE.md lacks. So every
  object the image links -- compile_commands.json names the source each
  object came from, and an object counts as linked as a component does -- has
  its source's leading comments read, from ESP-IDF and its managed
  components. A header that is Espressif's alone under Apache-2.0 is passed
  over. One that holds its licence terms is carried, once per distinct text
  (compared without comment markers, spacing, Espressif's contributor lines,
  or the description and author credits around the notice), with every
  linked source it heads. One that names its holders and only names its
  licence, or points at a file, is matched to the nearest licence file in its
  component that agrees with it, else to the COPYRIGHT.rst entry covering it,
  else to Apache-2.0 when its identifier allows that; a header naming only
  BSD-3-Clause gets SPDX's text with its holder lines, as TLSF does, and one
  naming only the FreeBSD License (or BSD-2-Clause-FreeBSD) gets SPDX's
  BSD-2-Clause-Views text the same way; anything else is carried and flagged.
  A licence file agrees with a header only when it meets every part of the
  header's SPDX expression -- an AND needs each side, and an identifier whose
  words this does not know is not taken as met -- Apache-2.0's text being
  ESP-IDF's own LICENSE, which travels with every image. A prebuilt archive from the IDF tree, which
  has no source, is Espressif's own when the README beside it says so, and
  otherwise matched to its COPYRIGHT.rst section (`components/xtensa/<chip>/
  libxt_hal.a`, Tensilica's MIT licence) when the image links any member of
  it rather than calling the ROM's copy. **What this cannot see:** code that
  reached the image with no global symbol of its own -- a static function
  inlined into another object, data reached only through a pointer -- does not
  make its object count as linked; and a notice below a file's first line of
  code is not read.

**Which image.** The crate's binaries in its target directory, or `--image
<path>` (repeatable) for a released ELF. An image found in the target
directory is checked against cargo's own record of the features it was built
with; a mismatch is a refusal, since the notice would describe another build.
Every image is checked for two things more, and refused on a mismatch: the
rustc its `.comment` names must be the one the crate's toolchain resolves to
now, and the ESP-IDF version its application description names must be the
tree's. **`RUSTUP_TOOLCHAIN` is dropped** from every command this runs, so the
crate's `rust-toolchain.toml` decides, as it did for the build -- a value left
exported would otherwise describe the standard library from another
toolchain's sources. An image given by path cannot be checked further: its
crate list, lock file and ESP-IDF component match are this checkout's and the
target directory's build as they are now, the notice says so, and they
describe the image only while that build is the one it came from -- the same
ESP-IDF, the same sdkconfig, the same component sources. Run straight after
the release's own build, they do.

**The project's own holder** is read from its repository's licence file as
the main line has it now (`origin/HEAD`, `main` or `master`, when HEAD is
behind it), so a rebuild in a clone at an older commit names the holder as
the project does today.

**Nothing invented.** Every text collected is copied from the crate, the
toolchain or the ESP-IDF tree. Three exceptions, each said so in the notice:
ESP-IDF ships no text for its FreeBSD net80211 code, so the upstream header is
carried here, with the commit it was taken from; a source that names its
licence only as the SPDX identifier BSD-3-Clause, with no licence file beside
it -- TLSF, lwIP's FreeRTOS port, littlefs's config -- gets SPDX's BSD-3-Clause
text filled in with the holder lines its header gives; and one that names only
the FreeBSD License, which newlib's headers do ("subject to the terms and
conditions of the FreeBSD License ... A copy of this license is available at
http://www.opensource.org/licenses") -- SiFive's and Red Hat's RISC-V string
functions -- gets SPDX's BSD-2-Clause-Views text, the general form SPDX
deprecated BSD-2-Clause-FreeBSD for, filled in the same way. Where a text is
owed and none is available, it is flagged, never made up.

**What is flagged**, on stderr and in the notice, with exit status 1:

* **copyleft** -- a licence such as the GPL, LGPL or MPL, with no permissive
  choice beside it. `MIT OR LGPL-2.1` is not flagged: it may be taken as MIT.
* **no licence** -- a crate that declares none, the project's own included.
* **check by hand** -- a licence this file does not know, a licence given only
  as a file, a crate that ships no text when its licence needs one, an ESP-IDF
  component with no text in the tree, a COPYRIGHT.rst entry this file has no
  rule for, a linked source whose header names a licence with no text to be
  found or reads as copyleft, a prebuilt library no rule names, or a build
  whose sources could not be read. Unknown is never taken for permissive.

**What is flagged has no text beside the image until the project supplies
one**, in its own notice: `--collect` copies only what exists.

Exit status: 0 nothing flagged, 1 something flagged, 2 the notice could not be
made -- no build, a feature mismatch, an image built by another rustc or
against another ESP-IDF, a lock file cargo would change.
"""

import argparse
import fcntl
import fnmatch
import glob
import hashlib
import html
import html.parser
import json
import os
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import tomllib

# --- licence expressions ------------------------------------------------------

# Licences that ask for nothing but their notice. SPDX identifiers, upper case.
PERMISSIVE = {
    "0BSD",
    "APACHE-2.0",
    "BSD-1-CLAUSE",
    "BSD-2-CLAUSE",
    "BSD-3-CLAUSE",
    "BSL-1.0",
    "CC0-1.0",
    "ISC",
    "MIT",
    "MIT-0",
    "NCSA",
    "UNICODE-3.0",
    "UNICODE-DFS-2016",
    "UNLICENSE",
    "ZLIB",
}

# Licences that ask for more than a notice -- the source of what is built from
# them, or of the files that carry them. Matched as prefixes of the
# identifier, so that `GPL-2.0-only`, `GPL-3.0-or-later` and the old `GPL-2.0+`
# all count.
COPYLEFT_PREFIXES = (
    "AGPL",
    "CC-BY-SA",
    "CDDL",
    "CECILL",
    "EPL",
    "EUPL",
    "GPL",
    "LGPL",
    "MPL",
    "OSL",
    "SSPL",
)

# How bad a licence is, as a number, so that an expression can be judged by
# taking the best or the worst of its parts.
PERMISSIVE_RANK = 0
UNKNOWN_RANK = 1
COPYLEFT_RANK = 2


def rank_of_identifier(identifier):
    """The rank of one SPDX licence identifier."""
    word = identifier.upper().rstrip("+")
    if word in PERMISSIVE:
        return PERMISSIVE_RANK
    for prefix in COPYLEFT_PREFIXES:
        if word.startswith(prefix):
            return COPYLEFT_RANK
    return UNKNOWN_RANK


def parse_expression(expression):
    """An SPDX licence expression as a tree of tuples, or None when it cannot be read.

    The tree is `("id", "MIT", None)`, `("id", "Apache-2.0", "LLVM-exception")`
    for an identifier and its `WITH` exception, `("or", [parts])` or
    `("and", [parts])`. `AND` binds tighter than `OR`, as in arithmetic. The
    old `MIT/Apache-2.0` spelling, from before cargo asked for SPDX, means
    "either", so a `/` is read as `OR`.

    Read by recursive descent: each inner function reads one level of the
    grammar from `position` and returns (tree, position after it).
    """
    spaced = expression.replace("(", " ( ").replace(")", " ) ").replace("/", " OR ")
    tokens = spaced.split()

    def read_or(position):
        parts = []
        part, position = read_and(position)
        parts.append(part)
        while position < len(tokens) and tokens[position].upper() == "OR":
            part, position = read_and(position + 1)
            parts.append(part)
        if len(parts) == 1:
            return parts[0], position
        return ("or", parts), position

    def read_and(position):
        parts = []
        part, position = read_one(position)
        parts.append(part)
        while position < len(tokens) and tokens[position].upper() == "AND":
            part, position = read_one(position + 1)
            parts.append(part)
        if len(parts) == 1:
            return parts[0], position
        return ("and", parts), position

    def read_one(position):
        if position >= len(tokens):
            raise ValueError("expression ends early")
        token = tokens[position]
        if token == "(":
            tree, position = read_or(position + 1)
            if position >= len(tokens) or tokens[position] != ")":
                raise ValueError("unclosed parenthesis")
            return tree, position + 1
        if token == ")" or token.upper() in ("AND", "OR", "WITH"):
            raise ValueError(f"unexpected {token}")
        exception = None
        position += 1
        if position < len(tokens) and tokens[position].upper() == "WITH":
            if position + 1 >= len(tokens):
                raise ValueError("WITH names no exception")
            exception = tokens[position + 1]
            position += 2
        return ("id", token, exception), position

    try:
        tree, position = read_or(0)
    except ValueError:
        return None
    if position != len(tokens):
        return None
    return tree


def rank_of_tree(tree):
    """The rank of a whole expression: `A OR B` is as good as its better part, `A AND B` as bad as its worse."""
    if tree[0] == "id":
        return rank_of_identifier(tree[1])
    ranks = []
    for part in tree[1]:
        ranks.append(rank_of_tree(part))
    if tree[0] == "or":
        return min(ranks)
    return max(ranks)


def met_by(tree, texts):
    """Whether the licence texts in `texts` (upper-case identifiers) satisfy the expression.

    `MIT OR Apache-2.0` is met by the Apache text alone; `MIT AND Apache-2.0`
    is not. An identifier with a `WITH` exception is met by its licence's text.
    """
    if tree[0] == "id":
        return tree[1].upper().rstrip("+") in texts
    answers = []
    for part in tree[1]:
        answers.append(met_by(part, texts))
    if tree[0] == "or":
        return any(answers)
    return all(answers)


def normal_form(expression):
    """The expression as a heading for its group: alternatives sorted, `/` spelt `OR`.

    `Apache-2.0 OR MIT` and `MIT/Apache-2.0` mean the same, and land in one
    group. Anything with an `AND` or an exception is left as it was written.
    """
    tree = parse_expression(expression)
    if tree is None:
        return " ".join(expression.split())
    if tree[0] == "id" and tree[2] is None:
        return tree[1]
    if tree[0] == "or":
        names = []
        for part in tree[1]:
            if part[0] != "id" or part[2] is not None:
                return " ".join(expression.replace("/", " OR ").split())
            names.append(part[1])
        return " OR ".join(sorted(names, key=str.upper))
    return " ".join(expression.replace("/", " OR ").split())


def flag_of(licence, licence_file=None):
    """What is wrong with a declared licence, for the notice and the summary, or ""."""
    if not licence:
        if licence_file:
            return "check by hand: the licence is only a file"
        return "no licence"
    tree = parse_expression(licence)
    if tree is None:
        return "check by hand: not an expression this can read"
    rank = rank_of_tree(tree)
    if rank == COPYLEFT_RANK:
        return "copyleft"
    if rank == UNKNOWN_RANK:
        return "check by hand: not a licence this knows"
    return ""


def apache_suffices(licence):
    """Whether the Apache-2.0 text alone meets the licence -- it travels with every image, so then nothing more is owed."""
    tree = parse_expression(licence or "")
    if tree is None:
        return False
    return met_by(tree, {"APACHE-2.0"})


# --- running things -----------------------------------------------------------


def toolchain_environment():
    """The caller's environment without `RUSTUP_TOOLCHAIN`, so the crate's own `rust-toolchain.toml` picks the toolchain.

    rustup takes `RUSTUP_TOOLCHAIN` over the toolchain file, so a value left
    exported in a shell -- a nightly tried for something else -- would have
    `rustc --print sysroot` and cargo answer for that toolchain, and the
    standard library would be described from the wrong `rust-src` with nothing
    to show for it but a toolchain name in the prose. Dropped from every
    command this runs: the image was built with the crate's toolchain, so that
    is the one to ask.
    """
    environment = dict(os.environ)
    environment.pop("RUSTUP_TOOLCHAIN", None)
    return environment


def run(command, directory, environment=None):
    """Run a command in `directory`: (status, stdout, stderr). One that cannot start is status 127.

    With no environment given, the caller's without `RUSTUP_TOOLCHAIN` (see
    `toolchain_environment`).
    """
    if environment is None:
        environment = toolchain_environment()
    try:
        result = subprocess.run(command, cwd=directory, capture_output=True, text=True, env=environment)
    except OSError as error:
        return 127, "", str(error)
    return result.returncode, result.stdout, result.stderr


def cannot(message):
    """Stop with exit status 2 and say why: the notice could not be made."""
    print(f"licences: {message}", file=sys.stderr)
    raise SystemExit(2)


def git_answer(directory, *arguments):
    """What a read-only git command prints, stripped, or None when it fails.

    `--no-optional-locks` keeps `git status` from refreshing and rewriting the
    index of the checkout it reads, which it otherwise does as a side effect.
    """
    status, out, _error = run(["git", "--no-optional-locks", *arguments], directory)
    if status != 0:
        return None
    return out.strip()


def cell(text):
    """Text safe inside a Markdown table cell: a `|` would end the cell, a newline the row."""
    return str(text).replace("|", "\\|").replace("\n", " ")


# --- licence files ------------------------------------------------------------

# What a licence file is called, by the start of its name, in any case.
LICENCE_FILE_PREFIXES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE")


def licence_files(directory, declared=None):
    """The licence files at the top of a crate's directory, by name, sorted; with its `license-file` if it has one."""
    found = []
    if not os.path.isdir(directory):
        return found
    for entry in sorted(os.listdir(directory)):
        if os.path.isfile(os.path.join(directory, entry)) and entry.upper().startswith(LICENCE_FILE_PREFIXES):
            found.append(entry)
    if declared:
        if os.path.isfile(os.path.join(directory, declared)) and declared not in found:
            found.append(declared)
    return found


def copy_texts(directory, names, destination):
    """Copy `names`, relative to `directory`, into `destination`; the names as copied."""
    os.makedirs(destination, exist_ok=True)
    copied = []
    for name in names:
        target = os.path.basename(name)
        shutil.copyfile(os.path.join(directory, name), os.path.join(destination, target))
        copied.append(target)
    return copied


def leading_comment(path):
    """The comment a C source file opens with -- where a licence header lives -- or None."""
    try:
        with open(path, encoding="utf-8", errors="replace") as file:
            lines = file.read().splitlines()
    except OSError:
        return None
    start = 0
    while start < len(lines) and not lines[start].strip():
        start += 1
    if start >= len(lines):
        return None
    taken = []
    if lines[start].lstrip().startswith("/*"):
        for line in lines[start:]:
            taken.append(line)
            if "*/" in line:
                return "\n".join(taken) + "\n"
        return None
    for line in lines[start:]:
        if not line.lstrip().startswith("//"):
            break
        taken.append(line)
    if taken:
        return "\n".join(taken) + "\n"
    return None


def newer_main_line(top):
    """A ref of the checkout's main line that is ahead of HEAD -- `origin/main`, `main` -- or None when HEAD is the newest there is.

    The remote's idea of its default branch (`origin/HEAD`) is asked first,
    then a local `main` or `master`. A ref counts only when HEAD is behind it
    -- an ancestor of it, and not it: a submodule's `origin/main` is often
    older than the commit checked out, which is then the newest text.
    """
    candidates = []
    remote = git_answer(top, "symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD")
    if remote:
        candidates.append(remote)
    candidates.extend(["main", "master"])
    head = git_answer(top, "rev-parse", "HEAD")
    for name in candidates:
        tip = git_answer(top, "rev-parse", "--verify", "--quiet", name)
        if tip is None or tip == head:
            continue
        status, _out, _error = run(["git", "--no-optional-locks", "merge-base", "--is-ancestor", "HEAD", name], top)
        if status == 0:
            return name
    return None


def current_licence_text(top, name):
    """(the text of the repository's licence file `name` as it is now, where it was read) -- or (None, None) without one.

    **As it is now, not as an older checked-out commit had it.** A released
    image is often rebuilt in a clone checked out at the image's commit, and
    an older commit's licence file can name the holder in an older form -- by
    initials, say -- which the project has since replaced. The holder is the
    same person, and the notice should name them as the project does today.
    So when the main line is ahead of HEAD, the file is read from its tip;
    otherwise from the working tree, which is the same file or newer.
    """
    path = os.path.join(top, name)
    branch = newer_main_line(top)
    if branch is None:
        if not os.path.isfile(path):
            return None, None
        with open(path, encoding="utf-8", errors="replace") as file:
            return file.read(), "the working tree"
    status, out, _error = run(["git", "--no-optional-locks", "show", f"{branch}:{name}"], top)
    if status != 0:
        return None, None
    return out, branch


def repository_licence(directory):
    """(repository name, licence file name, its first line, its first copyright line, where it was read) for the checkout holding `directory`."""
    top = git_answer(directory, "rev-parse", "--show-toplevel")
    if top is None:
        return None
    for name in ("LICENSE", "license", "LICENSE.md", "license.md", "LICENSE.txt", "licence", "COPYING"):
        text, where = current_licence_text(top, name)
        if text is None:
            continue
        lines = [line.strip() for line in text.splitlines() if line.strip()]
        first = lines[0] if lines else ""
        holder = ""
        for line in lines:
            if line.lower().startswith("copyright"):
                holder = line
                break
        return os.path.basename(top), name, first, holder, where
    return os.path.basename(top), None, "", "", None


# --- the crate and cargo --------------------------------------------------------


def cargo_config(crate):
    """The crate's `.cargo/config.toml`, parsed, or {} when it has none."""
    path = os.path.join(crate, ".cargo", "config.toml")
    if not os.path.isfile(path):
        return {}
    try:
        with open(path, "rb") as file:
            return tomllib.load(file)
    except (OSError, tomllib.TOMLDecodeError) as error:
        cannot(f"the crate's .cargo/config.toml cannot be read: {error}")


def target_of(config):
    """The target `[build] target` names, or None. A list of several cannot be guessed between."""
    target = config.get("build", {}).get("target")
    if isinstance(target, str):
        return target
    if isinstance(target, list) and len(target) == 1:
        return target[0]
    if isinstance(target, list) and len(target) > 1:
        cannot("the crate's config names several targets; give the image's with --target")
    return None


def feature_arguments(options):
    """Cargo's feature options, as the release passes them."""
    arguments = []
    if options.all_features:
        arguments.append("--all-features")
    if options.no_default_features:
        arguments.append("--no-default-features")
    if options.features:
        arguments.extend(["--features", ",".join(options.features)])
    return arguments


def host_of(crate):
    """The build machine's target triple, as the crate's toolchain names it."""
    status, out, error = run(["rustc", "-vV"], crate)
    if status != 0:
        cannot(f"rustc -vV failed: {error.strip()}")
    for line in out.splitlines():
        if line.startswith("host: "):
            return line[len("host: "):].strip()
    cannot("rustc -vV names no host")


def metadata(crate, target, features):
    """`cargo metadata` for the crate, parsed: where each package's files are, and what it declares.

    Filtered to the image's target and the build machine's: build scripts and
    procedural macros run on the build machine, and their dependencies are
    resolved for it. Unfiltered, cargo would want every platform's crates
    downloaded, windows-sys and its kind included.
    """
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--offline", *features]
    if target:
        command.extend(["--filter-platform", target, "--filter-platform", host_of(crate)])
    status, out, error = run(command, crate)
    if status != 0:
        cannot(f"cargo metadata failed:\n{error.strip()}")
    return json.loads(out)


# One line of `cargo tree --prefix none --format {p}`: a name, `v` and a
# version, and for anything not from crates.io its source in brackets -- a
# path, a git address, another registry.
TREE_LINE = re.compile(r"^(?P<name>\S+) v(?P<version>\S+)(?: \((?P<source>.*)\))?$")


def tree_lines(command, directory, environment=None):
    """Each package `cargo tree` printed, once: (name, version, source text or "")."""
    status, out, error = run(command, directory, environment)
    if status != 0:
        cannot(f"cargo tree failed:\n{error.strip()}")
    found = set()
    for line in out.splitlines():
        line = line.rstrip()
        if not line:
            continue
        # A repeat is marked ` (*)`, a procedural macro ` (proc-macro)`.
        if line.endswith(" (*)"):
            line = line[: -len(" (*)")]
        if line.endswith(" (proc-macro)"):
            line = line[: -len(" (proc-macro)")]
        match = TREE_LINE.match(line)
        if match is None:
            cannot(f"cargo tree printed a line this cannot read: {line}")
        found.add((match["name"], match["version"], match["source"] or ""))
    return found


def crate_tree(crate, edges, target, features):
    """The packages `cargo tree` reaches from the crate through the given kinds of edge."""
    command = ["cargo", "tree", "--locked", "--offline", "--prefix", "none", "--format", "{p}", "--edges", edges, *features]
    if target:
        command.extend(["--target", target])
    return tree_lines(command, crate)


def package_of(by_name_and_version, name, version, source):
    """The metadata package `cargo tree` meant by (name, version, source)."""
    candidates = by_name_and_version.get((name, version), [])
    if len(candidates) == 1:
        return candidates[0]
    for package in candidates:
        directory = os.path.dirname(package["manifest_path"])
        if source.startswith("/") and package["source"] is None and os.path.samefile(directory, source):
            return package
        if source and package["source"] and source.split("#")[0] in package["source"]:
            return package
        if not source and package["source"] and package["source"].startswith("registry+"):
            return package
    cannot(f"cargo tree names {name} {version} ({source or 'crates.io'}), which cargo metadata does not have")


# --- the image ------------------------------------------------------------------


def built_features(image, profile, package_name, binary):
    """The features cargo recorded building this image with, as a set, or None when its record is not found.

    The image in the profile directory is a hard link to the file the build
    wrote under a hashed name, and cargo's fingerprint for that hash records
    the package's features. Two layouts: `deps/<name>-<hash>` with
    `.fingerprint/<package>-<hash>/`, and the newer
    `build/<package>/<hash>/out/<name>` with `fingerprint/` beside `out/`.
    """
    record = None
    for name in {binary, binary.replace("-", "_")}:
        for candidate in glob.glob(os.path.join(glob.escape(profile), "deps", glob.escape(name) + "-*")):
            if os.path.samefile(candidate, image):
                digest = candidate.rsplit("-", 1)[1]
                record = os.path.join(profile, ".fingerprint", f"{package_name}-{digest}", f"bin-{binary}.json")
    for directory in glob.glob(os.path.join(glob.escape(profile), "build", glob.escape(package_name), "*")):
        candidate = os.path.join(directory, "out", binary)
        if os.path.isfile(candidate) and os.path.samefile(candidate, image):
            record = os.path.join(directory, "fingerprint", f"bin-{binary}.json")
    if record is None or not os.path.isfile(record):
        return None
    with open(record) as file:
        features = json.load(file).get("features")
    # Older cargo wrote the list as a string of JSON; newer, as a list.
    if isinstance(features, str):
        features = json.loads(features)
    return set(features or [])


# ELF: only what is needed to read a symbol table. Section type 2 is the
# symbol table; a symbol's section index 0 is "undefined here", and indexes
# from 0xff00 up are special (0xfff1 is an absolute value -- how the chip's ROM
# functions are named to the linker), so neither is code the image carries.
SECTION_SYMBOL_TABLE = 2
SECTION_UNDEFINED = 0
SECTION_RESERVED_FROM = 0xFF00
BINDING_GLOBAL = 1
BINDING_WEAK = 2


def elf_sections(data):
    """The section headers of an ELF held in `data`: [(name, type, file offset, size, linked section, entry size)], or None when it is not an ELF.

    `struct.unpack_from` reads fixed-size fields at an offset: `<` or `>` for
    the byte order, `I` a 32-bit and `Q` a 64-bit number, `H` 16 bits, `B` 8.
    A section's name is an offset into the section the header's last field
    names (`.shstrtab`).
    """
    if data[:4] != b"\x7fELF":
        return None
    is_64_bit = data[4] == 2
    order = "<" if data[5] == 1 else ">"
    if is_64_bit:
        (section_table,) = struct.unpack_from(order + "Q", data, 0x28)
        entry_size, entry_count, names_index = struct.unpack_from(order + "HHH", data, 0x3A)
    else:
        (section_table,) = struct.unpack_from(order + "I", data, 0x20)
        entry_size, entry_count, names_index = struct.unpack_from(order + "HHH", data, 0x2E)
    raw = []
    for index in range(entry_count):
        offset = section_table + index * entry_size
        if is_64_bit:
            fields = struct.unpack_from(order + "IIQQQQIIQQ", data, offset)
        else:
            fields = struct.unpack_from(order + "IIIIIIIIII", data, offset)
        # name offset, type, file offset, size, linked section, entry size
        raw.append((fields[0], fields[1], fields[4], fields[5], fields[6], fields[9]))
    names_offset = raw[names_index][2] if names_index < len(raw) else None
    sections = []
    for name_offset, kind, offset, size, linked, symbol_size in raw:
        name = ""
        if names_offset is not None:
            end = data.find(b"\0", names_offset + name_offset)
            if end >= 0:
                name = data[names_offset + name_offset : end].decode("utf-8", "replace")
        sections.append((name, kind, offset, size, linked, symbol_size))
    return sections


def read_file(path):
    """A file's bytes, or None when it cannot be read."""
    try:
        with open(path, "rb") as file:
            return file.read()
    except OSError:
        return None


def elf_section(path, wanted):
    """The bytes of the ELF section named `wanted`, or None."""
    data = read_file(path)
    if data is None:
        return None
    sections = elf_sections(data)
    if sections is None:
        return None
    for name, _kind, offset, size, _linked, _entry in sections:
        if name == wanted:
            return data[offset : offset + size]
    return None


def image_rustc(path):
    """The rustc versions an image's `.comment` names -- `1.95.0-nightly (95e5bda86 2026-04-15) (1.95.0.0)` -- as a set; empty when it names none.

    rustc writes `rustc version <version>` into `.comment` of every object it
    makes, and the linker keeps one copy of each distinct line, so an image
    built by one toolchain names one.
    """
    found = set()
    comment = elf_section(path, ".comment")
    if comment is None:
        return found
    for text in comment.split(b"\0"):
        line = text.decode("utf-8", "replace").strip()
        if line.startswith("rustc version "):
            found.add(line[len("rustc version "):].strip())
    return found


def rustc_version_of(crate):
    """The version the crate's own toolchain's rustc reports, spelt as `.comment` spells it, or None."""
    status, out, _error = run(["rustc", "--version"], crate)
    if status != 0:
        return None
    line = out.strip()
    if line.startswith("rustc "):
        return line[len("rustc "):].strip()
    return line or None


# ESP-IDF's application description, `esp_app_desc_t`, at the start of the
# `.flash.appdesc` section: a magic word, then the ESP-IDF version the image
# was built with, 32 bytes ended by a zero, at offset 112 -- after the magic
# (4), secure_version (4), two reserved words (8), the app's version (32), its
# project name (32), and the build's time (16) and date (16).
APP_DESCRIPTION_MAGIC = 0xABCD5432
APP_DESCRIPTION_IDF_VERSION = 112


def image_idf_version(path):
    """The ESP-IDF version an image's application description names -- `v5.5`, `v5.3.4` -- or None."""
    description = elf_section(path, ".flash.appdesc")
    if description is None or len(description) < APP_DESCRIPTION_IDF_VERSION + 32:
        return None
    data = read_file(path)
    order = "<" if data is not None and data[5] == 1 else ">"
    (magic,) = struct.unpack_from(order + "I", description, 0)
    if magic != APP_DESCRIPTION_MAGIC:
        return None
    field = description[APP_DESCRIPTION_IDF_VERSION : APP_DESCRIPTION_IDF_VERSION + 32]
    return field.split(b"\0")[0].decode("utf-8", "replace") or None


def idf_tree_versions(idf):
    """Every spelling of the IDF tree's version an image built from it may carry.

    ESP-IDF stamps `IDF_VER`, which is `git describe --always --tags --dirty`
    of the tree, or the tree's `version.txt` when it is not a git checkout.
    With and without `-dirty`: a tree touched since the build -- an editor's
    backup file -- is still the same version.
    """
    found = set()
    for arguments in (("describe", "--always", "--tags", "--dirty"), ("describe", "--always", "--tags")):
        answer = git_answer(idf, *arguments)
        if answer:
            found.add(answer)
    version_file = os.path.join(idf, "version.txt")
    if os.path.isfile(version_file):
        with open(version_file, encoding="utf-8", errors="replace") as file:
            text = file.read().strip()
        if text:
            found.add(text)
    return found


def elf_symbols(path):
    """(names defined globally in the image's own sections, every symbol name) -- or None without a symbol table."""
    data = read_file(path)
    if data is None:
        return None
    sections = elf_sections(data)
    if sections is None:
        return None
    is_64_bit = data[4] == 2
    order = "<" if data[5] == 1 else ">"
    defined = set()
    every = set()
    found_table = False
    for _name, kind, offset, size, linked, symbol_size in sections:
        if kind != SECTION_SYMBOL_TABLE or symbol_size == 0:
            continue
        found_table = True
        # The linked section is the symbol names' string table; [2] is its offset.
        strings = sections[linked][2]
        for index in range(size // symbol_size):
            position = offset + index * symbol_size
            if is_64_bit:
                name_offset, information, _other, section = struct.unpack_from(order + "IBBH", data, position)
            else:
                name_offset, _value, _size, information, _other, section = struct.unpack_from(order + "IIIBBH", data, position)
            end = data.index(b"\0", strings + name_offset)
            name = data[strings + name_offset : end].decode("utf-8", "replace")
            if not name:
                continue
            every.add(name)
            binding = information >> 4
            if binding in (BINDING_GLOBAL, BINDING_WEAK) and SECTION_UNDEFINED < section < SECTION_RESERVED_FROM:
                defined.add(name)
    if not found_table:
        return None
    return defined, every


# Archives already read, by path: an ESP-IDF build has a hundred, and several
# rules ask about the same one.
_archives = {}


def archive_members(path):
    """{member name: the global symbols it defines}, from a GNU `ar` archive's symbol index; None when it has none.

    The layout: `!<arch>\\n`, then members, each a 60-byte header -- name (16
    bytes), dates and owners, size in decimal at 48..58 -- and its contents,
    padded to an even length. The member named `/` is the index: a count, that
    many offsets of member headers, then that many symbol names, each ended by
    a zero byte; big-endian, 32 bits (`/SYM64/` uses 64). A name longer than
    15 characters is kept in the member `//` and given as `/<offset>`.
    """
    if path in _archives:
        return _archives[path]
    try:
        with open(path, "rb") as file:
            data = file.read()
    except OSError:
        _archives[path] = None
        return None
    if not data.startswith(b"!<arch>\n"):
        _archives[path] = None
        return None
    position = 8
    index = None
    width = 4
    long_names = b""
    names_at = {}
    while position + 60 <= len(data):
        header = data[position : position + 60]
        raw = header[0:16].decode("latin-1").rstrip()
        size = int(header[48:58].decode("latin-1").strip() or 0)
        body = data[position + 60 : position + 60 + size]
        if raw == "/":
            index = body
        elif raw == "/SYM64/":
            index = body
            width = 8
        elif raw == "//":
            long_names = body
        else:
            names_at[position] = raw
        position += 60 + size + (size % 2)
    if index is None:
        _archives[path] = None
        return None

    def member_name(raw):
        if raw.startswith("/") and raw[1:].isdigit():
            start = int(raw[1:])
            end = long_names.index(b"/\n", start)
            return long_names[start:end].decode("latin-1")
        if raw.endswith("/"):
            return raw[:-1]
        return raw

    number = "Q" if width == 8 else "I"
    (count,) = struct.unpack_from(">" + number, index, 0)
    offsets = struct.unpack_from(f">{count}{number}", index, width)
    symbol_names = index[width + width * count :].split(b"\0")
    members = {}
    for offset, symbol in zip(offsets, symbol_names):
        if offset not in names_at:
            continue
        name = member_name(names_at[offset])
        members.setdefault(name, set()).add(symbol.decode("latin-1"))
    _archives[path] = members
    return members


def archive_linked(path, defined, wanted_members=None):
    """True when a global symbol defined by the archive (by `wanted_members` only, when given) is defined in the image; None when it cannot be told."""
    members = archive_members(path)
    if members is None:
        return None
    for member, symbols in members.items():
        if wanted_members is not None and member not in wanted_members:
            continue
        if symbols & defined:
            return True
    return False


# --- the Rust standard library ----------------------------------------------------

# What cargo adds to `build-std`, as cargo's own standard_lib.rs does: asking
# for `std` brings core, alloc, panic_unwind, compiler_builtins and proc_macro;
# asking for `core` brings compiler_builtins. proc_macro and test are never
# linked into a firmware -- only a procedural macro uses proc_macro -- so they
# are not listed.
STD_BRINGS = ("core", "alloc", "panic_unwind", "compiler_builtins")
NEVER_LINKED = ("proc_macro", "test")
# The features cargo builds std with when the config names none.
DEFAULT_STD_FEATURES = ("panic-unwind", "backtrace")


def registry_directory(name, version, library):
    """Where a crate of the standard library's lock file is unpacked: the toolchain's vendor copy, or cargo's registry."""
    vendored = os.path.join(library, "vendor", f"{name}-{version}")
    if os.path.isdir(vendored):
        return vendored
    home = os.environ.get("CARGO_HOME") or os.path.join(os.path.expanduser("~"), ".cargo")
    for directory in sorted(glob.glob(os.path.join(glob.escape(home), "registry", "src", "*", f"{glob.escape(name)}-{glob.escape(version)}"))):
        return directory
    return None


def in_tree_licence_directory(directory, library):
    """The nearest directory from a library crate's own up to (not including) `library/` that holds licence files, or None."""
    current = directory
    while os.path.commonpath([current, library]) == library and current != library:
        if licence_files(current):
            return current
        current = os.path.dirname(current)
    return None


class _ExceptionReader(html.parser.HTMLParser):
    """Reads COPYRIGHT-library.html's in-tree section: each `<div>` an entry, an exception nested inside the entry it is an exception to.

    An entry's paragraphs say "File/Directory:", "License:" and
    "Copyright:"; an exception's path is relative to its parent's, so
    `mod.rs` inside `library/core/src/unicode` is that directory's `mod.rs`.
    `HTMLParser` calls `handle_starttag`, `handle_endtag` and `handle_data` as
    it meets each piece of the page.
    """

    def __init__(self):
        super().__init__()
        self.root = {"path": None, "licence": "", "holders": [], "children": []}
        self.stack = [self.root]
        self.paragraph = None

    def handle_starttag(self, tag, attributes):
        if tag == "div":
            entry = {"path": None, "licence": "", "holders": [], "children": []}
            self.stack[-1]["children"].append(entry)
            self.stack.append(entry)
        elif tag == "p":
            self.paragraph = ""

    def handle_endtag(self, tag):
        if tag == "div" and len(self.stack) > 1:
            self.stack.pop()
        elif tag == "p" and self.paragraph is not None:
            text = " ".join(self.paragraph.split())
            entry = self.stack[-1]
            if text.startswith("File/Directory:"):
                entry["path"] = text[len("File/Directory:"):].strip()
            elif text.startswith("License:"):
                entry["licence"] = text[len("License:"):].strip()
            elif text.startswith("Copyright:"):
                entry["holders"].append(text[len("Copyright:"):].strip())
            self.paragraph = None

    def handle_data(self, data):
        if self.paragraph is not None:
            self.paragraph += data


def copyright_exceptions(document):
    """The in-tree exceptions COPYRIGHT-library.html lists: [(path, licence, [copyright lines])], the root `.` left out; None when unreadable.

    A path the document leaves empty is given as "".
    """
    try:
        with open(document, encoding="utf-8") as file:
            text = file.read()
    except OSError:
        return None
    start = text.find('id="in-tree-files"')
    end = text.find('id="out-of-tree-dependencies"', start)
    if start < 0 or end < 0:
        return None
    reader = _ExceptionReader()
    reader.feed(text[start:end])
    found = []

    def walk(entry, parent):
        path = entry["path"]
        if path is None:
            path = ""
        if parent and parent != "." and path:
            path = parent + "/" + path
        if path != "." and (entry["licence"] or entry["holders"]):
            found.append((path, entry["licence"], entry["holders"]))
        for child in entry["children"]:
            walk(child, path)

    for entry in reader.root["children"]:
        walk(entry, "")
    return found


def mangled_needle(path):
    """The last two module names of a library source path, spelt as a mangled Rust symbol spells them, or None.

    `library/core/src/unicode/unicode_data.rs` is module
    `core::unicode::unicode_data`; both of rustc's manglings write each name
    as its length and the name, so `7unicode12unicode_data` is in the name of
    every symbol from that module. A path outside a crate's `src/` has no
    module path to read, and `mod.rs` names its directory's module.
    """
    parts = path.split("/")
    if len(parts) < 4 or parts[0] != "library" or parts[2] != "src":
        return None
    modules = [parts[1]]
    for part in parts[3:]:
        if part.endswith(".rs"):
            part = part[: -len(".rs")]
        if part != "mod":
            modules.append(part)
    if len(modules) < 2:
        return None
    needle = ""
    for name in modules[-2:]:
        needle += f"{len(name)}{name}"
    return needle


def standard_library(crate, config, target):
    """The standard library's crates for the target, from the toolchain's `rust-src`, or a reason it cannot be listed.

    Returns (packages, sysroot, library) where packages is a list of dicts --
    name, version, licence, directory or None, in_tree -- or (None, reason).
    """
    requested = config.get("unstable", {}).get("build-std")
    if not isinstance(requested, list) or not requested:
        return None, "the crate does not build the standard library from source (`[unstable] build-std`), so which of its crates the image holds is not read here"
    if not target:
        return None, "no target is named, so the standard library's crates for it cannot be read"
    status, out, error = run(["rustc", "--print", "sysroot"], crate)
    if status != 0:
        return None, f"rustc --print sysroot failed: {error.strip()}"
    sysroot = out.strip()
    library = os.path.join(sysroot, "lib", "rustlib", "src", "rust", "library")
    if not os.path.isfile(os.path.join(library, "Cargo.toml")):
        return None, "the toolchain has no rust-src component, so the standard library's sources and licences cannot be read (rustup component add rust-src)"

    roots = set(requested)
    if "std" in roots:
        roots.update(STD_BRINGS)
    if "core" in roots:
        roots.add("compiler_builtins")
    for name in NEVER_LINKED:
        roots.discard(name)
    features = []
    if "std" in roots:
        wanted = config.get("unstable", {}).get("build-std-features")
        if not isinstance(wanted, list):
            wanted = list(DEFAULT_STD_FEATURES)
        for feature in wanted:
            features.append(f"std/{feature}")

    command = ["cargo", "tree", "--manifest-path", os.path.join(library, "Cargo.toml"), "--locked", "--offline",
               "--prefix", "none", "--format", "{p}", "--edges", "normal", "--target", target]
    for root in sorted(roots):
        command.extend(["--package", root])
    if features:
        command.extend(["--features", ",".join(features)])
    # The toolchain's own cargo, whose library this is: rustup takes the
    # toolchain from `RUSTUP_TOOLCHAIN`, and a toolchain's directory is named
    # after it.
    environment = dict(os.environ, RUSTUP_TOOLCHAIN=os.path.basename(sysroot))
    found = tree_lines(command, library, environment)

    packages = []
    for name, version, source in sorted(found):
        if name in NEVER_LINKED:
            continue
        if source.startswith("/"):
            directory = source
            in_tree = True
            manifest = os.path.join(directory, "Cargo.toml")
        else:
            directory = registry_directory(name, version, library)
            in_tree = False
            manifest = os.path.join(directory, "Cargo.toml") if directory else None
        licence = ""
        if manifest and os.path.isfile(manifest):
            with open(manifest, "rb") as file:
                package_table = tomllib.load(file).get("package", {})
            declared = package_table.get("license", "")
            if isinstance(declared, str):
                licence = declared
            elif isinstance(declared, dict) and declared.get("workspace"):
                # `license.workspace = true`: the library workspace's own.
                with open(os.path.join(library, "Cargo.toml"), "rb") as file:
                    licence = tomllib.load(file).get("workspace", {}).get("package", {}).get("license", "")
        packages.append({"name": name, "version": version, "licence": licence, "directory": directory, "in_tree": in_tree})
    return packages, sysroot, library


# --- ESP-IDF ----------------------------------------------------------------------

# The upstream text ESP-IDF does not ship for its net80211 code. COPYRIGHT.rst
# names "FreeBSD net80211, Copyright (c) 2004-2008 Sam Leffler, Errno
# Consulting ... BSD license", with no licence file anywhere in the tree. This
# is the licence header of FreeBSD's sys/net80211/ieee80211.c, copied byte for
# byte; which FreeBSD files and which version Espressif's libnet80211.a derives
# from is not recorded, so the notice says so beside it.
NET80211_SOURCE = (
    "https://github.com/freebsd/freebsd-src/blob/1f76551e1a5e98673f31043d11366ca41d4f56fe/sys/net80211/ieee80211.c"
)
NET80211_HEADER = """\
/*-
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * Copyright (c) 2001 Atsushi Onoe
 * Copyright (c) 2002-2009 Sam Leffler, Errno Consulting
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions
 * are met:
 * 1. Redistributions of source code must retain the above copyright
 *    notice, this list of conditions and the following disclaimer.
 * 2. Redistributions in binary form must reproduce the above copyright
 *    notice, this list of conditions and the following disclaimer in the
 *    documentation and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR
 * IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
 * OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
 * IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
 * INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
 * NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
 * DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
 * THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
 * THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */
"""

# SPDX's BSD-2-Clause-Views text (https://spdx.org/licenses/BSD-2-Clause-Views.html),
# for a file that names the FreeBSD License, or SPDX's deprecated identifier
# for it, and ships no text -- newlib's RISC-V string functions in ESP-IDF.
# The copyright line is filled in from the file's own holder lines.
BSD_2_CLAUSE_VIEWS = """\
Copyright (c) {holder} All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

The views and conclusions contained in the software and documentation are those of the authors and should not be interpreted as representing official policies, either expressed or implied, of the copyright holders or contributors.
"""

# SPDX's BSD-3-Clause text (https://spdx.org/licenses/BSD-3-Clause.html), for
# a file that names its licence only by that identifier -- TLSF in ESP-IDF.
# The holder line is filled in from the file's own SPDX-FileCopyrightText.
BSD_3_CLAUSE = """\
Copyright (c) {holder}

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
"""

# One rule per entry of COPYRIGHT.rst's "Firmware Components": how to find
# the entry (`key`, a regular expression on its text), how to tell whether an
# image links it (`find`), and what carries its licence (`texts`).
#
# `find` is a list of places, any of which linked counts:
#   ("component", name, [paths])  the IDF component's archive; with paths
#                                 (relative to the IDF tree), only object
#                                 files compiled from sources under them
#   ("build", pattern)            archives in the build directory
#   ("idf", pattern)              archives in the IDF tree ({target} = the chip)
#   ("toolchain", [names])        the compiler's own archives, named in the map
# `when` is an sdkconfig option that must be `y` for the rule to apply at all.
#
# `texts` is what goes with the image:
#   ("file", path)            the file, from the IDF tree
#   ("header", path)          the licence comment a source file opens with
#   ("net80211",)             the upstream header above
#   ("spdx-bsd-3", path)      SPDX's text, with the holder from the file
#   ("apache",)               covered by ESP-IDF's own Apache-2.0 LICENSE
#   ("sources", [paths])      in the sources' own headers, which the pass
#                             over the linked sources carries; flagged when it
#                             carried none from under these paths
#   ("nothing", why)          a licence that asks nothing of an image
#   ("missing", why)          owed, and not in the tree: flagged
COMPONENT_RULES = [
    {"name": "Newlib", "key": r":component:`Newlib", "when_not": "CONFIG_LIBC_PICOLIBC",
     "find": [("toolchain", ["libc.a", "libc_nano.a", "libm.a", "libg.a", "libg_nano.a"])],
     "texts": [("file", "components/newlib/COPYING.NEWLIB")]},
    {"name": "Picolibc", "key": r":component:`Picolibc", "when": "CONFIG_LIBC_PICOLIBC",
     "find": [("toolchain", ["libc.a", "libm.a"])],
     "texts": [("file", "components/newlib/COPYING.picolibc")]},
    {"name": "Xtensa header files", "key": r"Xtensa header files", "when": "CONFIG_IDF_TARGET_ARCH_XTENSA",
     "find": [("component", "xtensa", None)],
     "texts": [("header", "components/xtensa/include/xtensa/hal.h")]},
    {"name": "FreeRTOS", "key": r"FreeRTOS_",
     "find": [("component", "freertos", ["components/freertos/FreeRTOS-Kernel", "components/freertos/FreeRTOS-Kernel-SMP"])],
     "texts": [("file", "components/freertos/FreeRTOS-Kernel/LICENSE.md")]},
    {"name": "lwIP", "key": r"LWIP_",
     "find": [("component", "lwip", ["components/lwip/lwip"])],
     "texts": [("file", "components/lwip/lwip/COPYING")]},
    {"name": "wpa_supplicant", "key": r"`wpa_supplicant`_",
     "find": [("component", "wpa_supplicant", ["components/wpa_supplicant/src"])],
     "texts": [("file", "components/wpa_supplicant/COPYING"), ("file", "components/wpa_supplicant/README")]},
    {"name": "Fast PBKDF2", "key": r"Fast PBKDF2",
     "find": [("component", "wpa_supplicant", ["components/wpa_supplicant/esp_supplicant/src/crypto/crypto_mbedtls.c"])],
     "texts": [("nothing", "CC0-1.0, which asks nothing of a copy")]},
    {"name": "FreeBSD net80211", "key": r"FreeBSD net80211",
     "find": [("idf", "components/esp_wifi/lib/{target}/libnet80211.a")],
     "texts": [("net80211",)]},
    {"name": "argtable3", "key": r"`argtable3`_",
     "find": [("component", "console", ["components/console/argtable3"])],
     "texts": [("file", "components/console/argtable3/LICENSE")]},
    {"name": "linenoise", "key": r"`linenoise`_",
     "find": [("component", "console", ["components/console/linenoise"])],
     "texts": [("file", "components/console/linenoise/LICENSE")]},
    {"name": "FatFs", "key": r"`FatFS`_",
     "find": [("component", "fatfs", ["components/fatfs/src"])],
     "texts": [("header", "components/fatfs/src/ff.h")]},
    {"name": "cJSON", "key": r"`cJSON`_",
     "find": [("component", "json", ["components/json/cJSON"])],
     "texts": [("file", "components/json/cJSON/LICENSE")]},
    {"name": "micro-ecc", "key": r"`micro-ecc`_",
     "find": [("component", "micro-ecc", None)],
     "texts": [("file", "components/bootloader/subproject/components/micro-ecc/micro-ecc/LICENSE.txt")]},
    {"name": "Mbed TLS", "key": r"`Mbed TLS`_",
     "find": [("build", "esp-idf/mbedtls/mbedtls/library/*.a")],
     "texts": [("file", "components/mbedtls/mbedtls/LICENSE")]},
    {"name": "SPIFFS", "key": r"`SPIFFS`_",
     "find": [("component", "spiffs", ["components/spiffs/spiffs"])],
     "texts": [("file", "components/spiffs/spiffs/LICENSE")]},
    # COPYRIGHT.rst gives no licence file for the SD/MMC driver: its licence is
    # in the sources. Five of them -- sdmmc_common.c, sdmmc_init.c, sdmmc_io.c,
    # sdmmc_mmc.c and sdmmc_sd.c, checked in v5.3.4 and v5.5 -- open with Uwe
    # Stuehler's ISC notice, which the pass over the linked sources carries.
    {"name": "SD/MMC driver", "key": r"SD/MMC driver",
     "find": [("component", "sdmmc", ["components/sdmmc"])],
     "texts": [("sources", ["components/sdmmc"])]},
    {"name": "ESP-MQTT", "key": r"ESP-MQTT",
     "find": [("component", "mqtt", None)],
     "texts": [("file", "components/mqtt/esp-mqtt/LICENSE")]},
    {"name": "BLE Mesh", "key": r"BLE Mesh",
     "find": [("component", "bt", ["components/bt/esp_ble_mesh"])],
     "texts": [("apache",)]},
    {"name": "NimBLE", "key": r"`mynewt-nimble`_",
     "find": [("component", "bt", ["components/bt/host/nimble/nimble"])],
     "texts": [("file", "components/bt/host/nimble/nimble/LICENSE"), ("file", "components/bt/host/nimble/nimble/NOTICE")]},
    {"name": "TLSF", "key": r"TLSF allocator",
     "find": [("component", "heap", ["components/heap/tlsf"])],
     "texts": [("spdx-bsd-3", "components/heap/tlsf/tlsf.c")]},
    {"name": "OpenThread", "key": r":component:`openthread`",
     "find": [("component", "openthread", ["components/openthread/openthread"])],
     "texts": [("file", "components/openthread/openthread/LICENSE")]},
    {"name": "UBSAN runtime", "key": r"UBSAN runtime",
     "find": [("component", "esp_system", ["components/esp_system/ubsan.c"])],
     "texts": [("header", "components/esp_system/ubsan.c")]},
    {"name": "HTTP Parser", "key": r"HTTP Parser",
     "find": [("component", "http_parser", None)],
     "texts": [("file", "components/http_parser/LICENSE.txt")]},
    {"name": "SEGGER SystemView", "key": r"SEGGER SystemView",
     "find": [("component", "app_trace", ["components/app_trace/sys_view"])],
     "texts": [("header", "components/app_trace/sys_view/SEGGER/SEGGER_SYSVIEW.c")]},
    {"name": "protobuf-c", "key": r"`protobuf-c`_",
     "find": [("component", "protobuf-c", ["components/protobuf-c/protobuf-c"])],
     "texts": [("file", "components/protobuf-c/protobuf-c/LICENSE")]},
    {"name": "CMock", "key": r"`CMock`_",
     "find": [("component", "cmock", ["components/cmock/CMock"])],
     "texts": [("file", "components/cmock/CMock/LICENSE.txt")]},
    {"name": "Unity", "key": r"`Unity`_",
     "find": [("component", "unity", ["components/unity/unity"])],
     "texts": [("file", "components/unity/unity/LICENSE.txt")]},
]

# The GCC runtime, which every image built with GCC links some of.
GCC_RUNTIME = ("libgcc.a", "libstdc++.a", "libsupc++.a", "libgcc_eh.a")


def plain_rst(text):
    """A COPYRIGHT.rst entry as plain text: roles and links reduced to the words they show."""
    text = re.sub(r":[a-z_]+:`([^`<]+?)\s*(?:<[^>]*>)?`", r"\1", text)
    text = re.sub(r"`([^`<]+?)\s*(?:<[^>]*>)?`_", r"\1", text)
    text = re.sub(r"\b([A-Za-z][\w-]*)_(?=[\s,.)]|$)", r"\1", text)
    if text.startswith("* "):
        text = text[2:]
    return " ".join(text.split())


def copyright_items(idf):
    """The entries of COPYRIGHT.rst's "Firmware Components", each as its raw text; None without the file."""
    path = os.path.join(idf, "docs", "en", "COPYRIGHT.rst")
    if not os.path.isfile(path):
        return None
    with open(path, encoding="utf-8") as file:
        lines = file.read().splitlines()
    items = []
    inside = False
    for number, line in enumerate(lines):
        underline = lines[number + 1] if number + 1 < len(lines) else ""
        if line.strip() == "Firmware Components" and underline.startswith("---"):
            inside = True
            continue
        if inside and underline.startswith("---") and line.strip():
            break
        if not inside or line.startswith("---") or not line.strip():
            continue
        if line.startswith("* ") or line.startswith(":component"):
            items.append(line.strip())
        elif line.startswith(" ") and items:
            items[-1] += " " + line.strip()
    return items


def build_script_outputs(profile):
    """(build output directory, the IDF tree it names) for each esp-idf-sys build under the profile directory."""
    found = []
    candidates = []
    # cargo's long-standing layout, and its newer one.
    for output in glob.glob(os.path.join(glob.escape(profile), "build", "esp-idf-sys-*", "output")):
        candidates.append((output, os.path.join(os.path.dirname(output), "out")))
    for output in glob.glob(os.path.join(glob.escape(profile), "build", "esp-idf-sys", "*", "run", "stdout")):
        candidates.append((output, os.path.join(os.path.dirname(os.path.dirname(output)), "out")))
    for output, out_directory in candidates:
        with open(output, encoding="utf-8", errors="replace") as file:
            for line in file:
                if line.startswith("cargo:EMBUILD_ESP_IDF_PATH="):
                    idf = line.split("=", 1)[1].strip()
                    if os.path.isfile(os.path.join(out_directory, "build", "project_description.json")):
                        found.append((out_directory, idf))
    return found


def chosen_build(profile, wanted_idf):
    """The esp-idf-sys build to read, and its IDF tree; exits when it cannot be told which."""
    builds = build_script_outputs(profile)
    if wanted_idf:
        if not os.path.isdir(wanted_idf):
            cannot(f"there is no ESP-IDF tree at {wanted_idf}")
        kept = []
        for out_directory, idf in builds:
            if os.path.isdir(idf) and os.path.samefile(idf, wanted_idf):
                kept.append((out_directory, idf))
        builds = kept
    if not builds and wanted_idf:
        cannot("no esp-idf-sys build under the target directory was made with the ESP-IDF tree given (--idf, or $IDF_PATH)")
    if not builds:
        cannot("the image links esp-idf-sys, and no esp-idf-sys build naming an ESP-IDF tree was found under the target directory -- build the image first")
    trees = set()
    for _out_directory, idf in builds:
        trees.add(os.path.realpath(idf))
    if len(trees) > 1:
        cannot("esp-idf-sys builds under the target directory name different ESP-IDF trees; name the image's with --idf")
    # One tree, perhaps several builds of it: the one described last.
    newest = None
    for out_directory, idf in builds:
        description = os.path.join(out_directory, "build", "project_description.json")
        stamp = os.path.getmtime(description)
        if newest is None or stamp > newest[0]:
            newest = (stamp, out_directory, idf)
    return newest[1], newest[2]


def sdkconfig_options(path):
    """{option: value} from an sdkconfig file."""
    options = {}
    if not path or not os.path.isfile(path):
        return options
    with open(path, encoding="utf-8", errors="replace") as file:
        for line in file:
            line = line.strip()
            if line.startswith("CONFIG_") and "=" in line:
                name, value = line.split("=", 1)
                options[name] = value.strip('"')
    return options


def map_archives(build_directory):
    """Every archive the linker loaded by an absolute path, from the LOAD lines of the build's map files."""
    found = set()
    for map_file in glob.glob(os.path.join(glob.escape(build_directory), "*.map")):
        with open(map_file, encoding="utf-8", errors="replace") as file:
            for line in file:
                if not line.startswith("LOAD ") or not line.rstrip().endswith(".a"):
                    continue
                path = os.path.normpath(line[len("LOAD "):].strip())
                if os.path.isabs(path):
                    found.add(path)
    return found


def inside(path, directory):
    """Whether `path` is under `directory`, as spelt or with symbolic links resolved."""
    for root in {os.path.abspath(directory), os.path.realpath(directory)}:
        if path.startswith(root + os.sep):
            return True
    return False


def toolchain_archives(build_directory, idf):
    """The archives the linker loaded from outside the build and the IDF tree -- the compiler's own."""
    found = set()
    for path in map_archives(build_directory):
        if inside(path, idf) or inside(path, build_directory):
            continue
        found.add(path)
    return found


def idf_archives(build_directory, idf):
    """The archives the linker loaded from inside the IDF tree: the libraries ESP-IDF ships prebuilt, with no source to read."""
    found = set()
    for path in map_archives(build_directory):
        if inside(path, idf):
            found.add(path)
    return found


# --- the notices in the linked sources --------------------------------------------
#
# COPYRIGHT.rst lists the third-party components, and it says itself that
# "where source code headers specify Copyright & License information, this
# information takes precedence over the summaries made here". The summaries
# miss notices that matter to a binary: lwIP files whose holders are not the
# one its COPYING names, an ESP-IDF file carrying the MINIX 3 Project's BSD
# notice under Espressif's SPDX header, newlib's RISC-V string functions from
# SiFive. So every source whose object the image links has its header read,
# and every notice in it that is not Espressif's own Apache-2.0 is carried.

# Lines a licence header uses to name a holder.
SPDX_HOLDER = re.compile(r"SPDX-FileCopyrightText:\s*(?P<holder>.+?)\s*$")
SPDX_LICENCE = re.compile(r"SPDX-License-Identifier:\s*(?P<expression>.+?)\s*$")
# "Copyright (c) 2002 ...", "Copyright 2015 ...", "(c) Copyright 2017 ...",
# "uIP version Copyright (c) 2002-2003, ..." -- a year or a (c) after the word,
# so that "the above copyright notice" and "COPYRIGHT HOLDERS" are not taken.
COPYRIGHT_LINE = re.compile(r"(?i)\bcopyright\b\s*(?:\(c\)|©)?\s*\d{4}|\(c\)\s*(?:copyright\s*)?\d{4}|\bcopyright\s*(?:\(c\)|©)")
# "Copyright The Mbed TLS Contributors": the word, capitalised, then a name.
# Case-sensitive, so that "Copyright notice" and "COPYRIGHT HOLDERS" are not.
NAMED_COPYRIGHT = re.compile(r"^Copyright\s+(?:\(c\)\s*)?[A-Z][a-z]")

# Words only a licence's own text uses: a header with them carries its terms.
# Newlib's "This copyrighted material is made available to anyone wishing to
# use, modify, copy, or redistribute it subject to the terms and conditions of
# the FreeBSD License" is not among them: it names a licence and holds none of
# its conditions, so it is matched below as a header that names its licence.
LICENCE_TEXT = re.compile(
    r"(?i)redistribution and use|permission to use, copy|permission is hereby granted|licensed under the apache license"
    r"|public domain|to the extent possible under law"
)
# A header that names the FreeBSD License, by its name only -- SiFive's in
# newlib's RISC-V memcpy.c, strcpy.c and strcmp.S. With no SPDX identifier of
# its own, that is the licence SPDX calls BSD-2-Clause-FreeBSD.
NAMES_FREEBSD_LICENCE = re.compile(r"(?i)\bfreebsd license\b")
# Words that send the reader to a licence file instead.
LICENCE_POINTER = re.compile(
    r"(?i)\bsee\s+(?:the\s+)?(?:file\s+|accompanying\s+)?[`'\"]?(?:README|LICEN[CS]E|COPYING)"
    r"|\b(?:README|LICEN[CS]E|COPYING)(?:\.\w+)?\s+(?:file|for\s+(?:more\s+)?details)"
)
COPYLEFT_TEXT = re.compile(r"(?i)GNU (?:Lesser |Library |Affero )?General Public License")
# A copyleft licence offered beside a permissive one: wpa_supplicant's older
# headers read "GNU General Public License version 2 ... Alternatively, this
# software may be distributed under the terms of BSD license."
PERMISSIVE_CHOICE = re.compile(r"(?i)alternatively[^.]*\b(?:BSD|MIT|Apache)\b")
# The last line of a licence's disclaimer -- BSD's, MIT's, ISC's.
DISCLAIMER_END = re.compile(r"(?i)such damage|dealings in the software|performance of this software|by use of this software")
# A line after the disclaimer that still belongs to the notice: a holder, a
# licence or a permission -- lwIP's igmp.c grants SICS a permission there.
NOTICE_WORDS = re.compile(r"(?i)copyright|licen[cs]e|permission|\(c\)|SPDX-")

# What a header's own text is, for the notice's licence column: the first match.
TERMS_LABELS = (
    (re.compile(r"(?i)freebsd license"), "the FreeBSD License, named in the header without its text"),
    (re.compile(r"(?i)redistribution and use"), "BSD-style terms, in the header"),
    (re.compile(r"(?i)permission to use, copy"), "ISC-style terms, in the header"),
    (re.compile(r"(?i)permission is hereby granted"), "MIT terms, in the header"),
    (re.compile(r"(?i)licensed under the apache license"), "Apache-2.0, by the header"),
    (re.compile(r"(?i)public domain|to the extent possible under law"), "public domain or CC0, by the header"),
)

# Licences that ask nothing of a binary, beside Apache-2.0, whose text travels
# with every ESP-IDF image anyway.
ASKS_NOTHING = {"CC0-1.0", "UNLICENSE", "MIT-0", "0BSD"}

# `#` starts a comment in an assembly source only when it is not a
# preprocessor line -- `.S` files go through the C preprocessor.
PREPROCESSOR_LINE = re.compile(r"#\s*(?:include|define|undef|if|ifdef|ifndef|elif|else|endif|pragma|error|warning|line)\b")


def strip_comment_marker(line, assembly):
    """One line of a comment without its markers -- `/*`, `*/`, a leading `*`, `//`, or an assembly `#` -- keeping the indentation after them."""
    text = line.strip()
    if text.startswith("/*"):
        # `/**`, `/*!` and `/*-` open documentation and licence comments alike.
        text = text[2:].lstrip("*!-")
    if text.endswith("*/"):
        text = text[:-2]
    text = text.rstrip()
    if text.startswith("//"):
        text = text[2:].lstrip("/!")
    elif text.startswith("*"):
        text = text[1:]
    elif assembly and text.startswith("#"):
        text = text[1:]
    elif text.startswith("/"):
        # FatFs frames its header in `/` down both sides.
        text = text[1:]
        if text.endswith("/"):
            text = text[:-1]
    # A line of dashes or stars is a frame, not text.
    if text.strip() and not text.strip(" -=*/~#"):
        return ""
    # One space after the marker is the comment's margin; any more is the text's own.
    if text.startswith(" "):
        text = text[1:]
    return text.rstrip()


def comment_blocks(path):
    """The comments a source file opens with, before its first line of code: a list of blocks, each a list of lines without comment markers.

    A `/* ... */` comment is one block, and so is a run of `//` lines (or `#`
    lines in an assembly file); a blank line ends a run. Reading stops at the
    first line that is neither, so a notice placed after code is not read.
    """
    try:
        with open(path, encoding="utf-8", errors="replace") as file:
            lines = file.read().splitlines()
    except OSError:
        return []
    assembly = path.endswith((".S", ".s"))

    def is_line_comment(stripped):
        if stripped.startswith("//"):
            return True
        return assembly and stripped.startswith("#") and not PREPROCESSOR_LINE.match(stripped)

    blocks = []
    index = 0
    while index < len(lines):
        stripped = lines[index].strip()
        if not stripped:
            index += 1
            continue
        if stripped.startswith("/*"):
            block = []
            while index < len(lines):
                line = lines[index]
                # The block ends at the first `*/` after its opening `/*`,
                # which may be on the opening line itself.
                searched = line[line.find("/*") + 2 :] if not block else line
                block.append(strip_comment_marker(line, assembly))
                index += 1
                if "*/" in searched:
                    break
            blocks.append(block)
            continue
        if is_line_comment(stripped):
            block = []
            while index < len(lines) and is_line_comment(lines[index].strip()):
                block.append(strip_comment_marker(lines[index], assembly))
                index += 1
            blocks.append(block)
            continue
        break
    return blocks


def is_espressif(holder):
    """Whether a holder line names Espressif."""
    return "espressif" in holder.lower()


def asks_nothing_more(expression):
    """Whether an SPDX expression is met by ESP-IDF's Apache-2.0 text, which travels with every image, or by a licence that asks nothing."""
    tree = parse_expression(expression)
    if tree is None:
        return False
    return met_by(tree, {"APACHE-2.0"} | ASKS_NOTHING)


def block_facts(lines):
    """What one comment block says: {holders, identifiers, text, pointer}, where text is whether it holds licence terms and pointer whether it sends the reader to a file."""
    holders = []
    identifiers = []
    for line in lines:
        stripped = line.strip()
        holder = SPDX_HOLDER.search(stripped)
        licence = SPDX_LICENCE.search(stripped)
        if holder:
            holders.append(holder["holder"])
        elif licence:
            identifiers.append(licence["expression"])
        elif "SPDX-FileContributor" in stripped:
            # A contributor is not a holder: Espressif marks the files it changed so.
            continue
        elif COPYRIGHT_LINE.search(stripped) or NAMED_COPYRIGHT.match(stripped):
            holders.append(stripped)
    joined = " ".join(" ".join(lines).split())
    return {
        "holders": holders,
        "identifiers": identifiers,
        "text": bool(LICENCE_TEXT.search(joined)),
        "pointer": bool(LICENCE_POINTER.search(joined)),
        "copyleft": bool(COPYLEFT_TEXT.search(joined)) and not PERMISSIVE_CHOICE.search(joined),
    }


def without_credits(block):
    """A comment block without what surrounds its notice: a line saying what the file is before it, and `Author:` lines, "This file is part of ..." after the licence.

    They differ from file to file under one licence and one holder, and are
    not part of the notice. Lines before the first that names a holder, a
    licence or a permission are dropped; so are the lines after the
    disclaimer's last line, unless one of them still names one of those.
    """
    first = 0
    while first < len(block) and not NOTICE_WORDS.search(block[first]):
        first += 1
    if first < len(block):
        block = block[first:]
    last = None
    for index, line in enumerate(block):
        if DISCLAIMER_END.search(line):
            last = index
    if last is None:
        return block
    for line in block[last + 1 :]:
        if NOTICE_WORDS.search(line):
            return block
    return block[: last + 1]


def notice_key(lines):
    """What two notices must share to be one: the text, without comment markers, spacing, or Espressif's contributor lines."""
    kept = []
    for line in lines:
        if "SPDX-FileContributor" in line:
            continue
        kept.append(line)
    return " ".join(" ".join(kept).split())


def header_notice(path):
    """The notice a source file's header carries that is not Espressif's own Apache-2.0, or None when it has none.

    Returns {lines, holders, identifiers, own_text, copyleft}: the blocks that
    hold the notice, without comment markers; the holder lines; the SPDX
    expressions; whether the terms themselves are in it, or it only names a
    licence or sends the reader to a file; and whether it reads as copyleft.

    A block counts when it names a holder other than Espressif, or a licence
    Apache-2.0 does not meet; a block of licence terms with no holder of its
    own counts when it follows one that does. Espressif's SPDX header, and a
    file's description in a documentation comment, are left out.
    """
    blocks = comment_blocks(path)
    kept = []
    previous_kept = False
    for block in blocks:
        facts = block_facts(block)
        foreign = False
        for holder in facts["holders"]:
            if not is_espressif(holder):
                foreign = True
        for expression in facts["identifiers"]:
            if not asks_nothing_more(expression):
                foreign = True
        if foreign:
            kept.append((block, facts))
            previous_kept = True
        elif previous_kept and facts["text"] and not facts["holders"] and not facts["identifiers"]:
            kept.append((block, facts))
        else:
            previous_kept = False
    if not kept:
        return None
    lines = []
    holders = []
    identifiers = []
    own_text = False
    copyleft = False
    for block, facts in kept:
        block = without_credits(block)
        # Blank lines at either end of a block are its comment markers' lines.
        while block and not block[0].strip():
            block = block[1:]
        while block and not block[-1].strip():
            block = block[:-1]
        if lines:
            lines.append("")
        lines.extend(block)
        for holder in facts["holders"]:
            if holder not in holders:
                holders.append(holder)
        for expression in facts["identifiers"]:
            if expression not in identifiers:
                identifiers.append(expression)
        if facts["text"]:
            own_text = True
        if facts["copyleft"]:
            copyleft = True
    return {"lines": lines, "holders": holders, "identifiers": identifiers, "own_text": own_text, "copyleft": copyleft}


def terms_of(notice_lines, identifiers):
    """The licence column for a carried notice: its SPDX expressions, and what its own text is."""
    parts = []
    if identifiers:
        parts.append("SPDX: " + "; ".join(identifiers))
    joined = " ".join(" ".join(notice_lines).split())
    for pattern, label in TERMS_LABELS:
        if pattern.search(joined):
            parts.append(label)
            break
    if not parts:
        parts.append("as the header states")
    return "; ".join(parts)


# Words each licence's text has, to tell whether a licence file is the one an
# SPDX identifier names. Upper-case identifiers, lower-case words.
LICENCE_SIGNATURES = {
    "BSD-2-CLAUSE": "redistribution and use",
    "BSD-3-CLAUSE": "redistribution and use",
    "MIT": "permission is hereby granted",
    "ISC": "permission to use, copy",
    "APACHE-2.0": "apache license",
    "ZLIB": "altered source versions must be plainly marked",
}


def file_agrees(path, identifiers):
    """Whether a licence file can be the text the header's SPDX expressions name.

    No expressions: the header only points at a file, and the nearest is
    taken. Otherwise every expression must be met, taking AND and OR as they
    are written: an identifier is met when the file holds its licence's words
    -- esp_littlefs's MIT LICENSE is the nearest file to littlefs's
    BSD-3-Clause sources, and is not their licence -- or when it is Apache-2.0
    or a licence that asks nothing, since ESP-IDF's own Apache-2.0 text travels
    with every image. An identifier this does not know the words of is not
    shown to be met, so that `BSD-2-Clause-FreeBSD AND Apache-2.0` is not
    taken as met by a file that only mentions the Apache License. The file
    must also hold the words of at least one identifier, or nothing says it is
    the licence at all.
    """
    if not identifiers:
        return True
    with open(path, encoding="utf-8", errors="replace") as file:
        content = " ".join(file.read().lower().split())
    # The upper-case identifiers whose words the file holds, and those met anyway.
    held = set()
    met_anyway = {"APACHE-2.0"} | ASKS_NOTHING
    for expression in identifiers:
        tree = parse_expression(expression)
        if tree is None:
            # An expression this cannot read cannot be shown to be met.
            return False
        for identifier in identifiers_of(tree):
            name = identifier.upper().rstrip("+")
            words = LICENCE_SIGNATURES.get(name)
            if words is not None and words in content:
                held.add(name)
    if not held:
        return False
    for expression in identifiers:
        if not met_by(parse_expression(expression), held | met_anyway):
            return False
    return True


def nearest_licence_file(source, top, identifiers):
    """The licence file nearest a source that agrees with its header -- in its directory, or one above it, up to and including `top` -- or None."""
    current = os.path.dirname(source)
    while True:
        for name in licence_files(current):
            candidate = os.path.join(current, name)
            if file_agrees(candidate, identifiers):
                return candidate
        if os.path.abspath(current) == os.path.abspath(top) or not inside(current, top):
            return None
        current = os.path.dirname(current)


# Libraries ESP-IDF ships prebuilt, with no source in the tree, that are not
# Espressif's own -- matched to the section of COPYRIGHT.rst that holds their
# licence. Espressif's own binaries are found by the README beside them.
PREBUILT_RULES = [
    {"name": "Xtensa libhal", "archive": "components/xtensa/*/libxt_hal.a", "section": "Xtensa libhal MIT License"},
]


def espressif_binary(archive, idf):
    """Whether a prebuilt archive is one of Espressif's own: a README in its directory, or one above it inside the IDF tree, says the binaries are under ESP-IDF's licence."""
    current = os.path.dirname(archive)
    while inside(current, idf):
        for entry in glob.glob(os.path.join(glob.escape(current), "README*")):
            with open(entry, encoding="utf-8", errors="replace") as file:
                if "same license as the parent esp-idf" in " ".join(file.read().split()):
                    return True
        current = os.path.dirname(current)
    return False


def copyright_section(idf, heading):
    """The text of one section of COPYRIGHT.rst, from its heading to the next one, or None."""
    path = os.path.join(idf, "docs", "en", "COPYRIGHT.rst")
    if not os.path.isfile(path):
        return None
    with open(path, encoding="utf-8") as file:
        lines = file.read().splitlines()
    taken = None
    for number, line in enumerate(lines):
        underline = lines[number + 1] if number + 1 < len(lines) else ""
        # An RST heading is a line with a line of one repeated mark under it.
        mark = underline.strip()
        is_heading = bool(line.strip()) and len(mark) >= 3 and len(set(mark)) == 1 and mark[0] in "=-~^*"
        if taken is not None:
            if is_heading or line.startswith(".. _"):
                break
            taken.append(line)
        elif line.strip() == heading and is_heading:
            taken = [line]
    if taken is None:
        return None
    return "\n".join(taken).rstrip() + "\n"


def component_manifest(directory):
    """What a managed component's `idf_component.yml` says of where it came from: {version, repository, url, commit}, any missing.

    Read by hand rather than with a YAML library, which a project's Python may
    not have: the four values are plain `key: value` lines, and `commit_sha`
    sits under `repository_info:`.
    """
    found = {}
    path = os.path.join(directory, "idf_component.yml")
    if not os.path.isfile(path):
        return found
    with open(path, encoding="utf-8", errors="replace") as file:
        for line in file:
            match = re.match(r"^(?P<indent>\s*)(?P<key>[A-Za-z_]+):\s*(?P<value>.*?)\s*$", line)
            if match is None:
                continue
            value = match["value"].strip("'\"")
            if not match["indent"] and match["key"] in ("version", "repository", "url") and value:
                found[match["key"]] = value
            elif match["indent"] and match["key"] == "commit_sha" and value:
                found["commit"] = value
    return found


class PlainImage:
    """An ELF with no ESP-IDF under it: only its symbols are read."""

    def __init__(self, label, elf):
        self.label = label
        self.symbols = elf_symbols(elf)


class Image:
    """One ELF to be matched against ESP-IDF: its symbols, and the build it came from."""

    def __init__(self, label, elf, build_directory, idf):
        self.label = label
        self.symbols = elf_symbols(elf) if elf and os.path.isfile(elf) else None
        self.build_directory = build_directory
        self.idf = idf
        description_path = os.path.join(build_directory, "project_description.json")
        with open(description_path, encoding="utf-8") as file:
            self.description = json.load(file)
        self.components = self.description.get("build_component_info", {})
        # The IDF tree as the build spelt it: the component sources below are
        # listed under this spelling, which a symbolic link given with --idf
        # need not share.
        self.source_root = self.description.get("idf_path") or idf
        self.chip = self.description.get("target", "")
        self.options = sdkconfig_options(self.description.get("config_file"))
        self.toolchain = toolchain_archives(build_directory, idf)

    def linked(self, rule):
        """True, False, or None when it cannot be told: whether this image links what the rule describes."""
        if rule.get("when") and self.options.get(rule["when"]) != "y":
            return False
        if rule.get("when_not") and self.options.get(rule["when_not"]) == "y":
            return False
        if self.symbols is None:
            return None
        defined = self.symbols[0]
        answers = []
        for place in rule["find"]:
            kind = place[0]
            if kind == "component":
                answers.append(self.component_linked(place[1], place[2]))
            elif kind == "build":
                for archive in sorted(glob.glob(os.path.join(glob.escape(self.build_directory), place[1]))):
                    answers.append(archive_linked(archive, defined))
            elif kind == "idf":
                archive = os.path.join(self.idf, place[1].format(target=self.chip))
                if os.path.isfile(archive):
                    answers.append(archive_linked(archive, defined))
            elif kind == "toolchain":
                # Without a linker map the compiler's archives are not known,
                # which is "cannot tell", never "not linked".
                if not self.toolchain:
                    answers.append(None)
                for archive in sorted(self.toolchain):
                    if os.path.basename(archive) in place[1]:
                        answers.append(archive_linked(archive, defined))
        if True in answers:
            return True
        if None in answers:
            return None
        return False

    def component_linked(self, name, paths):
        """Whether the component's archive -- only objects from sources under `paths`, when given -- is linked."""
        information = self.components.get(name)
        if not information or not information.get("file"):
            return False
        archive = information["file"]
        if not os.path.isabs(archive):
            archive = os.path.join(self.build_directory, archive)
        if not os.path.isfile(archive):
            return False
        wanted = None
        if paths is not None:
            wanted = set()
            for source in information.get("sources", []):
                for path in paths:
                    prefix = os.path.join(self.source_root, path)
                    if source == prefix or source.startswith(prefix + os.sep):
                        # CMake names an object after its source: tcp.c -> tcp.c.obj
                        wanted.add(os.path.basename(source) + ".obj")
                        wanted.add(os.path.basename(source) + ".o")
            if not wanted:
                return False
        return archive_linked(archive, self.symbols[0], wanted)

    def linked_sources(self):
        """The sources whose objects this image links, from the build's compile_commands.json: (sources, objects not told).

        compile_commands.json gives each source and the object compiled from
        it, `esp-idf/lwip/CMakeFiles/__idf_lwip.dir/core/tcp.c.obj`; the CMake
        target in that path names the archive it went into -- a component's,
        by its `lib`, or a library a component builds, `libmbedcrypto.a`
        beside its `CMakeFiles`. An object counts as linked when a global
        symbol it defines is defined in the image, as a component does. None
        for the sources when the build has no compile_commands.json or the
        image no symbols.
        """
        database = os.path.join(self.build_directory, "compile_commands.json")
        if self.symbols is None or not os.path.isfile(database):
            return None, 0
        with open(database, encoding="utf-8") as file:
            entries = json.load(file)
        archives_by_target = {}
        for information in self.components.values():
            archive = information.get("file") or ""
            if information.get("lib") and archive:
                if not os.path.isabs(archive):
                    archive = os.path.join(self.build_directory, archive)
                archives_by_target[information["lib"]] = archive
        defined = self.symbols[0]
        linked = []
        not_told = 0
        for entry in entries:
            source = entry.get("file", "")
            output = entry.get("output")
            if output is None:
                # CMake before 3.20 wrote no `output`: the object is the compiler's `-o`.
                found = re.search(r"\s-o\s+(\S+)", entry.get("command", ""))
                if found is None:
                    not_told += 1
                    continue
                output = found.group(1)
            if not os.path.isabs(output):
                output = os.path.join(entry.get("directory", self.build_directory), output)
            relative = os.path.relpath(output, self.build_directory)
            match = re.match(r"^(?:(?P<directory>.*)/)?CMakeFiles/(?P<target>[^/]+)\.dir/", relative)
            if match is None:
                not_told += 1
                continue
            archive = archives_by_target.get(match["target"])
            if archive is None:
                archive = os.path.join(self.build_directory, match["directory"] or "", f"lib{match['target']}.a")
            if not os.path.isfile(archive):
                # Linked into the ELF directly, not through an archive: the
                # build's own generated sources, such as project_elf_src.
                continue
            members = archive_members(archive)
            if members is None:
                not_told += 1
                continue
            # A member is named after the object's file name. Two objects of
            # one name in one archive share an entry here, and both count as
            # linked if either is: the safe direction.
            if members.get(os.path.basename(output), set()) & defined:
                linked.append(source)
        return sorted(set(linked)), not_told

    def linked_prebuilt(self):
        """The archives from inside the IDF tree -- shipped prebuilt -- that this image links some of: [path], or None when it cannot be told."""
        if self.symbols is None:
            return None
        found = []
        for archive in sorted(idf_archives(self.build_directory, self.idf)):
            if archive_linked(archive, self.symbols[0]):
                found.append(archive)
        return found

    def outside_components(self):
        """The components of this build that are not part of the IDF tree: (name, directory, archive)."""
        found = []
        idf_real = os.path.realpath(self.idf)
        for name, information in sorted(self.components.items()):
            directory = information.get("dir", "")
            if not directory or os.path.realpath(directory).startswith(idf_real + os.sep):
                continue
            archive = information.get("file") or ""
            if archive and not os.path.isabs(archive):
                archive = os.path.join(self.build_directory, archive)
            found.append((name, directory, archive))
        return found


def idf_version(idf):
    """(version as `git describe` gives it, commit) of the IDF tree."""
    described = git_answer(idf, "describe", "--tags", "--always")
    commit = git_answer(idf, "rev-parse", "--short=12", "HEAD")
    return described or "unknown", commit or "unknown"


# --- the notice -------------------------------------------------------------------


class Notice:
    """The notice as it is built: Markdown lines by section, what is flagged, and the texts collected.

    Sections are written in the order their facts are found -- the standard
    library's and ESP-IDF's before the crates', so that the crates' section can
    point at the Apache-2.0 text they collected -- and put in reading order at
    the end (`text`).
    """

    def __init__(self, collect):
        self.sections = {}
        self.current = None
        self.flags = []
        self.collect = collect
        # Where an Apache-2.0 text was collected, for the crates that rely on it.
        self.apache_text = None
        # Files already copied from the ESP-IDF tree, by their path there, so
        # a later part of the notice can point at the copy instead of making a
        # second one.
        self.carried = {}
        # The linked sources whose own notices were carried, relative to the
        # tree they are in, for a COPYRIGHT.rst entry whose licence is in its
        # sources' headers.
        self.source_coverage = set()

    def section(self, name):
        """Write what follows into the section `name`."""
        self.sections[name] = []
        self.current = self.sections[name]

    def add(self, line=""):
        self.current.append(line)

    def text(self, order):
        """The sections in `order`, those written, as one Markdown text."""
        lines = []
        for name in order:
            lines.extend(self.sections.get(name, []))
        return "\n".join(lines).rstrip() + "\n"

    def flag(self, what, why):
        self.flags.append((what, why))

    def link(self, relative):
        """A collected file, as the notice names it: a link when texts are collected, a path otherwise."""
        if self.collect:
            return f"[{os.path.basename(relative)}]({relative})"
        return f"`{os.path.basename(relative)}`"


def rust_crates_section(notice, linked):
    """The registry and git crates linked into the image, grouped by licence, their texts collected."""
    groups = {}
    for package in linked:
        if package["license"]:
            heading = normal_form(package["license"])
        elif package.get("license_file"):
            heading = "a licence given only as a file"
        else:
            heading = "no licence declared"
        groups.setdefault(heading, []).append(package)
    notice.add(f"## Rust crates linked into the image ({len(linked)})")
    notice.add()
    notice.add("Each crate's own licence files are named beside it" + (" and copied under `crates/`." if notice.collect else "."))
    if notice.apache_text:
        apache = "the Apache-2.0 text collected as " + notice.link(notice.apache_text)
    else:
        apache = "an Apache-2.0 text, which must go with the image"
    notice.add(f"A crate whose licence offers Apache-2.0 may be taken under it, and is then covered by {apache}, with the crate's NOTICE file when it ships one.")
    notice.add()
    without_text = []
    # The biggest group first; `-len` sorts larger counts earlier, and the
    # heading breaks a tie.
    for heading in sorted(groups, key=lambda name: (-len(groups[name]), name)):
        members = sorted(groups[heading], key=lambda package: (package["name"], package["version"]))
        notice.add(f"### {heading} ({len(members)})")
        notice.add()
        notice.add("| Crate | Version | Licence files | Repository |")
        notice.add("|---|---|---|---|")
        for package in members:
            directory = os.path.dirname(package["manifest_path"])
            names = licence_files(directory, package.get("license_file"))
            shown = []
            if names and notice.collect:
                destination = os.path.join("crates", f"{package['name']}-{package['version']}")
                for copied in copy_texts(directory, names, os.path.join(notice.collect, destination)):
                    shown.append(notice.link(f"{destination}/{copied}"))
            else:
                for name in names:
                    shown.append(f"`{os.path.basename(name)}`")
            if not names:
                shown.append("none shipped")
                without_text.append(package)
            flag = flag_of(package["license"], package.get("license_file"))
            if flag:
                notice.flag(f"{package['name']} {package['version']}", flag)
            notice.add(f"| {cell(package['name'])} | {cell(package['version'])} | {', '.join(shown)} | {cell(package.get('repository') or '')} |")
        notice.add()
    if without_text:
        notice.add("**Crates that ship no licence file:**")
        notice.add()
        for package in without_text:
            licence = package["license"] or "none declared"
            if apache_suffices(licence):
                notice.add(f"- {package['name']} {package['version']} ({licence}): taken under Apache-2.0, covered by {apache}.")
            else:
                notice.add(f"- {package['name']} {package['version']} ({licence}): its text and copyright line are not in the crate; take them from its repository at that version.")
                notice.flag(f"{package['name']} {package['version']}", "ships no licence text, and its licence needs one with the image")
        notice.add()


def project_section(notice, local):
    """The project's own crates, by path, each with the licence it declares and its repository's."""
    notice.add(f"## The project's own crates ({len(local)})")
    notice.add()
    notice.add("Path dependencies: this project's crates and garden's. Each is listed with the licence it declares and the licence file of the repository it is in, as that file reads on the repository's main line now.")
    notice.add()
    notice.add("| Crate | Version | Declared licence | Repository | Repository's licence file |")
    notice.add("|---|---|---|---|---|")
    for package in sorted(local, key=lambda package: package["name"]):
        directory = os.path.dirname(package["manifest_path"])
        repository = repository_licence(directory)
        if repository is None:
            where, file_text = "not in a git checkout", ""
        else:
            name, file_name, first, holder, read_from = repository
            where = name
            if file_name:
                file_text = f"`{file_name}`: {first}" + (f", {holder}" if holder else "")
                # Read from the main line rather than the checked-out commit:
                # said, so a reader comparing it with the image's commit knows why.
                if read_from != "the working tree":
                    file_text += f" (as on {read_from} now)"
            else:
                file_text = "none"
        declared = package["license"] or "none declared"
        flag = flag_of(package["license"], package.get("license_file"))
        if flag:
            notice.flag(f"{package['name']} (the project's own)", flag + " in its Cargo.toml")
            declared += f" -- ⚠ {flag}"
        notice.add(f"| {cell(package['name'])} | {cell(package['version'])} | {cell(declared)} | {cell(where)} | {cell(file_text)} |")
    notice.add()


def build_only_section(notice, packages):
    """The crates used only to build: procedural macros, build scripts and what they use."""
    notice.add(f"## Used only to build, not in the image ({len(packages)})")
    notice.add()
    notice.add("Procedural macros, build scripts and what they use run on the build machine; none of their code is linked.")
    notice.add()
    notice.add("| Crate | Version | Licence | Why |")
    notice.add("|---|---|---|---|")
    for package in sorted(packages, key=lambda package: (package["name"], package["version"])):
        why = "build script or procedural macro dependency"
        for target in package.get("targets", []):
            if "proc-macro" in target.get("kind", []):
                why = "procedural macro"
        licence = package["license"] or "none declared"
        flag = flag_of(package["license"], package.get("license_file"))
        if flag:
            notice.flag(f"{package['name']} {package['version']} (build only)", flag)
            licence += f" -- ⚠ {flag}"
        notice.add(f"| {cell(package['name'])} | {cell(package['version'])} | {cell(licence)} | {why} |")
    notice.add()


def standard_library_section(notice, crate, config, target, images):
    """The standard library: its crates for the target, the toolchain's licence texts, its exceptions."""
    answer = standard_library(crate, config, target)
    notice.add("## The Rust standard library")
    notice.add()
    if answer[0] is None:
        notice.add(f"Not listed: {answer[1]}.")
        notice.add()
        notice.flag("the Rust standard library", f"check by hand: {answer[1]}")
        return
    packages, sysroot, library = answer
    status, version, _error = run(["rustc", "--version"], crate)
    toolchain = os.path.basename(sysroot)
    notice.add(f"Built from the `{toolchain}` toolchain's rust-src ({version.strip()}) for `{target}`: {len(packages)} crates.")
    notice.add("Except as the exceptions below say, the standard library is Apache-2.0 OR MIT, \"Copyright: The Rust Project Developers (see https://thanks.rust-lang.org)\", as the toolchain's COPYRIGHT-library.html states" + (", copied as " + notice.link("rust/COPYRIGHT-library.html") if notice.collect else "") + ".")
    notice.add()

    documents = os.path.join(sysroot, "share", "doc", "rust")
    texts_needed = {"Apache-2.0", "MIT"}
    if notice.collect:
        os.makedirs(os.path.join(notice.collect, "rust"), exist_ok=True)
        if os.path.isfile(os.path.join(documents, "COPYRIGHT-library.html")):
            shutil.copyfile(os.path.join(documents, "COPYRIGHT-library.html"), os.path.join(notice.collect, "rust", "COPYRIGHT-library.html"))

    notice.add("| Crate | Version | Licence | From | Licence files |")
    notice.add("|---|---|---|---|---|")
    for package in packages:
        shown = []
        source_directory = None
        names = []
        if package["in_tree"]:
            source_directory = in_tree_licence_directory(package["directory"], library)
            where = "the toolchain's library"
        else:
            source_directory = package["directory"]
            where = "crates.io, " + ("vendored in rust-src" if source_directory and "/vendor/" in source_directory else "as cargo unpacked it")
        if source_directory:
            names = licence_files(source_directory)
        destination = os.path.join("rust", "crates", f"{package['name']}-{package['version']}")
        if names and notice.collect:
            for copied in copy_texts(source_directory, names, os.path.join(notice.collect, destination)):
                shown.append(notice.link(f"{destination}/{copied}"))
        else:
            for name in names:
                shown.append(f"`{name}`")
        # compiler_builtins includes libm's sources, whose licence file is its own.
        if package["name"] == "compiler_builtins":
            libm = os.path.join(library, "compiler-builtins", "libm", "LICENSE.txt")
            if os.path.isfile(libm):
                if notice.collect:
                    os.makedirs(os.path.join(notice.collect, destination), exist_ok=True)
                    shutil.copyfile(libm, os.path.join(notice.collect, destination, "libm-LICENSE.txt"))
                    shown.append(notice.link(f"{destination}/libm-LICENSE.txt") + " (libm)")
                else:
                    shown.append("`libm/LICENSE.txt` (libm)")
                texts_needed.add("LLVM-exception")
        if not shown:
            shown.append("the toolchain's" if package["in_tree"] else "none shipped")
        flag = flag_of(package["licence"])
        licence = package["licence"] or "none declared"
        if flag:
            notice.flag(f"{package['name']} {package['version']} (standard library)", flag)
            licence += f" -- ⚠ {flag}"
        notice.add(f"| {cell(package['name'])} | {cell(package['version'])} | {cell(licence)} | {where} | {', '.join(shown)} |")
    notice.add()

    names = set()
    for package in packages:
        names.add(package["name"])
    every_symbol = set()
    checked = False
    for image in images:
        if image.symbols is not None:
            every_symbol |= image.symbols[1]
            checked = True
    if "compiler_builtins" in names:
        found = ""
        if checked:
            if any("9libm_math" in symbol for symbol in every_symbol):
                found = " Its libm code is in the image (symbols of `compiler_builtins::math::libm_math`)."
            else:
                found = " No symbol of `compiler_builtins::math::libm_math` is in the image."
        notice.add("**compiler_builtins** is \"MIT AND Apache-2.0 WITH LLVM-exception AND (MIT OR Apache-2.0)\": both texts are owed, and the LLVM exception's. Its math functions are libm's, MIT only and ported from musl; libm's LICENSE.txt carries musl's copyright lines." + found)
        notice.add()

    exceptions = copyright_exceptions(os.path.join(documents, "COPYRIGHT-library.html"))
    if exceptions is None:
        notice.add("The toolchain's COPYRIGHT-library.html could not be read, so its in-tree exceptions are not listed.")
        notice.flag("the Rust standard library", "check by hand: COPYRIGHT-library.html could not be read")
    elif exceptions:
        notice.add("**In-tree exceptions**, as COPYRIGHT-library.html lists them, and whether each is in the image:")
        notice.add()
        for path, licence, holders in exceptions:
            parts = path.split("/")
            crate_name = parts[1] if len(parts) > 1 else ""
            needle = mangled_needle(path)
            if not path:
                state = "the document names no file for it, so it cannot be told; listed"
                applies = True
            elif crate_name == "backtrace":
                # std includes the backtrace crate's sources as a module of its own.
                if "std" in names:
                    state = "part of std, which the image links; not checked further"
                    applies = True
                else:
                    state = "part of std, which this image does not link"
                    applies = False
            elif crate_name not in names:
                state = f"not in the image ({crate_name} is not one of its crates)"
                applies = False
            elif needle is None or not checked:
                state = "in a crate the image links; not checked further"
                applies = True
            elif any(needle in symbol for symbol in every_symbol):
                state = "in the image"
                applies = True
            else:
                state = "not found in the image's symbols"
                applies = False
            shown_path = f"`{path}`" if path else "(no file named)"
            notice.add(f"- {shown_path}: {licence}; {'; '.join('Copyright ' + holder for holder in holders)} -- {state}.")
            if applies:
                tree = parse_expression(licence)
                if tree is not None:
                    for identifier in identifiers_of(tree):
                        texts_needed.add(identifier)
                directory = os.path.join(library, *parts[1:])
                if path and os.path.isdir(directory) and notice.collect and licence_files(directory):
                    destination = os.path.join("rust", "exceptions", parts[-1])
                    copied = copy_texts(directory, licence_files(directory), os.path.join(notice.collect, destination))
                    links = []
                    for name in copied:
                        links.append(notice.link(f"{destination}/{name}"))
                    notice.add(f"  Its licence files: {', '.join(links)}.")
        notice.add()

    notice.add("The licence texts these need, from the toolchain's share/doc/rust/licenses:")
    notice.add()
    for identifier in sorted(texts_needed):
        source = os.path.join(documents, "licenses", f"{identifier}.txt")
        if not os.path.isfile(source):
            notice.add(f"- {identifier}: not in the toolchain's licences directory.")
            notice.flag(f"{identifier} text", "check by hand: the toolchain does not ship it")
            continue
        if notice.collect:
            shutil.copyfile(source, os.path.join(notice.collect, "rust", f"{identifier}.txt"))
            notice.add(f"- {notice.link(f'rust/{identifier}.txt')}")
            if identifier == "Apache-2.0":
                notice.apache_text = "rust/Apache-2.0.txt"
        else:
            notice.add(f"- `{identifier}.txt`")
    notice.add()


def identifiers_of(tree):
    """Every licence identifier and exception an expression names."""
    if tree[0] == "id":
        found = [tree[1]]
        if tree[2]:
            found.append(tree[2])
        return found
    found = []
    for part in tree[1]:
        found.extend(identifiers_of(part))
    return found


def esp_idf_section(notice, images, idf, out_directory):
    """ESP-IDF: its own licence, each COPYRIGHT.rst component the images link with the text that carries it, and the notices in the linked sources."""
    version, commit = idf_version(idf)
    application = images[0]
    notice.add(f"## ESP-IDF {version} (commit {commit}), for the {application.chip}")
    notice.add()
    notice.add("ESP-IDF's own code, and the Wi-Fi, PHY, coexistence and Bluetooth controller libraries it ships as binaries, are Apache-2.0, Copyright Espressif Systems: its LICENSE"
               + (" is copied as " + notice.link("esp-idf/LICENSE") if notice.collect else " goes with the image") + ".")
    if notice.collect:
        os.makedirs(os.path.join(notice.collect, "esp-idf"), exist_ok=True)
        shutil.copyfile(os.path.join(idf, "LICENSE"), os.path.join(notice.collect, "esp-idf", "LICENSE"))
        notice.carried[os.path.realpath(os.path.join(idf, "LICENSE"))] = "esp-idf/LICENSE"
        if notice.apache_text is None:
            notice.apache_text = "esp-idf/LICENSE"
    notice.add()
    labels = []
    for image in images:
        state = "symbols read" if image.symbols is not None else "no symbol table, so not checked"
        labels.append(f"{image.label} ({state})")
    notice.add("Images read: " + "; ".join(labels) + ".")
    notice.add("A component counts as linked when a global symbol one of its object files defines is defined in the image.")
    notice.add()

    items = copyright_items(idf)
    if items is None:
        notice.add("This ESP-IDF tree has no docs/en/COPYRIGHT.rst, so its third-party components cannot be listed.")
        notice.flag("ESP-IDF", "check by hand: no COPYRIGHT.rst in the tree")
        matched = {}
    else:
        matched = {}
        for item in items:
            rules = []
            for rule in COMPONENT_RULES:
                if re.search(rule["key"], item):
                    rules.append(rule)
            if len(rules) != 1:
                text = plain_rst(item)
                if not rules:
                    notice.flag(f"ESP-IDF: {text[:70]}", "check by hand: COPYRIGHT.rst names it, and this tool has no rule for it")
                else:
                    notice.flag(f"ESP-IDF: {text[:70]}", "check by hand: more than one rule matches it")
                continue
            matched[rules[0]["name"]] = item

    # Which entries the images link, asked once: the table below shows it,
    # and the pass over the sources defers to an entry that is linked.
    answers_by_rule = {}
    linked_rule_paths = []
    for rule in COMPONENT_RULES:
        if rule["name"] not in matched:
            continue
        answers = []
        for image in images:
            answers.append(image.linked(rule))
        answers_by_rule[rule["name"]] = answers
        if True in answers:
            for place in rule["find"]:
                if place[0] == "component" and place[2]:
                    linked_rule_paths.append((rule["name"], place[2]))

    # The notices in the linked sources, found before the table is written:
    # an entry whose licence lives in its sources' headers is answered by
    # what this finds.
    found = linked_source_notices(notice, images, idf, out_directory, linked_rule_paths)

    if matched:
        columns = " | ".join(image.label for image in images)
        notice.add(f"| Component | COPYRIGHT.rst says | {columns} | Text with the image |")
        notice.add("|---|---|" + "---|" * len(images) + "---|")
        not_linked = []
        for rule in COMPONENT_RULES:
            if rule["name"] not in matched:
                continue
            answers = answers_by_rule[rule["name"]]
            if not any(answer is not False for answer in answers):
                not_linked.append(rule["name"])
                continue
            shown = []
            for answer in answers:
                if answer is True:
                    shown.append("linked")
                elif answer is None:
                    shown.append("not checked")
                else:
                    shown.append("no")
            statement = plain_rst(matched[rule["name"]])
            texts = component_texts(notice, rule, idf, statement)
            notice.add(f"| {rule['name']} | {cell(statement)} | {' | '.join(shown)} | {texts} |")
        notice.add()
        if not_linked:
            notice.add("Listed in COPYRIGHT.rst and not in these images: " + ", ".join(not_linked) + ".")
            notice.add()

    write_source_notices(notice, found, version)
    prebuilt_section(notice, images, idf)

    # The ROM, and the compiler's runtime.
    notice.add("The chip's ROM holds more third-party code (COPYRIGHT.rst, \"ROM Source Code Copyrights\"); what the image calls there is in the chip, not in this image. "
               "A library the ROM holds that the image also links from an archive is in the image, and is listed above.")
    gcc = []
    for image in images:
        if image.symbols is None:
            continue
        for archive in sorted(image.toolchain):
            if os.path.basename(archive) in GCC_RUNTIME and archive_linked(archive, image.symbols[0]) and os.path.basename(archive) not in gcc:
                gcc.append(os.path.basename(archive))
    if gcc:
        notice.add(f"The image links parts of the GCC runtime ({', '.join(gcc)}): GPL-3.0-or-later WITH GCC-exception-3.1, the GCC Runtime Library Exception, which lets code compiled with GCC carry them under any terms; nothing is owed in the image.")
    notice.add()

    outside = []
    for image in images:
        for name, directory, archive in image.outside_components():
            linked = None
            if image.symbols is not None and archive and os.path.isfile(archive):
                linked = archive_linked(archive, image.symbols[0])
            outside.append((image.label, name, directory, linked))
    if outside:
        notice.add("**Components from outside the ESP-IDF tree:**")
        notice.add()
        for label, name, directory, linked in outside:
            state = {True: "linked", False: "not linked", None: "not checked"}[linked]
            parts = os.path.normpath(directory).split(os.sep)
            # A managed component lives under the build's output too, so it is
            # asked about first: it was fetched, not generated.
            if "managed_components" in parts:
                manifest = component_manifest(directory)
                where = "fetched from Espressif's component registry"
                details = []
                if manifest.get("version"):
                    details.append(f"version {manifest['version']}")
                if manifest.get("url") or manifest.get("repository"):
                    details.append(f"repository {manifest.get('url') or manifest.get('repository')}")
                if manifest.get("commit"):
                    details.append(f"commit {manifest['commit'][:12]}")
                if details:
                    where += " (" + ", ".join(details) + ", as its idf_component.yml records)"
                else:
                    where += " (its idf_component.yml records no version)"
            elif inside(directory, out_directory):
                notice.add(f"- {name} ({label}): generated by esp-idf-sys for the build, the stub every ESP-IDF build needs -- {state}.")
                continue
            else:
                repository = repository_licence(directory)
                if repository is not None:
                    where = f"in the {repository[0]} repository, whose licence file says: {repository[2]}" + (f", {repository[3]}" if repository[3] else "")
                else:
                    where = "not in a git checkout"
            names = licence_files(directory)
            shown = ""
            if names and notice.collect and linked is not False:
                destination = os.path.join("esp-idf", "components", name)
                copied = copy_texts(directory, names, os.path.join(notice.collect, destination))
                shown = " Its licence files: " + ", ".join(notice.link(f"{destination}/{entry}") for entry in copied) + "."
            elif names:
                shown = " Its licence files: " + ", ".join(f"`{entry}`" for entry in names) + "."
            notice.add(f"- {name} ({label}): {where} -- {state}.{shown}")
            if linked is not False and not names and "managed_components" not in parts and repository_licence(directory) is None:
                notice.flag(f"ESP-IDF component {name}", "check by hand: it is outside the IDF tree and ships no licence file")
        notice.add()


def relative_source(source, image, out_directory):
    """A linked source as the notice names it -- relative to the IDF tree, or `managed_components/...` -- or None for one of the project's own."""
    for root in (image.source_root, image.idf):
        if inside(source, root):
            return os.path.relpath(os.path.realpath(source), os.path.realpath(root))
    managed = os.path.join(out_directory, "managed_components")
    if inside(source, managed):
        return os.path.relpath(os.path.realpath(source), os.path.realpath(out_directory))
    return None


def owning_component(source, image):
    """The directory of the component a source belongs to: the longest component directory it is under, or its own directory."""
    best = None
    for information in image.components.values():
        directory = information.get("dir") or ""
        if directory and inside(source, directory):
            if best is None or len(directory) > len(best):
                best = directory
    if best is None:
        return os.path.dirname(source)
    return best


def linked_source_notices(notice, images, idf, out_directory, linked_rule_paths):
    """Read the header of every source the images link, from ESP-IDF and its managed components, and sort what they say.

    Returns {"notices": {key: carried notice}, "deferred": {key: deferral},
    "not_read": [image labels], "not_told": count}. A carried notice is a
    header's own licence text, once per distinct text -- the key is the text
    with comment markers and spacing taken out -- with every source it heads.
    A deferral is a header that names holders and only names its licence or
    points at a file: matched to the licence file nearest the source inside
    its component, else to the COPYRIGHT.rst entry that covers it, else to
    ESP-IDF's Apache-2.0 when that meets it; with none of those, its header
    is carried and flagged.
    """
    found = {"notices": {}, "deferred": {}, "not_read": [], "not_told": 0}
    for image in images:
        sources, not_told = image.linked_sources()
        found["not_told"] += not_told
        if sources is None:
            found["not_read"].append(image.label)
            continue
        for source in sources:
            relative = relative_source(source, image, out_directory)
            if relative is None:
                continue
            header = header_notice(source)
            if header is None:
                continue
            if header["copyleft"] or any(rank_of_tree(parse_expression(expression) or ("id", "unreadable", None)) == COPYLEFT_RANK for expression in header["identifiers"]):
                notice.flag(f"ESP-IDF source {relative}", "check by hand: its header reads as copyleft")
            if header["own_text"]:
                carry_notice(found, header, relative, image.label)
                continue
            # The header names holders and a licence, and leaves the text to a file.
            #
            # **What it names, read once and used at every step below.** A
            # header with no SPDX tag that names the FreeBSD License is held to
            # BSD-2-Clause-FreeBSD here too: with the raw, empty identifiers, any
            # licence file beside it would agree, and a file with no BSD
            # conditions in it -- COPYING.NEWLIB -- would answer for it unflagged.
            identifiers = named_identifiers(header)
            component = owning_component(source, image)
            licence_file = nearest_licence_file(source, component, identifiers)
            if licence_file is not None:
                display = relative_source(licence_file, image, out_directory) or os.path.basename(licence_file)
                add_deferral(found, ("file", os.path.realpath(licence_file)), display, header, relative, image.label)
                continue
            covering = None
            for rule_name, paths in linked_rule_paths:
                for path in paths:
                    if relative == path or relative.startswith(path + "/"):
                        covering = rule_name
            if covering is not None:
                add_deferral(found, ("rule", covering), f"COPYRIGHT.rst's {covering} entry, in the table above", header, relative, image.label)
                continue
            if identifiers and all(asks_nothing_more(expression) for expression in identifiers):
                add_deferral(found, ("apache", ""), "ESP-IDF's LICENSE (Apache-2.0), which the identifier allows", header, relative, image.label)
                continue
            fills = spdx_fills_for(identifiers)
            if fills is not None and header["holders"]:
                # Named by identifier only, as TLSF is, or by name only, as
                # SiFive's FreeBSD License is: SPDX's text, with the holder
                # lines the header gives, carried with the header.
                filled = dict(header)
                filled["lines"] = list(header["lines"])
                filled["filled_with"] = []
                for name in fills:
                    fill = SPDX_FILLS[name]
                    filled["lines"] += ["", f"{fill['description']}, with the holder lines the header gives:", ""]
                    filled["lines"] += spdx_text_with_holders(fill["text"], header["holders"]).splitlines()
                    filled["filled_with"].append(fill["description"])
                filled["filled"] = True
                carry_notice(found, filled, relative, image.label)
                continue
            carry_notice(found, header, relative, image.label)
            notice.flag(f"ESP-IDF source {relative}", "check by hand: its header names its licence without the text, and no licence file is beside it")
    for entry in found["notices"].values():
        for relative in entry["sources"]:
            notice.source_coverage.add(relative)
    return found


# The licences whose text this tool fills in for a source that names its
# licence and ships no text for it, keyed by upper-case SPDX identifier: the
# text, whose first line is the copyright line SPDX marks to be replaced, and
# what the notice calls it.
#
# BSD-2-Clause-FreeBSD is deprecated in SPDX's list, which names
# BSD-2-Clause-Views as its general form: the same conditions, disclaimer and
# "views and conclusions" sentence, with "the copyright holders" where the
# FreeBSD text says "the FreeBSD Project". That general form is the one that
# fits another holder's code -- SiFive's and Red Hat's in newlib.
SPDX_FILLS = {
    "BSD-3-CLAUSE": {"text": BSD_3_CLAUSE, "description": "SPDX's BSD-3-Clause text"},
    "BSD-2-CLAUSE-FREEBSD": {
        "text": BSD_2_CLAUSE_VIEWS,
        "description": "SPDX's BSD-2-Clause-Views text (SPDX deprecated BSD-2-Clause-FreeBSD in favour of it, as its general form)",
    },
}


def named_identifiers(header):
    """The SPDX expressions a header names; for a header with none that names the FreeBSD License, the identifier SPDX gives that licence."""
    if header["identifiers"]:
        return header["identifiers"]
    joined = " ".join(" ".join(header["lines"]).split())
    if NAMES_FREEBSD_LICENCE.search(joined):
        return ["BSD-2-Clause-FreeBSD"]
    return []


def spdx_fills_for(identifiers):
    """Which of SPDX_FILLS, filled in, would meet every expression -- with ESP-IDF's Apache-2.0 text and the licences that ask nothing, which need none -- as a list of upper-case identifiers, or None.

    One filled text is preferred to two: `BSD-3-Clause OR MIT` gets
    BSD-3-Clause's alone.
    """
    if not identifiers:
        return None
    trees = []
    candidates = []
    for expression in identifiers:
        tree = parse_expression(expression)
        if tree is None:
            return None
        trees.append(tree)
        for identifier in identifiers_of(tree):
            name = identifier.upper().rstrip("+")
            if name in SPDX_FILLS and name not in candidates:
                candidates.append(name)
    if not candidates:
        return None
    met_anyway = {"APACHE-2.0"} | ASKS_NOTHING

    def all_met(texts):
        for tree in trees:
            if not met_by(tree, texts):
                return False
        return True

    for name in candidates:
        if all_met(met_anyway | {name}):
            return [name]
    if all_met(met_anyway | set(candidates)):
        return candidates
    return None


def spdx_text_with_holders(text, holders):
    """An SPDX licence text with these holders' lines in place of its copyright line: `Copyright (c) <holder>` for each, the SPDX tag taken off.

    A header often names one holder twice -- SiFive's in an SPDX tag and again
    in its own copyright line -- so lines that say the same once the words
    "Copyright", "(c)" and "All rights reserved" are taken off are given once.
    """
    lines = []
    seen = set()
    for holder in holders:
        holder = re.sub(r"^SPDX-FileCopyrightText:\s*", "", holder)
        holder = re.sub(r"(?i)^(?:\(c\)\s*)?copyright\s*(?:\(c\)|©)?\s*", "", holder)
        holder = " ".join(holder.split())
        # "2017 SiFive Inc." and "2017  SiFive Inc. All rights reserved." are
        # one holder; the line given keeps the header's own words.
        compared = re.sub(r"(?i)\s*all rights reserved\.?$", "", holder).rstrip(".").lower()
        if compared in seen:
            continue
        seen.add(compared)
        lines.append(f"Copyright (c) {holder}")
    body = text.split("\n", 1)[1]
    return "\n".join(lines) + "\n" + body


def carry_notice(found, header, relative, label):
    """Add a header's notice to the carried ones, merged with an earlier one of the same text."""
    key = notice_key(header["lines"])
    entry = found["notices"].get(key)
    if entry is None:
        entry = {"lines": header["lines"], "holders": [], "identifiers": [], "sources": set(), "images": set(),
                 "filled": header.get("filled", False), "filled_with": header.get("filled_with", [])}
        found["notices"][key] = entry
    for holder in header["holders"]:
        if holder not in entry["holders"]:
            entry["holders"].append(holder)
    for expression in header["identifiers"]:
        if expression not in entry["identifiers"]:
            entry["identifiers"].append(expression)
    entry["sources"].add(relative)
    entry["images"].add(label)


def add_deferral(found, key, display, header, relative, label):
    """Add a header that defers to a licence text kept elsewhere."""
    entry = found["deferred"].get(key)
    if entry is None:
        entry = {"display": display, "holders": [], "sources": set(), "images": set()}
        found["deferred"][key] = entry
    for holder in header["holders"]:
        if holder not in entry["holders"]:
            entry["holders"].append(holder)
    entry["sources"].add(relative)
    entry["images"].add(label)


def slug_of(text):
    """A file name from a holder line: its words, lower case, joined by dashes, without the year."""
    words = re.sub(r"(?i)spdx-filecopyrighttext:|copyright|\(c\)|©|all rights reserved|[0-9][0-9, -]*", " ", text)
    words = re.sub(r"<[^>]*>", " ", words)
    slug = re.sub(r"[^a-z0-9]+", "-", words.lower()).strip("-")
    return slug[:48].strip("-") or "notice"


def write_source_notices(notice, found, version):
    """The notices found in the linked sources, as the notice's text, with the carried ones written under `esp-idf/sources/`."""
    notice.add("### Notices in the linked sources")
    notice.add()
    notice.add("COPYRIGHT.rst says: \"Where source code headers specify Copyright & License information, this information takes precedence over the summaries made here.\" "
               "So the header of every source an image links is read too -- from ESP-IDF and from its managed components, found through the build's compile_commands.json, which names the object each source became, "
               "and counted as linked as a component is, by a global symbol the object defines being defined in the image. "
               "A header that is Espressif's alone under Apache-2.0 asks nothing beyond ESP-IDF's LICENSE, and is passed over. Any other notice goes with the image: "
               "a header that holds its licence terms is carried once per distinct text, with every linked source it heads; a header that names its holders and only names its licence, or points at a file, is matched to the licence file nearest it in its component that meets every part of its SPDX expression, "
               "else to the COPYRIGHT.rst entry covering it; one that names only BSD-3-Clause, or only the FreeBSD License (BSD-2-Clause-FreeBSD), gets SPDX's BSD-3-Clause or BSD-2-Clause-Views text with its holder lines, said so beside it; any other is carried and flagged.")
    notice.add()
    notice.add("**What this cannot see.** An object whose code reached the image with no global symbol of its own -- a static function inlined into another object, a table reached only through a pointer -- does not count as linked, so its header is not read. "
               "A notice written below a source's first line of code is not read. A prebuilt library has no source to read, and is matched below by its archive. The project's own sources, and garden's, are under the project's licence.")
    notice.add()
    if found["not_read"]:
        notice.add(f"Not read for: {', '.join(found['not_read'])} -- no compile_commands.json in the build, or no symbols in the image.")
        notice.add()
        for label in found["not_read"]:
            notice.flag(f"ESP-IDF sources ({label})", "check by hand: the linked sources' own notices could not be read (no compile_commands.json, or no symbols)")
    if found["not_told"]:
        notice.add(f"{found['not_told']} compiled object(s) could not be traced to an archive, so their sources' headers were not read.")
        notice.add()

    notices = found["notices"]
    entries = []
    for key, entry in notices.items():
        first = ""
        for holder in entry["holders"]:
            if not is_espressif(holder):
                first = holder
                break
        entries.append((slug_of(first or (entry["holders"][0] if entry["holders"] else "notice")), key, entry))
    entries.sort(key=lambda item: (item[0], item[1]))
    notice.add(f"**Carried: {len(entries)} distinct notice(s)**")
    notice.add()
    if entries:
        notice.add("| Notice | Holders | Licence | Linked sources | Images |")
        notice.add("|---|---|---|---|---|")
    used = set()
    for slug, _key, entry in entries:
        name = slug
        number = 2
        while name in used:
            name = f"{slug}-{number}"
            number += 1
        used.add(name)
        relative = f"esp-idf/sources/{name}.txt"
        sources = sorted(entry["sources"])
        images_text = ", ".join(sorted(entry["images"]))
        if notice.collect:
            os.makedirs(os.path.join(notice.collect, "esp-idf", "sources"), exist_ok=True)
            with open(os.path.join(notice.collect, relative), "w", encoding="utf-8") as file:
                file.write(f"The licence notice at the head of these sources, from ESP-IDF {version} and its managed components, which {images_text} link:\n\n")
                for source in sources:
                    file.write(f"    {source}\n")
                file.write("\nThe notice, as the first of them gives it, without its comment markers, or the description and the authors' credits around it:\n\n")
                file.write("\n".join(entry["lines"]).rstrip() + "\n")
            shown = notice.link(relative)
        else:
            shown = f"`{name}.txt`"
        holders = "; ".join(entry["holders"]) or "none named"
        if entry["filled"]:
            terms = f"SPDX: {'; '.join(entry['identifiers']) or 'none'}, named only; " + "; ".join(entry["filled_with"]) + " with the header's holder lines, carried by this tool"
            mentions_apache = False
            for expression in entry["identifiers"]:
                tree = parse_expression(expression)
                if tree is not None and "APACHE-2.0" in [name.upper() for name in identifiers_of(tree)]:
                    mentions_apache = True
            if mentions_apache:
                terms += "; Apache-2.0 by ESP-IDF's LICENSE"
        else:
            terms = terms_of(entry["lines"], entry["identifiers"])
        notice.add(f"| {shown} | {cell(holders)} | {cell(terms)} | {cell(', '.join(sources))} | {cell(images_text)} |")
    notice.add()

    deferred = found["deferred"]
    notice.add(f"**Headers that name their holders and leave the licence text to a file: {sum(len(entry['sources']) for entry in deferred.values())} source(s)**")
    notice.add()
    if deferred:
        notice.add("| Licence text | Holders the headers name | Linked sources | Images |")
        notice.add("|---|---|---|---|")
    for key in sorted(deferred, key=lambda item: (deferred[item]["display"], item)):
        entry = deferred[key]
        kind, target = key
        shown = entry["display"]
        if kind == "file":
            if notice.collect:
                copied = notice.carried.get(target)
                if copied is None:
                    copied = os.path.join("esp-idf", "sources", "files", entry["display"])
                    os.makedirs(os.path.dirname(os.path.join(notice.collect, copied)), exist_ok=True)
                    shutil.copyfile(target, os.path.join(notice.collect, copied))
                    notice.carried[target] = copied
                shown = notice.link(copied) + f" ({entry['display']})"
            else:
                shown = f"`{entry['display']}`"
        holders = "; ".join(entry["holders"]) or "none named"
        notice.add(f"| {cell(shown)} | {cell(holders)} | {cell(', '.join(sorted(entry['sources'])))} | {cell(', '.join(sorted(entry['images'])))} |")
    notice.add()


def prebuilt_section(notice, images, idf):
    """The libraries ESP-IDF ships prebuilt that the images link: Espressif's own are covered by its LICENSE; another's carries its COPYRIGHT.rst section."""
    rows = []
    for image in images:
        archives = image.linked_prebuilt()
        if archives is None:
            continue
        for archive in archives:
            relative = os.path.relpath(os.path.realpath(archive), os.path.realpath(idf))
            if espressif_binary(archive, idf):
                continue
            rule = None
            for candidate in PREBUILT_RULES:
                if fnmatch.fnmatch(relative, candidate["archive"]):
                    rule = candidate
            rows.append((image.label, relative, rule))
    if not rows:
        return
    notice.add("**Prebuilt libraries from the ESP-IDF tree that are not Espressif's own**, linked from their archives rather than called in ROM:")
    notice.add()
    for label, relative, rule in rows:
        if rule is None:
            notice.add(f"- `{relative}` ({label}): ⚠ no rule says whose it is.")
            notice.flag(f"ESP-IDF prebuilt {relative}", "check by hand: a prebuilt library the image links, with no source and no rule here")
            continue
        text = copyright_section(idf, rule["section"])
        if text is None:
            notice.add(f"- `{relative}` ({label}): {rule['name']}; ⚠ COPYRIGHT.rst has no \"{rule['section']}\" section in this tree.")
            notice.flag(f"ESP-IDF prebuilt {relative}", f"check by hand: COPYRIGHT.rst's \"{rule['section']}\" section is not in this tree")
            continue
        destination = os.path.join("esp-idf", re.sub(r"[^A-Za-z0-9]+", "-", rule["name"]).strip("-").lower(), "COPYRIGHT-section.txt")
        if notice.collect:
            os.makedirs(os.path.dirname(os.path.join(notice.collect, destination)), exist_ok=True)
            with open(os.path.join(notice.collect, destination), "w", encoding="utf-8") as file:
                file.write(f"{relative} is prebuilt, with no source in ESP-IDF. Its licence, as the \"{rule['section']}\" section of ESP-IDF's docs/en/COPYRIGHT.rst gives it:\n\n{text}")
            shown = notice.link(destination)
        else:
            shown = f"COPYRIGHT.rst's \"{rule['section']}\" section"
        notice.add(f"- `{relative}` ({label}): {rule['name']} -- {shown}.")
    notice.add()


def component_texts(notice, rule, idf, statement):
    """Collect what carries a component's licence; the notice's words for it. `statement` is COPYRIGHT.rst's entry, as text."""
    shown = []
    folder = os.path.join("esp-idf", re.sub(r"[^A-Za-z0-9]+", "-", rule["name"]).strip("-").lower())
    for text in rule["texts"]:
        kind = text[0]
        if kind == "file":
            path = os.path.join(idf, text[1])
            if not os.path.isfile(path):
                if text[1].endswith("NOTICE"):
                    continue
                shown.append(f"⚠ {text[1]} is not in this tree")
                notice.flag(f"ESP-IDF {rule['name']}", f"check by hand: its licence file {text[1]} is not in the tree")
                continue
            if notice.collect:
                copy_texts(os.path.dirname(path), [os.path.basename(path)], os.path.join(notice.collect, folder))
                notice.carried[os.path.realpath(path)] = f"{folder}/{os.path.basename(path)}"
                shown.append(notice.link(f"{folder}/{os.path.basename(path)}") + f" ({text[1]})")
            else:
                shown.append(f"`{text[1]}`")
            if rule["name"] == "Mbed TLS":
                with open(path, encoding="utf-8", errors="replace") as file:
                    content = file.read()
                if "GPL-2.0-or-later" in content:
                    shown.append("its LICENSE offers Apache-2.0 OR GPL-2.0-or-later; taken under Apache-2.0. COPYRIGHT.rst names ARM Limited; the sources say \"The Mbed TLS Contributors\"")
        elif kind == "header":
            path = os.path.join(idf, text[1])
            comment = leading_comment(path)
            if comment is None:
                shown.append(f"⚠ no licence comment at the top of {text[1]}")
                notice.flag(f"ESP-IDF {rule['name']}", f"check by hand: {text[1]} opens with no licence comment")
                continue
            name = os.path.basename(text[1]) + ".header.txt"
            if notice.collect:
                os.makedirs(os.path.join(notice.collect, folder), exist_ok=True)
                with open(os.path.join(notice.collect, folder, name), "w", encoding="utf-8") as file:
                    file.write(f"The licence comment at the top of {text[1]}, in ESP-IDF:\n\n{comment}")
                shown.append(notice.link(f"{folder}/{name}") + f" (from {text[1]})")
            else:
                shown.append(f"the comment heading `{text[1]}`")
        elif kind == "net80211":
            name = "net80211.txt"
            if notice.collect:
                os.makedirs(os.path.join(notice.collect, folder), exist_ok=True)
                with open(os.path.join(notice.collect, folder, name), "w", encoding="utf-8") as file:
                    file.write(
                        "ESP-IDF ships no licence text for its FreeBSD net80211 code (in the binary libnet80211.a).\n"
                        f"Its docs/en/COPYRIGHT.rst says: {statement}\n"
                        "Which FreeBSD files, and which version of them, it derives from is not recorded there.\n"
                        f"The licence header of FreeBSD's sys/net80211/ieee80211.c, from {NET80211_SOURCE}:\n\n"
                        + NET80211_HEADER
                    )
                shown.append(notice.link(f"{folder}/{name}") + " -- ESP-IDF ships none; FreeBSD's upstream header")
            else:
                shown.append("ESP-IDF ships none; FreeBSD's upstream header, carried by this tool")
        elif kind == "spdx-bsd-3":
            path = os.path.join(idf, text[1])
            holders = []
            if os.path.isfile(path):
                with open(path, encoding="utf-8", errors="replace") as file:
                    for line in file.read().splitlines()[:20]:
                        found = re.search(r"SPDX-FileCopyrightText:\s*(.+)$", line)
                        if found:
                            holders.append(found.group(1).strip())
            if not holders:
                shown.append(f"⚠ no SPDX copyright line in {text[1]}")
                notice.flag(f"ESP-IDF {rule['name']}", f"check by hand: {text[1]} names no holder")
                continue
            name = "BSD-3-Clause.txt"
            if notice.collect:
                os.makedirs(os.path.join(notice.collect, folder), exist_ok=True)
                with open(os.path.join(notice.collect, folder, name), "w", encoding="utf-8") as file:
                    file.write(
                        f"ESP-IDF names this licence only by SPDX identifier, in {text[1]}:\n"
                        "  SPDX-License-Identifier: BSD-3-Clause\n"
                        + "".join(f"  SPDX-FileCopyrightText: {holder}\n" for holder in holders)
                        + "This is SPDX's BSD-3-Clause text with that holder line:\n\n"
                        + "".join(BSD_3_CLAUSE.format(holder=holder) + "\n" for holder in holders[:1])
                    )
                shown.append(notice.link(f"{folder}/{name}") + " -- named by SPDX identifier only; SPDX's text with the file's holder")
            else:
                shown.append(f"SPDX's BSD-3-Clause text with the holder line of `{text[1]}`")
        elif kind == "sources":
            # The licence is in the sources' headers: answered when the pass
            # over the linked sources carried a notice from under these paths.
            covered = []
            for relative in sorted(notice.source_coverage):
                for prefix in text[1]:
                    if relative.startswith(prefix + "/"):
                        covered.append(relative)
            if covered:
                shown.append(f"the notices in its sources' own headers ({len(covered)} linked source(s)), carried under \"Notices in the linked sources\" below")
            else:
                shown.append("⚠ its licence is in its sources' headers, and none of the linked ones carries a notice")
                notice.flag(f"ESP-IDF {rule['name']}", "check by hand: COPYRIGHT.rst gives no licence file for it, and no linked source of it carries a notice in its header")
        elif kind == "apache":
            shown.append("Apache-2.0: ESP-IDF's LICENSE")
        elif kind == "nothing":
            shown.append(text[1])
        elif kind == "missing":
            shown.append(f"⚠ {text[1]}")
            notice.flag(f"ESP-IDF {rule['name']}", f"check by hand: {text[1]}")
    return "; ".join(shown)


# --- putting it together -----------------------------------------------------------

# What `--collect` writes; a directory holding anything else is not touched.
COLLECTED = ("licences.md", "crates", "rust", "esp-idf")


def check_collection(directory):
    """Refuse, before anything is written, a `--collect` directory this must not replace.

    It may not exist yet; if it does, it must be a directory holding only what
    an earlier run collected, since the whole of it is replaced.
    """
    if not os.path.exists(directory):
        return
    if not os.path.isdir(directory):
        cannot(f"{directory} is not a directory")
    for entry in os.listdir(directory):
        if entry not in COLLECTED:
            cannot(f"{directory} holds {entry}, which this did not write -- give an empty directory, or the one it collected into before")


def claim_collection(directory):
    """Hold the directory `directory` sits in for this run, and clear what an earlier run that was stopped left beside it.

    The collection is made in a sibling, `.<name>.new-*`, and the one it
    replaces is moved to `.<name>.old-*` for the moment of the swap. A run
    stopped by a signal removes its own (see `main`), but SIGKILL, a power cut
    or a crash of the machine leave them, and beside moisture's release tree
    they would be committed with it. So they are removed here; if the stop
    came in the middle of a swap, with the collection itself gone, the `.old-`
    one is the earlier, complete collection, and is put back.

    The lock -- `flock` on the parent directory, released when this process
    ends however it ends -- keeps a second run collecting into the same place
    from having its fresh directory removed as stale. Returns the open
    descriptor, which must stay open for the run, or None when the parent
    does not exist yet and so holds nothing.
    """
    parent = os.path.dirname(directory)
    if not os.path.isdir(parent):
        return None
    descriptor = os.open(parent, os.O_RDONLY)
    try:
        fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        os.close(descriptor)
        cannot(f"another licences.py run is collecting in {parent}; wait for it to finish")
    name = os.path.basename(directory)
    fresh = []
    aside = []
    for entry in sorted(os.listdir(parent)):
        path = os.path.join(parent, entry)
        if not os.path.isdir(path) or os.path.islink(path):
            continue
        if entry.startswith(f".{name}.new-"):
            fresh.append(path)
        elif entry.startswith(f".{name}.old-"):
            aside.append(path)
    if aside and not os.path.exists(directory):
        # Stopped between the two renames of a swap: newest first, put back.
        aside.sort(key=os.path.getmtime)
        restored = aside.pop()
        os.rename(restored, directory)
        print(f"licences: put back {directory} from {os.path.basename(restored)}, left by an earlier run stopped while it swapped", file=sys.stderr)
    for path in fresh + aside:
        shutil.rmtree(path, ignore_errors=True)
        print(f"licences: removed {path}, left by an earlier run that was stopped", file=sys.stderr)
    return descriptor


def start_collection(directory, lock):
    """A fresh directory beside `directory` to collect into, so that the earlier collection stays whole until the new one is; and the lock, taken now if the parent did not exist when `claim_collection` looked.

    A sibling, so that the swap at the end is a rename within one file system.
    `tempfile.mkdtemp` makes a directory of a name nothing else has.
    """
    parent = os.path.dirname(directory)
    os.makedirs(parent, exist_ok=True)
    if lock is None:
        lock = claim_collection(directory)
    staging = tempfile.mkdtemp(prefix=f".{os.path.basename(directory)}.new-", dir=parent)
    # mkdtemp makes the directory private (0700); the collection is a plain
    # directory like any other, so it gets what the umask gives a new one.
    # `os.umask` both sets and returns, so it is set back at once.
    mask = os.umask(0)
    os.umask(mask)
    os.chmod(staging, 0o777 & ~mask)
    return staging, lock


def finish_collection(staging, directory):
    """Put the finished collection in place of the earlier one: whole, or not at all.

    The earlier one is renamed aside first and removed only once the new one
    is in place; a crate dropped from the lock file leaves no text behind,
    since nothing of the earlier collection is kept.
    """
    # The two renames and the removal are not interrupted by a signal: one
    # that arrives meanwhile waits, and is handled once the swap is done, so
    # a stop leaves either the earlier collection or the new one in place.
    stopping = {signal.SIGINT, signal.SIGTERM, signal.SIGHUP}
    previous = signal.pthread_sigmask(signal.SIG_BLOCK, stopping)
    try:
        if os.path.exists(directory):
            aside = tempfile.mkdtemp(prefix=f".{os.path.basename(directory)}.old-", dir=os.path.dirname(directory))
            os.rmdir(aside)
            os.rename(directory, aside)
            os.rename(staging, directory)
            shutil.rmtree(aside)
        else:
            os.rename(staging, directory)
    finally:
        signal.pthread_sigmask(signal.SIG_SETMASK, previous)


def generator_stamp():
    """Which garden commit this file ran from, for the notice: `garden commit <hash>`, with uncommitted changes said."""
    here = os.path.dirname(os.path.abspath(__file__))
    commit = git_answer(here, "rev-parse", "--short=12", "HEAD")
    if commit is None:
        return "outside any git checkout of garden"
    stamp = f"garden commit {commit}"
    # Changes git tracks anywhere in garden, or this file not yet committed at all.
    tracked = git_answer(here, "status", "--porcelain", "--untracked-files=no")
    this_file = git_answer(here, "status", "--porcelain", "--", os.path.basename(__file__))
    if tracked or this_file:
        stamp += ", with uncommitted changes"
    return stamp


def stop_on_signal(number, frame):
    """A signal handler that ends the run as an exception would, so that `main`'s `finally` removes a half-made collection.

    Python's own handling of SIGTERM and SIGHUP ends the process at once,
    running no `finally`. The exit
    status is the shell's convention for a death by signal, 128 plus its number.

    **Every later stop is ignored from here on.** GNU `timeout` signals twice,
    the child and then its process group, and so does a double Ctrl-C; a second
    signal raised inside the clean-up would stop it halfway and leave part of
    the staging directory behind. The run is ending either way.
    """
    for stopping in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(stopping, signal.SIG_IGN)
    raise SystemExit(128 + number)


def main(argv=None):
    # SIGINT too, though Python would raise KeyboardInterrupt for it: through
    # the handler, a second Ctrl-C during the clean-up is ignored like the rest.
    signal.signal(signal.SIGINT, stop_on_signal)
    signal.signal(signal.SIGTERM, stop_on_signal)
    signal.signal(signal.SIGHUP, stop_on_signal)
    parser = argparse.ArgumentParser(description="What a firmware image carries of other people's work, and the licence texts that go with it.")
    parser.add_argument("crate", help="the crate's directory (where its Cargo.toml and Cargo.lock are)")
    parser.add_argument("--target", help="the image's target triple (default: the crate's [build] target)")
    parser.add_argument("--features", action="append", default=[], help="as cargo's, passed through (repeatable)")
    parser.add_argument("--no-default-features", action="store_true", help="as cargo's, passed through")
    parser.add_argument("--all-features", action="store_true", help="as cargo's, passed through")
    parser.add_argument("--image", action="append", default=[], help="the ELF released (repeatable; default: the crate's binaries in its target directory)")
    parser.add_argument("--idf", help="the ESP-IDF tree the image was built with (default: the one esp-idf-sys's build names, or $IDF_PATH)")
    parser.add_argument("--collect", metavar="DIRECTORY", help="also write the notice there as licences.md, beside the licence texts it names")
    options = parser.parse_args(argv)

    crate = os.path.abspath(options.crate)
    if not os.path.isfile(os.path.join(crate, "Cargo.toml")):
        cannot(f"there is no Cargo.toml in {options.crate}")
    if not os.path.isfile(os.path.join(crate, "Cargo.lock")):
        cannot(f"there is no Cargo.lock in {options.crate}: the notice describes a locked build")
    config = cargo_config(crate)
    target = options.target or target_of(config)
    features = feature_arguments(options)

    # A `--collect` directory this must not replace is refused now; nothing is
    # written to it until the notice is complete (see `start_collection`).
    collect = None
    collection_lock = None
    if options.collect:
        collect = os.path.abspath(options.collect)
        # Held until the process ends; see `claim_collection`.
        collection_lock = claim_collection(collect)
        check_collection(collect)

    data = metadata(crate, target, features)
    root_identifier = (data.get("resolve") or {}).get("root")
    if root_identifier is None:
        cannot("cargo metadata names no root package -- a workspace root has none; give a member's directory")
    packages = {package["id"]: package for package in data["packages"]}
    root = packages[root_identifier]
    by_name_and_version = {}
    for package in data["packages"]:
        by_name_and_version.setdefault((package["name"], package["version"]), []).append(package)

    linked_lines = crate_tree(crate, "normal,no-proc-macro", target, features)
    every_line = crate_tree(crate, "normal,build", target, features)
    linked = []
    local = []
    build_only = []
    linked_identifiers = set()
    for name, version, source in sorted(linked_lines):
        package = package_of(by_name_and_version, name, version, source)
        if package["id"] == root_identifier:
            continue
        linked_identifiers.add(package["id"])
        if package["source"] is None:
            local.append(package)
        else:
            linked.append(package)
    for name, version, source in sorted(every_line - linked_lines):
        package = package_of(by_name_and_version, name, version, source)
        if package["id"] == root_identifier or package["id"] in linked_identifiers:
            continue
        build_only.append(package)

    # The images, and whether they are this build's.
    profile = os.path.join(data["target_directory"], target, "release") if target else os.path.join(data["target_directory"], "release")
    binaries = []
    for item in root.get("targets", []):
        if "bin" in item.get("kind", []):
            binaries.append(item["name"])
    image_paths = []
    if options.image:
        for path in options.image:
            if not os.path.isfile(path):
                cannot(f"no image at {path}")
            image_paths.append(os.path.abspath(path))
    else:
        for binary in binaries:
            path = os.path.join(profile, binary)
            if os.path.isfile(path):
                image_paths.append(path)
    root_node = None
    for node in data["resolve"]["nodes"]:
        if node["id"] == root_identifier:
            root_node = node
    expected = set(root_node.get("features", [])) if root_node else set()
    confirmations = []
    for path in image_paths:
        binary = None
        for name in binaries:
            candidate = os.path.join(profile, name)
            if os.path.isfile(candidate) and os.path.samefile(candidate, path):
                binary = name
        if binary is None:
            confirmations.append(f"{os.path.basename(path)}, given by path (the features it was built with are not confirmed)")
            continue
        recorded = built_features(path, profile, root["name"], binary)
        if recorded is None:
            confirmations.append(f"{os.path.basename(path)} (its features not confirmed: cargo's record of it was not found)")
            continue
        if recorded != expected:
            cannot(f"{os.path.basename(path)} was built with features {sorted(recorded)}, not {sorted(expected)} -- build it with the release's options first, or pass the released image with --image")
        confirmations.append(f"{os.path.basename(path)} (built with these features, by cargo's record)")
    given_by_path = []
    for path in image_paths:
        in_profile = False
        for name in binaries:
            candidate = os.path.join(profile, name)
            if os.path.isfile(candidate) and os.path.samefile(candidate, path):
                in_profile = True
        if not in_profile:
            given_by_path.append(os.path.basename(path))

    # **The toolchain the image was built with is the one described.** The
    # standard library's crates are read from the crate's own toolchain's
    # rust-src, so an image whose `.comment` names another rustc -- a release
    # built before the toolchain moved -- would be described from the wrong
    # sources. Refused rather than described wrongly.
    crate_rustc = rustc_version_of(crate)
    if crate_rustc is None:
        cannot("rustc --version failed in the crate's directory")
    toolchain_notes = []
    for path in image_paths:
        built_with = image_rustc(path)
        if not built_with:
            toolchain_notes.append(f"{os.path.basename(path)} names no rustc in its .comment, so its toolchain is not confirmed")
            continue
        if crate_rustc not in built_with:
            cannot(f"{os.path.basename(path)} was built by rustc {', '.join(sorted(built_with))}, and the crate's toolchain is now rustc {crate_rustc} -- "
                   "the notice would describe another standard library. Build the image again, or run this where its toolchain is installed")
        toolchain_notes.append(f"{os.path.basename(path)} was built by rustc {crate_rustc}, the crate's toolchain now")

    # The header: what this was made from.
    lock = os.path.join(crate, "Cargo.lock")
    with open(lock, "rb") as file:
        lock_digest = hashlib.sha256(file.read()).hexdigest()[:16]
    commit = git_answer(crate, "rev-parse", "--short=12", "HEAD")
    lock_changes = git_answer(crate, "status", "--porcelain", "--", "Cargo.lock")
    tree_changes = git_answer(crate, "status", "--porcelain", "--untracked-files=no", "--", ".")
    if commit is None:
        made_from = "not in a git checkout"
    else:
        made_from = f"commit {commit}"
        if lock_changes:
            made_from += ", with Cargo.lock changed since"
        elif tree_changes:
            made_from += ", with other changes in the crate's directory"
    flags_text = " ".join(features) if features else "default features"
    repository = git_answer(crate, "rev-parse", "--show-toplevel")
    if repository is not None:
        made_from = f"{os.path.basename(repository)} {made_from}"

    # The images' symbols, read once: ESP-IDF's components and the standard
    # library's exceptions are both matched against them.
    images = []
    idf = None
    out_directory = None
    links_idf = any(package["name"] == "esp-idf-sys" for package in linked)
    if links_idf:
        if not image_paths:
            cannot("the image links esp-idf-sys and no built image was found -- build it first, or name it with --image")
        wanted = options.idf or os.environ.get("IDF_PATH")
        out_directory, idf = chosen_build(profile, wanted)
        build_directory = os.path.join(out_directory, "build")
        # **The ESP-IDF read is the one the image was built with.** The
        # application description in the image names its ESP-IDF version; a
        # tree of another version would match the image against components
        # it was not built from.
        tree_versions = idf_tree_versions(idf)
        for path in image_paths:
            built_with = image_idf_version(path)
            if built_with is None:
                toolchain_notes.append(f"{os.path.basename(path)} has no ESP-IDF application description, so its ESP-IDF version is not confirmed")
                continue
            if tree_versions and built_with not in tree_versions:
                cannot(f"{os.path.basename(path)} was built with ESP-IDF {built_with}, and the tree read is {', '.join(sorted(tree_versions))} ({idf}) -- "
                       "name the image's tree with --idf, or build the image again")
            toolchain_notes.append(f"{os.path.basename(path)} was built with ESP-IDF {built_with}, the tree read")
        for path in image_paths:
            images.append(Image(os.path.basename(path), path, build_directory, idf))
        bootloader_directory = os.path.join(build_directory, "bootloader")
        bootloader = os.path.join(bootloader_directory, "bootloader.elf")
        if os.path.isfile(os.path.join(bootloader_directory, "project_description.json")) and os.path.isfile(bootloader):
            images.append(Image("bootloader", bootloader, bootloader_directory, idf))
    else:
        for path in image_paths:
            images.append(PlainImage(os.path.basename(path), path))

    # Every refusal is behind us: from here the notice is made. With
    # `--collect` it is made in a fresh directory beside the one named, which
    # takes that one's place only once the notice is complete -- so a run that
    # stops, for whatever reason, leaves the earlier collection as it was.
    staging = None
    if collect:
        staging, collection_lock = start_collection(collect, collection_lock)
    try:
        notice = Notice(staging)
        notice.section("header")
        notice.add(f"# Licences: {root['name']} {root['version']}")
        notice.add()
        notice.add(f"What an image of `{root['name']}` built for `{target or 'the host'}` with {flags_text} carries of other people's work, and the texts that go with it. "
                   f"Generated by garden's tools/licences.py, at {generator_stamp()}.")
        notice.add()
        notice.add(f"- Made from: {made_from}; Cargo.lock sha256 {lock_digest}.")
        if image_paths:
            notice.add(f"- Images: {'; '.join(confirmations)}.")
            notice.add(f"- Toolchain: {'; '.join(toolchain_notes)}.")
        else:
            notice.add("- Images: none found, so nothing was matched against an image.")
        if given_by_path:
            notice.add(f"- **Given by path: {', '.join(given_by_path)}.** The crate list, the lock file and the ESP-IDF component match in this notice are this checkout's and this build's as they are now; "
                       "they describe the image only if it was built from them. Its rustc and its ESP-IDF version were compared with them (above); nothing else of the image could be, so a crate or a component that changed since it was built would not show here.")
        notice.add()

        # Written in the order the facts are found -- the standard library and
        # ESP-IDF collect the Apache-2.0 text the crates' section points at --
        # and put in reading order when the text is made, below.
        notice.section("rust")
        standard_library_section(notice, crate, config, target, images)
        if links_idf:
            notice.section("esp-idf")
            esp_idf_section(notice, images, idf, out_directory)
        notice.section("crates")
        rust_crates_section(notice, linked)
        notice.section("own")
        project_section(notice, local)
        notice.section("build")
        build_only_section(notice, build_only)

        if notice.flags:
            notice.section("flagged")
            notice.add("## Flagged")
            notice.add()
            for what, why in notice.flags:
                notice.add(f"- {what}: {why}")
            notice.add()

        text = notice.text(("header", "crates", "own", "rust", "esp-idf", "build", "flagged"))
        if staging:
            with open(os.path.join(staging, "licences.md"), "w", encoding="utf-8") as file:
                file.write(text)
            finish_collection(staging, collect)
            staging = None
    finally:
        # Anything that stopped the notice half made: the fresh directory
        # goes, and the earlier collection was never touched.
        if staging is not None:
            shutil.rmtree(staging, ignore_errors=True)
    sys.stdout.write(text)

    if notice.flags:
        print(f"\nlicences: {len(notice.flags)} thing(s) to look at:", file=sys.stderr)
        for what, why in notice.flags:
            print(f"  {what}: {why}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
