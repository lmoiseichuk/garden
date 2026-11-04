"""Ask garden's board.sh whether a project may open a port or touch a board.

**A bridge, not a second copy of the rule.** The rule -- which boards a project
may touch, and what to do with one it cannot identify -- lives in
`tools/board.sh`, beside this file. A Python tool that re-implemented it would
be a second copy, free to drift from the first, and the boards it protects
include a live lightning monitor. So this file runs the shell functions and
reads their answer; it decides nothing itself.

**Fails closed.** A port or board counts as allowed only when board.sh says
so explicitly. A missing board.sh, a shell that cannot start, an unexpected
exit status: each is a refusal, carrying what went wrong, because "the check
did not run" must never read as "the check passed".

From a project's Python tool, with garden as the project's submodule:

    import sys, pathlib
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "garden" / "tools"))
    import board

    refusal = board.port_refusal("/dev/serial/by-id/...", project="color_point")
    if refusal is not None:
        sys.exit(f"refusing: {refusal}")

From a shell, to see an answer by hand:

    python3 garden/tools/board.py <project> <port>
"""

import pathlib
import subprocess
import sys

# board.sh, beside this file in whichever checkout this file is in.
BOARD_SH = pathlib.Path(__file__).resolve().parent / "board.sh"

# What the shell prints, last, when it allows. Matched exactly, together with
# its exit status, so that no other output can be mistaken for permission.
ALLOWED = "ALLOWED"

# The shell's side. `$0` is board.sh, `$1` the function, `$2` its argument.
# The refusal functions print a reason and succeed when they refuse, and print
# nothing and fail when they allow -- so success here means "refused".
#
# Exit 10 for refused, 11 for allowed, and anything else -- 3 when board.sh
# could not be sourced -- is a failure to check.
SNIPPET = """
. "$0" || exit 3
if "$1" "$2"; then
    exit 10
fi
echo "ALLOWED"
exit 11
"""


def _ask(function, argument, project):
    """Run one of board.sh's refusal functions; the refusal, or None."""
    if not BOARD_SH.is_file():
        return f"garden's board.sh is missing ({BOARD_SH}), so nothing can be checked"
    environment = {
        # The project the refusal is decided for. Named explicitly, never
        # inherited: a stray BOARD_PROJECT left in the environment would
        # otherwise decide for whichever project ran this.
        "BOARD_PROJECT": project,
        # A search path for bash and the commands board.sh calls, and nothing
        # else from the caller's environment.
        "PATH": "/usr/local/bin:/usr/bin:/bin",
    }
    try:
        result = subprocess.run(
            ["bash", "-c", SNIPPET, str(BOARD_SH), function, argument],
            capture_output=True,
            text=True,
            env=environment,
            timeout=30,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        return f"the check could not run: {error}"

    output = result.stdout.strip()
    if result.returncode == 11 and output.splitlines()[-1:] == [ALLOWED]:
        return None
    if result.returncode == 10:
        return output or "refused, with no reason given"
    return f"the check failed (status {result.returncode}): {result.stderr.strip() or output or 'no output'}"


def port_refusal(port, project):
    """Why `project` must not open `port`, or None when it may.

    Asked of sysfs, never of the port itself: opening it is what restarts most
    of these boards. A port whose board cannot be told is refused.
    """
    return _ask("board_port_refusal", str(port), project)


def board_refusal(identity, project):
    """Why `project` must not touch the board with this MAC or id, or None."""
    return _ask("board_refusal", str(identity), project)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("usage: board.py <project> <port>")
    refusal = port_refusal(sys.argv[2], project=sys.argv[1])
    if refusal is None:
        print("allowed")
    else:
        print(f"refused: {refusal}")
        sys.exit(1)
