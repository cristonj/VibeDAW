import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolveLanguage } from "../src/locale.ts";

test("language overrides, ordered device preferences and fallback", () => {
  assert.equal(resolveLanguage("es", ["zh-CN"]), "es");
  assert.equal(resolveLanguage("system", ["fr", "zh-Hans-SG", "en"]), "zh-Hans");
  assert.equal(resolveLanguage(null, ["zh_Hant_TW", "es-419"]), "es");
  assert.equal(resolveLanguage("invalid", ["zh-HK"]), "en");
  assert.equal(resolveLanguage(null, ["en-CA", "es-MX"]), "en");
});
test("every string has both pilot translations", () => {
  const catalog = JSON.parse(readFileSync(new URL("../src/languages.json", import.meta.url)));
  for (const [source, translations] of Object.entries(catalog))
    for (const language of ["es", "zh-Hans"]) assert.ok(translations[language]?.trim(), source);
});
