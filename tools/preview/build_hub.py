#!/usr/bin/env python3
"""Build the static hub: out/preview/{index.html, docs/, vendor/, xref.json}.

out/preview/viewer/ is owned by export_viewer.py and is never touched here.
Run with: python3 -I tools/preview/build_hub.py
"""
import hashlib
import os
import html
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DOCS = ROOT / "docs"
OUT = ROOT / "out" / "preview"
VENDOR = OUT / "vendor"
VIEWER_INDEX = ROOT / "out" / "viewer" / "index-v3.json"
NAMES = ROOT / "analysis" / "ark-names.tsv"

NPM = {
    "docsify@4.13.1": {
        "lib/docsify.min.js": "docsify.min.js",
        "lib/themes/vue.css": "vue.css",
        "lib/plugins/search.min.js": "search.min.js",
    },
    "mermaid@11.6.0": {"dist/mermaid.min.js": "mermaid.min.js"},
    "docsify-mermaid@2.0.1": {"dist/docsify-mermaid.js": "docsify-mermaid.js"},
}

FENCE = re.compile(r"^(\s*)(```|~~~)")
TICK = re.compile(r"(?<!`)`([^`\n]+)`(?!`)")
MDLINK = re.compile(r"(?<!!)\[([^\]]+)\]\(([^)\s]+)\)")


def vendor():
    VENDOR.mkdir(parents=True, exist_ok=True)
    for pkg, files in NPM.items():
        if all((VENDOR / v).exists() for v in files.values()):
            continue
        with tempfile.TemporaryDirectory() as t:
            subprocess.run(["npm", "pack", pkg, "--silent"], cwd=t, check=True, stdout=subprocess.DEVNULL)
            tgz = next(Path(t).glob("*.tgz"))
            subprocess.run(["tar", "-xzf", str(tgz), "-C", t], check=True)
            for src, dst in files.items():
                shutil.copy(Path(t) / "package" / src, VENDOR / dst)


def known_targets():
    """(archive basename -> id, entry path -> archive id) from the viewer index and the name table."""
    arks, seen = {}, {}
    if VIEWER_INDEX.exists():
        for a in json.load(open(VIEWER_INDEX)):
            if a.startswith("@"):
                continue
            seen.setdefault(a.rsplit("/", 1)[-1], []).append(a)
        arks = {b: v[0] for b, v in seen.items() if len(v) == 1}
    paths = {}
    for line in NAMES.read_text(encoding="utf-8", errors="replace").splitlines()[1:]:
        c = line.split("\t")
        if len(c) >= 7 and "/" in c[1]:
            paths[c[1]] = c[6].split(",")[0]
    return arks, paths


def title_of(md):
    m = re.search(r"^#\s+(.+)$", md, re.M)
    return m.group(1).strip() if m else None


def anchor(href_kind, key):
    if href_kind == "ark":
        return f"../viewer-full/#ark={key}"
    return f"../viewer-full/#q={key}"


NOTE_FILES, REVIEW_FILES = {}, {}
CODE_DOC = re.compile(r"^docs/(review/)?(\d{2}[a-c]?)(?:-[\w-]+)?(?:\.md)?(?:\s+(?:§|section\s+)[\d.]+)?$")
PLAIN_DOC = re.compile(r"(?<![\w/.`-])docs/(review/)?(\d{2}[a-c]?)((?:\s*,\s*\d{2}[a-c]?(?=\s*(?:[|,;)]|\.(?:\s|$)|$)))*)(?![\w-])")


def doc_maps():
    NOTE_FILES.clear()
    REVIEW_FILES.clear()
    for f in DOCS.glob("[0-9][0-9]*.md"):
        NOTE_FILES[re.match(r"\d{2}[a-c]?(?=-)", f.name).group()] = f.name
    for f in (DOCS / "review").glob("[0-9][0-9]*.md"):
        REVIEW_FILES[re.match(r"\d{2}b?(?=-)", f.name).group()] = "review/" + f.name


def doc_target(review, key):
    return (REVIEW_FILES if review else NOTE_FILES).get(key)


def plain_doc(m):
    review, key, rest = m.group(1), m.group(2), m.group(3)
    target = doc_target(review, key)
    if not target:
        return m.group(0)
    out = f"[docs/{review or ''}{key}](/{target})"
    for k in re.findall(r"\d{2}[a-c]?", rest):
        t = doc_target(review, k)
        out += ", " + (f"[{k}](/{t})" if t else k)
    return out


def transform(rel, text, arks, paths, xref, doc_title):
    out, fence = [], None
    src_dir = (DOCS / rel).parent

    def drop_outside(m):
        label, href = m.group(1), m.group(2)
        if re.match(r"^(https?:|#|mailto:)", href):
            return m.group(0)
        target = (src_dir / href.split("#")[0]).resolve()
        if DOCS.resolve() in target.parents or target == DOCS.resolve():
            return m.group(0)
        return f"`{label.strip('`')}`" if "`" not in label else label

    def link_tick(m):
        tok = m.group(1)
        d = CODE_DOC.match(tok)
        if d and doc_target(d.group(1), d.group(2)):
            return f"[`{tok}`](/{doc_target(d.group(1), d.group(2))})"
        g = re.match(r"^docs/(.+\.md)$", tok)
        if g and (DOCS / g.group(1)).is_file():
            return f"[`{tok}`](/{g.group(1)})"
        if tok in paths:
            kind, key, ark = "path", tok, paths[tok]
            href = anchor("path", tok)
        else:
            base = tok.rsplit("/", 1)[-1]
            if not base.endswith(".ark") or base not in arks:
                return m.group(0)
            kind, key = "ark", arks[base]
            href = anchor("ark", key)
        xref[kind].setdefault(key, {}).setdefault(str(rel), doc_title)
        return f'<a href="{html.escape(href)}" target="_self"><code>{html.escape(tok)}</code></a>'

    for line in text.splitlines():
        f = FENCE.match(line)
        if f:
            fence = None if fence == f.group(2) else (fence or f.group(2))
            out.append(line)
            continue
        if fence:
            out.append(line)
            continue
        line = MDLINK.sub(drop_outside, line)
        if not re.match(r"^\s*\|?\s*[-:| ]+$", line):
            parts = re.split(r"(\[[^\]]*\]\([^)]*\)|<a [^>]*>.*?</a>)", line)
            def process(piece):
                bits = re.split(r"(`[^`\n]+`)", piece)
                return "".join(TICK.sub(link_tick, b) if j % 2 else PLAIN_DOC.sub(plain_doc, b) for j, b in enumerate(bits))
            line = "".join(p if i % 2 else process(p) for i, p in enumerate(parts))
        out.append(line)
    return "\n".join(out) + "\n"


TEASERS = Path(__file__).parent / "teasers.json"


def load_teasers():
    if not TEASERS.exists():
        return {"highlights": [], "briefs": {}, "examples": [], "brief_examples": {}}
    return json.loads(TEASERS.read_text(encoding="utf-8"))


def example_tile(e, viewer_dir="../viewer-full/", assets="../assets/"):
    return (f'<a class="ex" href="{viewer_dir}{html.escape(e["href"])}" target="_self">'
            f'<img src="{assets}{e["thumb"]}" alt="" loading="lazy">'
            f'<span class="ex-k">{html.escape(e["kind"])}</span><b>{html.escape(e["title"])}</b>'
            f'<span class="ex-c">{html.escape(e["caption"])}</span></a>')


def example_row(ids, teasers):
    by_id = {e["id"]: e for e in teasers["examples"]}
    tiles = "".join(example_tile(by_id[i]) for i in ids if i in by_id)
    return f'<div class="ex-row">{tiles}</div>' if tiles else ""


def doc_href(doc):
    return "#/" + doc.removesuffix(".md")


def inbrief(rel, text, teasers):
    related = [h for h in teasers["highlights"] if any(c["doc"] == rel for c in h["chapters"])]
    box = [f'<aside class="inbrief"><b>In brief</b>{lines(text)}']
    if related:
        links = " · ".join(f'<a href="#/highlights">{html.escape(h["hook"])}</a>' for h in related[:2])
        box.append(f'<span class="more">Highlights: {links}</span>')
    box.append(example_row(teasers["brief_examples"].get(rel, []), teasers))
    box.append("</aside>")
    return "".join(box)


START_HERE = ('<aside class="inbrief"><b>Start here</b>New to this corpus? Read the <a href="#/guide">reader\'s guide</a>, '
              'skim the <a href="#/highlights">highlights</a>, then open a <a href="#/review/00-plan">review chapter</a> or '
              'browse the data in the <a href="../viewer-full/" target="_self">viewer</a>.</aside>')


