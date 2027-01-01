# garden project, Copyright (c) 2026, 2027 Leonid Moiseichuk under MIT License

"""Draw a project's wiring from its page, doc/pinmap.md.

The page is the only copy of the project's pins and wires. The drawings are views of it, made again
whenever it changes: never edit one, change the page and run the project's own tools/wiring.py. That
small file holds what the page does not, how the parts look and where they stand, and leaves the rest
to this one, which it loads from its `garden` submodule by its path (garden's readme):

    HOST = wiring.computer("HOST", "the computer, or a USB charger")
    C6 = wiring.supermini("C6", "ESP32-C6")
    SENSOR = wiring.module("SENSOR", ("VCC", "GND", "SCL", "SDA"), "what it measures")

    BENCH = wiring.Layout({HOST: (40, 20, 0), C6: (40, 140, 0), SENSOR: (420, 180, 180)}, (620, 530))

    if __name__ == "__main__":
        wiring.main(__file__, "my_project", BENCH)

It writes SVG only and prints each file with the counts its caption gives. Python 3 standard library
only.

What it reads
-------------
- Every table with the columns from, to and colour: one row a wire, each end written PART.PAD, the
  wire belonging to the section (## heading) of its table.
- The table with the columns pin, use and goes to under "## The C6's pins": the pins of that board. It
  has to name every pad a pin's wires reach and nothing else, and every pin a wire reaches, 3V3 and GND
  aside, needs its row; the tool stops where they differ. Where no wire reaches a pin, as with a
  button on the board itself, the cell says so in words.
- The sentence that starts "Colours:", for the legend.
- The pictures the page embeds: the one above the first section is the whole drawing, and one inside a
  section is that section's, with the rest faded.

A wire to a part or a pad that the project's file does not know stops the tool and names the page's
line.

A project that is built in several ways
---------------------------------------
gives a layout for each, with a title. The whole drawing has all of them, each in a frame, and a wire is
drawn in every one that has both its pads. So two parts may share a reference, such as two displays of
which a device has one, and a wire that both have is one row of the page. A section's drawing shows
each of its wires once: a layout that would only repeat what the ones before it show is left out.

What each of them can have besides, such as one of several modules, needs no layout for every pair: an
`addition` is a layout of its own with the board and what can be wired to it.

How the wires find their way
----------------------------
Every pad sits on a grid point. Each wire is routed in turn with A*, a shortest-path search that also
charges for bends, for crossing another wire and for running right beside one, so wires come out
straight, cross rarely and never lie on top of each other. Which wire goes first changes what the later
ones can do, so a few orders are tried, the most crossed wires are routed again with the others in
place, and the tidiest result is drawn; a fixed seed makes every run draw the same. The tool then checks
its drawing and warns of lettering that touches lettering or a wire, and of a wire through a part.
"""

import argparse
import heapq
import itertools
import math
import os
import random
import re
import sys

# ---------------------------------------------------------------------------
# Sizes and colours

GRID = 10                        # px between two routing lanes; every pad sits on a grid point
STUB = 2.4 * GRID                # px from a part's edge to where the wires of its pins end
SMALL = 9.5                      # px, the lettering of most pads, and the words under a part's name
FONT = "DejaVu Sans, Verdana, Arial, sans-serif"
FADED = 0.18                     # opacity of what a section's drawing leaves out
MARGIN = 40                      # px from a drawing's edge to its title, legend and caption
HEAD = 80                        # px above the parts, for the title and one line under it
LINE, PROSE = 16, 11.5           # px, a line of prose above or below the parts, and its lettering
STRIP = 34                       # px at the top of a layout that has a title, kept clear for it

# The page's colour words, each drawn as a core line over a slightly wider casing, which keeps a
# wire visible where it crosses another; a white wire gets a grey casing to show on the page.
WIRE_COLOURS = {
    "red": ("#d0312d", "#ffffff"),
    "black": ("#1b1b1b", "#ffffff"),
    "yellow": ("#e0a800", "#ffffff"),
    "blue": ("#1f66d1", "#ffffff"),
    "purple": ("#8e44ad", "#ffffff"),
    "orange": ("#f07800", "#ffffff"),
    "brown": ("#8b5a2b", "#ffffff"),
    "green": ("#2e9e44", "#ffffff"),
    "grey": ("#8c8c8c", "#ffffff"),
    "white": ("#ffffff", "#6f6f6f"),
}
THIN, SUPPLY, CABLE = 2.6, 3.2, 5.0      # px, stroke widths

GOLD = "#c9a227"
GOLD_DARK = "#8f7420"
METAL = "#8c8c8c"
SILK = "#f2f2f2"                 # lettering on a dark board
SILK_DIM = "#c9d1e6"
INK = "#1d1d1f"
MUTED = "#5b6168"
OUTLINE = "#c9ced4"              # around a layout that has others beside it

# What the search charges, in lanes: a step, a bend, crossing a wire, running beside one, a lane
# next to a part, and sharing a lane, the last resort.
STEP, BEND, CROSS, ALONGSIDE, NEAR, CLOSED = 1.0, 5.0, 10.0, 1.2, 1.0, 400.0

DIRECTIONS = ((0, -1), (1, 0), (0, 1), (-1, 0))    # north, east, south, west

SUPPLY_PINS = ("3V3", "GND")     # a board's own, which need no row in the table of its pins


# ---------------------------------------------------------------------------
# What a project's file describes: its parts, and where they stand

class Part:
    """One part: its reference, as the page writes it; its look, a function of the part and its place
    that returns a Sketch; its pads in their printed order, one list an edge; and a few words of
    lettering. The pads' names are the ones the page writes; `prints` holds what the part itself
    prints beside a pad, where that is not the pad's name. `board` is set for a board whose pins the
    page has a table of."""

    def __init__(self, ref, look, edges, words="", prints=None, board=False):
        self.ref = ref
        self.look = look
        self.edges = [list(edge) for edge in edges]
        self.words = words
        self.prints = prints or {}
        self.board = board

    def pads(self):
        return [name for edge in self.edges for name in edge]


class Layout:
    """Where the parts stand: for each the x and y of its upper left corner, in px and on the grid,
    and its turn in degrees, clockwise by quarters. `size` is the room for the parts and the wires
    between them, on the grid too. The title is for a project that has more than one layout. An
    `addition` is not a way to build it: it shows what the others can have besides."""

    def __init__(self, places, size, title="", addition=False):
        self.places = places
        self.size = size
        self.title = title
        self.addition = addition
        refs = [part.ref for part in places]
        if len(set(refs)) < len(refs):
            raise ValueError(f"a reference stands twice in one layout: {', '.join(refs)}")
        corners = {part.ref: place[:2] for part, place in places.items()}
        for what, (x, y) in {**corners, "the size": size}.items():
            if x % GRID or y % GRID:
                raise ValueError(f"{what} is not on the grid of {GRID} px: {x}, {y}")

    def has(self, end):
        """Whether an end of a wire, PART.PAD, is in this layout."""
        ref, pad = end.split(".", 1)
        return any(part.ref == ref and pad in part.pads() for part in self.places)


# ---------------------------------------------------------------------------
# Reading the page

PICTURE = re.compile(r"!\[[^\]]*\]\((wiring[A-Za-z0-9_]*\.svg)\)")
END = re.compile(r"([A-Za-z0-9_]+)\.(.+)")                    # PART.PAD
PINS_OF = re.compile(r"The ([A-Za-z0-9_]+)['’]s pins")        # the heading over a board's table


def refuse(message):
    """Stop with a message for the person editing the page; nothing is written."""
    sys.exit("wiring.py: " + message)


def split_cells(line):
    """'| a | b |' -> ['a', 'b']; a backslash-escaped pipe stays inside its cell."""
    text = line.strip()
    if text.startswith("|"):
        text = text[1:]
    if text.endswith("|") and not text.endswith("\\|"):
        text = text[:-1]
    return [cell.strip().replace("\\|", "|") for cell in re.split(r"(?<!\\)\|", text)]


def read_tables(text):
    """Every markdown table of the page, with the level-2 section it sits in.

    A row is a dict keyed by the lower-cased column names, plus '_line', its
    line number in the page, for messages."""
    tables = []
    section = ""
    lines = text.splitlines()
    rule = re.compile(r"^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)*\|?\s*$")
    index = 0
    while index < len(lines):
        line = lines[index]
        heading = re.match(r"^##\s+(.*?)\s*$", line)       # '##' and not '###'
        if heading:
            section = heading.group(1)
        if line.lstrip().startswith("|") and index + 1 < len(lines) and rule.match(lines[index + 1]):
            headers = [cell.lower() for cell in split_cells(line)]
            table = {"section": section, "headers": headers, "rows": [], "line": index + 1}
            index += 2
            while index < len(lines) and lines[index].lstrip().startswith("|"):
                row = dict.fromkeys(headers, "")        # a cell that is missing counts as empty
                row.update(zip(headers, split_cells(lines[index])))
                row["_line"] = index + 1
                table["rows"].append(row)
                index += 1
            tables.append(table)
            continue
        index += 1
    return tables


