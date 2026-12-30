"""Install a per-user Linux launcher for this copy of Rivive."""
import os
from pathlib import Path
import shutil
import subprocess

root = Path(__file__).resolve().parent
binary = root / "rivive"
if not binary.is_file() or not os.access(binary, os.X_OK):
    raise SystemExit(f"Missing executable: {binary}")
if any(c in str(binary) for c in "\r\n"):
    raise SystemExit("Launcher paths cannot contain line breaks")

data = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
icon = data / "icons/hicolor/scalable/apps/rivive.svg"
launcher = data / "applications/rivive.desktop"
source = root / "rivive.svg"
if not source.is_file():
    source = root / "assets/rivive.svg"
icon.parent.mkdir(parents=True, exist_ok=True)
launcher.parent.mkdir(parents=True, exist_ok=True)
shutil.copyfile(source, icon)

# Exec is unescaped twice: first as a desktop entry, then as a quoted argument.
path = "".join("\\" + c if c in '\\`"$' else c for c in str(binary))
path = path.replace("\\", "\\\\").replace("%", "%%")
launcher.write_text(
    "[Desktop Entry]\n"
    "Type=Application\n"
    "Name=Rivive\n"
    f'Exec="{path}"\n'
    "Icon=rivive\n"
    "StartupWMClass=rivive\n"
    "Categories=Game;ActionGame;\n"
    "Terminal=false\n",
    encoding="utf-8",
)
print(launcher)
if shutil.which("gio"):
    # Optional: file managers using GVfs can also decorate the ELF file.
    subprocess.run(["gio", "set", binary, "metadata::custom-icon", icon.as_uri()])
