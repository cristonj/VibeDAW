"""Capture the companion's offline demo for the website, not App Store submission."""
from io import BytesIO
import os
import re
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from PIL import Image
from playwright.sync_api import expect

from capture import offline_page
from screenshots import ROOT, SITE

APP = ROOT / "mobile/app"
# Leave room around the app for the phone frame on the site.
FRAME = ('<style>body{margin:22px 0 0;background:#0b0b0b}iframe{border:0}</style>'
         '<iframe src="/remote/index.html" width="390" height="810"></iframe>')


def capture(folder, page):
    app = page.frame_locator("iframe")

    def tap(text):
        app.get_by_text(text, exact=True).last.tap()

    def shot(name, ready):
        app.get_by_text(ready, exact=True).last.wait_for()
        page.wait_for_timeout(800)  # Finish native-stack and modal transitions.
        with Image.open(BytesIO(page.screenshot())) as image:
            image.save(folder / f"phone-{name}.webp", quality=90, method=6)

    tap("Last Light")
    shot("arrange", "Ask Cue")
    tap("Lyrics")
    tap("Prompter")
    shot("prompter", "When the city sleeps")
    tap("Studio")
    tap("Cue")
    tap("Make the vocal stand out")
    shot("thread", "Verse peaks")
    page.reload()

    def button(label):
        return app.get_by_role("button", name=label, exact=True).last

    button("Play all songs").tap()
    button("Now Playing, Last Light").tap()
    app.get_by_text("0:04", exact=True).last.wait_for()
    button("Pause").tap()
    shot("listening", "Queue")

    # A paused timestamp should remain the same in the draft and the editor.
    note = app.get_by_role("button", name=re.compile(r"^Note at ")).last
    stamp = note.get_attribute("aria-label").removeprefix("Note at ")
    assert stamp != "0:00"
    note.tap()
    app.get_by_label("Mix note", exact=True).last.fill("Bring the lead in more gently")
    button("Add to draft").tap()
    button("Open song in editor here").tap()
    app.get_by_text(stamp + " / 0:20", exact=True).last.wait_for()
    tap("Cue")
    button("Continue draft").tap()
    expect(app.locator("textarea").last).to_have_value(f"[{stamp}] Bring the lead in more gently")


if __name__ == "__main__":
    expo = APP / "node_modules/.bin" / ("expo.cmd" if os.name == "nt" else "expo")
    with TemporaryDirectory() as tmp:
        folder = Path(tmp).resolve()
        subprocess.run([expo, "export", "--platform", "web", "--max-workers", "2", "--output-dir", folder / "remote"],
                       cwd=APP, check=True, env=dict(os.environ, CI="1", EXPO_OFFLINE="1",
                                                   EXPO_PUBLIC_VIBE_DEMO="1"))
        with offline_page(folder, FRAME, 390, 844, 1.5, has_touch=True, color_scheme="dark", locale="en-US") as page:
            capture(folder, page)
        for file in folder.glob("phone-*.webp"):
            (SITE / file.name).write_bytes(file.read_bytes())
            print(file.name)
