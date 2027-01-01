# garden project, Copyright (c) 2026, 2027 Leonid Moiseichuk under MIT License

"""Talk to a board's console over USB, line by line.

    usb = usb_console.UsbConsole("kitchen")     # a name of the project's devices.list, or its first
    answer, wrong = usb.ask("status")           # the answer's lines, and None or what went wrong
    for line in usb.lines(): ...                # what it prints by itself; None when nothing came
    usb.close()

For a firmware whose every answer ends with a line `ok`, or `error: ` and why, and which says
`# ready` at the end of its start: so a program knows when it has all of an answer. The console in
the firmware is the crate `terminal`.

**It attaches without disturbing the board.** Opening the port the usual way of a serial tool, with
its two control lines let go, restarts an ESP32; both are left as the system sets them. Only a board
of the project's own list is opened, and one tool at a time: portlock.py, beside this file, asks and
takes the lock before the port is opened.

Grown in lab_thermometer's remote.py, moved here for plane_radar. A project's own tool loads this
file from its `garden` submodule by its path, as it does portlock.py (garden's readme).
"""

import importlib.util
import os
import pathlib
import sys
import time

# An answer that takes longer is no longer coming, unless the caller says otherwise.
PATIENCE_SECONDS = 15


def _beside(name):
    """Another tool of this folder, by its path: a plain import could find a module of that name
    elsewhere first."""
    path = pathlib.Path(os.path.abspath(__file__)).parent / f"{name}.py"
    specification = importlib.util.spec_from_file_location(f"garden_{name}", path)
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


portlock = _beside("portlock")
board_port = _beside("board").board_port


class UsbConsole:
    """A board's console over its own USB port."""

    def __init__(self, board=None):
        status, self._port = board_port(board)
        if status != 0:
            raise SystemExit(1)  # board.sh has said why
        self._holder = portlock.claim(self._port)
        self.open()

    def open(self):
        """Open the port, at the start or again after its cable was out."""
        # Imported here, so that a tool's `--help` works without the package.
        import serial

        self._link = serial.Serial(self._port, 115200, timeout=0.05)
        self._rest = b""
        # An empty line ends whatever half a line the console may hold, and is no command itself.
        # What was printed before this moment is not ours.
        self._link.write(b"\n")
        time.sleep(0.1)
        self._link.reset_input_buffer()

    def open_again(self):
        """After the cable was out: wait until the board is back."""
        self._link.close()
        while True:
            time.sleep(1)
            try:
                return self.open()
            except OSError:
                pass  # not back yet

    def lines(self):
        """Every line as it comes, and `None` when there was nothing for a moment."""
        while True:
            # The first byte is waited for, then whatever else has arrived is taken with it.
            self._rest += self._link.read(1)
            self._rest += self._link.read(self._link.in_waiting)
            *whole, self._rest = self._rest.split(b"\n")
            for line in whole:
                yield line.decode("utf-8", "replace").rstrip("\r")
            if not whole:
                yield None

    def ask(self, command, patience=PATIENCE_SECONDS):
        """Send a command. Its answer's lines and `None`, or the lines so far and what went wrong."""
        self._link.write(command.encode() + b"\n")
        answer = []
        end = time.monotonic() + patience
        for line in self.lines():
            if time.monotonic() > end:
                return answer, f"no answer to `{command}` in {patience} s"
            if line is None:
                continue
            if line == "ok" or line.startswith("# ready") and command in ("reboot", "restart"):
                # A restart has no answer of its own: it is done when the board is back.
                return answer, None
            if line.startswith("error: "):
                return answer, line.removeprefix("error: ")
            answer.append(line)

    def send(self, commands):
        """Several commands one after the other, their answers printed. Ends the program with why when
        one of them fails."""
        for command in commands:
            answer, wrong = self.ask(command)
            for line in answer:
                print(line)
            if wrong is not None:
                raise SystemExit(f"error: {wrong}")

    def watch(self, seconds=None):
        """Print what comes by itself, for so many seconds, or until it is interrupted."""
        end = None if seconds is None else time.monotonic() + seconds
        for line in self.lines():
            if line is not None:
                print(line, flush=True)
            if end is not None and time.monotonic() > end:
                return

    def close(self):
        self._link.close()
        self._holder.close()


if __name__ == "__main__":
    sys.exit("usb_console.py is for a project's own tool to load; see its first lines")
