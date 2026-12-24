"""Draw the Home ducks: Explore with goggles and a spyglass, Transforms with a hard hat and a
wrench, Bill with glasses, a notepad and a big bill, and Bill's head for his avatar.

python3 build.py

Each duck is drawn in a 160 x 140 box as layers in paint order. A still layer is one coloured
SVG that the app rasterizes. A moving layer is split into one-colour passes the app tints and
transforms together, because GPUI can rotate, scale and fade only single-colour SVGs. Pass
files are named <layer>-<n>-<role>.svg; the app maps each role to its light or dark colour.
The head is drawn as three frames of the jaw opening, for Bill's chatter.
"""
import math
import pathlib

LIGHT = {
    "ink": "#2b2f36",
    "body": "#fff3d4",
    "wing": "#f5dfa6",
    "bill": "#f2902f",
    "prop": "#a6cffa",
    "prop2": "#c3c8cf",
    "paper": "#ffffff",
    "white": "white",
    "glass": "#ffffff40",
}

BODY = "M34 98C24 94 17 85 18 72C27 77 33 79 39 79C46 70 58 66 72 66C98 66 114 81 114 100C114 117 98 127 76 127H54C38 127 28 115 34 98Z"


def shape(element, fill=None, stroke=None, width=0, extra=""):
    return (element, fill, stroke, width, extra)


def path(d, fill=None, stroke=None, width=0, extra=""):
    return shape(f'path d="{d}"', fill, stroke, width, extra)


def base(wing=True):
    items = [
        path(BODY, "ink", "ink", 7),
        shape('circle cx="86" cy="48" r="26"', "ink", "ink", 7),
        path(BODY, "body"),
        shape('circle cx="86" cy="48" r="26"', "body"),
        shape('ellipse cx="62" cy="127" rx="11" ry="5.5"', "bill", "ink", 3.5),
        shape('ellipse cx="88" cy="127" rx="11" ry="5.5"', "bill", "ink", 3.5),
    ]
    if wing:
        items.append(path("M48 94C60 85 77 87 86 98C78 108 62 109 51 104C55 100 55 98 48 94Z", "wing", "ink", 3))
    return items


def eye(cx=94, cy=43):
    return [
        shape(f'circle cx="{cx}" cy="{cy}" r="5"', "ink"),
        shape(f'circle cx="{cx + 1.6:g}" cy="{cy - 1.8:g}" r="1.6"', "white"),
    ]


BILL = path("M108 46C118 42 130 43 134 49C131 56 119 58 108 56Z", "bill", "ink", 3.5)
JAW = path("M108 54C122 56 140 56 148 54C146 62 126 65 108 61Z", "bill", "ink", 3.5)
UPPER = path("M107 45C124 36 146 38 154 47C150 55 126 57 107 55Z", "bill", "ink", 3.5)
NOSTRIL = path("M136 43.5v.1", None, "ink", 3)
GLASS_TURN = 'transform="rotate(-24 96 98)"'
PAD_TURN = 'transform="rotate(-8 98 99)"'

