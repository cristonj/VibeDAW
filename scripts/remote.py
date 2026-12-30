"""Build the /remote/ Expo app and its iroh WebAssembly module from locked inputs."""
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "mobile/app"
CLIENT = ROOT / "mobile/browser"
TARGET = ROOT / "target/web"
WASM = "wasm32-unknown-unknown"
FIXED = {"index.html", "boot.js", "bridge.js", "bridge_bg.wasm", "score.html",
         "icon-192.png", "icon-512.png", "manifest.webmanifest", "sw.js"}


def allowed(name):
    """Reject arbitrary files in a previous staging directory, including source maps."""
    return name in FIXED or bool(re.fullmatch(
        r"(?:_expo/static/js/web/[\w.-]+-[a-f0-9]{32}\.js|"
        r"assets/[\w@./-]+\.[a-f0-9]{32}(?:@\dx)?\.(?:wav|png|ttf))", name))


def build(output):
    """Requires the Expo dependencies, Rust's wasm target, clang and wasm-bindgen-cli."""
    cli = shutil.which("wasm-bindgen")
    version = re.search(r'wasm-bindgen = "=(.+)"', (CLIENT / "Cargo.toml").read_text())[1]
    if not cli or subprocess.check_output([cli, "--version"], text=True).strip() != f"wasm-bindgen {version}":
        raise RuntimeError(f"Install wasm-bindgen-cli {version} as described in docs/browser-remote.md")
    subprocess.run(["cargo", "build", "--locked", "--release", "--target", WASM,
                    "--target-dir", TARGET, "--manifest-path", CLIENT / "Cargo.toml"], check=True)
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        web, wasm = folder / "app", folder / "wasm"
        subprocess.run([cli, "--target", "web", "--out-dir", wasm, "--out-name", "bridge",
                        TARGET / WASM / "release/vibe_browser.wasm"], check=True)
        subprocess.run(["node", "node_modules/expo/bin/cli", "export", "--platform", "web",
                        "--max-workers", "2", "--output-dir", web], cwd=APP, check=True)
        stage(web, wasm, output)


def stage(web, wasm, output):
    """Precache only this build's static files. Never cache network replies or pairing data."""
    from PIL import Image

    assets = {p.relative_to(web).as_posix(): p for p in web.rglob("*") if p.is_file()}
    assets.pop("metadata.json", None)
    if any(not allowed(name) or (name in FIXED and name != "index.html") for name in assets):
        raise ValueError("Unexpected Expo export. Check the public asset list.")
    page = assets.pop("index.html").read_text(encoding="utf-8")
    if 'src="/remote/_expo/' not in page:
        raise ValueError("Export Expo with baseUrl /remote")
    assets.update({"bridge.js": wasm / "bridge.js", "bridge_bg.wasm": wasm / "bridge_bg.wasm",
                   "boot.js": CLIENT / "boot.js", "manifest.webmanifest": CLIENT / "manifest.webmanifest",
                   "icon-192.png": ROOT / "site/icon-192.png"})
    old = {p.relative_to(output).as_posix(): p for p in output.rglob("*") if p.is_file()}
    if any(not allowed(name) for name in old):
        raise ValueError("Unexpected file in remote directory")
    for name, path in assets.items():
        target = output / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, target)
    with Image.open(APP / "assets/icon.png") as icon:
        icon.resize((512, 512), Image.Resampling.LANCZOS).save(output / "icon-512.png")
    head = """<title>Vibe Remote</title>
    <meta name="theme-color" content="#0b0b0b">
    <link rel="manifest" href="/remote/manifest.webmanifest">
    <link rel="apple-touch-icon" href="/remote/icon-192.png">
    <script src="/remote/boot.js"></script>"""
    page = page.replace("<title>Vibe</title>", head).replace("shrink-to-fit=no", "viewport-fit=cover")
    (output / "index.html").write_text(page, encoding="utf-8")
    viewer = (APP / "src/score/osmdHtml.ts").read_text(encoding="utf-8")
    html, _ = json.JSONDecoder().raw_decode(viewer.split("export default ", 1)[1])
    (output / "score.html").write_text(html, encoding="utf-8")
    names = sorted((set(assets) | FIXED) - {"sw.js"})
    for name in old.keys() - set(names) - {"sw.js"}:
        old[name].unlink()
    version = hashlib.sha256()
    for name in names:
        version.update(name.encode())
        version.update((output / name).read_bytes())
    script = (CLIENT / "sw.js").read_text(encoding="utf-8")
    script = script.replace("__VERSION__", version.hexdigest()[:16]).replace("__ASSETS__", json.dumps(names))
    (output / "sw.js").write_text(script, encoding="utf-8")
