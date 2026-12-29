"""The command, as ``netex`` and as ``python -m netex``."""

import signal
import sys

from . import _native


def main() -> int:
    # Ctrl-C ends the command at once; Python would only take note of it.
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    return _native.main(["netex", *sys.argv[1:]])


if __name__ == "__main__":
    sys.exit(main())