def colour_meanings(page):
    """What each colour stands for, read from the page's sentence that starts 'Colours:'."""
    prose = " ".join(page.split())
    names = "|".join(WIRE_COLOURS)
    sentence = re.search(r"Colours:\s*(.*?)(?:\.\s|\.$)", prose)
    if not sentence:
        return {}
    # A meaning runs to the next colour's "for", so it may hold a comma of its own.
    pattern = rf"\b({names}) for (.+?)(?=,? and (?:{names}) for |, (?:{names}) for |;|$)"
    return {colour: meaning.strip() for colour, meaning in re.findall(pattern, sentence.group(1))}


class Connection:
    """One row of a connections table: a wire from one pad to another."""

    def __init__(self, index, row, section):
        self.index = index                      # the row's place among all the page's rows
        self.line = row["_line"]
        self.section = section
        self.start = row["from"].strip()
        self.end = row["to"].strip()
        self.colour = row["colour"].strip().lower()
        if self.colour == "grey":
            self.width = CABLE
        elif self.colour in ("red", "black"):
            self.width = SUPPLY
        else:
            self.width = THIN

    def __str__(self):
        return f"{self.start} - {self.end} (line {self.line})"


class Page:
    """The wiring page, read, and checked against the parts that the project's file describes."""

    def __init__(self, path, layouts):
        self.name = os.path.basename(path)
        try:
            with open(path, encoding="utf-8") as handle:
                text = handle.read()
        except OSError as error:
            refuse(f"cannot read {path}: {error}")
        tables = read_tables(text)
        self.connections = []
        for table in tables:
            if all(column in table["headers"] for column in ("from", "to", "colour")):
                self.take_connections(table, layouts)
        if not self.connections:
            refuse(f"{self.name} has no connections table (columns from, to, colour)")
        self.check_boards(tables, {part.ref for layout in layouts for part in layout.places if part.board})
        self.meanings = colour_meanings(text)
        self.pictures = {}                      # section -> file; '' above the first section
        self.take_pictures(text)

    def refuse(self, line, message):
        refuse(f"{self.name} line {line}: {message}")

    def take_connections(self, table, layouts):
        pads = {}                               # reference -> the pads of every part that has it
        for layout in layouts:
            for part in layout.places:
                pads.setdefault(part.ref, {}).update(dict.fromkeys(part.pads()))
        if not table["section"]:
            self.refuse(table["line"], "a connections table above the first section belongs to no section")
        for row in table["rows"]:
            connection = Connection(len(self.connections), row, table["section"])
            if connection.colour not in WIRE_COLOURS:
                self.refuse(connection.line, f"the colour '{row['colour']}' is not one the drawing knows "
                                             f"({', '.join(WIRE_COLOURS)})")
            for end in (connection.start, connection.end):
                match = END.fullmatch(end)
                if not match:
                    self.refuse(connection.line, f"'{end}' is not written PART.PAD")
                ref, pad = match.groups()
                if ref not in pads:
                    self.refuse(connection.line, f"{end} names the part {ref}, which tools/wiring.py does not "
                                                 f"know (it knows {', '.join(pads)})")
                if pad not in pads[ref]:
                    self.refuse(connection.line, f"{end} names the pad {pad}, which {ref} does not have "
                                                 f"(its pads: {', '.join(pads[ref])})")
            if not any(layout.has(connection.start) and layout.has(connection.end) for layout in layouts):
                self.refuse(connection.line, f"no layout has both {connection.start} and {connection.end}")
            self.connections.append(connection)

    def check_boards(self, tables, boards):
        """Every board's table of pins against the connections."""
        pins = {}                               # the board's reference -> its rows
        for table in tables:
            if not all(column in table["headers"] for column in ("pin", "use", "goes to")):
                continue
            heading = PINS_OF.fullmatch(table["section"])
            if not heading or heading.group(1) not in boards:
                known = ", ".join(sorted(boards)) or "there is none"
                self.refuse(table["line"], f'a table of pins under "## {table["section"]}": the heading has to name '
                                           f"one of the boards ({known}), as in \"## The C6's pins\"")
            pins.setdefault(heading.group(1), []).extend(table["rows"])
        for board in sorted(boards):
            if board not in pins:
                refuse(f"{self.name} has no table of the {board}'s pins (columns pin, use, goes to)")
            self.check_pins(board, pins[board])

    def check_pins(self, board, rows):
        """The table of a board's pins and the connections tables are two views of one set of wires:
        each pin's row must name every pad its wires reach and nothing else, and each wire to one of
        its pins, but for its 3V3 and GND, must have its row."""
        listed = {}
        for row in rows:
            pin = row["pin"].strip()
            if pin in listed:
                self.refuse(row["_line"], f"the pin {pin} has two rows")
            listed[pin] = row
        reached = {}
        for connection in self.connections:
            for here, there in ((connection.start, connection.end), (connection.end, connection.start)):
                ref, pad = here.split(".", 1)
                if ref == board and pad not in SUPPLY_PINS:
                    reached.setdefault(pad, []).append((connection, there))
        for pin, row in listed.items():
            targets = sorted(target.strip() for target in row["goes to"].split(",") if target.strip())
            found = sorted(there for _, there in reached.get(pin, []))
            if not found and not any(END.fullmatch(target) for target in targets):
                continue                        # no wire, and the cell says what is there in words
            if targets != found:
                self.refuse(row["_line"], f"{board}.{pin} goes to {', '.join(targets)} here, but its wires go "
                                          f"to {', '.join(found) or 'nothing'}")
        for pin, ends in reached.items():
            if pin not in listed:
                self.refuse(ends[0][0].line, f"{board}.{pin} has a wire but no row in the table of the "
                                             f"{board}'s pins")

    def take_pictures(self, text):
        wired = {connection.section for connection in self.connections}
        section = ""
        for line_number, line in enumerate(text.splitlines(), 1):
            heading = re.match(r"^##\s+(.*?)\s*$", line)
            if heading:
                section = heading.group(1)
            for name in PICTURE.findall(line):
                if section and section not in wired:
                    self.refuse(line_number, f'"## {section}" embeds {name} but has no connections table')
                if self.pictures.get(section, name) != name:
                    where = f'under "## {section}"' if section else "above the first section"
                    self.refuse(line_number, f"two drawings {where}, {self.pictures[section]} and {name}")
                if name in self.pictures.values() and self.pictures.get(section) != name:
                    self.refuse(line_number, f"{name} is embedded in two sections")
                self.pictures[section] = name


# ---------------------------------------------------------------------------
# Measuring text
#
# An SVG names its fonts and does not carry them, so the width of a label depends on the font the
# viewer has. These are the advance widths of DejaVu Sans, in 1/2048 of the font size: about as
# wide as Verdana and wider than Arial, so lettering that fits here fits in a browser too.

WIDTH_CHARACTERS = (" !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ"
                    "[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~µΩ°±·–—→×²≈−")
WIDTH_REGULAR = (
    651, 821, 942, 1716, 1303, 1946, 1597, 563, 799, 799, 1024, 1716, 651, 739, 651, 690,
    1303, 1303, 1303, 1303, 1303, 1303, 1303, 1303, 1303, 1303, 690, 690, 1716, 1716, 1716,
    1087, 2048, 1401, 1405, 1430, 1577, 1294, 1178, 1587, 1540, 604, 604, 1343, 1141, 1767,
    1532, 1612, 1235, 1612, 1423, 1300, 1251, 1499, 1401, 2025, 1403, 1251, 1403, 799, 690,
    799, 1716, 1024, 1024, 1255, 1300, 1126, 1300, 1260, 721, 1300, 1298, 569, 569, 1186,
    569, 1995, 1298, 1253, 1300, 1300, 842, 1067, 803, 1298, 1212, 1675, 1212, 1212, 1075,
    1303, 690, 1303, 1716, 1303, 1565, 1024, 1716, 651, 1024, 2048, 1716, 1716, 821, 1716, 1716)
WIDTH_BOLD = (
    713, 934, 1067, 1716, 1425, 2052, 1786, 627, 936, 936, 1071, 1716, 778, 850, 778, 748,
    1425, 1425, 1425, 1425, 1425, 1425, 1425, 1425, 1425, 1425, 819, 819, 1716, 1716, 1716,
    1188, 2048, 1585, 1561, 1503, 1700, 1399, 1399, 1681, 1714, 762, 762, 1587, 1305, 2038,
    1714, 1741, 1501, 1741, 1577, 1475, 1397, 1663, 1585, 2259, 1579, 1483, 1485, 936, 748,
    936, 1716, 1024, 1024, 1382, 1466, 1214, 1466, 1389, 891, 1466, 1458, 702, 702, 1362,
    702, 2134, 1458, 1407, 1466, 1466, 1010, 1219, 979, 1458, 1335, 1892, 1321, 1335, 1192,
    1458, 748, 1458, 1716, 1507, 1741, 1024, 1716, 778, 1024, 2048, 1716, 1716, 897, 1716, 1716)
REGULAR_WIDTHS = dict(zip(WIDTH_CHARACTERS, WIDTH_REGULAR))
BOLD_WIDTHS = dict(zip(WIDTH_CHARACTERS, WIDTH_BOLD))