def add_brief(rel, text, teasers):
    brief = teasers["briefs"].get(rel) if rel != "README.md" else None
    if rel == "README.md" and teasers["highlights"]:
        lines = text.split("\n")
        for i, line in enumerate(lines):
            if line.startswith("# "):
                return "\n".join(lines[: i + 1] + ["", START_HERE, ""] + lines[i + 1 :])
    if not brief:
        return text
    lines = text.split("\n")
    for i, line in enumerate(lines):
        if line.startswith("# "):
            return "\n".join(lines[: i + 1] + ["", inbrief(rel, brief, teasers), ""] + lines[i + 1 :])
    return text


TAG_CLASS = {"obs": "obs", "inf": "inf", "?": "unk", "ctx": "ctx", "ctx?": "ctx", "run": "run", "cad": "run"}


def badges(text):
    def one(m):
        key = m.group(1)
        weak = " tag-weak" if key == "ctx?" else ""
        return f'<span class="tag tag-{TAG_CLASS[key]}{weak}">{key}</span>'
    return re.sub(r"\[(obs|inf|\?|ctx\?|ctx|run|cad)\]", one, html.escape(text))


SENTENCE = re.compile(r"(?<=[.?!])\s+(?=[A-Z])")


def lines(text):
    return "<br>".join(badges(part) for part in SENTENCE.split(text))


def highlight_card(h, docs="", viewer_dir="../viewer-full/", assets="../assets/", examples=()):
    chapters = " ".join(f'<a href="{docs}{doc_href(c["doc"])}">{html.escape(c["label"])}</a>' for c in h["chapters"])
    viewer = ""
    if h.get("viewer"):
        viewer = f'<a href="{viewer_dir}{html.escape(h["viewer"]["href"])}" target="_self">{html.escape(h["viewer"]["label"])} ↗</a>'
    ex = next((e for e in examples if e["id"] == h.get("example")), None)
    thumb = example_tile(ex, viewer_dir, assets) if ex else ""
    return (f'<div class="hcard"><h3>{html.escape(h["hook"])}</h3><p>{lines(h["answer"])}</p>{thumb}'
            f'<div class="go">{chapters} {viewer}</div></div>')


def build_docs(teasers):
    doc_maps()
    dst = OUT / "docs"
    if dst.exists():
        shutil.rmtree(dst)
    dst.mkdir(parents=True)
    arks, paths = known_targets()
    xref = {"ark": {}, "path": {}}
    titles = {}
    for p in sorted(DOCS.rglob("*")):
        rel = p.relative_to(DOCS)
        if p.is_dir() or rel.name in ("index.html", "_sidebar.md"):
            continue
        (dst / rel).parent.mkdir(parents=True, exist_ok=True)
        if p.suffix == ".md":
            txt = p.read_text(encoding="utf-8")
            title = title_of(txt) or rel.stem
            titles[str(rel)] = title
            body = transform(rel, txt, arks, paths, xref, title)
            (dst / rel).write_text(add_brief(str(rel), body, teasers), encoding="utf-8")
        else:
            shutil.copy(p, dst / rel)
    return xref, titles


def sidebar_groups():
    groups, cur = [], None
    for line in (DOCS / "_sidebar.md").read_text(encoding="utf-8").splitlines():
        m = re.match(r"^- (?!\[)(.+)$", line)
        if m:
            cur = (m.group(1), [])
            groups.append(cur)
            continue
        m = re.match(r"^\s+- \[(.+?)\]\((.+?)\)", line)
        if m and cur:
            cur[1].append((m.group(1), m.group(2)))
    return groups


def write_entities(xref, titles):
    def rows(d, label):
        yield f"| {label} | Cited in |\n|---|---|\n"
        for key in sorted(d):
            cites = ", ".join(f"[{t}]({r})" for r, t in sorted(d[key].items()))
            href = anchor("ark" if label == "Archive" else "path", key)
            yield f'| <a href="{html.escape(href)}" target="_self"><code>{html.escape(key)}</code></a> | {cites} |\n'

    md = ["# Entities\n\nEvery archive and every named entry that the chapters cite, with the chapters that cite it. "
          "Each name opens the data viewer on that resource; the viewer lists the same chapters on the entry page.\n\n",
          "## Archives\n\n", *rows(xref["ark"], "Archive"), "\n## Entries\n\n", *rows(xref["path"], "Entry")]
    (OUT / "docs" / "entities.md").write_text("".join(md), encoding="utf-8")
    titles["entities.md"] = "Entities"


def write_highlights(teasers, titles):
    if not teasers["highlights"]:
        return
    cards = "\n".join(highlight_card(h, examples=teasers["examples"]) for h in teasers["highlights"])
    md = ("# Highlights\n\nThe corpus is dense. These are the findings that make the best entry points: each one is a question the "
          "reverse engineering answered, in two lines, with the chapter that proves it and, when there is one, the data to look at.\n\n"
          f'<div class="hcard-grid">\n{cards}\n</div>\n')
    (OUT / "docs" / "highlights.md").write_text(md, encoding="utf-8")
    titles["highlights.md"] = "Highlights"


def write_docsify(groups, titles, static_diagrams=False):
    sidebar = (DOCS / "_sidebar.md").read_text(encoding="utf-8").rstrip("\n")
    if TEASERS.exists():
        sidebar = sidebar.replace("- [Reader's guide](guide.md)", "- [Reader's guide](guide.md)\n- [Highlights](highlights.md)", 1)
    sidebar = re.sub(r"\]\((?![a-z]+:|/|#)([^)]+)\)", r"](/\1)", sidebar)
    sidebar = sidebar.replace("- Review\n  - [Review plan](/review/00-plan.md)\n", "- [Review](/review/00-plan.md)\n", 1)
    papers = papers_meta(load_teasers())
    if papers:
        group = "- The papers\n" + "".join(f"  - [{i} · {t}](/{k})\n" for i, (k, t, _) in enumerate(papers, 1))
        sidebar = sidebar.replace("- [Home](/README.md)\n", group, 1)
        sidebar = sidebar.replace("  - [Blog: reading Split/Second from the inside](/blog.md)\n", "", 1)
        sidebar = sidebar.replace("- [Highlights](/highlights.md)", "- [Highlights](/highlights.md)\n- [Play the port](/play.md)\n- [Roadmap](/roadmap.md)\n- [Visualizations and playgrounds](/viz.md)\n- [Trivia](/trivia.md)\n- [Topics](/topics.md)\n- [Logbook (index of the notes)](/README.md)", 1)
    side = [sidebar, "- Cross-references", "  - [Entities (archives and entries)](/entities.md)", ""]
    (OUT / "docs" / "_sidebar.md").write_text("\n".join(side), encoding="utf-8")
    # the same entries with the numbered notes gathered in one list, in chapter order (the sidebar's "group by" switch)
    notes, kept, groups_out, cur = [], [], [], None
    for line in "\n".join(side).splitlines():
        m = re.match(r"^- (?!\[)(.+)$", line)
        if m:
            cur = [line, []]
            groups_out.append(cur)
            continue
        item = re.match(r"^  - \[(.+?)\]\(/(\d{2})([a-c]?)-[^)]*\.md\)$", line)
        if item and cur is not None:
            notes.append((int(item.group(2)), item.group(3), line))
        elif cur is not None and line.startswith("  - "):
            cur[1].append(line)
        else:
            groups_out.append([line, None])
    notes.sort()
    flat = ["- Notes, in chapter order"] + [n[2] for n in notes]
    outl, placed = [], False
    for head, items in groups_out:
        if items is None:
            outl.append(head)
            continue
        if not items:
            if not placed:
                outl += flat
                placed = True
            continue
        outl += [head] + items
    if not placed:
        outl += flat
    (OUT / "docs" / "_sidebar-chapters.md").write_text("\n".join(outl) + "\n", encoding="utf-8")
    (OUT / "docs" / "index.html").write_text("""<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <title>Split/Second port: documentation</title>
  <link rel="stylesheet" href="../vendor/vue.css">
  <link rel="stylesheet" href="../assets/hub.css">
</head>
<body>
  <div id="app">Loading…</div>
  <script>
    window.$docsify = {
      name: "Split/Second", loadSidebar: true, relativePath: true, homepage: "blog.md", alias: (() => { let t = "/_sidebar.md"; try { if (localStorage.getItem("hub:sidebar") === "chapters") t = "/_sidebar-chapters.md"; } catch (e) { /* storage blocked */ } return { "/.*/_sidebar.md": t, "/_sidebar.md": t }; })(), subMaxLevel: 3, auto2top: true,
      search: { placeholder: "Search the docs", noData: "No results", depth: 3, maxAge: 86400000, paths: @@PATHS@@ },
    };
  </script>
@@MERMAID_HEAD@@  <script src="../assets/docs-tags.js"></script>
  <script src="../assets/docs-sidebar.js"></script>
  <script src="../assets/hub-nav.js" data-mode="fixed" defer></script>
  <script src="../vendor/docsify.min.js"></script>
  <script src="../vendor/search.min.js"></script>
@@MERMAID_TAIL@@  <script src="../assets/docs-diagrams.js"></script>
  <script src="../assets/docs-zoom.js"></script>
  <script src="../assets/docs-anchors.js"></script>
  <script src="../assets/docs-scroll.js"></script>
  <script src="../assets/docs-widgets.js"></script>
  <script src="../assets/docs-trail.js"></script>
  <script src="../assets/docs-hole.js"></script>
  <script src="../assets/docs-prov.js"></script>
  <script src="../assets/docs-sticky.js"></script>
  <script src="../assets/docs-layout.js"></script>
  <script src="../assets/docs-topics.js"></script>
</body>
</html>
""".replace("@@PATHS@@", json.dumps(["/" + k[:-3] for k in sorted(titles) if k.endswith(".md")]))
        .replace("@@MERMAID_HEAD@@", "" if static_diagrams else '  <script src="../vendor/mermaid.min.js"></script>\n  <script>\n    mermaid.initialize({ startOnLoad: true, theme: matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "default" });\n  </script>\n')
        .replace("@@MERMAID_TAIL@@", "" if static_diagrams else '  <script src="../vendor/docsify-mermaid.js"></script>\n'), encoding="utf-8")


