"""Reader for the `.params` text files (tweak-variable serialisation, see docs/19 and specs/checks/check_params_format.py).

  !directory: /Root
  /Group/Path:
  <TAB>'name' = value (min, max);

A file may hold several `!directory:` sections (the camera data files do); each section is returned separately.
"""
import re

ASSIGN = re.compile(r"^(?:\t|    )('(?:[^'\\]|\\.)*'|[^\s=]+) = (.*?);\s*$")
RANGE = re.compile(r"^(.*?)\s*\((-?[\d.e+-]+), (-?[\d.e+-]+)\)$")


def scalar(text):
    t = text.strip()
    if t in ("true", "false"):
        return t == "true"
    if t.startswith("[") and t.endswith("]"):
        return [scalar(x) for x in t[1:-1].split()]
    try:
        return int(t) if re.fullmatch(r"-?\d+", t) else float(t)
    except ValueError:
        return t


def parse(text):
    """Returns a list of sections: {'root': str, 'groups': {group_path: {name: (value, lo, hi)}}}."""
    sections, cur, group = [], None, None
    for line in text.replace("\r", "").split("\n"):
        if line.startswith("!directory:"):
            cur = {"root": line[len("!directory:"):].strip(), "groups": {}}
            sections.append(cur)
            group = None
        elif cur is not None and re.match(r"^\t?[^\t:][^:]*:$", line) and not line.startswith(("\t'", "    ")):
            group = line.strip()[:-1]
            cur["groups"].setdefault(group, {})
        elif cur is not None and group is not None:
            m = ASSIGN.match(line)
            if m:
                name = m.group(1).strip("'")
                name = re.sub(r"^\d+[a-z]?;\s*", "", name)
                body = m.group(2)
                r = RANGE.match(body)
                val, lo, hi = (scalar(r.group(1)), float(r.group(2)), float(r.group(3))) if r else (scalar(body), None, None)
                cur["groups"][group][name] = (val, lo, hi)
    return sections
