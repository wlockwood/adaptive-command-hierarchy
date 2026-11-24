"""Bounded opening MEX/Power timing campaign runner (ACH-1272). Stdlib only.

Importing this package puts the sibling tools directory on sys.path so the
reviewed awake-clock, journal and owned-process helpers can be reused by import.
Nothing here launches a process, Cargo, a World or an optimizer at import time.
"""
import sys
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent.parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.append(str(TOOLS_DIR))
