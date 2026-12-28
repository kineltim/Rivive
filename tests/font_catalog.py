"""Verify the bundled catalog font, or regenerate with --write (fonttools 4.69.1)."""
import argparse
from pathlib import Path

from fontTools import subset
from fontTools.pens.t2CharStringPen import T2CharStringPen
from fontTools.ttLib import TTFont


ASSETS = Path(__file__).resolve().parents[1] / "assets"
FONT = ASSETS / "fonts/RiviveCatalog.otf"
WASLA = 0xFBC2


def add_wasla(font):
    # Neither DDNet font includes this spacing symbol in persian.txt.
    # Draw a small raised sad in the spare slot retained by the subsetter.
    name = font.getBestCmap()[ord("!")]
    top = font["CFF "].cff[0]
    private = top.CharStrings[name].private
    pen = T2CharStringPen(460 - private.nominalWidthX, None)
    pen.moveTo((30, 520))
    pen.lineTo((290, 520))
    pen.curveTo((480, 520), (450, 750), (316, 750))
    pen.curveTo((220, 750), (140, 642), (100, 575))
    pen.lineTo((30, 575))
    pen.closePath()
    pen.moveTo((170, 575))
    pen.curveTo((210, 634), (270, 695), (316, 695))
    pen.curveTo((380, 695), (386, 575), (290, 575))
    pen.closePath()
    top.CharStrings[name] = pen.getCharString(private, top.GlobalSubrs)
    font["hmtx"][name] = (460, 30)
    for table in font["cmap"].tables:
        if table.isUnicode() and ord("!") in table.cmap:
            table.cmap[WASLA] = table.cmap.pop(ord("!"))


def generate(data, missing):
    font = TTFont(data / "fonts/SourceHanSans.ttc", fontNumber=0, recalcTimestamp=False)
    options = subset.Options()
    options.layout_features = []
    options.hinting = False
    options.drop_tables += ["BASE", "vhea", "vmtx", "VORG"]
    builder = subset.Subsetter(options)
    builder.populate(unicodes=(missing - {WASLA}) | {ord("!")})
    builder.subset(font)
    add_wasla(font)

    family = "Rivive Catalog"
    ps = "RiviveCatalog-Regular"
    for record in font["name"].names:
        if record.nameID in (1, 3, 4, 6):
            record.string = (family if record.nameID in (1, 4) else ps).encode(record.getEncoding())
    cff = font["CFF "].cff
    top = cff[0]
    cff.fontNames[0] = ps
    top.FamilyName = top.FullName = family
    for fd in top.FDArray:
        fd.FontName = fd.FontName.replace("SourceHanSans-Regular", ps)
    font.save(FONT)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("data", type=Path, help="DDNet 20.4 data directory")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    chars = sorted({
        ch for file in (args.data / "languages").glob("*.txt")
        for line in file.read_text(encoding="utf-8").splitlines()
        if line.startswith("== ") for ch in line[3:]
    })
    assert len(chars) == 2049, "expected DDNet 20.4 translations and language index"
    primary = ASSETS / "DejaVuSans.ttf"
    assert primary.read_bytes() == (args.data / "fonts/DejaVuSans.ttf").read_bytes()
    missing = set(map(ord, chars)) - TTFont(primary).getBestCmap().keys()
    if args.write:
        generate(args.data, missing)
    assert TTFont(FONT).getBestCmap().keys() == missing
    print(f"{len(chars)} catalog characters, {len(missing)} bundled fallback glyphs")


if __name__ == "__main__":
    main()
