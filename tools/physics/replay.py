"""Runs specs/checks/check_physics_rest.py silently and returns its namespace (filter table TAB, cinfo dict W, ...)."""
import contextlib
import io
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT + "/specs/checks")


def namespace():
    """Namespace of the replay, or None when the game folder is absent. The shared `common` results are left untouched."""
    from common import GAME, _results
    if not os.path.exists(GAME + "/SplitSecond.exe"):
        return None
    saved = list(_results)
    path = ROOT + "/specs/checks/check_physics_rest.py"
    ns = {"__name__": "replay", "__file__": path}
    with contextlib.redirect_stdout(io.StringIO()):
        try:
            exec(compile(open(path).read(), path, "exec"), ns)
        except SystemExit:
            pass
    _results[:] = saved
    return ns
