# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya CAD 3D contributors
"""The recipe vocabulary for Triya's icon masters: elements, palette roles, Tabler glyphs, badges.

recipes.py and originals.py build every master from these; build_icons.py writes them out.
"""
import hashlib
import io
import os
import sys
import tarfile
import urllib.request
import xml.etree.ElementTree as ET

import svgpath

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, '..', '..', '..'))
TABLER_VERSION = '3.35.0'
TABLER_URL = 'https://registry.npmjs.org/@tabler/icons/-/icons-%s.tgz' % TABLER_VERSION
TABLER_SHA256 = 'a6d2352902a746c2d78ce6f81dbb2f1688a812da0c95aad7df61f1fd639af162'

# The Tabler glyphs the recipe being built used (build_icons.py resets it per icon).
USED = []

# Palette roles (crates/color/inputs/palette.toml `source` values); `line` is currentColor.
ROLE = {
    'line': 'currentColor', 'ink': '#34465b', 'p1': '#e2e8ef', 'p2': '#b8c3cf', 'p3': '#8e9faf',
    'gap': '#ffffff', 'guide': '#6f879c', 'a1': '#b9ddf8', 'a2': '#328bd3', 'a3': '#236ead',
    'o1': '#f1d2af', 'o2': '#c06f00', 'o3': '#a45000', 'y1': '#e5d99b', 'y2': '#a28200', 'y3': '#826700',
}
# Stroke widths on the 64 grid. Tabler draws 2 on 24 (5.33 on 64); the ribbon's larger slots read
# better a little lighter.
WIDTH = {'model': 4.6, 'flat': 5.3, 'workspace': 4.6, 'small': 5.6}


class El:
    """One element of a master: a path (`d`, absolute segments) or a circle."""

    def __init__(self, segs=None, circle=None, stroke='line', fill=None, width=None):
        self.segs, self.circle, self.stroke, self.fill, self.width = segs, circle, stroke, fill, width

    def moved(self, s, tx, ty, flip=False, w=24.0):
        if self.circle:
            cx, cy, r = self.circle
            if flip:
                cx = w - cx
            return El(circle=(cx * s + tx, cy * s + ty, r * s), stroke=self.stroke, fill=self.fill, width=self.width)
        return El(segs=svgpath.transform(self.segs, s, tx, ty, flip, w), stroke=self.stroke, fill=self.fill, width=self.width)

    def svg(self, fam):
        attrs = []
        if self.circle:
            cx, cy, r = self.circle
            tag = '<circle cx="%s" cy="%s" r="%s"' % tuple(svgpath.fmt_num(v) for v in (cx, cy, r))
        else:
            tag = '<path d="%s"' % svgpath.fmt(self.segs)
        attrs.append('fill="%s"' % (ROLE[self.fill] if self.fill else 'none'))
        if self.stroke:
            w = self.width if self.width is not None else WIDTH[fam]
            attrs.append('stroke="%s" stroke-width="%s" stroke-linejoin="round" stroke-linecap="round"' % (ROLE[self.stroke], svgpath.fmt_num(w)))
        return '  %s %s/>' % (tag, ' '.join(attrs))


# ---- Tabler -------------------------------------------------------------------------------

_TABLER = {}


def load_tabler(tgz):
    if tgz is None:
        cache = os.path.join(ROOT, 'target', 'triya-icons')
        os.makedirs(cache, exist_ok=True)
        tgz = os.path.join(cache, 'tabler-icons-%s.tgz' % TABLER_VERSION)
        if not os.path.exists(tgz):
            with urllib.request.urlopen(TABLER_URL, timeout=120) as r, open(tgz + '.part', 'wb') as f:
                f.write(r.read())
            os.replace(tgz + '.part', tgz)
    data = open(tgz, 'rb').read()
    if hashlib.sha256(data).hexdigest() != TABLER_SHA256:
        sys.exit('%s: sha256 differs from the pinned Tabler Icons %s' % (tgz, TABLER_VERSION))
    with tarfile.open(fileobj=io.BytesIO(data)) as t:
        for m in t.getmembers():
            name = m.name
            if name.startswith('package/icons/outline/') and name.endswith('.svg') and m.isfile():
                f = t.extractfile(m)
                if f is not None:
                    _TABLER[os.path.basename(name)[:-4]] = f.read().decode('utf-8')
    if not _TABLER:
        sys.exit('no outline icons in %s' % tgz)