def copy_assets():
    dst = OUT / "assets"
    shutil.rmtree(dst, ignore_errors=True)
    shutil.copytree(Path(__file__).parent / "assets", dst)
    shutil.rmtree(OUT / "extras", ignore_errors=True)
    if EXTRAS.exists():
        shutil.copytree(EXTRAS, OUT / "extras")


VIEWERS = ("viewer", "viewer-full")


def patch_viewer():
    for v in VIEWERS:
        page = OUT / v / "index.html"
        if not page.exists():
            continue
        html_ = page.read_text(encoding="utf-8")
        if "hub-nav.js" in html_:
            continue
        tags = ('<link rel="stylesheet" href="../assets/hub.css">\n'
                '<script src="../assets/hub-nav.js" data-mode="flow" defer></script>\n')
        page.write_text(html_.replace("</head>", tags + "</head>", 1), encoding="utf-8")


def reduced_viewer_links():
    """REDUCED_VIEWER=1: point every link at viewer/ while viewer-full/ is not published."""
    pats = [('href="viewer-full/', 'href="viewer/'), ('href="../viewer-full/', 'href="../viewer/'), ('"viewer-full/"', '"viewer/"'), ("../viewer-full/", "../viewer/")]
    for f in list(OUT.glob("*.html")) + list((OUT / "docs").glob("*.md")) + list((OUT / "docs").glob("**/*.md")) + list((OUT / "assets").glob("*.js")) + list((OUT / "extras").glob("*.html")) + [OUT / "docs" / "highlights.md", OUT / "docs" / "samples.json"]:
        if not f.is_file():
            continue
        t = f.read_text(encoding="utf-8")
        n = t
        for a, b in pats:
            n = n.replace(a, b)
        n = re.sub(r"\]\((\.\./)?viewer-full/", lambda m: "](" + (m.group(1) or "") + "viewer/", n)
        if n != t:
            f.write_text(n, encoding="utf-8")


def version_assets():
    """?v=<hash> on every shared asset reference, so nginx can serve them as immutable."""
    names = {f.name: hashlib.sha256(f.read_bytes()).hexdigest()[:8] for f in (OUT / "assets").iterdir() if f.is_file()}
    for page in (OUT / "index.html", OUT / "docs" / "index.html", *(OUT / v / "index.html" for v in VIEWERS), *sorted((OUT / "extras").glob("*.html"))):
        if not page.exists():
            continue
        text = page.read_text(encoding="utf-8")
        for name, h in names.items():
            text = re.sub(rf'assets/{re.escape(name)}(\?v=[0-9a-f]+)?"', f'assets/{name}?v={h}"', text)
        page.write_text(text, encoding="utf-8")


def write_offline(static_diagrams):
    """offline.json (what the Offline button caches) and sw.js at the site root."""
    files = ["", "docs/"]
    skip = () if not static_diagrams else ("vendor/mermaid", "vendor/docsify-mermaid")
    for top in ("index.html", "xref.json"):
        files.append(top)
    for d in ("docs", "assets", "vendor", "extras"):
        for f in sorted((OUT / d).rglob("*")):
            rel = f.relative_to(OUT).as_posix()
            if f.is_file() and not rel.endswith(".gz") and not rel.startswith(skip):
                files.append(rel)
    size = sum((OUT / f).stat().st_size for f in files if f and (OUT / f).is_file())
    (OUT / "offline.json").write_text(json.dumps({"files": files, "bytes": size}, separators=(",", ":")), encoding="utf-8")
    shutil.copy(Path(__file__).parent / "sw.js", OUT / "sw.js")


PAPERS = [
    ("blog.md", "Gravity is 16, except for the cars", "The engine from the inside: a 30 fps picture over a 60 Hz simulation, a rewind authored by level designers, and cars that skip Havok's vehicle kit."),
    ("post-2-data.md", "What 4.3 GiB of unnamed data holds", "How file names came back from hashes, what the 37,113 entries are, and the map of references between them."),
    ("post-3-method.md", "How an AI-assisted analysis stays honest", "Checks written before the sentences that rely on them, the mistakes that taught something, and the limits."),
    ("post-4-visualization.md", "A window on 37,113 files", "The data viewer, the rabbit-hole map of the notes, and why every brick underneath has to be right; an old racing game as a classroom."),
]


def papers_meta(teasers):
    out = []
    for key, title, abstract in PAPERS:
        f = DOCS / key
        if not f.exists():
            continue
        m = re.search(r"^# (.+)$", f.read_text(encoding="utf-8"), re.M)
        out.append((key, m.group(1).strip() if m else title, teasers["briefs"].get(key, abstract)))
    return out


TRIVIA = Path(__file__).parent / "trivia.json"
EXTRAS = Path(__file__).parent / "extras"


def load_trivia():
    return json.loads(TRIVIA.read_text(encoding="utf-8")) if TRIVIA.exists() else []


def trivia_li(t, docs=""):
    fact = re.sub(r"`([^`]+)`", lambda m: f"<code>{html.escape(m.group(1))}</code>", html.escape(t["fact"], quote=False).replace("&#x27;", "'"))
    return f'<li>{fact} {badges("[" + t["tag"] + "]")} <a href="{docs}#/{t["doc"]}">{html.escape(t["label"])}</a></li>'


