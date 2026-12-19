"""Usage: [BIN=path] [OUT=dir] python3 capture_ligatures.py. Photographs a line of operators with ligatures off and on."""
import os, sys, time, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "tools"))
from msui import MonkeyShell
from PIL import Image

R = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
OUT = os.environ.get("OUT", tempfile.mkdtemp(prefix="mslig-"))
BIN = os.environ.get("BIN", R + "/target/debug/monkeyshell")
os.makedirs(OUT, exist_ok=True)
LINES = [
    "-> => != == >= <= === !== www ::",
    "a->b x=>y i!=j a===b a!==b a>=b a<=b",
    "http://www.example.com::path",
]
CONFIG = '[colors]\nbackground = "#14161a"\nforeground = "#e6e6e6"\n'

for name, flag in (("off", "false"), ("on", "true")):
    with MonkeyShell(binary=BIN, headless=True, size=(900, 560), config_text=f"font_size = 22.0\n[font]\nligatures = {flag}\n" + CONFIG) as ms:
        ms.type_text("clear; PS1=\"> \"\n")
        time.sleep(0.6)
        for line in LINES:
            ms.type_text("printf '%s\\n' '" + line + "'\n")
            time.sleep(0.4)
        ms.sync(); time.sleep(0.5); ms.sync()
        raw = f"{OUT}/raw-{name}.png"
        ms.screenshot(raw)
    image = Image.open(raw).convert("RGB")
    image = image.crop((0, 0, 900, 560)).quantize(colors=16)
    image.save(f"{OUT}/ligatures-{name}.png", optimize=True)
    os.remove(raw)
print(OUT)
