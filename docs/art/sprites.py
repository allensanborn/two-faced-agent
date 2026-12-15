#!/usr/bin/env python3
"""Draws the cast as 16x16 pixel-art SVGs. Run: python3 docs/art/sprites.py"""
from pathlib import Path

PALETTE = {
    "k": "#1a1423", "s": "#f2c9a1", "d": "#c98f6b", "w": "#f5f5f0",
    "y": "#e8b923", "Y": "#b07d1c", "g": "#4caf50", "G": "#1f6b3a",
    "h": "#2b2233", "b": "#4a6fb5", "B": "#26365e", "a": "#c9ccd6",
    "A": "#7d8492", "H": "#3a3f52", "r": "#c0566b", "c": "#a8d5e5",
    "C": "#5c9ab8", "n": "#8a5a3c", "N": "#5a3a26", "p": "#8e6bbf",
    "m": "#6d4fa0", "P": "#4b3a78", "o": "#f08c2e", "t": "#d94f4f",
}

# name: (tile colour, 16 rows of 16 palette keys; "." shows the tile)
SPRITES = {
    "loki": ("#16261d", """
.y............y.
.yy..........yy.
..yy........yy..
..yyyyyyyyyyyy..
..hyyyyyyyyyyh..
..hsskksskkssh..
..hsswgsswgssh..
..hssssssssssh..
..hsssssdssssh..
..hssssssssksh..
...hsssskkksh...
....hssssssh....
...GGgssssgGG...
..GGgggyygggGG..
.GGggggggggggGG.
.GGggggggggggGG.
"""),
    "odin": ("#1c2233", """
................
.....HHHHHH.....
....HHHHHHHH....
....HHHHHHHH....
.HHHHHHHHHHHHHH.
...ksssssssss...
...skkksswkss...
...skkkssssss...
...assssdsssa...
...aaassssaaa...
...aaaakkaaaa...
...aaaaaaaaaa...
....aaaaaaaa....
.BBbbaaaaaabbBB.
.BbbbbaaaabbbbB.
.BbbbbbaabbbbbB.
"""),
    "frigg": ("#2c2438", """
................
.....yyyyyy.....
...yyyyyyyyyy...
..yywwwwwwwwyy..
..yyssssssssyy..
..yssssssssssy..
..ysskssssksyy..
..yyssssssssyy..
..yyssssdsssyy..
..Yysssrrsssyy..
..Yy.ssssss.yY..
..Yy..ssss..yY..
..YyCccccccCyY..
.YYCccccccccCYY.
.YCccccwwccccCY.
.CCccccccccccCC.
"""),
    "heimdall": ("#20283a", """
................
................
....aaaaaaaa....
...aawwwwwwaa...
...awwwwwwwwa...
...awwwwwwwwa...
...asssaasssa...
...swksaaswks...
...asssaasssa...
...assssssssa...
....ssyyyyss....
.....ssssss.....
...AAwwwwwwAA...
..AwwwwyywwwwA..
.AwwwwwwwwwwwwA.
ttoooyyyggbbbppp
"""),
    "baldr": ("#6fa8dc", """
....w......w....
.w....yyyy....w.
....yyyyyyyy....
...yyyyyyyyyy...
..yyyssssssyyy..
..yyssssssssyy..
..yyskksskksyy..
..yyssssssssyy..
..yysssdssssyy..
...yssksskssy...
...yssskksssy...
....ssssssss....
.....ssssss.....
...wwwwsswwww...
..wwwwwwwwwwww..
.wwwwywwwwywwww.
"""),
    "hodr": ("#2b2622", """
................
.....hhhhhh.....
...hhhhhhhhhh...
..hhhhhhhhhhhh..
..hhsssssssshh..
..haaaaaaaaaah..
..hAaaaaaaaaAh..
..hhsssssssshh..
..hhsssdsssshh..
...hssssssssh...
...hsskkkkssh...
....ssssssss....
.....ssssss..g..
...nnnnssnnnngw.
..nnnnnnnnnnsgg.
.NnnnnnnnnnnsNN.
"""),
    "norns": ("#1d1a2e", """
................
..pp...mm...PP..
.pppp.mmmm.PPPP.
.pkkp.mkkm.PkkP.
.pssp.mssm.PssP.
.pppp.mmmm.PPPP.
.pppp.mmmm.PPPP.
.pssp.mssm.PssP.
yyyyyyyyyyyyyyyy
.pppp.mmmm.PPPP.
.pppp.mmmm.PPPP.
.pppp.mmmm.PPPP.
.pppp.mmmm.PPPP.
pppppmmmmmmPPPPP
pppppmmmmmmPPPPP
cccccccccccccccc
"""),
    "mistletoe": ("#1b2a22", """
................
.......GG.......
..gg...GG...gg..
.gggg..GG..gggg.
.ggggg.GG.ggggg.
..gggggGGggggg..
...ggggGGgggg...
....gggGGggg....
.gg....GG....gg.
gggg...GG...gggg
ggggg..GG..ggggg
.gggggGGGGggggg.
..ggggGGGGgggg..
...ggwwGGwwgg...
.....wwGGww.....
.......GG.......
"""),
}


def pixels(name, x0=0):
    tile, art = SPRITES[name]
    rows = art.split()
    assert len(rows) == 16 and all(len(r) == 16 for r in rows), f"{name} is not 16x16"
    out = [f'<rect x="{x0}" width="16" height="16" rx="1.5" fill="{tile}"/>']
    for y, row in enumerate(rows):
        for x, key in enumerate(row):
            if key != ".":
                out.append(f'<rect x="{x0 + x}" y="{y}" width="1" height="1" fill="{PALETTE[key]}"/>')
    return "".join(out)


def svg(width, body, title):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} 16" '
            f'shape-rendering="crispEdges"><title>{title}</title>{body}</svg>\n')


here = Path(__file__).parent
for name in SPRITES:
    (here / f"{name}.svg").write_text(svg(16, pixels(name), name))
strip = "".join(pixels(name, i * 18) for i, name in enumerate(SPRITES))
(here / "cast.svg").write_text(svg(len(SPRITES) * 18 - 2, strip, "the cast: " + ", ".join(SPRITES)))
