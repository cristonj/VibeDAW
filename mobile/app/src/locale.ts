export const languages = ["system", "en", "es", "zh-Hans"] as const;
export type Language = typeof languages[number];

export function resolveLanguage(override: unknown, tags: readonly string[]) {
  if (override === "en" || override === "es" || override === "zh-Hans") return override;
  for (const raw of tags) {
    const tag = raw.toLowerCase().replaceAll("_", "-");
    const language = tag.split(/[-.]/)[0];
    if (language === "en" || language === "es") return language;
    if (language === "zh" && !/-(hant|tw|hk|mo)\b/.test(tag)) return "zh-Hans";
  }
  return "en";
}