def tabler_elements(name):
    """A Tabler outline glyph as elements on its 24 grid (strokes `line`, dots filled)."""
    src = _TABLER.get(name)
    if src is None:
        raise KeyError('Tabler %s has no outline icon %r' % (TABLER_VERSION, name))
    root = ET.fromstring(src)
    out = []
    for e in root.iter():
        tag = e.tag.split('}')[-1]
        if tag == 'svg':
            continue
        if e.get('stroke') == 'none':
            continue  # the 24 × 24 bounding box every Tabler glyph starts with
        filled = e.get('fill') == 'currentColor'
        if tag == 'path':
            out.append(El(segs=svgpath.parse(e.get('d', '')), fill='line' if filled else None))
        elif tag == 'circle':
            out.append(El(circle=(float(e.get('cx', 0)), float(e.get('cy', 0)), float(e.get('r', 0))), fill='line' if filled else None))
        elif tag == 'rect':
            x, y, w, h = (float(e.get(k, 0)) for k in ('x', 'y', 'width', 'height'))
            rx = float(e.get('rx', 0) or 0)
            if rx:
                d = 'M%s %sH%sA%s %s 0 0 1 %s %sV%sA%s %s 0 0 1 %s %sH%sA%s %s 0 0 1 %s %sV%sA%s %s 0 0 1 %s %sZ' % (
                    x + rx, y, x + w - rx, rx, rx, x + w, y + rx, y + h - rx, rx, rx, x + w - rx, y + h, x + rx, rx, rx, x, y + h - rx, y + rx, rx, rx, x + rx, y)
            else:
                d = 'M%s %sH%sV%sH%sZ' % (x, y, x + w, y + h, x)
            out.append(El(segs=svgpath.parse(d)))
        elif tag in ('line', 'polyline', 'polygon', 'ellipse'):
            raise ValueError('Tabler %s: <%s> is not supported' % (name, tag))
    return out


# ---- the recipe vocabulary (used by recipes.py and originals.py) -----------------------------

def T(name, acc=(), fill=None, box=(0.0, 0.0, 64.0), flip=False, role='line', acc_role='a3', fill_role='a1', drop=()):
    """Tabler glyph `name` in the square `box` (x, y, side on the 64 grid). Elements whose index
    is in `acc` are stroked in `acc_role` (the accent: the icon's semantic colour); `fill` maps
    an index to a fill role (or lists indices to fill with `fill_role`); `drop` leaves elements out."""
    USED.append(name)
    els = tabler_elements(name)
    x, y, side = box
    s = side / 24.0
    if isinstance(fill, (list, tuple, set)):
        fill = {i: fill_role for i in fill}
    fill = fill or {}
    n = len(els)
    norm = lambda ix: {(i if i >= 0 else n + i) for i in ix}
    acc, drop = norm(acc), norm(drop)
    fill = {(i if i >= 0 else n + i): r for i, r in fill.items()}
    out = []
    for i, e in enumerate(els):
        if i in drop:
            continue
        m = e.moved(s, x, y, flip)
        if m.fill == 'line':
            m.fill = acc_role if i in acc else role
            m.stroke = None
        else:
            m.stroke = acc_role if i in acc else role
            if i in fill:
                m.fill = fill[i]
        out.append(m)
    # fills go under every stroke
    return [e for e in out if e.fill and e.stroke] + [e for e in out if not (e.fill and e.stroke)]


CORNERS = {'br': (30.0, 30.0), 'bl': (0.0, 30.0), 'tr': (30.0, 0.0), 'tl': (0.0, 0.0)}


def badge(name, pos='br', role='a3', side=34.0, knock=True, acc=(), acc_role='a3', flip=False):
    """A second glyph in a corner, cut free of the artwork under it by a gap-coloured disc."""
    x, y = CORNERS[pos] if isinstance(pos, str) else pos
    out = []
    if knock:
        r = side * 0.40 + 3.0
        out.append(El(circle=(x + side / 2, y + side / 2, r), stroke=None, fill='gap'))
    if callable(name):
        out.extend(name((x, y, side)))
    else:
        out.extend(T(name, box=(x, y, side), role=role, acc=acc, acc_role=acc_role, flip=flip))
    return out


def P(d, stroke='line', fill=None, width=None):
    """An original path on the 64 grid (absolute M L C Q A Z)."""
    return El(segs=svgpath.parse(d), stroke=stroke, fill=fill, width=width)


def C(cx, cy, r, stroke='line', fill=None, width=None):
    return El(circle=(cx, cy, r), stroke=stroke, fill=fill, width=width)


def U():
    """Copy upstream's master of the same id unchanged (only an MIT OR Apache-2.0 one)."""
    return 'upstream'