def text_width(text, size, bold=False):
    """Width in px of one line of text at a font size in px."""
    table = BOLD_WIDTHS if bold else REGULAR_WIDTHS
    units = 0
    for character in text:
        units += table.get(character, 1600)     # anything unlisted: as wide as a capital
    return units * size / 2048.0


def text_box(x, y, text, size, bold=False, vertical=False):
    """The rectangle that a line of text with its middle at (x, y) covers."""
    width, height = text_width(text, size, bold), size * 1.2
    if vertical:
        width, height = height, width
    return (x - width / 2, y - height / 2, x + width / 2, y + height / 2)


def broken(text, width):
    """Prose in as many lines as it takes to stay within a width."""
    lines = []
    for word in text.split(" "):
        if lines and text_width(f"{lines[-1]} {word}", PROSE) <= width:
            lines[-1] += " " + word
        else:
            lines.append(word)
    return lines


# ---------------------------------------------------------------------------
# Writing SVG

def escape(text):
    return (str(text).replace("&", "&amp;").replace("<", "&lt;")
            .replace(">", "&gt;").replace('"', "&quot;"))


def number(value):
    """At most two decimals and no trailing zeros, so the file stays small and stable."""
    text = f"{value:.2f}".rstrip("0").rstrip(".")
    return "0" if text in ("", "-0") else text


def svg_text(x, y, text, size, fill=INK, weight="normal", anchor="middle", vertical=False,
             italic=False, halo=False):
    """One line of text whose middle line passes through y; vertical text reads upwards.

    A halo is a white outline painted under the letters, so they stay legible
    where a faint line runs behind them."""
    baseline = y + size * 0.35
    attributes = [f'x="{number(x)}"', f'y="{number(baseline)}"', f'font-size="{number(size)}"',
                  f'fill="{fill}"']
    if weight != "normal":
        attributes.append(f'font-weight="{weight}"')
    if anchor != "start":
        attributes.append(f'text-anchor="{anchor}"')
    if italic:
        attributes.append('font-style="italic"')
    if halo:
        attributes.append('stroke="#ffffff" stroke-width="3" stroke-linejoin="round" '
                          'paint-order="stroke"')
    if vertical:
        attributes.append(f'transform="rotate(-90 {number(x)} {number(y)})"')
    return f"<text {' '.join(attributes)}>{escape(text)}</text>"


def svg_polyline(points, colour, width, dash=None, cap="round"):
    text = " ".join(f"{number(x)},{number(y)}" for x, y in points)
    extra = f' stroke-dasharray="{dash}"' if dash else ""
    return (f'<polyline points="{text}" fill="none" stroke="{colour}" stroke-width="{number(width)}" '
            f'stroke-linecap="{cap}" stroke-linejoin="round"{extra}/>')


def svg_polygon(points, fill, stroke="none", width=0.0):
    text = " ".join(f"{number(x)},{number(y)}" for x, y in points)
    extra = f' stroke="{stroke}" stroke-width="{number(width)}"' if stroke != "none" else ""
    return f'<polygon points="{text}" fill="{fill}"{extra}/>'


def svg_rect(rect, fill, stroke="none", width=0.0, radius=0.0, dash=None):
    x0, y0, x1, y1 = rect
    extra = ""
    if radius:
        extra += f' rx="{number(radius)}"'
    if stroke != "none":
        extra += f' stroke="{stroke}" stroke-width="{number(width)}"'
    if dash:
        extra += f' stroke-dasharray="{dash}"'
    return (f'<rect x="{number(x0)}" y="{number(y0)}" width="{number(x1 - x0)}" '
            f'height="{number(y1 - y0)}" fill="{fill}"{extra}/>')


def svg_circle(x, y, radius, fill, stroke="none", width=0.0, dash=None):
    extra = ""
    if stroke != "none":
        extra += f' stroke="{stroke}" stroke-width="{number(width)}"'
    if dash:
        extra += f' stroke-dasharray="{dash}"'
    return f'<circle cx="{number(x)}" cy="{number(y)}" r="{number(radius)}" fill="{fill}"{extra}/>'


def overlaps(first, second):
    return not (first[2] <= second[0] or second[2] <= first[0] or
                first[3] <= second[1] or second[3] <= first[1])


def grow(rect, margin):
    return (rect[0] - margin, rect[1] - margin, rect[2] + margin, rect[3] + margin)


# ---------------------------------------------------------------------------
# Drawing a part
#
# Every part is drawn in its own coordinates (u to the right, v down) and then turned by a multiple of
# 90 degrees and moved to its place by a Frame. Lettering stays upright whatever the turn.

