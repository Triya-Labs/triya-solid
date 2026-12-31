#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
"""Proves that no SolidCraft brand-licensed asset (LICENSE-BRAND) ships in a Triya build.

usage:
  check-brand-assets.py source
      Triya's icon masters (triya/icons/svg) cover every upstream icon id, pass upstream's icon
      lint, match their recipes, and share no drawing with a brand-licensed master.
  check-brand-assets.py artifacts PATH... [--depinfo FILE...]
      Every file under PATH (binaries, wasm, a web dist folder): no brand-licensed SVG master, no
      path data of one, and no brand-licensed image file is in it. Every cargo dep-info FILE (the
      `.d` next to a built binary lists every source file compiled into it, include_str! files
      too) names no brand-licensed file, so code-drawn brand art (crates/viewport/src/app_icon.rs)
      is proved absent as well.

The brand-licensed files are the rows of ATTRIBUTION.md, and of the rows waiting to be folded into
it (attribution/pending/*.md), whose licence names LICENSE-BRAND (or the SolidCraft Brand Licence).
Standard library only.
"""
import glob
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..'))
UPSTREAM_SVG = os.path.join(ROOT, 'crates', 'look', 'icons', 'design', 'svg')
TRIYA_SVG = os.path.join(ROOT, 'triya', 'icons', 'svg')
# Path data shorter than this is too generic to call a copy ("M0 0L64 64").
MIN_PATH = 24
D_ATTR = re.compile(rb'\sd="([^"]+)"')

# SolidCraft v0.78.0's lint wants an alias where two ids draw one picture. The alias table is
# SolidCraft's own file (read-only here) and names these ids as masters, so Triya, which draws both
# from one Tabler glyph, needs a file for each. A repeat that is not in this list still fails.
SAME_PICTURE = re.compile(r'^svg/\w+/(\w+)\.svg: draws the same picture as ')
SHARED_PICTURES = set('''
    component prefs_assistant prefs_graphics prefs_mouse3d prefs_navigation render_compare
    render_from_material render_image render_quality render_shot settings settings_keyboard
    settings_monitor settings_palette timeline_play weld_type_fillet weld_type_groove window_here
    ws_drawing
'''.split())


def brand_files():
    out = []
    for table in [os.path.join(ROOT, 'ATTRIBUTION.md')] + sorted(glob.glob(os.path.join(ROOT, 'attribution', 'pending', '*.md'))):
        for line in open(table, encoding='utf-8'):
            cells = [c.strip() for c in line.split('|')]
            if len(cells) > 4 and line.startswith('|') and ('LICENSE-BRAND' in cells[4] or 'SolidCraft Brand Licence' in cells[4]):
                out.append(cells[1].strip('`'))
    if len(out) < 100:
        sys.exit('ATTRIBUTION.md lists only %d brand-licensed files: the parser no longer matches its rows' % len(out))
    return out


def brand_svg_data(brand):
    """Whole texts and long path data of every brand-licensed SVG."""
    texts, paths = {}, {}
    for rel in brand:
        p = os.path.join(ROOT, rel)
        if rel.endswith('.svg') and os.path.isfile(p):
            data = open(p, 'rb').read()
            texts[data.strip()] = rel
            for m in D_ATTR.finditer(data):
                if len(m.group(1)) >= MIN_PATH:
                    paths.setdefault(m.group(1), rel)
    return texts, paths


def fail(msgs):
    for m in msgs:
        print('::error::%s' % m)
    print('brand-asset check FAILED (%d problem%s)' % (len(msgs), '' if len(msgs) == 1 else 's'))
    sys.exit(1)


