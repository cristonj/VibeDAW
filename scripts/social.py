"""Refresh site/og.png from the landing page's own wordmark, font and studio picture."""
from io import BytesIO

from PIL import Image

import brand
from capture import offline_page

STYLE = """
html, body {width:1200px; height:630px; overflow:hidden; background:#090909; min-height:0}
* {animation:none!important}
.vibe-layered {position:absolute!important; left:70px; top:128px; width:452px!important; z-index:2}
.app {position:absolute; left:590px; top:36px; width:920px; height:474px; border-radius:14px; overflow:hidden;
  box-shadow:0 0 0 1px #ffffff2e, 0 0 0 10px #ffffff08, 0 30px 90px #000}
.app img {width:920px}
.app::after {content:""; position:absolute; inset:0; background:linear-gradient(#0000 50%, #090909e0 78%, #090909f0)}
h1 {position:absolute; margin:0; left:0; width:1200px; top:392px; z-index:3; text-align:center; font-size:64px;
  font-weight:750; line-height:1.2; letter-spacing:-.03em; text-shadow:0 2px 14px #000c, 0 0 44px #000}
"""


if __name__ == "__main__":
    html = (
        '<!doctype html><meta charset="utf-8"><link rel="stylesheet" href="style.css">'
        f'<link rel="stylesheet" href="brand/wordmark.css"><style>{STYLE}</style>{brand.hero(brand.SITE)}'
        '<div class="app"><img src="studio.webp"></div><h1>Record, arrange and mix with Cue</h1>')
    with offline_page(brand.SITE, html, 1200, 630, 2) as page:
        page.evaluate("document.fonts.ready")
        page.locator(".app img").evaluate("image => image.decode()")
        with Image.open(BytesIO(page.screenshot())) as image:
            image.convert("RGB").resize((1200, 630), Image.Resampling.LANCZOS).save(brand.SITE / "og.png", optimize=True)