class Frame:
    def __init__(self, x, y, width, height, turn):
        if turn % 90:
            raise ValueError("parts turn in quarter turns")
        self.x, self.y = x, y
        self.width, self.height = width, height
        self.turn = turn % 360

    def size(self):
        """Width and height as it stands in the drawing."""
        if self.turn in (90, 270):
            return self.height, self.width
        return self.width, self.height

    def point(self, u, v):
        """A point of the part in the drawing; turns are clockwise."""
        if self.turn == 0:
            return self.x + u, self.y + v
        if self.turn == 90:
            return self.x + self.height - v, self.y + u
        if self.turn == 180:
            return self.x + self.width - u, self.y + self.height - v
        return self.x + v, self.y + self.width - u

    def rect(self, u0, v0, u1, v1):
        ax, ay = self.point(u0, v0)
        bx, by = self.point(u1, v1)
        return (min(ax, bx), min(ay, by), max(ax, bx), max(ay, by))

    def side(self, side):
        order = "NESW"
        return order[(order.index(side) + self.turn // 90) % 4]


class Pad:
    def __init__(self, ref, name, x, y, side):
        self.ref = ref
        self.name = name
        self.x, self.y = x, y           # a grid point just outside the part, where wires end
        self.side = side                # the side of the part it is on, in the drawing
        self.wires = []


class Sketch:
    """One part's drawing, with what the router and the checks must avoid. `place` is the x and y of its
    upper left corner and its turn; width and height are the part's own, before it is turned."""

    def __init__(self, part, place, width, height):
        self.part = part
        self.width, self.height = width, height
        self.frame = Frame(place[0], place[1], width, height, place[2])
        self.elements = []          # SVG, drawn under the wires
        self.bodies = []            # rects closed to wires
        self.letters = []           # rects of lettering, closed to wires
        self.lettering = []         # (rect, text) of every piece of lettering, for the checks
        self.captions = []          # rects of the lettering outside the part, for the checks
        self.one_way = []           # (rect, 'vertical' or 'horizontal'): the only way wires run there
        self.pads = {}
        self.holes = {}             # a supply line: name -> its holes, each good for one wire

    def caption(self, side, lines, gap=5):
        """Lines of lettering, each (text, size, colour, weight), just outside the part: above it, to
        its right, below it or to its left (N, E, S, W), whichever way it is turned."""
        width, height = self.frame.size()
        x0, y0 = self.frame.x, self.frame.y
        x1, y1 = x0 + width, y0 + height
        widths = [text_width(text, size, weight == "bold") for text, size, _, weight in lines]
        heights = [size * 1.25 for _, size, _, _ in lines]
        block_width, block_height = max(widths), sum(heights)
        if side == "N":
            cx, top = (x0 + x1) / 2, y0 - gap - block_height
        elif side == "S":
            cx, top = (x0 + x1) / 2, y1 + gap
        elif side == "W":
            cx, top = x0 - gap - block_width / 2, (y0 + y1) / 2 - block_height / 2
        else:
            cx, top = x1 + gap + block_width / 2, (y0 + y1) / 2 - block_height / 2
        for (text, size, fill, weight), line_height in zip(lines, heights):
            self.write_at(cx, top + line_height / 2, text, size, fill, weight, halo=True)
            top += line_height

    def name(self, side="N", size=13, gap=5):
        """The part's reference and its words, beside it."""
        lines = [(self.part.ref, size, INK, "bold"), (self.part.words, SMALL, MUTED, "normal")]
        self.caption(side, [line for line in lines if line[0]], gap)

    def box(self, u0, v0, u1, v1, fill, stroke="none", width=0.0, radius=0.0, body=False,
            dash=None):
        rect = self.frame.rect(u0, v0, u1, v1)
        self.elements.append(svg_rect(rect, fill, stroke, width, radius, dash))
        if body:
            self.bodies.append(rect)
        return rect

    def disc(self, u, v, radius, fill, stroke="none", width=0.0):
        x, y = self.frame.point(u, v)
        self.elements.append(svg_circle(x, y, radius, fill, stroke, width))

    def line(self, points, colour, width, dash=None, cap="round"):
        self.elements.append(svg_polyline([self.frame.point(u, v) for u, v in points], colour, width, dash, cap))

    def polygon(self, points, fill, stroke="none", width=0.0):
        self.elements.append(svg_polygon([self.frame.point(u, v) for u, v in points], fill, stroke, width))

    def write(self, u, v, text, size, fill=INK, weight="normal", vertical=False, keep_clear=True,
              italic=False):
        """Centred lettering at a point of the part; it stays upright in the drawing."""
        x, y = self.frame.point(u, v)
        self.write_at(x, y, text, size, fill, weight, vertical, keep_clear, italic)

    def write_at(self, x, y, text, size, fill=INK, weight="normal", vertical=False,
                 keep_clear=True, italic=False, halo=False):
        self.elements.append(svg_text(x, y, text, size, fill, weight, "middle", vertical, italic,
                                      halo))
        box = text_box(x, y, text, size, weight == "bold", vertical)
        self.lettering.append((box, text))
        if halo:
            self.captions.append(box)
        if keep_clear:
            self.letters.append(grow(box, 1.0))

    def pad(self, name, u, v, side, pin_from=None, colour=GOLD, label=None, label_at=None,
            label_fill=SILK, label_size=SMALL, pitch=2 * GRID, vertical=None):
        """A pad whose wires end at (u, v), a grid point just outside the part.

        pin_from, a point on the part's edge, draws the pin out to that point. The
        pad's name, printed at label_at, turns to read upwards when the pads run
        along a horizontal edge too close together for it to lie flat."""
        x, y = self.frame.point(u, v)
        if pin_from is not None:
            self.line([pin_from, (u, v)], colour, 5, cap="butt")
        drawn_side = self.frame.side(side)
        pad = Pad(self.part.ref, name, int(round(x)), int(round(y)), drawn_side)
        self.pads[name] = pad
        if label is not None and label_at is not None:
            if vertical is None:
                vertical = drawn_side in "NS" and text_width(label, label_size) > pitch - 3
            self.write(label_at[0], label_at[1], label, label_size, label_fill, keep_clear=False,
                       vertical=vertical)
        return pad

    def legs(self, u0, v0, u1, v1):
        """The strip where a row of pins stands out of the part, closed to wires: one across it
        would seem to touch every pin it passes."""
        self.bodies.append(self.frame.rect(u0, v0, u1, v1))

    def row(self, side, names, first=3, hole=3.8, text=6.6, size=SMALL, square=False):
        """A row of pins down the left or the right edge, W or E, three lanes apart, each with its
        name as the part prints it. `first` is how many lanes the first pin is below the top; `hole`
        and `text` are how many the pins' holes and the middle of their names are inward from where
        the wires end. `square` draws pads in place of round holes."""
        g = GRID

        def inward(lanes):
            return lanes * g if side == "W" else self.width - lanes * g

        u = inward(hole)
        for index, name in enumerate(names):
            v = (first + 3 * index) * g
            if square:
                self.box(u - 0.6 * g, v - 0.6 * g, u + 0.6 * g, v + 0.6 * g, GOLD, GOLD_DARK, 1)
            else:
                self.disc(u, v, 0.62 * g, GOLD, GOLD_DARK, 1)
            self.pad(name, inward(0), v, side, pin_from=(u, v), label=self.part.prints.get(name, name),
                     label_at=(inward(text), v), label_size=size, pitch=3 * g)
        self.legs(inward(0.6), (first - 1) * g, inward(STUB / g), (first + 3 * len(names) - 2) * g)

    def all_pads(self):
        return list(self.pads.values()) + [hole for row in self.holes.values() for hole in row]


# ---------------------------------------------------------------------------
# Parts that several projects have
#
# Each function makes a part, with its pads and its look. A project draws a part that only it has in
# the same way: a function of the part and its place that returns a Sketch.

# The pins of the SuperMini boards with their USB-C socket up: down the left edge, then down the right.
SUPERMINI_PINS = {
    "ESP32-C3": (("GPIO5", "GPIO6", "GPIO7", "GPIO8", "GPIO9", "GPIO10", "GPIO20", "GPIO21"),
                 ("5V", "GND", "3V3", "GPIO4", "GPIO3", "GPIO2", "GPIO1", "GPIO0")),
    "ESP32-C6": (("GPIO16", "GPIO17", "GPIO0", "GPIO1", "GPIO2", "GPIO3", "GPIO4", "GPIO5", "GPIO6", "GPIO7"),
                 ("5V", "GND", "3V3", "GPIO20", "GPIO19", "GPIO18", "GPIO15", "GPIO14", "GPIO9", "GPIO8")),
}
# The boards print a GPIO's number alone, and these in their own way.
SUPERMINI_PRINTS = {
    "ESP32-C3": {"GND": "G", "3V3": "3.3"},
    "ESP32-C6": {"GPIO16": "TX", "GPIO17": "RX"},
}


def supermini(ref, chip):
    """An ESP32 SuperMini board from above with its USB-C socket up: the pins down both edges with the
    names it prints, BOOT and RST under the socket, the chip on its corner, the antenna at the far
    end. The C6's holes 12, 13, 21, 22 and 23 inside the board are left out: they have no pins."""
    left, right = SUPERMINI_PINS[chip]
    prints = {name: name[4:] for name in left + right if name.startswith("GPIO")}
    prints.update(SUPERMINI_PRINTS[chip])

    def look(part, place):
        g = GRID
        width, height = 28 * g, (3 * len(left) + 6) * g
        sketch = Sketch(part, place, width, height)
        sketch.box(STUB, 1.6 * g, width - STUB, height - g, "#1f2a44", "#0d1322", 1.4, 6, body=True)
        for side, names in (("W", left), ("E", right)):
            sketch.row(side, names, first=5, hole=3.6, text=6.2, size=11)
        middle = width / 2
        sketch.box(middle - 3.6 * g, 0.6 * g, middle + 3.6 * g, 7 * g, "#c3c8cd", "#7d848b", 1.2, 5,
                   body=True)
        sketch.pad("USB", middle, 0, "N", pin_from=(middle, 0.6 * g), colour=METAL)
        for u, name in ((middle - 4.2 * g, "BOOT"), (middle + 4.2 * g, "RST")):
            sketch.box(u - 1.7 * g, 9 * g, u + 1.7 * g, 11.6 * g, "#aeb4ba", "#5b6168", 0.8, 2)
            sketch.disc(u, 10.3 * g, 0.75 * g, "#3a3f45")
            sketch.write(u, 12.6 * g, name, 7, SILK_DIM, keep_clear=False)
        # The chip sits between the buttons and the board's name, as large as the shorter board allows.
        centre, chip_half = height / 2 + g, min(3.9 * g, height / 2 - 11.8 * g)
        sketch.polygon([(middle, centre - chip_half), (middle + chip_half, centre), (middle, centre + chip_half),
                        (middle - chip_half, centre)], "#0c0d0f", "#5b6168", 1)
        sketch.write(middle, centre, part.words, 9, SILK, "bold", keep_clear=False)
        sketch.box(middle - 4 * g, height - 4.6 * g, middle + 4 * g, height - 2.2 * g, "#d0453a", "#e9d9b0", 2, 1)
        sketch.write(middle, height - 3.4 * g, "antenna", 7, "#ffffff", keep_clear=False)
        sketch.write(middle, height - 9.6 * g, part.ref, 15, "#ffffff", "bold", keep_clear=False)
        sketch.write(middle, height - 7.6 * g, "SuperMini", 8.5, SILK_DIM, keep_clear=False)
        return sketch

    return Part(ref, look, [left, right, ("USB",)], chip, prints, board=True)


def module(ref, pins, words="", width=18 * GRID, colours=("#1d4f8c", "#0e2c52"), face=None, prints=None):
    """A module with one row of pins, down its right edge as it stands unturned. `colours` are the board's
    and its edge's; `face`, a function of the sketch, draws what else is to be seen on it."""

    def look(part, place):
        sketch = Sketch(part, place, width, (3 * len(pins) + 3) * GRID)
        sketch.box(0, 0, width - STUB, sketch.height, *colours, 1.2, 6, body=True)
        sketch.row("E", pins, hole=4, text=7.4, square=True)
        if face:
            face(sketch)
        sketch.name()
        return sketch

    return Part(ref, look, [pins], words, prints)


# A resistor's colour bands, the digits 0 to 9: black, brown, red, orange, yellow, green, blue,
# violet, grey, white.
BAND_COLOURS = ("#1b1b1b", "#7b4a1e", "#d0312d", "#f07800", "#e8cf1c", "#2e9e44", "#1f66d1",
                "#8e44ad", "#8c8c8c", "#ffffff")


def resistor_bands(words):
    """The first three colour bands of the value a part's words give: its first two digits, then
    the power of ten that follows them (470 kΩ: yellow, violet, yellow)."""
    value = re.search(r"([0-9.]+)\s*([kM]?)Ω", words)
    if not value:
        refuse(f"tools/wiring.py: no resistance in '{words}' to draw the bands of")
    ohms = float(value.group(1)) * {"": 1, "k": 1e3, "M": 1e6}[value.group(2)]
    power = int(math.floor(math.log10(ohms) + 1e-9)) - 1
    digits = int(round(ohms / 10 ** power))
    return BAND_COLOURS[digits // 10], BAND_COLOURS[digits % 10], BAND_COLOURS[power]


def resistor(ref, words):
    """A through-hole resistor: its leads, its body with the value's three colour bands and a gold
    one, and its name and value beside it. Its pad 1 is at the top as it stands unturned."""

    def look(part, place):
        g = GRID
        span = 10 * g
        sketch = Sketch(part, place, 4 * g, span)
        sketch.line([(2 * g, 0), (2 * g, span)], "#9a9a9a", 2)
        sketch.legs(1.2 * g, 0.6 * g, 2.8 * g, span - 0.6 * g)
        sketch.box(1.2 * g, 1.8 * g, 2.8 * g, span - 1.8 * g, "#d9c08f", "#8f7a4f", 0.8, 6, body=True)
        for v, colour in zip((3.0 * g, 4.2 * g, 5.4 * g, span - 2.8 * g), resistor_bands(words) + (GOLD,)):
            sketch.box(1.2 * g, v - 0.3 * g, 2.8 * g, v + 0.3 * g, colour)
        sketch.pad("1", 2 * g, 0, "N")
        sketch.pad("2", 2 * g, span, "S")
        sketch.name("N" if sketch.frame.turn in (90, 270) else "W", size=11, gap=-4)
        return sketch

    return Part(ref, look, [("1",), ("2",)], words)


def ceramic(ref, words):
    """A ceramic capacitor on its two leads, its name and value beside it."""

    def look(part, place):
        g = GRID
        span = 10 * g
        sketch = Sketch(part, place, 4 * g, span)
        sketch.line([(2 * g, 0), (2 * g, span)], "#9a9a9a", 2)
        sketch.legs(1.2 * g, 0.6 * g, 2.8 * g, span - 0.6 * g)
        sketch.box(0.9 * g, 3.4 * g, 3.1 * g, span - 3.4 * g, "#e39a3c", "#9a5f14", 0.8, 9, body=True)
        sketch.pad("1", 2 * g, 0, "N")
        sketch.pad("2", 2 * g, span, "S")
        sketch.name("E", size=11, gap=0)
        return sketch

    return Part(ref, look, [("1",), ("2",)], words)


def rails(ref, words, supply="3V3", columns=42):
    """A breadboard's pair of supply lines, a row of holes along each: every wire takes a hole of its
    own. The two rows are a column apart, so that a wire to the far row passes between the near
    row's holes, and wires only cross the lines, never run along them."""

    def look(part, place):
        g = GRID
        width, height = (2 * columns + 3) * g, 8 * g
        sketch = Sketch(part, place, width, height)
        frame = sketch.frame
        sketch.box(0, 0, width, height, "#f4f2ec", "#b9b4a6", 1.2, 4)
        sketch.one_way.append((frame.rect(0, 0, width, height), "vertical"))
        for name, v, line_v, colour, shift in ((supply, 3 * g, 1.4 * g, "#d0312d", 2),
                                               ("GND", 5 * g, 6.6 * g, "#1b1b1b", 3)):
            sketch.line([(1 * g, line_v), (width - g, line_v)], colour, 2.4)
            row = []
            for index in range(columns):
                x, y = frame.point((shift + 2 * index) * g, v)
                row.append(Pad(ref, name, int(round(x)), int(round(y)), frame.side("N")))
            sketch.holes[name] = row
        for text, v, colour in ((supply, 2.2 * g, "#d0312d"), ("GND", 5.8 * g, INK)):
            sketch.write_at(*frame.point(-2.2 * g, v), text, 11, colour, "bold")
        sketch.caption("S", [(f"{ref}: {words}", 10.5, INK, "bold")], gap=4)
        return sketch

    return Part(ref, look, [(supply,), ("GND",)], words)


def computer(ref, words):
    """The computer's end of the USB cable."""

    def look(part, place):
        g = GRID
        width, height = 28 * g, 8 * g
        sketch = Sketch(part, place, width, height)
        sketch.box(0, 0, width, 6.4 * g, "#46566a", "#2b3542", 1.2, 6, body=True)
        sketch.write(width / 2, 2.4 * g, ref, 13, "#ffffff", "bold", keep_clear=False)
        sketch.write(width / 2, 4.5 * g, words, SMALL, SILK_DIM, keep_clear=False)
        sketch.pad("USB", width / 2, height, "S", pin_from=(width / 2, 6.4 * g), colour=METAL)
        return sketch

    return Part(ref, look, [("USB",)], words)


# ---------------------------------------------------------------------------
# Routing

class Router:
    """A* over the grid points of a layout, one wire at a time."""

    def __init__(self, width, height):
        self.columns = width // GRID + 1
        self.rows = height // GRID + 1
        count = self.columns * self.rows
        self.blocked = bytearray(count)
        self.only = bytearray(count)        # 1: wires run only north-south here, 2: only east-west
        self.extra = [0.0] * count
        self.across = [-1] * count          # wire running east-west through the point
        self.down = [-1] * count            # wire running north-south through the point
        self.turned = [-1] * count          # wire turning at the point
        self.anchors = {}                   # point -> wires that end there
        self.ports = {}                     # point -> directions already used there
        self.cables = {}                    # wire -> the pair of parts it joins

    def reset(self):
        """Forget every routed wire, keep the parts: ready for another attempt."""
        count = self.columns * self.rows
        self.across = [-1] * count
        self.down = [-1] * count
        self.turned = [-1] * count
        for point in self.ports:
            self.ports[point] = set()

    def crossings(self):
        """How many grid points two different wires cross at."""
        total = 0
        for point in range(len(self.across)):
            if (self.across[point] >= 0 and self.down[point] >= 0 and self.turned[point] < 0 and
                    self.across[point] != self.down[point]):
                total += 1
        return total

    def index(self, x, y):
        return (y // GRID) * self.columns + (x // GRID)

    def point(self, index):
        return (index % self.columns) * GRID, (index // self.columns) * GRID

    def _span(self, rect, clearance):
        x0, y0, x1, y1 = rect
        i0 = max(0, math.ceil((x0 - clearance) / GRID))
        i1 = min(self.columns - 1, math.floor((x1 + clearance) / GRID))
        j0 = max(0, math.ceil((y0 - clearance) / GRID))
        j1 = min(self.rows - 1, math.floor((y1 + clearance) / GRID))
        return i0, i1, j0, j1

    def close(self, rect, clearance=3.0):
        i0, i1, j0, j1 = self._span(rect, clearance)
        for j in range(j0, j1 + 1):
            base = j * self.columns
            for i in range(i0, i1 + 1):
                self.blocked[base + i] = 1

    def one_way(self, rect, axis):
        i0, i1, j0, j1 = self._span(rect, 0)
        mark = 1 if axis == "vertical" else 2
        for j in range(j0, j1 + 1):
            base = j * self.columns
            for i in range(i0, i1 + 1):
                self.only[base + i] = mark

    def charge_halo(self, cost):
        """A little cost on every open point next to a closed one: wires keep a lane off
        parts and lettering where there is room."""
        columns = self.columns
        halo = []
        for point, closed in enumerate(self.blocked):
            if not closed:
                continue
            i, j = point % columns, point // columns
            for di in (-1, 0, 1):
                for dj in (-1, 0, 1):
                    ni, nj = i + di, j + dj
                    if 0 <= ni < columns and 0 <= nj < self.rows:
                        neighbour = nj * columns + ni
                        if not self.blocked[neighbour]:
                            halo.append(neighbour)
        for point in halo:
            self.extra[point] = max(self.extra[point], cost)

    def anchor(self, x, y, wires):
        """Open a pad's point, for the wires that end there and no other."""
        point = self.index(x, y)
        self.anchors.setdefault(point, set()).update(wires)
        self.ports.setdefault(point, set())
        self.blocked[point] = 0

    def route(self, wire, start, goal, strict=True):
        """Cheapest path of grid points from start to goal, or None."""
        columns, rows = self.columns, self.rows
        blocked, extra, only = self.blocked, self.extra, self.only
        across, down, turned = self.across, self.down, self.turned
        anchors = self.anchors
        # Wires between the same two parts are one cable: they may run side by side.
        cables = self.cables
        cable = cables.get(wire)
        goal_i, goal_j = goal % columns, goal // columns
        start_ports = self.ports.get(start, set())
        goal_ports = self.ports.get(goal, set())
        offsets = (-columns, 1, columns, -1)
        best = {(start, -1): 0.0}
        came = {}
        counter = 0
        heap = [(0.0, 0.0, 0, start, -1)]
        while heap:
            _, cost, _, here, heading = heapq.heappop(heap)
            if here == goal:
                path = [here]
                key = (here, heading)
                while key in came:
                    key = came[key]
                    path.append(key[0])
                path.reverse()
                return path
            if cost > best.get((here, heading), math.inf):
                continue
            i, j = here % columns, here // columns
            # A wire crossing another goes straight over it: no turning on a crossing.
            crossing = here != start and (across[here] >= 0 or down[here] >= 0)
            for direction in range(4):
                if heading >= 0 and direction == (heading + 2) % 4:
                    continue
                if crossing and direction != heading:
                    continue
                if here == start and direction in start_ports:
                    continue
                di, dj = DIRECTIONS[direction]
                ni, nj = i + di, j + dj
                if ni < 0 or nj < 0 or ni >= columns or nj >= rows:
                    continue
                there = here + offsets[direction]
                step = STEP
                if there == goal:
                    if (direction + 2) % 4 in goal_ports:
                        continue
                else:
                    if blocked[there] or there in anchors:
                        continue
                    if only[there] and only[there] != 1 + direction % 2:
                        # Against the one way of a block of pins: allowed only for the two
                        # straight steps that leave a pin or the two that reach one.
                        leaving = here == start or (
                            direction == heading and here - offsets[heading] == start)
                        arriving = there + offsets[direction] == goal
                        if not (leaving or arriving):
                            continue
                    if turned[there] >= 0:
                        if strict:
                            continue
                        step += CLOSED
                    if direction % 2:           # east or west
                        if across[there] >= 0:
                            if strict:
                                continue
                            step += CLOSED
                        if down[there] >= 0:
                            step += CROSS
                        for side in (there - columns, there + columns):
                            # A turn marks across and down both, so across covers it.
                            if 0 <= side < len(across) and across[side] >= 0 and \
                                    cables.get(across[side]) != cable:
                                step += ALONGSIDE
                    else:
                        if down[there] >= 0:
                            if strict:
                                continue
                            step += CLOSED
                        if across[there] >= 0:
                            step += CROSS
                        for side in (there - 1, there + 1):
                            if 0 <= side < len(down) and down[side] >= 0 and \
                                    cables.get(down[side]) != cable:
                                step += ALONGSIDE
                    step += extra[there]
                if heading >= 0 and direction != heading:
                    step += BEND
                total = cost + step
                key = (there, direction)
                if total < best.get(key, math.inf):
                    best[key] = total
                    came[key] = (here, heading)
                    counter += 1
                    estimate = abs(ni - goal_i) + abs(nj - goal_j)
                    heapq.heappush(heap, (total + estimate, total, counter, there, direction))
        return None

    def uncommit(self, wire, path):
        """Take a routed wire out again, to try it another way."""
        for position in range(1, len(path) - 1):
            here = path[position]
            if self.across[here] == wire:
                self.across[here] = -1
            if self.down[here] == wire:
                self.down[here] = -1
            if self.turned[here] == wire:
                self.turned[here] = -1
        self.ports[path[0]].discard(heading_of(path[0], path[1]))
        self.ports[path[-1]].discard((heading_of(path[-2], path[-1]) + 2) % 4)

    def crosses_itself(self, members, paths):
        """Whether two wires of one cable cross each other."""
        for wire in members:
            for here in paths[wire][1:-1]:
                if self.turned[here] >= 0:
                    continue
                other = self.down[here] if self.across[here] == wire else self.across[here]
                if other != wire and other in members:
                    return True
        return False

    def crossings_of(self, wire, path):
        """How many other wires this wire's path crosses."""
        total = 0
        for position in range(1, len(path) - 1):
            here = path[position]
            if self.turned[here] >= 0:
                continue
            if self.across[here] == wire and 0 <= self.down[here] != wire:
                total += 1
            elif self.down[here] == wire and 0 <= self.across[here] != wire:
                total += 1
        return total

    def commit(self, wire, path):
        for position in range(1, len(path) - 1):
            here = path[position]
            incoming = heading_of(path[position - 1], here)
            outgoing = heading_of(here, path[position + 1])
            if incoming == outgoing:
                if incoming % 2:
                    self.across[here] = wire
                else:
                    self.down[here] = wire
            else:
                self.turned[here] = wire
                self.across[here] = wire
                self.down[here] = wire
        self.ports[path[0]].add(heading_of(path[0], path[1]))
        self.ports[path[-1]].add((heading_of(path[-2], path[-1]) + 2) % 4)


def heading_of(a, b):
    """The direction from one grid point to the next: 0 north, 1 east, 2 south, 3 west."""
    difference = b - a
    if difference == 1:
        return 1
    if difference == -1:
        return 3
    return 2 if difference > 0 else 0


def simplify(points):
    """Drop the points in the middle of straight runs."""
    if len(points) < 3:
        return list(points)
    kept = [points[0]]
    for index in range(1, len(points) - 1):
        a, b, c = kept[-1], points[index], points[index + 1]
        if (a[0] == b[0] == c[0]) or (a[1] == b[1] == c[1]):
            continue
        kept.append(b)
    kept.append(points[-1])
    return kept


def segments_of(points):
    return [(points[k], points[k + 1]) for k in range(len(points) - 1)]


def uncross(router, paths):
    """Rip up and reroute: a wire routed early could not see the ones routed after it. Route the most
    crossed wires again with every other wire in place, and keep the new way only where it crosses
    fewer."""
    for _ in range(3):
        worst = sorted(paths, key=lambda index: -router.crossings_of(index, paths[index]))
        improved = False
        for index in worst[:24]:
            old = paths[index]
            before = router.crossings_of(index, old)
            if before == 0:
                break
            router.uncommit(index, old)
            new = router.route(index, old[0], old[-1], strict=True)
            if new is None:
                router.commit(index, old)
                continue
            router.commit(index, new)
            if router.crossings_of(index, new) < before:
                paths[index] = new
                improved = True
            else:
                router.uncommit(index, new)
                router.commit(index, old)
        if not improved:
            break


def untwist(router, paths, members, turns):
    """Route the wires of a cable that crosses itself again, in each of these orders, every other
    wire in place, and keep the order whose wires cross the fewest: each wire may have taken a lane
    the next one needed."""

    def crossed(chosen):
        return (sum(router.crossings_of(index, chosen[index]) for index in members),
                sum(len(chosen[index]) for index in members))

    best_paths = {index: paths[index] for index in members}
    best_score = crossed(best_paths)
    for index in members:
        router.uncommit(index, paths[index])
    for turn in turns:
        trial = {}
        for index in turn:
            path = router.route(index, paths[index][0], paths[index][-1], strict=True)
            if path is None:
                break
            router.commit(index, path)
            trial[index] = path
        if len(trial) == len(members) and crossed(trial) < best_score:
            best_score, best_paths = crossed(trial), dict(trial)
        for index, path in trial.items():
            router.uncommit(index, path)
    for index in members:
        router.commit(index, best_paths[index])
        paths[index] = best_paths[index]


def route_all(router, order):
    """Route the wires in one order, then improve what came out. Returns the score, the crossings, the
    bends, the wires that found no clean way, and each wire's polyline."""
    router.reset()
    problems = []
    routes = {}
    paths = {}
    for wire in order:
        start = router.index(wire.start.x, wire.start.y)
        goal = router.index(wire.end.x, wire.end.y)
        path = router.route(wire.index, start, goal, strict=True)
        if path is None:
            path = router.route(wire.index, start, goal, strict=False)
            problems.append(f"{wire.connection} {'found no way' if path is None else 'shares a lane'}")
        if path is None:
            routes[wire.index] = [(wire.start.x, wire.start.y), (wire.end.x, wire.start.y),
                                  (wire.end.x, wire.end.y)]
            continue
        router.commit(wire.index, path)
        paths[wire.index] = path
    uncross(router, paths)

    def span(index):
        start, goal = router.point(paths[index][0]), router.point(paths[index][-1])
        return abs(start[0] - goal[0]) + abs(start[1] - goal[1])

    members_of = {}
    for index in paths:
        members_of.setdefault(router.cables[index], []).append(index)
    for members in members_of.values():
        if 2 <= len(members) <= 4 and router.crosses_itself(members, paths):
            untwist(router, paths, members, itertools.permutations(members))
    # A larger cable has too many orders to try them all: shortest first, then longest first.
    for members in members_of.values():
        if len(members) >= 5 and router.crosses_itself(members, paths):
            shortest = sorted(members, key=span)
            untwist(router, paths, members, (shortest, list(reversed(shortest))))
    for index, path in paths.items():
        routes[index] = simplify([router.point(point) for point in path])
    bends = sum(len(points) - 2 for points in routes.values())
    cells = sum(abs(b[0] - a[0]) + abs(b[1] - a[1]) for points in routes.values()
                for a, b in segments_of(points)) / GRID
    crossings = router.crossings()
    score = 5000 * len(problems) + 30 * crossings + 4 * bends + cells
    return score, crossings, bends, problems, routes


# ---------------------------------------------------------------------------
# A layout with the page's wires on it

class Wire:
    """A connection on a bench: the pads it is tied to, and its way between them."""

    def __init__(self, connection):
        self.connection = connection
        self.index = connection.index
        self.start = None                       # Pad
        self.end = None                         # Pad
        self.points = []                        # the routed polyline, px


class Bench:
    """A layout as it is drawn: its parts, and those of the page's wires that have both their pads
    here. `corner` is where the layout's own corner lies in the drawing."""

    def __init__(self, page, layout, corner=(0, 0)):
        self.page = page
        self.layout = layout
        self.corner = corner
        self.wires = [Wire(connection) for connection in page.connections
                      if layout.has(connection.start) and layout.has(connection.end)]
        reached = {end.split(".", 1)[0] for wire in self.wires for end in (wire.connection.start, wire.connection.end)}
        self.parts = {part.ref: part for part in layout.places if part.ref in reached}
        self.sketches = {}
        for ref, part in self.parts.items():
            x, y, turn = layout.places[part]
            self.sketches[ref] = part.look(part, (corner[0] + x, corner[1] + y, turn))
        self.tie_ends()

    def at(self, corner):
        """This bench somewhere else in a drawing, its wires on the ways they have found."""
        moved = Bench(self.page, self.layout, corner)
        dx, dy = corner[0] - self.corner[0], corner[1] - self.corner[1]
        for wire, routed in zip(moved.wires, self.wires):
            wire.points = [(x + dx, y + dy) for x, y in routed.points]
        return moved

    def strip(self):
        """Where the layout's title goes, if it has one: no part and no wire may reach into it."""
        x, y = self.corner
        return [(x, y, x + self.layout.size[0], y + STRIP)] if self.layout.title else []

    def tie_ends(self):
        """Tie every wire's ends to pads. An end on a supply line takes a hole of its own, the
        nearest free one to the wire's other end."""

        def named(end):
            ref, name = end.split(".", 1)
            return self.sketches[ref].pads.get(name)

        def hole(end, other, line):
            ref, name = end.split(".", 1)
            free = [pad for pad in self.sketches[ref].holes[name] if not pad.wires]
            if not free:
                self.page.refuse(line, f"no hole is left for this wire on {end}")
            return min(free, key=lambda pad: (abs(pad.x - other.x) + abs(pad.y - other.y), pad.x))

        for wire in self.wires:
            start, end, line = wire.connection.start, wire.connection.end, wire.connection.line
            wire.start, wire.end = named(start), named(end)
            if wire.start is None and wire.end is None:
                self.page.refuse(line, "both ends are on supply lines")
            if wire.start is wire.end:
                self.page.refuse(line, "both ends are the same pad")
            if wire.start is None:
                wire.start = hole(start, wire.end, line)
            if wire.end is None:
                wire.end = hole(end, wire.start, line)
            wire.start.wires.append(wire.index)
            wire.end.wires.append(wire.index)

    def router(self):
        """The routing grid of the layout: its edges, the parts and the lettering closed, every pad an
        anchor that only its own wires may reach."""
        width, height = self.layout.size
        router = Router(width, height)
        for sketch in self.sketches.values():
            for rect in sketch.bodies + sketch.letters:
                router.close(rect, 3.0)
        edge = 2 * GRID
        for rect in [(0, 0, width, 0), (0, height, width, height), (0, 0, edge, height),
                     (width - edge, 0, width, height)] + self.strip():
            router.close(rect, 0)
        router.charge_halo(NEAR)
        for sketch in self.sketches.values():
            for rect, axis in sketch.one_way:
                router.one_way(rect, axis)
            for pad in sketch.all_pads():
                router.anchor(pad.x, pad.y, pad.wires)
        for wire in self.wires:
            router.cables[wire.index] = frozenset((wire.start.ref, wire.end.ref))
        return router

    def route(self):
        """Route every wire and keep the tidiest of a few orders: the fewest crossings, then the
        fewest bends, then the shortest wires. Returns how many orders were tried, the crossings,
        the bends and the wires that found no clean way."""
        router = self.router()

        def length(wire):
            return abs(wire.start.x - wire.end.x) + abs(wire.start.y - wire.end.y)

        orders = [sorted(self.wires, key=length), sorted(self.wires, key=lambda wire: -length(wire)),
                  sorted(self.wires, key=lambda wire: (min(wire.start.x, wire.end.x), length(wire)))]
        shuffler = random.Random(1)     # a fixed seed: the drawing comes out the same every run
        for _ in range(12):
            orders.append(shuffler.sample(self.wires, len(self.wires)))
        best = min((route_all(router, order) for order in orders), key=lambda result: result[0])
        _, crossings, bends, problems, routes = best
        for wire in self.wires:
            wire.points = routes[wire.index]
        return len(orders), crossings, bends, problems

    def checks(self):
        return self.misplaced() + self.lettering_clashes() + self.wire_clashes()

    def misplaced(self):
        """Every part that reaches out of the layout, where another one or the legend may be, or up into
        the layout's title."""
        found = []
        x0, y0 = self.corner
        x1, y1 = x0 + self.layout.size[0], y0 + self.layout.size[1]
        for ref, sketch in self.sketches.items():
            left, top = sketch.frame.x, sketch.frame.y
            width, height = sketch.frame.size()
            if left < x0 or top < y0 or left + width > x1 or top + height > y1:
                found.append(f"{ref} reaches out of the layout; move it or give the layout more room")
            if any(overlaps(strip, rect) for strip in self.strip() for rect in sketch.bodies + sketch.captions):
                found.append(f"{ref} reaches into the layout's title; move it down")
        return found

    def lettering_clashes(self):
        """Every two pieces of lettering that touch, any two parts on top of each other, and a part's
        name outside its body running into another part. The drawing is meant to have none."""
        items = [(grow(box, -0.5), f"{ref} '{text}'") for ref, sketch in self.sketches.items()
                 for box, text in sketch.lettering]
        clashes = [f"lettering touches: {first[1]} and {second[1]}"
                   for first, second in itertools.combinations(items, 2) if overlaps(first[0], second[0])]
        for (ref, one), (other_ref, other) in itertools.permutations(self.sketches.items(), 2):
            if ref < other_ref and any(overlaps(a, b) for a in one.bodies for b in other.bodies):
                clashes.append(f"parts overlap: {ref} and {other_ref}; move one of them")
            if any(overlaps(grow(box, -0.5), body) for box in one.captions for body in other.bodies):
                clashes.append(f"{ref}'s lettering runs into {other_ref}")
        return clashes

    def wire_clashes(self):
        """A wire over lettering that is kept clear (a name, a print on the board), or through
        a part it does not end at. The router keeps them off; this checks what it drew."""
        clashes = []
        for wire in self.wires:

            def rects(half):
                return [(min(a[0], b[0]) - half, min(a[1], b[1]) - half,
                         max(a[0], b[0]) + half, max(a[1], b[1]) + half)
                        for a, b in segments_of(wire.points)]

            width = wire.connection.width
            cased, core = rects(width / 2 + 1.2), rects(width / 2)
            for ref, sketch in self.sketches.items():
                # A text box is the line's height, a little more than its letters: a casing
                # that grazes its edge touches no letter.
                if any(overlaps(rect, grow(letter, -2.5)) for rect in cased for letter in sketch.letters):
                    clashes.append(f"{wire.connection} runs over {ref}'s lettering")
                if ref not in (wire.start.ref, wire.end.ref) and any(
                        overlaps(rect, body) for rect in core for body in sketch.bodies):
                    clashes.append(f"{wire.connection} runs through {ref}")
        return clashes


# ---------------------------------------------------------------------------
# Writing a drawing

def pad_mark(pad):
    """A ring at a pad: filled when a wire reaches it, hollow when none does."""
    if pad.wires:
        return svg_circle(pad.x, pad.y, 4.4, GOLD, GOLD_DARK, 1.0)
    return svg_circle(pad.x, pad.y, 3.2, "#ffffff", "#8d959d", 1.2)


def wire_lines(wire):
    core, casing = WIRE_COLOURS[wire.connection.colour]
    return [svg_polyline(wire.points, casing, wire.connection.width + 2.4),
            svg_polyline(wire.points, core, wire.connection.width)]


def wire_ends(wire):
    core, casing = WIRE_COLOURS[wire.connection.colour]
    edge = "#1d1d1f" if core == "#ffffff" else casing
    return [svg_circle(x, y, wire.connection.width / 2 + 1.4, core, edge, 0.8)
            for x, y in (wire.points[0], wire.points[-1])]


def legend(page, width, top):
    """Every colour the page's wires have, with what the page says it stands for, in columns of three
    or of as many as the words' length asks for. Returns the SVG and how many rows it takes."""
    used = [colour for colour in WIRE_COLOURS if any(wire.colour == colour for wire in page.connections)]
    words = [f"{colour}: {page.meanings.get(colour, 'not on the page')}" for colour in used]
    longest = max(words, key=lambda text: text_width(text, 10.5))
    rows = 3
    while True:
        columns = math.ceil(len(used) / rows)
        column_width = (width - 2 * MARGIN) / columns
        if text_width(longest, 10.5) <= column_width - 50:
            break
        if columns == 1:
            refuse(f"the legend's '{longest}' is too long; shorten it on {page.name}")
        rows += 1
    out = ['<g id="legend">']
    for index, colour in enumerate(used):
        column, row = divmod(index, rows)
        x, y = MARGIN + column * column_width, top + 16 + row * 20
        core, casing = WIRE_COLOURS[colour]
        out.append(svg_polyline([(x, y), (x + 34, y)], casing, SUPPLY + 2.4))
        out.append(svg_polyline([(x, y), (x + 34, y)], core, SUPPLY))
        out.append(svg_text(x + 44, y, words[index], 10.5, INK, anchor="start"))
    out.append("</g>")
    return out, rows


def grid_of(benches, columns):
    """The benches of one drawing in rows, so many side by side, and how wide each column is."""
    rows = [benches[first:first + columns] for first in range(0, len(benches), columns)]
    widths = [max(row[column].layout.size[0] for row in rows if column < len(row))
              for column in range(len(rows[0]))]
    return rows, widths


def arrange(rows, widths, top):
    """Each bench of these rows in the middle of a cell as wide as its column and as high as its row,
    the first row at `top`. Returns each bench with its cell, and how far down they reach."""
    placed = []
    for row in rows:
        bottom = top + max(bench.layout.size[1] for bench in row)
        left = 0
        for bench, width in zip(row, widths):
            spare = (width - bench.layout.size[0]) // (2 * GRID) * GRID
            placed.append((bench.at((left + spare, top)), (left, top, left + width, bottom)))
            left += width
        top = bottom
    return placed, top


def outline(bench, cell):
    """What sets one of several layouts apart: a thin line around its cell, and its title with the
    count of its wires."""
    if not bench.layout.title:
        return []
    x0, y0, x1, y1 = cell
    title = bench.layout.title + ":"
    after = x0 + 24 + text_width(title, 14, True) + 6
    return [svg_rect((x0 + 8, y0, x1 - 8, y1 - 8), "none", OUTLINE, 1.2, 8),
            svg_text(x0 + 24, y0 + 24, title, 14, INK, "bold", "start"),
            svg_text(after, y0 + 24, f"{len(bench.wires)} connections", 14, MUTED, anchor="start")]


def drawing(page, benches, columns, title, subtitle, caption, lit=None):
    """One drawing, as SVG lines. With `lit`, a set of connections, those are in colour with the parts
    they reach, and the rest is faded; without, everything is in colour."""
    rows, widths = grid_of(benches, columns)
    width = sum(widths)
    subtitle, caption = broken(subtitle, width - 2 * MARGIN), broken(caption, width - 2 * MARGIN)
    placed, bottom = arrange(rows, widths, HEAD + LINE * (len(subtitle) - 1))
    benches = [bench for bench, _ in placed]
    legend_lines, legend_rows = legend(page, width, bottom)
    below = bottom + 20 * legend_rows + 28
    height = below + LINE * (len(caption) - 1) + 22

    def prose(lines, y, colour):
        return [svg_text(MARGIN, y + LINE * index, line, PROSE, colour, anchor="start")
                for index, line in enumerate(lines)]

    def is_lit(wire):
        return lit is None or wire.connection in lit

    out = ['<?xml version="1.0" encoding="UTF-8"?>',
           "<!-- Generated by tools/wiring.py from doc/pinmap.md. Do not edit: change pinmap.md "
           "and run python3 tools/wiring.py. -->",
           f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
           f'viewBox="0 0 {width} {height}" font-family="{FONT}">',
           f"<title>{escape(title)}</title>",
           f'<rect width="{width}" height="{height}" fill="#ffffff"/>',
           svg_text(MARGIN, 34, title, 21, INK, "bold", "start"), *prose(subtitle, 60, MUTED)]

    def group(name, elements, faded):
        if not elements:
            return []
        opening = f'<g id="{name}"' + (f' opacity="{number(FADED)}"' if faded else "") + ">"
        return [opening] + elements + ["</g>"]

    out += group("layouts", [line for bench, cell in placed for line in outline(bench, cell)], False)
    # The parts, then the wires, then the pads and the wires' ends over both; of each the faded first.
    reached = [{pad.ref for wire in bench.wires if is_lit(wire) for pad in (wire.start, wire.end)} for bench in benches]
    faded, shown = [], []
    for bench, refs in zip(benches, reached):
        for ref, sketch in bench.sketches.items():
            (shown if ref in refs else faded).extend(sketch.elements)
    out += group("parts-faded", faded, True) + group("parts", shown, False)
    faded, shown = [], []
    wires = [wire for bench in benches for wire in bench.wires]
    for wire in sorted(wires, key=lambda wire: -wire.connection.width):
        (shown if is_lit(wire) else faded).extend(wire_lines(wire))
    out += group("wires-faded", faded, True) + group("wires", shown, False)
    faded, shown = [], []
    for bench, refs in zip(benches, reached):
        lit_here = {wire.index for wire in bench.wires if is_lit(wire)}
        for ref, sketch in bench.sketches.items():
            for pad in sketch.all_pads():
                in_colour = any(index in lit_here for index in pad.wires) if pad.wires else ref in refs
                (shown if in_colour else faded).append(pad_mark(pad))
    for wire in wires:
        (shown if is_lit(wire) else faded).extend(wire_ends(wire))
    out += group("pads-faded", faded, True) + group("pads", shown, False)
    return out + legend_lines + prose(caption, below, INK) + ["</svg>"]


def showing(benches, connections):
    """The benches that show each of these connections once: the first ones that have them."""
    missing = set(connections)
    chosen = []
    for bench in benches:
        new = missing.intersection(wire.connection for wire in bench.wires)
        if new:
            chosen.append(bench)
            missing -= new
    return chosen


def drawings(project, page, benches, columns, also):
    """The whole drawing, and one for each section that embeds a picture of its own: for each its
    file's name, its SVG and its caption."""
    total = len(page.connections)
    whole = page.pictures.get("", "wiring.svg")
    source = "Drawn by tools/wiring.py from doc/pinmap.md."
    parts = {part for bench in benches for part in bench.parts.values()}
    subtitle = ("From above, not to scale: each part drawn roughly as it looks, its pads by their printed "
                "names; each wire is one row of a table in pinmap.md.")
    counts = f"{len(parts)} parts, {total} connections"
    additions = sum(bench.layout.addition for bench in benches)
    if len(benches) > 1:
        subtitle += " Each frame is one way to build it, complete"
        subtitle += ", but for the last ones: they show what it can have besides." if additions else "."
        counts += f", {len(benches) - additions} ways to build it"
    if additions:
        counts += f", {additions} frames with what it can have besides"
    caption = f"{counts}. {source}"
    yield whole, drawing(page, benches, columns, f"{project}: the wiring", subtitle, caption), caption
    for section, file_name in page.pictures.items():
        if not section:
            continue
        shown = showing(benches, [connection for connection in page.connections if connection.section == section])
        wanted = {section, *also.get(section, ())}
        lit = {wire.connection for bench in shown for wire in bench.wires if wire.connection.section in wanted}
        parts = {bench.parts[pad.ref] for bench in shown for wire in bench.wires if wire.connection in lit
                 for pad in (wire.start, wire.end)}
        caption = (f"{section}: {len(lit)} of the {total} connections and the {len(parts)} parts they "
                   f"reach in colour, the rest faded. {source}")
        what = "This section of pinmap.md and those it adds to" if section in also else "This section of pinmap.md"
        subtitle = f"{what} in colour, and the rest of {whole} faded, laid out the same."
        if len(shown) < len(benches):
            subtitle += " Frames that would only repeat it are left out."
        yield file_name, drawing(page, shown, columns, f"{project}: {section}", subtitle, caption, lit), caption


def main(script, project, *layouts, columns=2, also=None):
    """Draw a project's page. `script` is the project's tools/wiring.py, whose place tells where the
    page is. With several layouts, `columns` of them stand side by side. `also` names, for a section
    whose table adds to another one's, those other sections: their wires are in colour too."""
    root = os.path.dirname(os.path.dirname(os.path.abspath(script)))
    parser = argparse.ArgumentParser(description=f"Draw the wiring of {project} from its page.")
    parser.add_argument("pinmap", nargs="?", default=os.path.join(root, "doc", "pinmap.md"),
                        help="the page (default: doc/pinmap.md of the project)")
    parser.add_argument("folder", nargs="?", default=None,
                        help="the folder to write the drawings in (default: the page's own)")
    arguments = parser.parse_args()
    folder = arguments.folder or os.path.dirname(os.path.abspath(arguments.pinmap))
    also = also or {}
    if len(layouts) > 1 and not all(layout.title for layout in layouts):
        raise ValueError("each of several layouts needs a title")

    page = Page(arguments.pinmap, layouts)
    sections = dict.fromkeys(connection.section for connection in page.connections)
    for name in itertools.chain(also, *also.values()):
        if name not in sections:
            refuse(f'{page.name} has no connections under "## {name}", which tools/wiring.py names')
    benches = [Bench(page, layout) for layout in layouts]
    warnings = []
    for bench in benches:
        tried, crossings, bends, problems = bench.route()
        where = f" {bench.layout.title}" if bench.layout.title else ""
        print(f"routing{where}: the best of {tried} orders has {crossings} crossings and {bends} bends")
        warnings += [f"{bench.layout.title}: {line}" if bench.layout.title else line
                     for line in problems + bench.checks()]
    # All of them are finished before the first is written: a page that is refused changes no file.
    for file_name, lines, caption in list(drawings(project, page, benches, columns, also)):
        with open(os.path.join(folder, file_name), "w", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
        print(f"wrote {file_name}: {caption.split(' Drawn by')[0]}")
    for section in sections:
        if section not in page.pictures:
            print(f'no drawing for "## {section}": the section embeds none')
    drawn = {part for bench in benches for part in bench.parts.values()}
    unwired = dict.fromkeys(part.ref for layout in layouts for part in layout.places if part not in drawn)
    if unwired:
        print("not drawn, having no wire: " + ", ".join(unwired))
    for line in warnings:
        print("warning: " + line)


if __name__ == "__main__":
    sys.exit("wiring.py is for a project's own tools/wiring.py to load; see its first lines")
