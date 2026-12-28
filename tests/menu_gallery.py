"""Build a local gallery from the isolated menu screenshot runs."""
from html import escape
from pathlib import Path
import sys
from urllib.parse import quote
from zipfile import ZipFile

root = Path(__file__).resolve().parents[1] / "target"
groups = [
    ("Старт и диалоги", "start"),
    ("Настройки", "settings"),
    ("Языки DDNet", "languages"),
    ("Українська", "ukrainian"),
    ("Браузер", "browser/after"),
    ("Игра и демо", "game/after"),
    ("Дополнительные проверки", "extra"),
    ("Редактор", "editor/after"),
    ("Редактор 3440x1440", "editor/wide"),
    ("DDNet 20.4: настройки", "ddnet"),
    ("DDNet 20.4: языки", "ddnet/languages"),
    ("DDNet 20.4: українська", "ddnet/ukrainian"),
    ("DDNet 20.4: браузер", "ddnet/browser"),
    ("DDNet 20.4: пауза", "ddnet/pause"),
    ("DDNet 20.4: редактор", "ddnet/editor"),
    ("Старт до правок", "start-before"),
    ("Браузер до правок", "browser"),
    ("Редактор до правок", "editor"),
    ("Первый обход игры и демо", "game"),
    ("Пауза и демо до правок", "game-before-236"),
]
page = """<!doctype html><html lang="ru"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Rivive | Обход меню</title>
<style>
body{background:#121920;color:#f1f5f8;font:16px system-ui;margin:3vw}
nav,section{display:flex;flex-wrap:wrap;gap:1em}
section{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,320px),1fr))}
a{color:#91dacc;text-decoration:none}a:hover{text-decoration:underline}
img{display:block;width:100%;margin-bottom:.4em;border-radius:6px}
input{padding:.7em;border:0;border-radius:5px;margin:1.5em 0;font:inherit}
.pairs{grid-template-columns:repeat(2,minmax(0,1fr))}
[hidden]{display:none}
</style><body id="top"><h1>Rivive | Обход меню</h1>
<input type="search" placeholder="Поиск по названию кадра" aria-label="Поиск"><nav>"""
sections = []
files = set()
total = 0
comparisons = []
for original in sorted((root / "tour-ddnet").rglob("ddnet-*.png")):
    key = original.stem.removeprefix("ddnet-")
    group = original.parent.name
    if group in {"languages", "ukrainian"}:
        current = root / f"tour-{group}/rivive-{key}.png"
        if group == "ukrainian":
            key = "Українська: " + key
    elif group == "editor":
        if key == "start":
            continue
        current = root / f"tour-editor/after/{key}.png"
    elif group == "pause":
        if key == "start":
            continue
        current = root / f"tour-game/after/{key}.png"
    elif group == "browser":
        if key not in {"internet", "favorites", "lan", "friends", "countries", "types", "filters"}:
            continue
        current = root / f"tour-browser/after/{key}.png"
    else:
        current = root / f"tour-settings/rivive-{key}.png"
    if current.exists():
        for label, path in [("DDNet 20.4", original), ("Rivive", current)]:
            url = quote(path.relative_to(root).as_posix())
            comparisons.append(f'<a href="{url}">{label}: {escape(key)}<img loading="lazy" src="{url}" alt=""></a>')
if comparisons:
    page += f'<a href="#pairs">Сравнение ({len(comparisons)//2} пар)</a>'
    sections.append('<h2 id="pairs">DDNet 20.4 и Rivive <a href="#top">Наверх</a></h2><section class="pairs">')
    sections.extend(comparisons)
    sections.append("</section>")
for i, (title, folder) in enumerate(groups):
    shots = sorted((root / f"tour-{folder}").glob("*.png"))
    if not shots:
        continue
    total += len(shots)
    page += f'<a href="#s{i}">{title} ({len(shots)})</a>'
    sections.append(f'<h2 id="s{i}">{title} <a href="#top">Наверх</a></h2><section>')
    for path in shots:
        files.add(path)
        label = escape(path.stem.removeprefix("rivive-").removeprefix("ddnet-"))
        url = quote(path.relative_to(root).as_posix())
        sections.append(f'<a href="{url}"><img loading="lazy" src="{url}" alt="">{label}</a>')
    sections.append("</section>")
if (root / "menu-comparison/index.html").exists():
    page += '<a href="menu-comparison/index.html">Архив сравнения с DDNet 20.4</a>'
    files.add(root / "menu-comparison/index.html")
    files.update((root / "menu-comparison").rglob("*.png"))
page += "</nav>" + "".join(sections) + """
<script>
document.querySelector("input").oninput = function() {
  for (const section of document.querySelectorAll("section")) {
    for (const a of section.children)
      a.hidden = !a.textContent.toLowerCase().includes(this.value.trim().toLowerCase());
    section.previousElementSibling.hidden = section.hidden = !section.querySelector("a:not([hidden])");
  }
};
</script></body></html>"""
if not total:
    raise SystemExit("No screenshots found in target/tour-*")
index = root / "menu-gallery.html"
index.write_text(page, encoding="utf-8")
print(f"{total} screenshots, {len(comparisons)//2} pairs: {index}")
if "--zip" in sys.argv:
    with ZipFile(index.with_suffix(".zip"), "w") as archive:
        for path in [index, *sorted(files)]:
            archive.write(path, path.relative_to(root))
