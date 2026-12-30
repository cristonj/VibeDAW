# Interface Languages

The first translation pass covers English, Spanish and Simplified Chinese. It follows the preference order used by [MusicTheory](https://github.com/cristonj/MusicTheory). A saved choice wins, then the first supported device language, then English. A Spanish regional preference such as `es-MX` selects Spanish. Traditional Chinese preferences do not silently switch to Simplified Chinese.

| Surface | Language control | First translated areas |
| --- | --- | --- |
| Desktop | Settings → General → Language | Common dialogs, workspace preferences and Note Chain controls |
| Website | Language menu at the top | Headline, main downloads, feature headings and browser remote |
| iPhone and browser remote | Pairing screen or bottom of Songs | Pairing, library controls, new songs, studio tabs and draft prompts |

Choose **System** to follow the device again. The desktop checks its system language on startup. The website and browser remote share the selection on the same origin. Desktop and iOS keep their own preferences. On Linux, install a CJK system font such as Noto Sans CJK for Chinese.

This is partial coverage. Many editor controls, error messages, help articles, website details and App Store listings are still in English. The English and [Simplified Chinese](../README_ZH.md) READMEs are separate documents.

## Adding Translations

1. Add explicit user-facing strings to [the shared catalog](../mobile/app/src/languages.json). The English phrase identifies the source. Supply a value for each pilot language. Keep user titles, lyrics, presets, server messages, command IDs, file formats and provider names out of the catalog.
2. Use the translation helper at the display boundary. Never use translated text as an edit key or a protocol value. Larger English headings use title case. Other languages follow local capitalization and spacing.
3. Update the language selectors and locale tests together. Exercise manual choice, system preferences, unsupported locales, regional tags and a cold start. Check the longest labels at narrow widths and larger text sizes.
4. Run the app verification, the desktop language and interaction tests and the staged portal tests. Inspect the actual output. Source copies of the website get the catalog at build time.

## Before a Global Release

- Inventory untranslated strings by screen. Give translators a glossary, screenshots and separate descriptions for ambiguous words such as track, take and bar. Have musicians review the first two translations before expanding the list.
- Replace remaining concatenated sentences with messages that support parameters, plurals and locale-aware number and date formatting. Keep file and protocol numbers stable. Test script coverage and right-to-left layout before adding RTL locales. Preserve the direction of musical time and playback controls.
- Test native builds with device language changes, Dynamic Type, VoiceOver and large score labels. Check Android browser installation, text entry, offline startup and recovery on real devices.
- Localize the guide, permissions, release notes, screenshots, store product pages and support information separately. Publish a coverage report and only advertise fully supported languages once the relevant screens and listing have passed review.