def write_samples(xref):
    """docs/samples.json: for each page, the entries and archives it cites, as viewer links (the dropdown of the layout maps)."""
    per = {}
    rank = lambda k: (0 if re.search(r"\.(model|tex|textures|lip|fev|fsb|irds|rdhs|cxf|sav|xml)$", k) else 1, len(k))
    for kind in ("path", "ark"):
        for key, docs in xref[kind].items():
            for rel in docs:
                per.setdefault(rel, []).append((rank(key), kind, key))
    out = {}
    for rel, items in per.items():
        items.sort()
        seen, lst = set(), []
        for _, kind, key in items:
            if key in seen:
                continue
            seen.add(key)
            lst.append({"label": key.rsplit("/", 1)[-1] if kind == "path" else key, "title": key, "href": anchor(kind, key)})
            if len(lst) == 10:
                break
        out[rel] = lst
    (OUT / "docs" / "samples.json").write_text(json.dumps(out, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")


def docsify_slug(text, seen):
    """The id docsify gives a heading (same steps as its slugify), with its -1, -2 suffix for repeated headings of a page."""
    t = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", text)
    t = "".join(c if i % 2 else re.sub(r"[*_~]", "", c) for i, c in enumerate(re.split(r"`([^`]*)`", t))).replace("&", "&amp;").replace("'", "&#39;").replace("<", "&lt;").replace(">", "&gt;").replace('"', "&quot;")
    slug = t.lower().strip()
    slug = re.sub(r"<[^>\d]+>", "", slug)
    slug = re.sub(r"[\u2000-\u206F\u2E00-\u2E7F\\'!\"#$%&()*+,./:;<=>?@\[\]^`{|}~]", "", slug)
    slug = re.sub(r"\s", "-", slug)
    slug = re.sub(r"-+", "-", slug)
    slug = re.sub(r"^(\d)", r"_\1", slug)
    n = seen.get(slug)
    seen[slug] = 0 if n is None else n + 1
    return slug if n is None else f"{slug}-{n + 1}"


WIDGET_NAMES = {"hash": ("Hash a path", "type a path, see the 32-bit hash computed byte by byte and look it up in the viewer"),
                "lzss": ("LZSS compressor and decoder", "compress any text with the game's scheme and replay the decoder item by item"),
                "airace": ("AI race replay", "eight AI cars on a real track from a headless sandbox race, with standings and speeds")}


def write_viz(titles):
    out = OUT / "docs"
    found = {"widget": [], "layout": [], "mermaid": [], "image": []}
    for p in sorted(out.rglob("*.md")):
        rel = str(p.relative_to(out))
        if rel in ("viz.md", "topics.md", "entities.md", "highlights.md", "trivia.md") or rel not in titles:
            continue
        seen, head, fence, rows = {}, None, False, []
        lines = p.read_text(encoding="utf-8").split("\n")
        for i, ln in enumerate(lines):
            if ln.lstrip().startswith("```"):
                fence = not fence
            if fence and ln.lstrip().startswith("```") and ln.strip() == "```mermaid" or (not fence and False):
                pass
            if ln.strip() == "```mermaid" or ln.startswith('<figure class="dg"'):
                found["mermaid"].append(("mermaid", rel, head))
            if fence:
                continue
            for im in re.finditer(r"!\[([^\]]*)\]\(([^)\s]+)", ln):
                found["image"].append((im.group(1), rel, head, im.group(2)))
            m = re.match(r"^(#{1,4})\s+(.*)$", ln)
            if m:
                head = (m.group(2).strip(), docsify_slug(m.group(2).strip(), seen))
                continue
            w = re.search(r'data-widget="(\w+)"', ln)
            if w and w.group(1) in WIDGET_NAMES:
                found["widget"].append((w.group(1), rel, head))
            if ln.startswith("|") and i + 1 < len(lines) and re.match(r"^\|[\s:|-]+\|?$", lines[i + 1]):
                heads = [h.strip().lower() for h in ln.strip("|").split("|")]
                if any(h in ("offset", "off") for h in heads) and (any(h in ("size", "len", "length", "bytes", "stored") for h in heads) or len(heads) >= 2):
                    nrows = 0
                    for r in lines[i + 2:]:
                        if not r.startswith("|"):
                            break
                        nrows += 1
                    if nrows >= 3:
                        found["layout"].append(("layout", rel, head))
    def short(t, n=60):
        t = re.sub(r"\*\*|`|\[(?:obs|inf|\?|ctx\??|run)\]|<[^>]+>", "", t).strip()
        t = re.sub(r"^\d+[a-z]?\s*[—-]\s*", "", t)
        t = re.split(r":\s", t)[0]
        return t if len(t) <= n else t[: n - 1].rstrip() + "…"

    def link(rel, head):
        route = "/" + rel[:-3]
        num = re.match(r"^(\d+[a-z]?)\s*[—-]", titles[rel].split(" · ")[0])
        where = (num.group(1) + " " if num else "") + short(titles[rel].split(" · ")[0], 38)
        return f"[{where}{' · ' + short(head[0], 70) if head else ''}](/{rel}{'#' + head[1] if head else ''})"
    md = ["# Visualizations and playgrounds\n\nEverything on this site that can be played with or explored, with a link to the place in the documentation that explains it. Interactive blocks are built from measured data (never invented); each one sits beside the text that states the facts.\n"]
    md.append("## Playgrounds\n\n- <b><a href=\"../play/\" target=\"_self\">The browser build</a></b>: the first lap of a level over your own game files, with AI opponents, blow-ups on demand, a debug overlay ([notes and limits](/play.md)).\n"
              "- <b><a href=\"../native/ss-native-win64.zip\" target=\"_self\">Windows build</a></b> and <b><a href=\"../native/ss-native-linux-amd64.tgz\" target=\"_self\">Linux build</a></b>: the same port natively, with a local test log ([how to use it](/play.md)).\n"
              "- <b><a href=\"../extras/cameras.html\" target=\"_self\">Interactive cameras</a></b>: how the game films destruction, 2,791 camera sections, the director's grammar and nine staging diagrams, animated.\n"
              "- <b><a href=\"../viewer/\" target=\"_self\">The data viewer</a></b>: the 37,113 entries as bytes, models, textures, sound and video; the size map (`Map`), the hex view with decoded fields and a minimap, cross-references ([how it works](/50-data-viewer.md)).\n")
    md.append("## Interactive blocks inside the notes\n\n")
    for kind, (name, desc) in WIDGET_NAMES.items():
        for k, rel, head in [f for f in found["widget"] if f[0] == kind]:
            md.append(f"- **{name}**, {desc}: {link(rel, head)}\n")
    md.append("\n## Layout maps\n\nEvery table of offsets and sizes gets an interactive map above it: blocks sized by their bytes, a tooltip with the contents, a jump to the row, and a list of viewer samples.\n\n")
    for _, rel, head in found["layout"]:
        md.append(f"- {link(rel, head)}\n")
    from collections import defaultdict
    by = defaultdict(list)
    for _, rel, head in found["mermaid"]:
        by[rel].append(head)
    md.append(f"\n## Diagrams ({len(found['mermaid'])})\n\nThe flow, state and sequence diagrams of the notes, by page; each link opens the section that holds the diagram (click a diagram to zoom and pan).\n\n")
    for rel in sorted(by):
        heads = by[rel]
        md.append(f"- {link(rel, None).rsplit('](', 1)[0]}]({'/' + rel}) ({len(heads)}): " + " · ".join(f"[{short(h[0], 38)}](/{rel}#{h[1]})" for h in heads if h) + "\n")
    md.append(f"\n## Figures and screenshots ({len(found['image'])})\n\n")
    for alt, rel, head, src in found["image"]:
        md.append(f"- {link(rel, head)}: {short(alt or src.rsplit('/', 1)[-1], 60)}\n")
    md.append("\n## Navigation aids\n\n- **Down the rabbit hole** (end of most notes): a map of the subjects a page touches and where each is discussed most; hover or click a page for the sentences and sections, switch to *By chapter* (subjects along the chapters), *Paths* or *List*, and a path bar at the bottom right to climb back. How to use it: [reading paths](/guide.md#_3-reading-paths).\n- **Group by** (sidebar): notes by theme or by chapter order. **Sticky bar**: where you are in the page. **Topics**: [pages by topic](/topics.md).\n- **Link previews**: hover (mouse) or long-press (touch) any link to see the start of its target; links inside a card preview in turn, *Dig deeper* continues in the rabbit panel. **Cited by** (panel footer) lists the notes that link to the current one; the sticky bar names the subjects of the section on screen.\n- **Offline**: the *Offline* button of the top bar caches the notes, diagrams and search (about 13 MB) for reading without a network; the viewer and the game are not included.\n")
    md.append("\n## Tools in the viewer\n\n- **Size map**: <a href=\"../viewer/#view=map\" target=\"_self\">archives by size</a>, with filters and drill-down.\n- **Hex view**: decoded fields in six colours, sections, a minimap of the whole entry, bookmarks, search, *Copy as* C or Rust with a comment per recognised field.\n- **Previews**: textures (every channel), models (orbit, wireframe), sounds (waveform and playback), Bink video, AI lanes.\n")
    (out / "viz.md").write_text("".join(x if x.endswith("\n") else x + "\n" for x in md), encoding="utf-8")
    titles["viz.md"] = "Visualizations and playgrounds"


def write_trails(titles, xref):
    """docs/graph.json (+ graph-ctx.json), the relation graph behind the "rabbit hole": for each note, the subjects it touches (terms of the glossary of review chapter 17, then names that
    recur across the notes), each with its meaning and the pages where it is discussed most."""
    import math
    out = OUT / "docs"
    notes = sorted(k for k in titles if k.endswith(".md") and re.match(r"^(review/)?\d", k) and "/" not in k.replace("review/", "", 1) and (DOCS / k).exists())
    text = {k: (DOCS / k).read_text(encoding="utf-8") for k in notes}
    from collections import Counter
    tok = {k: Counter(re.findall(r"[a-z0-9_:+.-]+", v.lower())) for k, v in text.items()}
    for k in tok:  # a token followed by punctuation of the prose counts as the bare token
        for w in [w for w in tok[k] if w[-1:] in ".:-" or w[:1] in ".:-"]:
            tok[k][w.strip(".:-")] += tok[k][w]
    low = {k: v.lower() for k, v in text.items()}
    glossary = {}
    ann = (DOCS / "review" / "17-annexes.md").read_text(encoding="utf-8")
    sect = ann[ann.index("## 1. Glossary"):ann.index("## 2. ")]
    for ln in sect.splitlines():
        c = [x.strip() for x in ln.strip().strip("|").split("|")]
        if len(c) >= 3 and ln.startswith("|") and not set(c[0]) <= set("-: ") and c[0].lower() != "term":
            term = c[0].strip("`")
            if len(term) >= 3 and term.lower() not in ("check", "mistake", "note", "chapter"):
                glossary[term] = re.sub(r"\[([^\]]*)\]\([^)]*\)|[`*]", lambda m: m.group(1) or "", c[1])
    auto = set()
    stop = re.compile(r"^(0x|[0-9]|true$|false$|none$|some$|self$|null$|u8$|u16$|u32$|f32$|i32$|bool$)", re.I)
    for t in text.values():
        for m in set(re.findall(r"`([A-Za-z][A-Za-z0-9_:.+-]{3,38})`", t)):
            if not stop.match(m) and "/" not in m and not re.search(r"\.(rs|py|md|tsv|ark|json)$", m) and re.search(r"[a-z][A-Z]|_|::|^ss-", m):
                auto.add(m)
    def count(term, k):
        w = term.lower()
        if re.fullmatch(r"[a-z0-9_:+.-]+", w):
            return tok[k].get(w, 0)
        return len(re.findall(r"(?<![\w])" + re.escape(w) + r"(?![\w])", low[k]))
    curated = json.loads((Path(__file__).parent / "topics.json").read_text(encoding="utf-8")).get("subjects", [])
    subjects, seen_low = {}, set()
    gl_low = {g.lower() for g in glossary}
    for term in curated + list(glossary) + [a for a in sorted(auto) if a.lower() not in gl_low]:
        if term.lower() in seen_low:
            continue
        seen_low.add(term.lower())
        per = {k: count(term, k) for k in notes}
        df = sum(1 for v in per.values() if v)
        if df >= 2 and (term in glossary or term in curated or df >= 4):
            subjects[term] = per
    N = len(notes)
    res, edges = {}, []
    for k in notes:
        cand = []
        for term, per in subjects.items():
            n = per[k]
            if n < 2:
                continue
            df = sum(1 for v in per.values() if v)
            score = n * math.log((N + 1) / df) * (1.8 if term in curated else 1.5 if term in glossary else 1.0)
            cand.append((score, term, n))
            edges.append([k, term, n, round(score, 3), round(per[k] / (len(text[k]) / 6000 + 1), 3)])
        cand.sort(reverse=True)
        items = []
        for _, term, n in cand:
            per = subjects[term]
            dens = lambda o: per[o] / (len(text[o]) / 6000 + 1)
            others = sorted(((dens(o), o) for o in per if o != k and per[o] >= 3), reverse=True)[:6]
            if not others:
                continue
            items.append({"t": term, "m": glossary.get(term) or glossary.get(term.lower()) or glossary.get(term.upper()) or "", "n": n,
                          "r": [{"to": o, "title": re.sub(r"^(?:chapter\s+)?\d+[a-z]?\s*[—:-]\s*", "", titles[o].replace("`", ""), flags=re.I).split(":")[0][:48], "n": per[o]} for _, o in others]})
            if len(items) == 6:
                break
        if items:
            res[k] = items
    short = lambda o: re.sub(r"^(?:chapter\s+)?\d+[a-z]?\s*[—:-]\s*", "", titles[o].replace("`", ""), flags=re.I).split(":")[0][:48]
    cited = {}
    for src, body in text.items():
        for m in re.finditer(r"\]\(/?((?:review/)?[0-9][0-9a-z-]*\.md)(?:#[^)]*)?\)", body):
            if m.group(1) in text and m.group(1) != src:
                cited.setdefault(m.group(1), Counter())[src] += 1
    cited = {k: [[p, n] for p, n in c.most_common(8)] for k, c in cited.items()}
    graph = {"pages": {k: short(k) for k in notes}, "subjects": {t: glossary.get(t) or glossary.get(t.lower()) or glossary.get(t.upper()) or "" for t in subjects},
             "cited": cited, "edges": edges, "doc": "edge = [page, subject, mentions, score of the subject for the page, mentions per 6000 chars]; contexts in graph-ctx.json"}
    (out / "graph.json").write_text(json.dumps(graph, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    sections = {}
    def sections_of(o):
        if o not in sections:
            seen, fence, head, slug, buf, out_ = {}, False, "", "", [], []
            for ln in text[o].splitlines():
                if ln.startswith("```"):
                    fence = not fence
                m = None if fence else re.match(r"^(#{2,4})\s+(.*?)(?:\s+:id=\S+)?\s*$", ln)
                if m:
                    out_.append((head, slug, " ".join(buf)))
                    head, slug, buf = re.sub(r"[`*]", "", m.group(2)), docsify_slug(m.group(2), seen), []
                elif not fence and not ln.startswith(("|", "<", "![")):
                    buf.append(ln)
            out_.append((head, slug, " ".join(buf)))
            sections[o] = out_
        return sections[o]
    def context(term, o):
        pat = re.compile(r"(?<![\w])" + re.escape(term) + r"(?![\w])", re.I)
        found = []
        for head, slug, body in sections_of(o):
            body = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", body)
            body = re.sub(r"[`*]|~~|<[^>]*>", "", body)
            hits = list(pat.finditer(body))
            if not hits:
                continue
            i = hits[0].start()
            a = max(body.rfind(". ", 0, i) + 2, i - 70, 0)
            b = body.find(". ", i)
            b = len(body) if b < 0 else b + 1
            if a > 0 and body[a - 1] != " " and body[a - 2:a] != ". ":
                a = body.find(" ", a) + 1
            if b > i + 110:
                b = body.rfind(" ", i, i + 110)
            snip = body[a:b].strip() + ("…" if b < len(body) and not body[:b].rstrip().endswith(".") else "")
            found.append((len(hits), slug, head, ("…" if a > 0 else "") + re.sub(r"^[-•]\s+|\s{2,}", " ", snip).strip()))
        found.sort(key=lambda x: -x[0])
        return [[sl, hd, sn] for _, sl, hd, sn in found[:4]]
    ctx = {}
    for items in res.values():
        for it in items:
            for r in it["r"]:
                ctx.setdefault(it["t"], {}).setdefault(r["to"], context(it["t"], r["to"]))
    (out / "graph-ctx.json").write_text(json.dumps(ctx, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")


def write_play(titles):
    p = Path(__file__).parent / "play.md"
    if p.exists():
        text = p.read_text(encoding="utf-8")
        cl = Path(__file__).parent / "play-changelog.md"
        manual = re.sub(r"<!--.*?-->\s*", "", cl.read_text(encoding="utf-8"), flags=re.S).strip() if cl.exists() else ""
        auto = subprocess.run(["git", "-C", str(ROOT), "log", "-n", "25", "--date=short", "--format=- %ad `%h` %s", "--", "ss", "tools/web-test"], capture_output=True, text=True).stdout.strip()
        build = (OUT / "play" / "BUILD.txt").read_text(encoding="utf-8").strip() if (OUT / "play" / "BUILD.txt").exists() else ""
        log = f"**Online build:** {build}\n\n{manual}\n\n### Recent commits touching the port (automatic)\n\n{auto}\n"
        (OUT / "docs" / "play.md").write_text(text.replace("@@CHANGELOG@@", log), encoding="utf-8")
        titles["play.md"] = "Play: the Rust port, as test builds"


SPLIT_MIN_WORDS = 9000
SPLIT_GROUP_WORDS = 1800


def _sections(text):
    """(intro, [(heading, body)]) of a page cut at its `## ` lines, outside code fences."""
    lines, intro, secs, fence = text.split("\n"), [], [], False
    for ln in lines:
        if ln.lstrip().startswith("```"):
            fence = not fence
        if not fence and ln.startswith("## "):
            secs.append([ln[3:].strip(), [ln]])
        elif secs:
            secs[-1][1].append(ln)
        else:
            intro.append(ln)
    return "\n".join(intro), [(h, "\n".join(b)) for h, b in secs]


def _absolute_links(body, rel):
    """Relative links and images of a part (which lives one folder deeper) made absolute from the docs root."""
    import posixpath
    here = posixpath.dirname(rel)

    def fix(target):
        if re.match(r"^(?:[a-z][a-z0-9+.-]*:|/|#|\.\./\.\./)", target):
            return target
        return "/" + posixpath.normpath(posixpath.join(here, target))

    body = re.sub(r"(\]\()([^)\s]+)", lambda m: m.group(1) + fix(m.group(2)), body)
    return re.sub(r'((?:href|src)=")([^"]+)(")', lambda m: m.group(1) + fix(m.group(2)) + m.group(3), body)


def prerender_mermaid():
    """Mermaid blocks become inline SVG (light and dark variants), drawn at build time: no 2.7 MB script, no layout shift, instant pages.
    Returns True when every block was rendered (the mermaid script is then left out of the docs page)."""
    import hashlib
    docs = sorted((OUT / "docs").rglob("*.md"))
    rx = re.compile(r"^```mermaid\n(.*?)\n```[ \t]*$", re.S | re.M)
    items = {}
    for p in docs:
        for m in rx.finditer(p.read_text(encoding="utf-8")):
            items[hashlib.sha1(m.group(1).encode()).hexdigest()[:12]] = m.group(1)
    if not items:
        return True
    cache = ROOT / "out" / "mermaid-cache"
    missing = {h: s for h, s in items.items() if not ((cache / f"{h}-l.svg").exists() and (cache / f"{h}-d.svg").exists())}
    if missing:
        tmp = ROOT / "out" / "mermaid-in.json"
        tmp.write_text(json.dumps(missing), encoding="utf-8")
        r = subprocess.run(["node", str(Path(__file__).parent / "prerender_mermaid.mjs"), str(tmp), str(cache), str(OUT / "vendor" / "mermaid.min.js")], capture_output=True, text=True)
        print(r.stdout.strip() or r.stderr.strip()[:300], file=sys.stderr)
    done = True

    def swap(m, name):
        nonlocal done
        h = hashlib.sha1(m.group(1).encode()).hexdigest()[:12]
        l, d = cache / f"{h}-l.svg", cache / f"{h}-d.svg"
        if not (l.exists() and d.exists()):
            done = False
            return m.group(0)
        clean = lambda f: re.sub(r"\n\s*\n", "\n", re.sub(r"<!--.*?-->", "", f.read_text(encoding="utf-8"), flags=re.S)).strip()
        (OUT / "docs" / "diagrams").mkdir(exist_ok=True)
        (OUT / "docs" / "diagrams" / f"{h}-l.svg").write_text(clean(l), encoding="utf-8")
        (OUT / "docs" / "diagrams" / f"{h}-d.svg").write_text(clean(d), encoding="utf-8")
        return f'<figure class="dg" data-dg="{h}" role="img" aria-label="Diagram, click to zoom and pan"></figure>'
    for p in docs:
        t = p.read_text(encoding="utf-8")
        t2 = rx.sub(lambda m: swap(m, p.name), t)
        if t2 != t:
            p.write_text(t2, encoding="utf-8")
    return done


def _words(t):
    return len(re.sub(r"<svg.*?</svg>", "", t, flags=re.S).split())


ABBR = {"e.g", "i.e", "vs", "etc", "cf", "no", "approx", "fig", "sec"}


def _sentences(line):
    """Splits a paragraph line after a full stop that is outside parentheses, brackets and code and is followed by a capital, a tag or a link."""
    out, depth, code, start = [], 0, False, 0
    for i, ch in enumerate(line):
        if ch == "`":
            code = not code
        elif not code:
            if ch in "([":
                depth += 1
            elif ch in ")]":
                depth = max(0, depth - 1)
            elif ch in ".!?" and depth == 0 and i + 2 < len(line) and line[i + 1] == " " and (line[i + 2].isupper() or line[i + 2] in "*[`("):
                word = re.search(r"([A-Za-z.]+)$", line[start:i])
                if ch != "." or not (word and word.group(1).lower().rstrip(".") in ABBR):
                    out.append(line[start:i + 1])
                    start = i + 2
    out.append(line[start:])
    return [x for x in out if x.strip()]


def _clauses(piece, sep=";"):
    """Cuts at the separator (a semicolon or a comma) outside parentheses, brackets and code."""
    out, depth, code, start = [], 0, False, 0
    for i, ch in enumerate(piece):
        if ch == "`":
            code = not code
        elif not code:
            if ch in "([":
                depth += 1
            elif ch in ")]":
                depth = max(0, depth - 1)
            elif ch == sep and depth == 0 and piece[i + 1:i + 2] == " ":
                out.append(piece[start:i].strip())
                start = i + 2
    out.append(piece[start:].strip())
    return [c for c in out if c]


def skimify(text):
    """Output only: a paragraph longer than 450 characters is cut after a sentence into blocks of 260 characters or more, so a note reads as short blocks (the sources are untouched)."""
    lines, out, para, fence = text.split("\n"), [], [], False
    plain = lambda l: l.strip() and not re.match(r"^(\s{2,}|#|\||>|<|[-*+] |\d+[.)] |!\[|:::|\[\^|---|===)", l)

    def flush():
        if not para:
            return
        text = " ".join(l.strip() for l in para)
        if len(text) < 450:
            out.append("\n".join(para))
        else:
            pieces, cur = [], ""
            for sent in _sentences(text):
                if cur and (sent.startswith("**") or len(sent) > 400):
                    pieces.append(cur)
                    cur = ""
                cur = f"{cur} {sent}".strip()
                if len(cur) >= 260:
                    pieces.append(cur)
                    cur = ""
            if cur:
                if len(cur) > 60 or not pieces:
                    pieces.append(cur)
                else:
                    pieces[-1] += " " + cur
            blocks = []
            for pc in pieces:
                cl = _clauses(pc) if len(pc) > 600 and len(_sentences(pc)) == 1 else []
                if len(cl) < 4 and len(pc) > 700 and len(_sentences(pc)) == 1 and ": " not in pc[:200]:
                    cm = _clauses(pc, ",")
                    if len(cm) >= 8:
                        blocks.append("\n".join("- " + c for c in cm))
                        continue
                if len(cl) >= 4:
                    tag = re.match(r"^\*\*\[[^\]]+\]\*\* ", cl[0])
                    label = re.match(r"^\*\*[^*]+:\*\* ", cl[0])
                    lead = ""
                    if tag:
                        cl = [cl[0][tag.end():]] + cl[1:]
                    elif label:
                        lead, cl = label.group(0).strip() + "\n", [cl[0][label.end():]] + cl[1:]
                    up = lambda c: c[0].upper() + c[1:] if c[0].islower() else c
                    blocks.append(lead + "\n".join("- " + (tag.group(0) if tag else "") + up(c) for c in cl))
                else:
                    blocks.append(pc)
            out.append("\n\n".join(blocks))
        para.clear()

    quote = []

    def flush_quote():
        if quote:
            inner = skimify("\n".join(re.sub(r"^>\s?", "", q) for q in quote))
            out.append("\n".join((">" if not ln.strip() else "> " + ln) for ln in inner.split("\n")))
            quote.clear()

    for l in lines:
        if l.startswith(">") and not fence:
            flush()
            quote.append(l)
            continue
        flush_quote()
        if l.startswith("```"):
            flush()
            fence = not fence
            out.append(l)
        elif fence:
            out.append(l)
        elif plain(l):
            para.append(l)
        else:
            flush()
            out.append(re.sub(r"`[^`]*`", lambda m: re.sub(r"(?<!\\)\|", r"\\|", m.group(0)), l) if l.startswith("|") else l)
    flush()
    flush_quote()
    return "\n".join(out)


def skim_docs(titles):
    skip = {"guide.md", "play.md", "viz.md", "roadmap.md", "topics.md", "entities.md", "highlights.md", "trivia.md", "_sidebar.md", "_sidebar-chapters.md"}
    for p in sorted((OUT / "docs").rglob("*.md")):
        if p.name not in skip and "diagrams" not in p.parts:
            p.write_text(skimify(p.read_text(encoding="utf-8")), encoding="utf-8")


def split_long_docs(titles):
    """Long notes are shown as an index plus parts of about SPLIT_GROUP_WORDS words (cut at `## `); the sources are untouched."""
    out = OUT / "docs"
    for rel in sorted(k for k in list(titles) if k.endswith(".md")):
        p = out / rel
        if not p.exists():
            continue
        text = p.read_text(encoding="utf-8")
        if _words(text) < SPLIT_MIN_WORDS:
            continue
        intro, secs = _sections(text)
        if len(secs) < 4:
            continue
        groups, cur, words = [], [], 0
        for h, b in secs:
            cur.append((h, b))
            words += _words(b)
            if words >= SPLIT_GROUP_WORDS:
                groups.append(cur)
                cur, words = [], 0
        if cur:
            if groups and sum(_words(b) for _, b in cur) < SPLIT_GROUP_WORDS // 3:
                groups[-1].extend(cur)
            else:
                groups.append(cur)
        if len(groups) < 3:
            continue
        stem, note = rel[:-3], titles[rel]
        base = "/" + rel
        names = []
        for i, g in enumerate(groups, 1):
            slug = re.sub(r"[^a-z0-9]+", "-", re.sub(r"^[0-9a-z.]+[.)]?\s+", "", re.sub(r"<[^>]+>", "", g[0][0]).lower())).strip("-")[:40] or "part"
            names.append(f"{stem}/{i:02d}-{slug}.md")
        for i, g in enumerate(groups):
            titles[names[i]] = f"{note} · {re.sub(r'^[0-9a-z.]+[.)]?\s+', '', g[0][0])}"
        for i, g in enumerate(groups):
            crumb = f"> ← [{note}]({base}) · part {i + 1} of {len(groups)}" + \
                (f" · [‹ previous](/{names[i - 1]})" if i else "") + (f" · [next ›](/{names[i + 1]})" if i + 1 < len(groups) else "")
            body = _absolute_links("\n\n".join(b for _, b in g), rel)
            (out / names[i]).parent.mkdir(parents=True, exist_ok=True)
            (out / names[i]).write_text(f"{crumb}\n\n{body}\n\n{crumb}\n", encoding="utf-8")
        toc = [f"## Contents\n\nThis note is long, so it is shown in {len(groups)} parts of about {SPLIT_GROUP_WORDS:,} words; the text is the same.\n"]
        for i, g in enumerate(groups):
            w = sum(_words(b) for _, b in g)
            toc.append(f"{i + 1}. **[{re.sub(r'^[0-9a-z.]+[.)]?\s+', '', g[0][0])}](/{names[i]})** ({w:,} words)  \n   {' · '.join(re.sub(r'^[0-9a-z.]+[.)]?\s+', '', h) for h, _ in g[1:]) or '&nbsp;'}")
        p.write_text(f"{intro.rstrip()}\n\n" + "\n".join(toc) + "\n", encoding="utf-8")


def write_roadmap(titles):
    p = Path(__file__).parent / "roadmap.md"
    if p.exists():
        (OUT / "docs" / "roadmap.md").write_text(p.read_text(encoding="utf-8"), encoding="utf-8")
        titles["roadmap.md"] = "Roadmap: where the port is going"


def write_topics(titles):
    p = Path(__file__).parent / "topics.json"
    if not p.exists():
        return
    data = json.loads(p.read_text(encoding="utf-8"))
    shutil.copy2(p, OUT / "docs" / "topics.json")
    md = "# Topics\n\nEvery page carries the topics it touches (the chips under its title and the icon in the sidebar); this page lists them by topic.\n\n"
    for tid, t in data["topics"].items():
        pages = [f for f, ids in data["pages"].items() if tid in ids and f in titles]
        if not pages:
            continue
        md += f"## {t['label']} :id={tid}\n\n{t['desc']}.\n\n" + "\n".join(f"- [{re.sub(r'^(Chapter )?[0-9a-z]+[ -]*[—:-] ', '', titles[f]) or titles[f]}](/{f})" for f in pages) + "\n\n"
    (OUT / "docs" / "topics.md").write_text(md, encoding="utf-8")
    titles["topics.md"] = "Topics"


def write_trivia(titles):
    items = load_trivia()
    if not items:
        return
    body = "\n".join(f'- {t["fact"]} **[{t["tag"]}]** [{t["label"]}](/{t["doc"]}.md)' for t in items)
    md = ("# Trivia\n\nSmall things the analysis turned up, each with its tag and the page that establishes it. "
          "They are the entry points, not the evidence: follow the link for the measurement.\n\n" + body + "\n")
    (OUT / "docs" / "trivia.md").write_text(md, encoding="utf-8")
    titles["trivia.md"] = "Trivia"


def stats():
    pages = [p for p in DOCS.rglob("*.md") if not p.name.startswith("_")]
    diagrams = sum(p.read_text(encoding="utf-8").count("```mermaid") + p.read_text(encoding="utf-8").count('<figure class="dg"') for p in pages)
    return len(pages), diagrams


def write_hub(groups, teasers):
    n_pages, n_diag = stats()
    review = next((g for n, g in groups if n == "Review"), [])
    chapters = [(t, h) for t, h in review if h.startswith("review/") and "Ch." in t]
    sections = "".join(
        f'<section><h3>{html.escape(n)}</h3><ul>' + "".join(
            f'<li><a href="docs/#/{h.removesuffix(".md")}">{html.escape(t)}</a></li>' for t, h in items) + "</ul></section>"
        for n, items in groups if n != "Review")
    ch = "".join(f'<li><a href="docs/#/{h.removesuffix(".md")}">{html.escape(t)}</a></li>' for t, h in chapters)
    hl_section = ""
    if teasers["highlights"]:
        cards = "".join(highlight_card(h, docs="docs/", viewer_dir="viewer-full/", assets="assets/", examples=teasers["examples"]) for h in teasers["highlights"][:3])
        hl_section = (f'<h2>Highlights <a class="all" href="docs/#/highlights">all {len(teasers["highlights"])} →</a></h2>'
                      f'<div class="hcard-grid">{cards}</div>')
    ex_section = ""
    if teasers["examples"]:
        tiles = "".join(example_tile(e, "viewer-full/", "assets/") for e in teasers["examples"])
        ex_section = f'<h2>See the data <a class="all" href="viewer-full/">open the viewer →</a></h2><div class="ex-row">{tiles}</div>'
    papers = papers_meta(teasers)
    play_section = ('<h2>Try the port <span class="hlinks"><a class="all" href="docs/#/play">notes and caveats →</a><a class="all" href="docs/#/viz">all visualizations →</a></span></h2><div class="archive playcards">'
                    '<a class="feat" href="play/"><b>In the browser (WebAssembly, alpha)</b><small>Nothing to install. Needs Chrome or Edge 113+ and the game\'s data folder; loads in about 20 s on a fast machine, slower than native, may look brighter. Nothing is uploaded.</small></a>'
                    '<div class="nat"><b>Native builds</b><small>Test builds that read your copy of the game; unsigned, with a local test log (opt-out). Linux sound is new and untested on real hardware.</small>'
                    '<span><a href="native/ss-native-win64.zip">Windows</a><a href="native/ss-native-linux-amd64.tgz">Linux amd64</a><a href="native/ss-native-linux-arm64.tgz">Raspberry Pi (arm64)</a></span></div></div>')
    trivia = load_trivia()
    duo = ""
    if trivia or (EXTRAS / "cameras.html").exists():
        tl = "".join(trivia_li(t, "docs/") for t in trivia[:6])
        left = f'<div><h2>Trivia <a class="all" href="docs/#/trivia">all {len(trivia)} →</a></h2><ul class="trivia">{tl}</ul></div>' if trivia else ""
        right = ('<div><h2>Interactive</h2><a class="card" href="extras/cameras.html"><small>Cameras and staging</small><b>How the game films destruction</b>'
                 '<span>2,791 camera sections, the director\'s grammar and nine staging diagrams, animated. Movements, shots, cuts and a style guide.</span></a></div>') if (EXTRAS / "cameras.html").exists() else ""
        duo = f'<div class="duo">{left}{right}</div>'
    paper_cards = "".join(
        f'<a class="card paper" href="docs/#/{key.removesuffix(".md")}"><small>Paper {i}</small><b>{html.escape(title)}</b><span>{html.escape(abstract)}</span></a>'
        for i, (key, title, abstract) in enumerate(papers, 1))
    numbers = [("37,113", "entries in 42 archives, none with a name"), ("24,145", "file names recovered from their hashes"),
               ("227", "vehicle settings found in the code"), ("1,271", "Shader Model 3 programs"),
               ("2,930", "C++ classes read from the binary"), ("45,679", "functions exported and mapped")]
    strip = "".join(f'<div class="num"><b>{n}</b><span>{html.escape(t)}</span></div>' for n, t in numbers)
    (OUT / "index.html").write_text(f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Split/Second, read from the inside</title>
<link rel="stylesheet" href="assets/hub.css">
<script src="assets/hub-nav.js" data-mode="flow" defer></script>
<style>
html {{ font-size:112.5% }}
:root {{ --bg:#fbfbfa; --fg:#1d2026; --mut:#5d6370; --card:#fff; --line:#dcdfe5; --acc:#2a5bd7; }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg:#14161a; --fg:#dde0e6; --mut:#9aa1ae; --card:#1b1e24; --line:#32363f; --acc:#7da2ff; }} }}
* {{ box-sizing:border-box }}
body {{ margin:0; background:var(--bg); color:var(--fg); font:1rem/1.55 system-ui,sans-serif; }}
main {{ max-width:1100px; margin:0 auto; padding:36px 16px 64px; }}
h1 {{ font-size:2.1rem; line-height:1.2; margin:0 0 8px }} .lead {{ color:var(--mut); margin:0 0 30px; max-width:68ch; font-size:1.05rem }}
a {{ color:var(--acc); text-decoration:none }} a:hover {{ text-decoration:underline }}
/* visited: only colours can change; a cooler, quieter shade, and the cards keep their layout */
:root {{ --vis:#6b4fbb; --vis-line:#c9c2e6 }} @media (prefers-color-scheme: dark) {{ :root {{ --vis:#b39ddb; --vis-line:#4a4468 }} }}
a:visited {{ color:var(--vis) }} .card:visited, .archive a:visited {{ color:var(--fg); border-color:var(--vis-line) }} .card:visited b, .archive a:visited b {{ color:var(--vis) }} .all:visited {{ color:var(--vis); border-color:var(--vis-line) }}
.papers {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(280px,1fr)); gap:16px; margin-bottom:12px }}
.card {{ display:block; background:var(--card); border:1px solid var(--line); border-radius:10px; padding:18px; color:var(--fg) }}
.card:hover {{ border-color:var(--acc); text-decoration:none }}
.card small {{ display:block; color:var(--mut); font-size:.78rem; text-transform:uppercase; letter-spacing:.08em; margin-bottom:6px }}
.card b {{ display:block; font-size:1.18rem; line-height:1.3; margin-bottom:6px }} .card span {{ color:var(--mut); font-size:.95rem }}
.numrow {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(150px,1fr)); gap:10px; margin:6px 0 4px }}
.num {{ border-left:3px solid var(--acc); padding:2px 0 2px 12px }} .num b {{ display:block; font-size:1.5rem; line-height:1.2 }} .num span {{ color:var(--mut); font-size:.85rem; line-height:1.35; display:block }}
h2 {{ font-size:1.2rem; margin:38px 0 14px; border-bottom:1px solid var(--line); padding-bottom:10px; display:flex; align-items:center; justify-content:space-between; flex-wrap:wrap; gap:8px 16px }}
.hlinks {{ display:flex; flex-wrap:wrap; gap:8px }}
.cols {{ columns:2 260px; column-gap:28px }} section {{ break-inside:avoid; margin-bottom:14px }}
h3 {{ font-size:.95rem; margin:0 0 4px; color:var(--mut); text-transform:uppercase; letter-spacing:.04em }}
ul {{ margin:0; padding-left:1.1em }} li {{ margin:2px 0 }}
.all {{ font-size:.85rem; font-weight:500; padding:3px 11px; border:1px solid var(--line); border-radius:2px; white-space:nowrap }} .all:hover {{ border-color:var(--acc); text-decoration:none }}
details {{ margin-top:38px; border:1px solid var(--line); border-radius:10px; background:var(--card) }}
summary {{ cursor:pointer; padding:14px 18px; font-weight:600 }} details > div {{ padding:0 18px 18px }}
.archive {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(200px,1fr)); gap:10px; margin:8px 0 18px }}
.archive a {{ display:block; border:1px solid var(--line); border-radius:6px; padding:10px 12px; color:var(--fg) }} .archive a:hover {{ border-color:var(--acc); text-decoration:none }}
.archive small {{ display:block; color:var(--mut); font-size:.85rem }}
.archive .feat {{ border-color:var(--acc); grid-column:span 2 }} @media (max-width:520px) {{ .archive .feat {{ grid-column:auto }} }}
.archive .nat {{ border:1px solid var(--line); border-radius:6px; padding:10px 12px }} .nat span {{ display:flex; flex-wrap:wrap; gap:6px; margin-top:8px }} .nat span a {{ font-size:.85rem; padding:2px 10px; border:1px solid var(--line); border-radius:2px }} .nat span a:hover {{ border-color:var(--acc); text-decoration:none }} .nat span a:visited {{ border-color:var(--vis-line) }}
.note {{ color:var(--mut); font-size:.85rem; margin-top:40px }}
.repo {{ margin:-4px 0 22px; font-size:.95rem }}
.duo {{ display:grid; grid-template-columns:2fr 1fr; gap:32px; align-items:start }} @media (max-width:760px) {{ .duo {{ grid-template-columns:1fr }} }}
ul.trivia {{ padding-left:1.1em }} ul.trivia li {{ margin:0 0 .55em; line-height:1.5 }}
</style>
</head>
<body>
<main>
<h1>Split/Second, read from the inside</h1>
<p class="lead">An experience shared: reverse engineering a 2010 racing game with an AI assistant, with no source code, and rebuilding it in Rust. Three short papers tell it; everything else on this site is the evidence behind them.</p>
<p class="repo">Source code, notes and tools: <a href="https://github.com/janroudaut/split-second-inside">github.com/janroudaut/split-second-inside</a></p>
<div class="papers">{paper_cards}</div>
<h2>What the work produced</h2>
<div class="numrow">{strip}</div>
{ex_section}
{play_section}
{duo}
{hl_section}
<details><summary>The full archive: guide, {len(chapters)} review chapters, working notes, mistakes</summary><div>
<div class="archive">
<a href="docs/#/guide"><b>Reader's guide</b><small>how the corpus fits together, three reading paths, how to verify a claim</small></a>
<a href="docs/#/review/00-plan"><b>Architecture review</b><small>the engine read from the inside, chapter by chapter</small></a>
<a href="docs/#/README"><b>Working notes</b><small>formats, crates, measurements, decisions</small></a>
<a href="viewer-full/"><b>Data viewer</b><small>archives and entries as bytes, models, textures, sound: originals, full size</small></a>
<a href="docs/#/viz"><b>Visualizations and playgrounds</b><small>every interactive block, map and replay, and the rabbit-hole map that ends each note</small></a>
<a href="docs/#/roadmap"><b>Roadmap</b><small>where the port is going: graphics, pads, multiplayer, editor, modes, scoreboard</small></a>
<a href="docs/#/entities"><b>Entities</b><small>every archive and entry the text cites, and where</small></a>
<a href="docs/#/mistakes"><b>Mistakes</b><small>what went wrong on the way</small></a>
</div>
<h2>Review chapters</h2><ul class="cols">{ch}</ul>
<h2>All notes</h2><div class="cols">{sections}</div>
</div></details>
<p class="note">{n_pages} pages, {n_diag} diagrams. The data viewer shows material extracted from the original game: it is password protected, no game data is published here.</p>
</main>
</body>
</html>
""", encoding="utf-8")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    vendor()
    teasers = load_teasers()
    xref, titles = build_docs(teasers)
    static_diagrams = prerender_mermaid()
    split_long_docs(titles)
    skim_docs(titles)
    groups = sidebar_groups()
    write_entities(xref, titles)
    write_highlights(teasers, titles)
    write_trivia(titles)
    write_samples(xref)
    write_trails(titles, xref)
    write_play(titles)
    write_roadmap(titles)
    write_topics(titles)
    write_viz(titles)
    write_docsify(groups, titles, static_diagrams)
    copy_assets()
    write_hub(groups, teasers)
    patch_viewer()
    if os.environ.get("REDUCED_VIEWER") == "1":
        reduced_viewer_links()
    version_assets()
    (OUT / "xref.json").write_text(json.dumps(
        {k: {key: [{"doc": d, "title": t} for d, t in v.items()] for key, v in d.items()} for k, d in xref.items()},
        ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    write_offline(static_diagrams)
    print(f"docs: {len(titles)} pages; xref: {len(xref['ark'])} archives, {len(xref['path'])} entries", file=sys.stderr)


if __name__ == "__main__":
    main()