def source():
    problems = []
    brand = brand_files()
    _, brand_paths = brand_svg_data(brand)
    # 1. Every icon id upstream draws has a Triya master (the build would draw a placeholder).
    for fam in ('model', 'flat', 'workspace'):
        up = {f for f in os.listdir(os.path.join(UPSTREAM_SVG, fam)) if f.endswith('.svg')}
        ours = {f for f in os.listdir(os.path.join(TRIYA_SVG, fam)) if f.endswith('.svg')}
        for f in sorted(up - ours):
            problems.append('triya/icons/svg/%s/%s missing: upstream draws this id (add a recipe, triya/icons/README.md)' % (fam, f))
    # 2. No Triya master shares path data with a brand-licensed master.
    for fam in os.listdir(TRIYA_SVG):
        for f in sorted(os.listdir(os.path.join(TRIYA_SVG, fam))):
            if not f.endswith('.svg'):
                continue
            data = open(os.path.join(TRIYA_SVG, fam, f), 'rb').read()
            for m in D_ATTR.finditer(data):
                if m.group(1) in brand_paths:
                    problems.append('triya/icons/svg/%s/%s copies path data of %s' % (fam, f, brand_paths[m.group(1)]))
    # 3. Upstream's icon lint on Triya's masters (with upstream's aliases and references).
    with tempfile.TemporaryDirectory() as t:
        for fam in os.listdir(TRIYA_SVG):
            os.makedirs(os.path.join(t, 'svg', fam))
            for f in os.listdir(os.path.join(TRIYA_SVG, fam)):
                if f.endswith('.svg'):
                    shutil.copy(os.path.join(TRIYA_SVG, fam, f), os.path.join(t, 'svg', fam, f))
        for f in ('aliases.toml', 'references.toml'):
            shutil.copy(os.path.join(UPSTREAM_SVG, '..', f), os.path.join(t, f))
        lint = subprocess.run([sys.executable, '-B', os.path.join(UPSTREAM_SVG, '..', 'tools', 'lint_icons.py'), t], capture_output=True, text=True)
        # Ids that share a picture on purpose are the one thing the lint refuses and Triya allows.
        found = [l for l in lint.stdout.splitlines() if l.strip()]
        left = [l for l in found if not ((m := SAME_PICTURE.match(l)) and m.group(1) in SHARED_PICTURES)]
        print('\n'.join(left) or 'upstream icon lint: %d known shared pictures, nothing else' % len(found))
        if left or (lint.returncode != 0 and not found):
            problems.append('upstream icon lint fails on triya/icons/svg:\n' + '\n'.join(left) + lint.stderr)
    # 4. The masters are what the recipes make, and their ATTRIBUTION rows are current.
    gen = subprocess.run([sys.executable, os.path.join(ROOT, 'triya', 'icons', 'tools', 'build_icons.py'), '--check'] +
                         (['--tabler-tgz', os.environ['TRIYA_TABLER_TGZ']] if os.environ.get('TRIYA_TABLER_TGZ') else []),
                         capture_output=True, text=True)
    print(gen.stdout.strip())
    if gen.returncode != 0:
        problems.append('triya/icons: ' + (gen.stdout + gen.stderr).strip())
    if problems:
        fail(problems)
    print('brand-asset check (source): Triya draws every icon id with its own masters')


def walk(paths):
    for p in paths:
        if os.path.isdir(p):
            for d, _, files in os.walk(p):
                for f in files:
                    yield os.path.join(d, f)
        elif os.path.isfile(p):
            yield p
        else:
            fail(['%s: no such file or folder' % p])


def depinfo_sources(path):
    """The source files a cargo `.d` file lists (escaped spaces kept)."""
    text = open(path, encoding='utf-8', errors='replace').read().replace('\\\n', ' ')
    out = set()
    for line in text.splitlines():
        if ':' not in line:
            continue
        _, deps = line.split(':', 1) if not re.match(r'^[A-Za-z]:\\', line) else line[2:].split(':', 1)
        for dep in re.split(r'(?<!\\) ', deps.strip()):
            if dep:
                out.add(os.path.normpath(dep.replace('\\ ', ' ')))
    return out


