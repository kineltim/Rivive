# Rivive Catalog

`RiviveCatalog.otf` is a renamed subset of face 0 of `data/fonts/SourceHanSans.ttc` from [DDNet 20.4](https://github.com/ddnet/ddnet/tree/81a2cb137033e75048ef3427432bc381720f6766/data/fonts). It adds an original outline for U+FBC2 (Arabic Symbol Wasla Above). The entire modified font is licensed under the SIL Open Font License 1.1 in `OFL.txt`.

To regenerate the font with FontTools 4.69.1, run `python3 tests/font_catalog.py /path/to/ddnet/data --write`. Omit `--write` to check coverage. The Rust rasterization test reads the bundled language index and translations directly.

The desktop binary embeds the font. Distribute `OFL.txt` with the binary and retain the existing licenses for DejaVu Sans and Font Awesome.