DUCKS = {
    "explore": [
        ("body", base(False) + [BILL] + eye()),
        ("glass", [
            path("M118 88a3 3 0 0 1 3-3h16a3 3 0 0 1 3 3v16a3 3 0 0 1-3 3h-16a3 3 0 0 1-3-3z", "prop", "ink", 3.5, GLASS_TURN),
            path("M104 90a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-12a2 2 0 0 1-2-2z", "prop", "ink", 3.5, GLASS_TURN),
            path("M92 93a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-10a2 2 0 0 1-2-2z", "prop2", "ink", 3.5, GLASS_TURN),
            path("M140 86v20", None, "ink", 3, GLASS_TURN),
        ]),
        ("wing", [path("M58 98C70 90 86 92 96 98C88 108 72 110 60 106Z", "wing", "ink", 3)]),
        ("goggles", [
            path("M61 38C64 28 72 22 82 21", None, "ink", 6),
            shape('rect x="78" y="13" width="19" height="16" rx="6"', "prop"),
            shape('rect x="98" y="15" width="17" height="16" rx="6"', "prop"),
            shape('rect x="78" y="13" width="19" height="16" rx="6"', None, "ink", 3.5),
            shape('rect x="98" y="15" width="17" height="16" rx="6"', None, "ink", 3.5),
            path("M96 21h3", None, "ink", 3),
            path("M83 17l-2 4M102 19l-2 4", None, "white", 2.5, 'stroke-opacity=".8"'),
        ]),
    ],
    "transforms": [
        ("body", [
            path("M128 128V104a8 8 0 0 1 8-8h14v14h-8v18z", "prop2", "ink", 3.5),
            shape('rect x="124" y="122" width="22" height="8" rx="2"', "prop2", "ink", 3.5),
            shape('rect x="146" y="92" width="8" height="22" rx="2"', "prop2", "ink", 3.5),
        ] + base(False) + [BILL] + eye(94, 46)),
        ("wrench", [
            path("M72 104L43 56l7-4 29 48z", "prop", "ink", 3.5),
            path("M44 58c-9 -2 -14 -12 -10 -20l9 6 6-4-1-10c9-2 17 6 16 15z", "prop", "ink", 3.5),
        ]),
        ("wing", [path("M60 96C68 90 79 92 84 100C78 106 68 107 61 104Z", "wing", "ink", 3)]),
        ("hat", [
            path("M61 35C61 19 73 10 87 10C102 10 112 20 112 35Z", "prop"),
            path("M61 35C61 19 73 10 87 10C102 10 112 20 112 35Z", None, "ink", 3.5),
            path("M57 36H119", None, "ink", 7),
            path("M87 11V35M75 14l3 21", None, "ink", 3),
        ]),
    ],
    "bill": [
        ("body", base()),
        ("jaw", [JAW]),
        ("face", [UPPER, NOSTRIL] + eye(93, 43) + [
            shape('circle cx="93" cy="43" r="9"', "glass", "ink", 3),
            path("M84 41L66 38", None, "ink", 3),
            shape('rect x="84" y="82" width="28" height="34" rx="3"', "paper", "ink", 3.5, PAD_TURN),
            path("M90 107l3-8 4 3 5-10 4 4", None, "ink", 3, PAD_TURN),
            path("M89 82v-4M96 82v-4M103 82v-4", None, "ink", 3, PAD_TURN),
            path("M50 96C60 88 74 89 82 98C76 106 62 108 52 104Z", "wing", "ink", 3),
        ]),
        ("bubble", [
            path("M108 4h40a8 8 0 0 1 8 8v12a8 8 0 0 1-8 8h-24l-8 7 1-7h-9a8 8 0 0 1-8-8v-12a8 8 0 0 1 8-8z", "paper"),
            path("M108 4h40a8 8 0 0 1 8 8v12a8 8 0 0 1-8 8h-24l-8 7 1-7h-9a8 8 0 0 1-8-8v-12a8 8 0 0 1 8-8z", None, "ink", 3),
        ]),
    ],
}

MOVING = {"glass", "goggles", "wrench", "hat", "jaw", "bubble"}
BOX = 'viewBox="0 0 160 140" width="160" height="140"'
HEAD_BOX = 'viewBox="58 18 100 62" width="100" height="62"'
HINGE = (110, 57)
HEAD_FRAMES = {"closed": 0, "half": 8, "open": 16}


def coloured(items, box):
    out = []
    for element, fill, stroke, width, extra in items:
        attrs = [f'fill="{LIGHT[fill]}"' if fill else 'fill="none"']
        if stroke:
            attrs.append(f'stroke="{LIGHT[stroke]}" stroke-width="{width:g}"')
        if extra:
            attrs.append(extra)
        out.append(f"<{element} {' '.join(attrs)}/>")
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" {box} stroke-linejoin="round" stroke-linecap="round">'
        + "".join(out)
        + "</svg>\n"
    )


def passes(items):
    runs = []
    for element, fill, stroke, width, extra in items:
        if fill:
            runs.append((fill, f'<{element} fill="#000" {extra}/>'))
        if stroke:
            runs.append((stroke, f'<{element} fill="none" stroke="#000" stroke-width="{width:g}" {extra}/>'))
    merged = []
    for role, snippet in runs:
        if merged and merged[-1][0] == role:
            merged[-1][1].append(snippet)
        else:
            merged.append((role, [snippet]))
    return [
        (role, f'<svg xmlns="http://www.w3.org/2000/svg" {BOX} stroke-linejoin="round" stroke-linecap="round">'
         + "".join(s.replace(" />", "/>") for s in snippets) + "</svg>\n")
        for role, snippets in merged
    ]


def head(angle):
    hinge = f"{HINGE[0]} {HINGE[1]}"
    jaw = JAW[:4] + (f'transform="rotate({angle} {hinge})"' if angle else "",)
    return coloured([
        shape('circle cx="86" cy="48" r="26"', "body", "ink", 3.5),
        jaw, UPPER,
    ] + eye(93, 43) + [shape('circle cx="93" cy="43" r="9"', "glass", "ink", 3)], HEAD_BOX)


def main():
    root = pathlib.Path(__file__).parent
    for name, layers in DUCKS.items():
        folder = root / name
        for old in folder.glob("*.svg"):
            old.unlink()
        folder.mkdir(exist_ok=True)
        for layer, items in layers:
            if layer in MOVING:
                for n, (role, svg) in enumerate(passes(items)):
                    (folder / f"{layer}-{n}-{role}.svg").write_text(svg)
            else:
                (folder / f"{layer}.svg").write_text(coloured(items, BOX))
    folder = root / "head"
    folder.mkdir(exist_ok=True)
    for frame, angle in HEAD_FRAMES.items():
        (folder / f"{frame}.svg").write_text(head(angle))


if __name__ == "__main__":
    main()
