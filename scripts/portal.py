"""Stage only website assets. The desktop packages live on GitHub Releases."""
from pathlib import Path
import re
import json
from shutil import copyfile
import subprocess

import brand
import remote
import sys

OUTPUT = brand.SITE.parent / "dist-portal"
RELEASES = "https://github.com/cristonj/VibeDAW/releases"
VERSION = "0.14.0"
PACKAGE_ROOT = f"{RELEASES}/download/v{VERSION}/"
PACKAGES = ("Vibe-Windows-x64.msi", "Vibe-Windows-x64.exe",
            "Vibe-macOS-universal.dmg", "Vibe-Linux-x64.deb", "Vibe-Linux-arm64.deb",
            "Vibe-Linux-x64.tar.gz", "Vibe-Linux-arm64.tar.gz", "SHA256SUMS.txt")
CONNECT = ("index.html", "config.json", "connect.js", "connect.css", "terms.html", "privacy.html")
# The parts of the app the landing page shows. scripts/tour.py names and cuts them.
TOUR = sorted(set(re.findall(r"tour/([\w-]+)[.]webp", (brand.SITE / "index.html").read_text(encoding="utf-8"))))
PUBLIC = (*(f"tour/{name}.webp" for name in TOUR),
          "phone-arrange.webp", "phone-prompter.webp", "phone-thread.webp",
          "mark.svg", "icon-192.png", "og.png",
          "style.css", "sw.js", "downloads.js", "language.js", "landing.js", "brand/wordmark.js", "brand/wordmark.css",
          "project-footer.css", "fonts/inter.woff2")


def validate_downloads(page):
    links = re.findall(r'(?:href|src)="([^"]+)"', page)
    binaries = [link for link in links if link.endswith((".dmg", ".deb", ".tar.gz", ".msi", ".exe", "SHA256SUMS.txt"))]
    if sorted(binaries) != sorted(PACKAGE_ROOT + name for name in PACKAGES):
        raise ValueError("Desktop downloads must link directly to the matching GitHub release")
    if f"{RELEASES}/tag/v{VERSION}" not in links or any(url.lstrip("/").startswith("downloads/") for url in links):
        raise ValueError("Unexpected release or local download link")


def stage(site=brand.SITE, output=OUTPUT, with_remote=False):
    subprocess.run(["node", Path(__file__).with_name("footer.mjs"), "--check", site], check=True)
    page = (site / "index.html").read_text(encoding="utf-8")
    if brand.hero(site) not in page or brand.closing(site) not in page:
        raise ValueError("Run python scripts/brand.py to refresh the wordmarks first")
    validate_downloads(page)
    allowed = {"index.html", *PUBLIC, *brand.COMPONENTS}
    allowed.update(f"connect/{asset}" for asset in CONNECT)
    if with_remote:
        allowed.update("remote/" + p.relative_to(output / "remote").as_posix()
                       for p in (output / "remote").rglob("*")
                       if p.is_file() and remote.allowed(p.relative_to(output / "remote").as_posix()))
    if output.exists():
        extras = [p for p in output.rglob("*") if p.is_file() and p.relative_to(output).as_posix() not in allowed]
        if extras:
            raise ValueError(f"Unexpected file in public directory: {extras[0]}")
    if with_remote:
        remote.build(output / "remote")
    for asset in (*PUBLIC, *brand.COMPONENTS):
        target = output / asset
        target.parent.mkdir(parents=True, exist_ok=True)
        if asset == "language.js":
            catalog = json.loads((remote.APP / "src/languages.json").read_text(encoding="utf-8"))
            script = (site / asset).read_text(encoding="utf-8")
            target.write_text(script.replace("/* VIBE_CATALOG */ {}", json.dumps(catalog)), encoding="utf-8")
        else:
            copyfile(site / asset, target)
    subprocess.run(["node", Path(__file__).with_name("connect.mjs"), output.resolve()], check=True)
    (output / "index.html").write_bytes(page.encode("utf-8"))
    count = sum(p.is_file() for p in output.rglob("*"))
    print(f"Download portal ready in {output} · {count} files")


if __name__ == "__main__":
    stage(with_remote="--with-remote" in sys.argv)
