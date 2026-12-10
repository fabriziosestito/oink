#!/usr/bin/env python3
"""Build a tiny synthetic gamebook PDF for the convert-gamebook self-test.

The book has eight numbered sections, a rules page, one combat, one item
pickup, one consumable, one drawn illustration, and two endings. The hero
starts with a sword and a ration. The converted bundle ends three ways: the
win at the pass, the gate death, and the combat defeat. All text is
original. Needs pymupdf.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

try:
    import pymupdf as fitz
except ImportError:
    try:
        import fitz
    except ImportError:
        sys.exit("make_fixture needs pymupdf. Run: .venv/bin/pip install pymupdf")

RULES = [
    "A synthetic gamebook for the convert-gamebook self-test.",
    "Skill starts at 7. Luck starts at 7. Health starts at 24.",
    "Tests roll 2d6 and add Skill over a difficulty.",
    "Combat: each round roll 2d6 and add Skill over the enemy attack number.",
    "A hit deals 2 damage to the enemy. A wound costs 6 Health.",
    "Health 0 means death. Eating a ration restores 6 Health.",
    "You carry a sword and a ration.",
]

SECTIONS = [
    (1, [
        "You stand at the foot of the test pass.",
        "A cave mouth waits on the left. A ridge climbs on the right.",
        "To enter the cave, turn to 2.",
        "To climb the ridge, turn to 4.",
    ]),
    (2, [
        "A coil of rope hangs on a hook. You take it.",
        "The cave darkens ahead.",
        "To go deeper, turn to 3.",
        "To turn back, turn to 1.",
    ]),
    (3, [
        "A cave imp blocks the tunnel. It bares its teeth.",
        "Fight the imp: attack number 14, health 6.",
        "Each round, roll 2d6 and add Skill over 14.",
        "A hit deals 2 damage. A wound costs 6 Health.",
        "If the imp dies, turn to 6.",
        "If the imp kills you, your quest ends here.",
        "To flee to the ridge, turn to 4.",
    ]),
    (4, [
        "The ridge opens over a wide valley. A shrine stands at the top.",
        "To take the high path, turn to 6.",
        "To rest at the shrine, turn to 5.",
    ]),
    (5, [
        "A ration pack sits by the shrine. You take it and eat.",
        "You recover 6 Health.",
        "To press on, turn to 6.",
    ]),
    (6, [
        "The last gate bars the pass. Force it.",
        "Roll 2d6 and add Skill over 12.",
        "If you succeed, turn to 7.",
        "If you fail, turn to 8.",
    ]),
    (7, [
        "The gate yields. The pass is open. You win.",
    ]),
    (8, [
        "The gate holds. Your strength fails. You die.",
    ]),
]


def draw_picture(path: Path) -> None:
    pix = fitz.Pixmap(fitz.csRGB, fitz.IRect(0, 0, 240, 160))
    pix.set_rect(pix.irect, (235, 235, 228))
    pix.set_rect(fitz.IRect(0, 0, 240, 70), (180, 200, 215))
    pix.set_rect(fitz.IRect(180, 10, 210, 40), (240, 220, 120))
    pix.set_rect(fitz.IRect(20, 70, 90, 160), (110, 110, 120))
    pix.set_rect(fitz.IRect(90, 50, 160, 160), (90, 90, 100))
    pix.set_rect(fitz.IRect(160, 80, 230, 160), (120, 120, 130))
    pix.save(str(path))


def main() -> None:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("fixture.pdf")
    out.parent.mkdir(parents=True, exist_ok=True)
    picture = out.parent / "fixture-valley.png"
    draw_picture(picture)
    doc = fitz.open()
    page = doc.new_page(width=595, height=842)
    page.insert_text((60, 70), "The Test Pass", fontsize=22, fontname="hebo")
    y = 110
    for line in RULES:
        page.insert_text((60, y), line, fontsize=11, fontname="helv")
        y += 16
    for number, lines in SECTIONS:
        page = doc.new_page(width=595, height=842)
        page.insert_text((60, 70), str(number), fontsize=28, fontname="hebo")
        y = 110
        if number == 4:
            page.insert_image(fitz.Rect(60, y, 300, y + 160), filename=str(picture))
            y += 180
        for line in lines:
            page.insert_text((60, y), line, fontsize=11, fontname="helv")
            y += 16
    doc.save(str(out))
    print(json.dumps({"book": str(out), "sections": len(SECTIONS),
                      "picture": str(picture)}))


if __name__ == "__main__":
    main()
