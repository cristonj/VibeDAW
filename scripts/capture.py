"""Render local site and phone assets in an isolated, offline Chrome page."""
from contextlib import contextmanager
import os
from urllib.parse import unquote, urlsplit

from playwright.sync_api import sync_playwright


@contextmanager
def offline_page(folder, html, width, height, scale, **options):
    folder = folder.resolve()

    def serve(route):
        url = urlsplit(route.request.url)
        if url.netloc != "demo.invalid":
            return route.abort()
        if url.path == "/":
            return route.fulfill(content_type="text/html", body=html)
        file = (folder / unquote(url.path).lstrip("/")).resolve()
        if file.is_relative_to(folder) and file.is_file():
            return route.fulfill(path=file)
        route.abort()

    with sync_playwright() as pw:
        chrome = os.environ.get("CHROME")
        browser = pw.chromium.launch(executable_path=chrome) if chrome else pw.chromium.launch(channel="chrome")
        page = browser.new_page(viewport={"width": width, "height": height},
                                device_scale_factor=scale, service_workers="block", **options)
        page.set_default_timeout(15000)
        page.route("**/*", serve)
        errors = []
        page.on("pageerror", errors.append)
        page.goto("https://demo.invalid")
        yield page
        if errors:
            raise errors[0]