def distinctive_window(data, size=256):
    """A 256-byte window of `data` varied enough not to occur by chance in another file (a run of
    zeros, such as an icon's transparent rows, would match any binary), searched from the middle
    outward; None when the file has no such window (then only its hash is compared)."""
    if len(data) <= size:
        return data if len(set(data)) >= 32 else None
    mid = (len(data) - size) // 2
    best, best_n = None, 0
    for step in range(0, len(data) // 2 + 64, 64):
        for start in (mid - step, mid + step):
            if 0 <= start <= len(data) - size:
                window = data[start:start + size]
                n = len(set(window))
                if n >= 96:
                    return window
                if n > best_n:
                    best, best_n = window, n
    return best if best_n >= 32 else None


def artifacts(paths, depinfos):
    problems = []
    brand = brand_files()
    brand_abs = {os.path.normpath(os.path.join(ROOT, rel)): rel for rel in brand}
    brand_rel = {os.path.normpath(rel): rel for rel in brand}
    texts, brand_paths = brand_svg_data(brand)
    blobs = {}
    for rel in brand:
        p = os.path.join(ROOT, rel)
        if os.path.isfile(p) and not rel.endswith(('.svg', '.rs', '.json')):
            data = open(p, 'rb').read()
            blobs[rel] = (hashlib.sha256(data).hexdigest(), distinctive_window(data))
    checked = 0
    for d in depinfos:
        if not os.path.isfile(d):
            problems.append('%s: no such dep-info file (build the artifact first)' % d)
            continue
        srcs = depinfo_sources(d)
        if not srcs:
            problems.append('%s lists no source files' % d)
        for s in srcs:
            hit = brand_abs.get(s) or brand_rel.get(s)
            if hit is None and s.startswith(ROOT):
                hit = brand_rel.get(os.path.relpath(s, ROOT))
            if hit:
                problems.append('%s: the build compiled brand-licensed %s' % (d, hit))
        print('dep-info %s: %d sources, none brand-licensed' % (d, len(srcs)) if not problems else 'dep-info %s checked' % d)
    for f in walk(paths):
        data = open(f, 'rb').read()
        checked += 1
        before = len(problems)
        digest = hashlib.sha256(data).hexdigest()
        for rel, (h, window) in blobs.items():
            if digest == h:
                problems.append('%s is brand-licensed %s' % (f, rel))
            elif window and window in data:
                problems.append('%s contains brand-licensed %s' % (f, rel))
        # Every embedded SVG document (include_str! keeps the text as is).
        start = data.find(b'<svg')
        while start != -1:
            end = data.find(b'</svg>', start)
            if end == -1:
                break
            doc = data[start:end + 6]
            if doc.strip() in texts:
                problems.append('%s embeds brand-licensed %s' % (f, texts[doc.strip()]))
            for m in D_ATTR.finditer(doc):
                if m.group(1) in brand_paths:
                    problems.append('%s embeds path data of brand-licensed %s' % (f, brand_paths[m.group(1)]))
                    break
            start = data.find(b'<svg', end)
        if len(data) > 1 << 20:
            print('%s: %d bytes, %s' % (f, len(data), 'clean' if len(problems) == before else 'NOT clean'))
    if checked == 0:
        problems.append('no artifact files to check')
    if problems:
        fail(sorted(set(problems)))
    print('brand-asset check (artifacts): %d files and %d dep-info lists, no brand-licensed asset' % (checked, len(depinfos)))


def main(argv):
    if len(argv) >= 1 and argv[0] == 'source':
        return source()
    if len(argv) >= 2 and argv[0] == 'artifacts':
        rest = argv[1:]
        dep = []
        if '--depinfo' in rest:
            i = rest.index('--depinfo')
            rest, dep = rest[:i], rest[i + 1:]
        return artifacts(rest, dep)
    sys.exit(__doc__)


if __name__ == '__main__':
    main(sys.argv[1:])
