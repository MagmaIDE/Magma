#!/usr/bin/env python3
"""Generate Magma's original icon set (assets/icons/ui, assets/icons/file).

Design language (see docs/design/icons.md):
  - 24x24 canvas, 3px safe margin, 18x18 content box (3..21)
  - stroke icons (ui/): 2px stroke, round caps/joins, no fill
  - solid marks (file/): filled silhouettes; interior detail is CUT OUT via
    a luminance mask so theme tinting (alpha-preserving recolor) keeps it
    visible; opacity layers are only drawn outside the silhouette.
  - diagonals at 45 degrees; corners follow the rx=4 family

Usage: python3 gen_icons.py            (writes both directories)
       python3 gen_icons.py --sheet    (also writes preview.html next to it)
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

STROKE_ATTRS = (
    'fill="none" stroke="currentColor" stroke-width="2" '
    'stroke-linecap="round" stroke-linejoin="round"'
)
SOLID_ATTRS = 'fill="currentColor" stroke="none"'

# Affordance rule: things you "trigger now" (run/stop/breakpoint) are solid.
FILLED = 'fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"'
DOT = 'fill="currentColor" stroke="none"'

# ── UI icons (stroke language) ────────────────────────────────────────────

UI = {
    "file": '<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/>'
            '<path d="M14 3v5h5"/>',
    "folder": '<path d="M3.5 6.5A2.5 2.5 0 0 1 6 4h3.8a2 2 0 0 1 1.6.8L13 7h5.5A2.5 2.5 0 0 1 21 9.5v8A2.5 2.5 0 0 1 18.5 20h-13A2.5 2.5 0 0 1 3 17.5z"/>',
    "folder-open": '<path d="M3 16.5V6.5A2.5 2.5 0 0 1 5.5 4h3.8a2 2 0 0 1 1.6.8L12.5 7H18a2.5 2.5 0 0 1 2.5 2.4V11"/>'
                   '<path d="M3 16.5L5.6 10a2 2 0 0 1 1.9-1.5H22l-2.7 6.8a2.5 2.5 0 0 1-2.3 1.7H5.5A2.5 2.5 0 0 1 3 16.5z"/>',
    "files": '<path d="M15 3H8a2 2 0 0 0-2 2v10"/>'
             '<path d="M17 7H11a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2z"/>',
    "search": '<circle cx="10.5" cy="10.5" r="6.5"/>'
              '<path d="M15.5 15.5L20.5 20.5"/>',
    # two slots + a hand-off arrow: "this text becomes that text"
    "replace": '<rect x="3.5" y="3.5" width="8" height="8" rx="2"/>'
               '<rect x="12.5" y="12.5" width="8" height="8" rx="2"/>'
               '<path d="M14.5 4.5h1.5a3 3 0 0 1 3 3V10"/>'
               '<path d="M17 8l2 2 2-2"/>',
    "source-control": '<circle cx="7" cy="5.5" r="2.5"/>'
                      '<circle cx="7" cy="18.5" r="2.5"/>'
                      '<circle cx="17.5" cy="12" r="2.5"/>'
                      '<path d="M7 8v8"/>'
                      '<path d="M9.5 5.9H12a4 4 0 0 1 4 4v.1"/>'
                      '<path d="M15 13.9a4.6 4.6 0 0 1-3.3 4.1H9.5"/>',
    "branch": '<circle cx="6.5" cy="5.5" r="2.5"/>'
              '<circle cx="17.5" cy="5.5" r="2.5"/>'
              '<circle cx="12" cy="18.5" r="2.5"/>'
              '<path d="M6.5 8v2a5 5 0 0 0 5 5h3"/>'
              '<path d="M17.5 8v1a5 5 0 0 1-3 4.6"/>',
    "commit": '<path d="M3 12h5.5"/>'
              '<path d="M15.5 12H21"/>'
              '<circle cx="12" cy="12" r="3.5"/>',
    "push": '<path d="M12 14.5V4"/>'
            '<path d="M6.5 9.5L12 4l5.5 5.5"/>'
            '<path d="M4.5 16v2A2.5 2.5 0 0 0 7 20.5h10a2.5 2.5 0 0 0 2.5-2.5v-2"/>',
    "pull": '<path d="M12 3.5V14"/>'
            '<path d="M6.5 8.5L12 14l5.5-5.5"/>'
            '<path d="M4.5 16v2A2.5 2.5 0 0 0 7 20.5h10a2.5 2.5 0 0 0 2.5-2.5v-2"/>',
    "terminal": '<rect x="3" y="4.5" width="18" height="15" rx="2.5"/>'
                '<path d="M7 9.5l3 3-3 3"/>'
                '<path d="M12.5 15.5h4.5"/>',
    "run": f'<path d="M8 5.8v12.4a1.2 1.2 0 0 0 1.85 1L19.6 13a1.2 1.2 0 0 0 0-2L9.85 4.8A1.2 1.2 0 0 0 8 5.8z" {FILLED}/>',
    "stop": f'<rect x="6.5" y="6.5" width="11" height="11" rx="2" {FILLED}/>',
    "debug": '<path d="M12 8.5c-2.5 0-3.8 1.9-3.8 4.6s1.3 5.4 3.8 5.4 3.8-2.7 3.8-5.4S14.5 8.5 12 8.5z"/>'
             '<path d="M8.2 11.5H5M8.2 15.5H5M15.8 11.5H19M15.8 15.5H19"/>'
             '<path d="M9.7 8.2L7.8 5.8M14.3 8.2l1.9-2.4"/>'
             '<path d="M12 8.5V18.5"/>'
             '<path d="M9.5 8.2a2.5 2.5 0 0 1 5 0"/>',
    "breakpoint": f'<circle cx="12" cy="12" r="5.2" {FILLED}/>',
    "variables": '<path d="M9 4c-2.2 0-3 1.2-3 3s.3 3-2.5 3v2c2.8 0 2.5 1.2 2.5 3s.8 3 3 3"/>'
                 '<path d="M15 4c2.2 0 3 1.2 3 3s-.3 3 2.5 3v2c-2.8 0-2.5 1.2-2.5 3s-.8 3-3 3"/>'
                 '<path d="M12 10.5v3"/>',
    "call-stack": '<path d="M4 5.5h1.5M8.5 5.5H20"/>'
                  '<path d="M4 12h1.5M8.5 12H20"/>'
                  '<path d="M4 18.5h1.5M8.5 18.5H20"/>',
    "watch": '<path d="M3 12c2.6-4.6 5.6-6.8 9-6.8s6.4 2.2 9 6.8c-2.6 4.6-5.6 6.8-9 6.8S5.6 16.6 3 12z"/>'
             '<circle cx="12" cy="12" r="2.8"/>',
    # alert circle — distinct from `warning` (triangle) and `error` (circle-x)
    "problems": '<circle cx="12" cy="12" r="8.5"/>'
                '<path d="M12 7.5v5.2"/>'
                f'<circle cx="12" cy="16.2" r="1.3" {DOT}/>',
    "warning": '<path d="M12 3.8L21 19.3a1.9 1.9 0 0 1-1.7 2.7H4.7A1.9 1.9 0 0 1 3 19.3z"/>'
               '<path d="M12 9.5v4.5"/>'
               f'<circle cx="12" cy="17.2" r="1.3" {DOT}/>',
    "error": '<circle cx="12" cy="12" r="8.5"/>'
             '<path d="M9.2 9.2l5.6 5.6M14.8 9.2l-5.6 5.6"/>',
    "info": '<circle cx="12" cy="12" r="8.5"/>'
            '<path d="M12 11.2v5"/>'
            f'<circle cx="12" cy="8" r="1.4" {DOT}/>',
    # hammer at 45°: solid head (trigger-now affordance, flat face +
    # tapered peen) on a single-stroke handle
    "build": f'<path d="M11.91 3.34 19.34 10.76 19.51 14.83 15.45 14.65 8.02 7.23z" {FILLED}/>'
             '<path d="M12.62 12.53L4.49 20.66"/>',
    "services": '<rect x="3.5" y="3.5" width="7" height="7" rx="1.8"/>'
                '<rect x="13.5" y="3.5" width="7" height="7" rx="1.8"/>'
                '<rect x="3.5" y="13.5" width="7" height="7" rx="1.8"/>'
                '<rect x="13.5" y="13.5" width="7" height="7" rx="1.8"/>',
    "database": '<ellipse cx="12" cy="5.5" rx="7.5" ry="2.8"/>'
                '<path d="M4.5 5.5v13c0 1.5 3.4 2.8 7.5 2.8s7.5-1.3 7.5-2.8v-13"/>'
                '<path d="M4.5 12c0 1.5 3.4 2.8 7.5 2.8s7.5-1.3 7.5-2.8"/>',
    # two chain links on the 45° diagonal, inside the 3..21 box
    "connection": '<path d="M9.5 14.5l5-5"/>'
                  '<path d="M11 6.5l1.5-1.5a4.2 4.2 0 0 1 6 6L17 12.5"/>'
                  '<path d="M13 17.5l-1.5 1.5a4.2 4.2 0 0 1-6-6L7 11.5"/>',
    "agent": '<path d="M10.5 3.5c.55 3.7 2.55 5.7 6.25 6.25-3.7.55-5.7 2.55-6.25 6.25-.55-3.7-2.55-5.7-6.25-6.25 3.7-.55 5.7-2.55 6.25-6.25z"/>'
             '<path d="M17.8 15.2c.35 2.2 1.5 3.35 3.7 3.7-2.2.35-3.35 1.5-3.7 3.7-.35-2.2-1.5-3.35-3.7-3.7 2.2-.35 3.35-1.5 3.7-3.7z"/>',
    "chat": '<path d="M12 4c-5 0-8.5 2.9-8.5 6.5 0 3.7 3.5 6.5 8.5 6.5.5 0 1.1 0 1.6-.1L18.5 20l-.7-3.6c1.9-1.2 3.2-3 3.2-5.4C21 6.9 17 4 12 4z"/>',
    # a panel streaming lines — not a page (that is `file`)
    "output": '<rect x="3" y="4.5" width="18" height="15" rx="2.5"/>'
              '<path d="M7 9h10M7 12.5h6M7 16h8"/>',
    # 6-tooth gear (computed: radii 6.8/9, round joins) around a hub —
    # fewer teeth than a typical gear so it stays crisp at 14–16px
    "settings": '<path d="M9.48 5.69 10.04 3.22 13.96 3.22 14.52 5.69 16.21 6.66 18.62 5.91 '
                '20.59 9.31 18.73 11.03 18.73 12.97 20.59 14.69 18.62 18.09 16.21 17.34 '
                '14.52 18.31 13.96 20.78 10.04 20.78 9.48 18.31 7.79 17.34 5.38 18.09 '
                '3.41 14.69 5.27 12.97 5.27 11.03 3.41 9.31 5.38 5.91 7.79 6.66z"/>'
                '<circle cx="12" cy="12" r="3"/>',
    "plugins": '<path d="M9 7V3.5M15 7V3.5"/>'
               '<path d="M6.5 7h11v4.5a5.5 5.5 0 0 1-11 0z"/>'
               '<path d="M12 17v3.5"/>',
    "split": '<rect x="3" y="4.5" width="18" height="15" rx="2.5"/>'
             '<path d="M12 4.5v15"/>',
    "layout": '<rect x="3" y="4.5" width="18" height="15" rx="2.5"/>'
              '<path d="M3 15h18"/>',
    "back": '<path d="M14.5 5.5L8 12l6.5 6.5"/>',
    "forward": '<path d="M9.5 5.5L16 12l-6.5 6.5"/>',
    # collapse-all / expand-all: vertical chevron pairs (converge / diverge)
    "collapse": '<path d="M7.5 4.5L12 9l4.5-4.5"/>'
                '<path d="M7.5 19.5L12 15l4.5 4.5"/>',
    "expand": '<path d="M7.5 8L12 3.5 16.5 8"/>'
              '<path d="M7.5 16l4.5 4.5 4.5-4.5"/>',
    "pin": '<path d="M8.5 3.5h7l-.8 6.2 2.8 3v1.8h-11v-1.8l2.8-3z"/>'
           '<path d="M12 14.5v6"/>',
    "close": '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>',
    "more": f'<circle cx="5.5" cy="12" r="1.7" {DOT}/>'
            f'<circle cx="12" cy="12" r="1.7" {DOT}/>'
            f'<circle cx="18.5" cy="12" r="1.7" {DOT}/>',
    "bell": '<path d="M12 3.5a6 6 0 0 1 6 6v3.5c0 1.2 1 2.4 1.6 3.1.6.7.1 1.9-.8 1.9H5.2c-.9 0-1.4-1.2-.8-1.9.6-.7 1.6-1.9 1.6-3.1V9.5a6 6 0 0 1 6-6z"/>'
            '<path d="M10 18v.5a2 2 0 0 0 4 0V18"/>',
    "refresh": '<path d="M20.5 12A8.5 8.5 0 1 1 18 6"/>'
               '<path d="M20.5 3.5V8H16"/>',
    "filter": '<path d="M4 5h16l-6.2 7.3V19l-3.6 1.8v-8.5z"/>',
    "new-file": '<path d="M13.5 3.5H7a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h4"/>'
                '<path d="M13.5 3.5V8H18"/>'
                '<path d="M17 13.5v7M13.5 17h7"/>',
    "new-folder": '<path d="M3.5 17.5v-11A2.5 2.5 0 0 1 6 4h3.8a2 2 0 0 1 1.6.8L13 7h5.5A2.5 2.5 0 0 1 21 9.5v1"/>'
                  '<path d="M17 13.5v7M13.5 17h7"/>',
    "check": '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
    "save": '<path d="M5 5.5A2.5 2.5 0 0 1 7.5 3h8L20.5 8v10.5A2.5 2.5 0 0 1 18 21H7.5A2.5 2.5 0 0 1 5 18.5z"/>'
            '<path d="M8 3.5V9h8V3.5"/>'
            '<rect x="8" y="14" width="8" height="7" rx="1"/>',
    "eye": '<path d="M3 12c2.6-4.6 5.6-6.8 9-6.8s6.4 2.2 9 6.8c-2.6 4.6-5.6 6.8-9 6.8S5.6 16.6 3 12z"/>'
           '<path d="M12 9.2a2.8 2.8 0 1 0 0 5.6 2.8 2.8 0 0 0 0-5.6z"/>',
    "dot": f'<circle cx="12" cy="12" r="3.6" {FILLED}/>',
    "chevron-down": '<path d="M6 9.5l6 6 6-6"/>',
    "chevron-right": '<path d="M9.5 6l6 6-6 6"/>',
    "chevron-up": '<path d="M6 14.5l6-6 6 6"/>',
    "plus": '<path d="M12 5v14M5 12h14"/>',
    # composer send: a plain up arrow (sits on a filled accent disc)
    "send": '<path d="M12 19V5"/>'
            '<path d="M6 11l6-6 6 6"/>',
    "minus": '<path d="M5 12h14"/>',
    "trash": '<path d="M4.5 6.5h15"/>'
             '<path d="M8 6.5V5a1.5 1.5 0 0 1 1.5-1.5h5A1.5 1.5 0 0 1 16 5v1.5"/>'
             '<path d="M6.5 6.5l1 12A2 2 0 0 0 9.5 20.5h5a2 2 0 0 0 2-2l1-12"/>'
             '<path d="M10 10.5v6M14 10.5v6"/>',
    "copy": '<rect x="8.5" y="8.5" width="12" height="12" rx="2"/>'
            '<path d="M5.5 15.5h-1a1 1 0 0 1-1-1v-10a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>',
    "external": '<path d="M13.5 5H19v5.5"/>'
                '<path d="M19 5l-8 8"/>'
                '<path d="M19 14.5v3A2.5 2.5 0 0 1 16.5 20h-9A2.5 2.5 0 0 1 5 17.5v-9A2.5 2.5 0 0 1 7.5 6h3"/>',
    "step-into": '<path d="M12 3.5V13"/>'
                 '<path d="M7.5 9.5L12 14l4.5-4.5"/>'
                 f'<circle cx="12" cy="19" r="2" {FILLED}/>',
    # arc that jumps over the current line (dot), landing to its right
    "step-over": '<path d="M4.5 13a7.5 7.5 0 0 1 14.6-2.4"/>'
                 '<path d="M20.2 6.3l-1.1 4.3-4.3-1.1"/>'
                 f'<circle cx="12" cy="18" r="2" {FILLED}/>',
    # counter-clockwise loop around a solid play: "run it again"
    "restart": '<path d="M4.5 12A7.5 7.5 0 1 0 7 6.4"/>'
               '<path d="M3.5 3v4.5H8"/>'
               f'<path d="M10.5 9.3v5.4a.7.7 0 0 0 1.05.6l4.3-2.7a.7.7 0 0 0 0-1.2l-4.3-2.7a.7.7 0 0 0-1.05.6z" {FILLED}/>',
    "sync": '<path d="M20.5 11A8.5 8.5 0 0 0 6 5.5"/>'
            '<path d="M6 2v4h4"/>'
            '<path d="M3.5 13a8.5 8.5 0 0 0 14.5 5.5"/>'
            '<path d="M18 22v-4h-4"/>',
    "key": '<circle cx="8" cy="14.5" r="4.5"/>'
           '<path d="M11.2 11.3L20 3.5"/>'
           '<path d="M16.5 7l3 3M14 9.5l2.5 2.5"/>',
    "pause": '<path d="M9 5.5v13M15 5.5v13"/>',
    "clock": '<circle cx="12" cy="12" r="8.5"/>'
             '<path d="M12 7.5V12l3 2"/>',
    "step-out": '<path d="M12 14V4.5"/>'
                '<path d="M7.5 9L12 4.5 16.5 9"/>'
                f'<circle cx="12" cy="19" r="2" {FILLED}/>',
    "window-minimize": '<path d="M5 12.5h14"/>',
    "window-maximize": '<rect x="5" y="5" width="14" height="14" rx="2.5"/>',
    "window-restore": '<rect x="4" y="7" width="11" height="11" rx="2"/>'
                      '<path d="M8.5 4.5H17A2.5 2.5 0 0 1 19.5 7v8.5"/>',
}

# ── File-type marks (solid language) ──────────────────────────────────────
#
# solid(name, base, cuts=..., layers=...)
#   base   — silhouette elements, rendered at full alpha
#   cuts   — mask content (black = transparent): interior detail survives
#            alpha-preserving theme tinting as punched holes
#   layers — (element, opacity) drawn after the silhouette; only for
#            regions OUTSIDE the silhouette (flaps, fold corners)

CUT_W = 1.8


def solid(name: str, base: str, cuts: str = "", layers: str = "") -> str:
    parts = []
    if cuts:
        parts.append(
            f'<mask id="m-{name}"><rect width="24" height="24" fill="#fff"/>'
            f'{cuts}</mask>'
        )
    glyph = f'<g mask="url(#m-{name})">{base}</g>' if cuts else base
    parts.append(glyph)
    if layers:
        parts.append(layers)
    return "".join(parts)


def cuts(content: str, w: float = CUT_W) -> str:
    return (f'<g stroke="#000" stroke-width="{w}" stroke-linecap="round" '
            f'stroke-linejoin="round" fill="none">{content}</g>')


PAGE = ('<path d="M6.5 3h8L20 8.5V19a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 19'
        'V5.5A2.5 2.5 0 0 1 6.5 3z"/>')
CHIP = '<rect x="3" y="4" width="18" height="16" rx="3"/>'
FRAME = '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/>'

FILE = {
    "doc": solid("doc", PAGE,
                 cuts('<path d="M8.5 12h7M8.5 15.5h4.5"/>'),
                 '<path d="M14 3l6 5.5h-4.5A1.5 1.5 0 0 1 14 7z" opacity=".45"/>'),
    "text": solid("text", PAGE, cuts('<path d="M8.5 9h3M8.5 12h7M8.5 15.5h7M8.5 18h4.5"/>')),
    # timestamp tick + message per row — distinct from `text`
    "log": solid("log", PAGE, cuts('<path d="M8 10h.5M11 10h4.5M8 13.5h.5M11 13.5h3'
                                   'M8 17h.5M11 17h4.5"/>')),
    "changelog": solid("changelog", PAGE,
                       cuts('<path d="M8.5 9h6M8.5 12h4"/>'
                            '<circle cx="14.8" cy="15.8" r="2.9" stroke-width="1.6"/>'
                            '<path d="M14.8 14.7v1.3l.9.6" stroke-width="1.4"/>')),
    # page with a cut-out "P" — the old down-arrow read as "download"
    "pdf": solid("pdf", PAGE, cuts('<path d="M9.5 18v-8h3a2.4 2.4 0 0 1 0 4.8h-3"/>', 1.9)),
    "readme": solid("readme",
                    '<path d="M12 6.5C10.2 4.9 7.6 4 4.5 4a1 1 0 0 0-1 1v12.6a1 1 0 0 0 1 1'
                    'c3.1 0 5.7.9 7.5 2.4 1.8-1.5 4.4-2.4 7.5-2.4a1 1 0 0 0 1-1V5a1 1 0 0 0-1-1'
                    'c-3.1 0-5.7.9-7.5 2.5z"/>',
                    cuts('<path d="M12 6.5V21M6.5 9h3.2M6.5 12h3.2M14.3 9h3.2M14.3 12h3.2"/>', 1.6)),
    "license": solid("license",
                     '<circle cx="12" cy="9" r="5.5"/>'
                     '<path d="M9 13.5L7.5 21l4.5-2.6 4.5 2.6-1.5-7.5"/>',
                     cuts('<path d="M14.7 7.6a3 3 0 1 0 .1 2.8"/>', 1.6)),
    "lock": solid("lock",
                  '<rect x="4.5" y="10" width="15" height="11" rx="2.5"/>'
                  '<path d="M8 10V7.5a4 4 0 0 1 8 0V10" fill="none" stroke="currentColor" stroke-width="2.2"/>',
                  cuts('<circle cx="12" cy="14.4" r="1.7" stroke-width="1.5"/>'
                       '<path d="M12 16.3v1.9" stroke-width="1.5"/>')),
    # chip + cut-out "$" (the old top tabs made it read as a calendar)
    "env": solid("env", CHIP,
                 cuts('<path d="M14.4 9.3c-.5-.7-1.3-1.1-2.3-1.1-1.3 0-2.3.7-2.3 1.7 0 2.3 4.8 1.2 4.8 3.5 0 1.1-1 1.8-2.4 1.8-1.2 0-2.1-.4-2.6-1.2"/>'
                      '<path d="M12 6.7v1.4M12 15.9v1.4"/>', 1.7)),
    "config": '<g stroke="currentColor" stroke-width="2" stroke-linecap="round" fill="none">'
              '<path d="M4 6.5h6.7M15.8 6.5H20M4 12h2.2M11.3 12H20M4 17.5h9.2M18.3 17.5H20"/></g>'
              '<circle cx="13.2" cy="6.5" r="2.4"/><circle cx="8.7" cy="12" r="2.4"/>'
              '<circle cx="15.8" cy="17.5" r="2.4"/>',
    "diff": solid("diff",
                  '<path d="M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/>',
                  cuts('<path d="M12 3v18" stroke-width="1.7"/>'
                       '<path d="M5.8 8h3.4"/>'
                       '<path d="M16.4 13.6v3.8M14.5 15.5h3.8"/>')),
    "image": solid("image", FRAME,
                   cuts('<circle cx="9" cy="9.5" r="1.8"/>'
                        '<path d="M3.5 16l4.5-4.5a1.5 1.5 0 0 1 2.1 0l2.9 2.9 2-2a1.5 1.5 0 0 1 2.1 0l3.9 3.9"/>')),
    # page with a zipper running down the spine and a pull tab
    "archive": solid("archive", PAGE,
                     cuts('<path d="M10 3h2v2h-2zM12 5h2v2h-2zM10 7h2v2h-2zM12 9h2v2h-2z'
                          'M10.2 12.5h3.6v4.2a1.8 1.8 0 0 1-3.6 0z" fill="#000" stroke="none"/>')),
    "binary": solid("binary", FRAME,
                    cuts('<circle cx="8.6" cy="12" r="3.1"/>'
                         '<path d="M13.7 8.9h2.2V15.1"/>')),
    # cylinder: the lid rim and one band are cut so it reads as a drum,
    # not a stack of slabs
    "sql": solid("sql",
                 '<path d="M12 3c-4.1 0-7.5 1.3-7.5 3v12c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3V6c0-1.7-3.4-3-7.5-3z"/>',
                 cuts('<path d="M4.5 6.2c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3"/>'
                      '<path d="M4.5 12.3c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3"/>', 1.6)),
    "csv": solid("csv", FRAME,
                 cuts('<path d="M3.5 9.5h17M3.5 14.5h17M9 9.5v10M15 9.5v10"/>', 1.6)),
    # 8-tooth gear (computed, radii 6/8, round-joined) with a cut hub
    "make": solid("make",
                  '<path d="M10.23 6.27 10.41 4.16 13.59 4.16 13.77 6.27 14.80 6.69 16.42 5.33 '
                  '18.67 7.58 17.31 9.20 17.73 10.23 19.84 10.41 19.84 13.59 17.73 13.77 17.31 14.80 '
                  '18.67 16.42 16.42 18.67 14.80 17.31 13.77 17.73 13.59 19.84 10.41 19.84 10.23 17.73 '
                  '9.20 17.31 7.58 18.67 5.33 16.42 6.69 14.80 6.27 13.77 4.16 13.59 4.16 10.41 6.27 10.23 '
                  '6.69 9.20 5.33 7.58 7.58 5.33 9.20 6.69z" stroke="currentColor" stroke-width="1.2" '
                  'stroke-linejoin="round"/>',
                  cuts('<circle cx="12" cy="12" r="2.6" fill="#000" stroke="none"/>')),
    # chip with a cut-out message schema: braces around numbered fields
    "protobuf": solid("protobuf", CHIP,
                      cuts('<path d="M8.5 7.5c-1.2 0-1.7.6-1.7 1.6v1.4c0 .8-.4 1.5-1.2 1.5.8 0 1.2.7 1.2 1.5v1.4'
                           'c0 1 .5 1.6 1.7 1.6M15.5 7.5c1.2 0 1.7.6 1.7 1.6v1.4c0 .8.4 1.5 1.2 1.5-.8 0-1.2.7-1.2 1.5v1.4'
                           'c0 1-.5 1.6-1.7 1.6"/>'
                           '<path d="M10.5 10.5h3M10.5 13.5h3"/>', 1.6)),
    # chip with a cut-out "</>" — XML and other tag markup
    "markup": solid("markup", CHIP,
                    cuts('<path d="M8.5 8.5L5.5 12l3 3.5M15.5 8.5l3 3.5-3 3.5M13.2 7.5l-2.4 9"/>', 1.7)),
    "folder-solid": solid("folder-solid",
                          '<path d="M3 6.5A2.5 2.5 0 0 1 5.5 4h4.2a2 2 0 0 1 1.6.8L12.8 7H18.5A2.5 2.5 0 0 1 21 9.5v8A2.5 2.5 0 0 1 18.5 20h-13A2.5 2.5 0 0 1 3 17.5z"/>'),
    "folder-open-solid": solid(
        "folder-open-solid",
        '<path d="M3 6.5A2.5 2.5 0 0 1 5.5 4h4.2a2 2 0 0 1 1.6.8L12.8 7H18.5A2.5 2.5 0 0 1 21 9.5v1h-9l-2.5 6H5.5A2.5 2.5 0 0 1 3 13.5z"/>',
        layers='<path d="M10.9 10h10.6a1 1 0 0 1 .9 1.4l-2.6 6.2a2.5 2.5 0 0 1-2.3 1.6H6.3a2.5 2.5 0 0 1-2.4-1.8z" opacity=".75"/>'),
    "flask": solid("flask",
                   '<path d="M10.3 3.5v5L6.2 16.9a3 3 0 0 0 2.6 4.4h6.4a3 3 0 0 0 2.6-4.4l-4.1-8.4v-5z"/>'
                   '<path d="M9 3.5h6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
                   cuts('<path d="M8.2 14.5h7.6M11.5 17.5h2.5" stroke-width="1.6"/>')),
    "globe": solid("globe",
                   '<circle cx="12" cy="12" r="8.5"/>',
                   cuts('<path d="M3.5 12h17" stroke-width="1.6"/>'
                        '<path d="M12 3.5c-3 0-4.7 4-4.7 8.5s1.7 8.5 4.7 8.5 4.7-4 4.7-8.5-1.7-8.5-4.7-8.5" stroke-width="1.6"/>')),
}


def wrap(name: str, body: str, attrs: str) -> str:
    return (
        '<svg width="24" height="24" viewBox="0 0 24 24" '
        f'{attrs} xmlns="http://www.w3.org/2000/svg">\n  {body}\n</svg>\n'
    )


def write_all(sheet: bool) -> None:
    ui_dir = os.path.join(ROOT, "ui")
    file_dir = os.path.join(ROOT, "file")
    os.makedirs(ui_dir, exist_ok=True)
    os.makedirs(file_dir, exist_ok=True)
    for name, body in UI.items():
        with open(os.path.join(ui_dir, f"{name}.svg"), "w") as f:
            f.write(wrap(name, body, STROKE_ATTRS))
    for name, body in FILE.items():
        with open(os.path.join(file_dir, f"{name}.svg"), "w") as f:
            f.write(wrap(name, body, SOLID_ATTRS))
    write_rust_index()
    print(f"ui={len(UI)} file={len(FILE)}")
    if sheet:
        with open(os.path.join(ROOT, "preview.html"), "w") as f:
            f.write(sheet_html())


def write_rust_index() -> None:
    """Emit the generated include_str! registry consumed by the shell."""
    groups = [("ui", sorted(UI)), ("file", sorted(FILE))]
    tech = sorted(n[:-4] for n in os.listdir(os.path.join(ROOT, "tech"))
                  if n.endswith(".svg"))
    groups.append(("tech", tech))
    prov = sorted(n[:-4] for n in os.listdir(os.path.join(ROOT, "providers"))
                  if n.endswith(".svg"))
    groups.append(("providers", prov))
    out = os.path.join(ROOT, "..", "..", "crates", "icons", "src", "assets.rs")
    lines = [
        "// @generated by assets/icons/tools/gen_icons.py — do not edit.",
        "// Maps registry names (`ui/agent`, `file/doc`, `tech/rust`) to the",
        "// bundled 24x24 SVG masters.  Rendering (parse, rasterize, tint)",
        "// lives in the shell; this is the single source of asset names.",
        "pub static ASSETS: &[(&str, &str)] = &[",
    ]
    for group, names in groups:
        lines.append(f"    // ── {group} ──")
        for n in names:
            lines.append(
                f'    ("{group}/{n}", include_str!("../../../assets/icons/'
                f'{group}/{n}.svg")),'
            )
    lines.append("];")
    lines.append("")
    lines.append("pub fn lookup(name: &str) -> Option<&'static str> {")
    lines.append("    ASSETS.iter()")
    lines.append("        .find(|(id, _)| *id == name)")
    lines.append("        .map(|(_, src)| *src)")
    lines.append("}")
    lines.append("")
    with open(out, "w") as f:
        f.write("\n".join(lines))
    print(f"index: {sum(len(n) for _, n in groups)} assets")


def read_svg(directory: str, name: str) -> str:
    with open(os.path.join(ROOT, directory, f"{name}.svg")) as f:
        return f.read()


def inline(directory: str, name: str, ns: str) -> str:
    svg = read_svg(directory, name)
    # unique mask ids: the same icon is inlined once per theme section
    return svg.replace('id="m-', f'id="{ns}-m-').replace('url(#m-', f'url(#{ns}-m-')


def row(directory: str, names, ns: str, size: int, color: str) -> str:
    cells = "".join(
        f'<td><div class="i" style="color:{color};width:{size}px;height:{size}px">'
        f'{inline(directory, n, ns)}</div><div class="l">{n}</div></td>'
        for n in names)
    return f'<table class="g">{cells}</table>'


def sheet_html() -> str:
    tech_names = sorted(n[:-4] for n in os.listdir(os.path.join(ROOT, "tech"))
                        if n.endswith(".svg"))
    rows = []
    for theme, bg, fg, muted in (("dark", "#1e1e2e", "#cdd6f4", "#a6adc8"),
                                 ("light", "#eff1f5", "#4c4f69", "#6c6f85")):
        rows.append(f'<h2>ui · {theme}</h2><div class="bg" style="background:{bg}">'
                    f'{row("ui", sorted(UI), theme, 24, fg)}</div>')
        rows.append(f'<h2>file · {theme}</h2><div class="bg" style="background:{bg}">'
                    f'{row("file", sorted(FILE), theme, 24, muted)}</div>')
        tree_icons = (("doc", "file"), ("folder-solid", "file"), ("rust", "tech"),
                      ("python", "tech"), ("json", "tech"), ("toml", "tech"),
                      ("readme", "file"), ("lock", "file"), ("diff", "file"))
        rows.append(f'<h2>file @16px in tree rows · {theme}</h2>'
                    f'<div class="bg" style="background:{bg}">'
                    f'<div class="tree" style="color:{fg}">'
                    + "".join(
                        f'<div class="tr" style="background:{bg}"><span class="ti" '
                        f'style="color:{muted}">{inline(d, n, theme + "s")}</span>'
                        f'{n}.rs</div>'
                        for n, d in tree_icons)
                    + '</div></div>')
        cells = "".join(
            f'<td><div class="i tech{"" if theme == "light" else " inv}"}">'
            f'<img src="tech/{n}.svg"></div><div class="l">{n}</div></td>'
            for n in tech_names)
        rows.append(f'<h2>tech · {theme}</h2>'
                    f'<div class="bg" style="background:{bg}"><table class="g">{cells}</table></div>')
    return ("<!doctype html><meta charset=utf-8>"
            "<style>body{font:12px system-ui;margin:24px}"
            "h2{font-size:13px;margin:18px 0 6px}"
            "table.g{border-spacing:8px}"
            "td{width:60px;text-align:center;vertical-align:top}"
            ".i svg{width:24px;height:24px}"
            ".i.tech img{width:24px;height:24px}"
            ".i.tech.inv img{filter:invert(1) brightness(1.6)}"
            ".bg{padding:10px;border-radius:8px}"
            ".tree{width:240px;border:1px solid rgba(128,128,128,.3);border-radius:6px;padding:4px}"
            ".tr{display:flex;align-items:center;gap:8px;padding:3px 8px;border-radius:4px;font-size:13px}"
            ".ti{display:inline-flex;width:16px;height:16px}"
            ".ti svg{width:16px;height:16px}"
            ".l{color:#888;margin-top:3px;font-size:9px}</style>"
            + "".join(rows))


if __name__ == "__main__":
    write_all("--sheet" in sys.argv)
