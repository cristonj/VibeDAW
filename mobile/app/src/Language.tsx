import React, { useEffect, useSyncExternalStore } from "react";
import { Platform, Pressable, View } from "react-native";
import { useLocales } from "expo-localization";
import { languages, resolveLanguage, type Language } from "./locale";
import catalog from "./languages.json";
import { storage } from "./storage";
import { c } from "./theme";
import { Txt } from "./ui";

const key = "vibeLanguage";
const saved = storage(key);
let choice: Language = languages.find((tag) => tag === saved) ?? "system";
const subscribers = new Set<() => void>();
function subscribe(listener: () => void) {
  subscribers.add(listener);
  return () => { subscribers.delete(listener); };
}
function choose(next: Language) {
  choice = next;
  storage(key, next);
  subscribers.forEach((fn) => fn());
}
export function useLanguage() {
  const preference = useSyncExternalStore(subscribe, () => choice, () => "system" as const);
  const locales = useLocales();
  const language = resolveLanguage(preference, locales.map((locale) => locale.languageTag));
  useEffect(() => {
    if (Platform.OS === "web") document.documentElement.lang = language;
  }, [language]);
  const t = React.useCallback((source: keyof typeof catalog) =>
    language === "en" ? source : catalog[source][language] || source, [language]);
  return { t, preference };
}

export function LanguagePicker() {
  const { t, preference } = useLanguage();
  const names = { system: t("System"), en: "English", es: "Español", "zh-Hans": "简体中文" };
  return (
    <View accessibilityLabel={t("Language")} style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "center", gap: 4 }}>
      {languages.map((language) => (
        <Pressable key={language} accessibilityRole="button" accessibilityState={{ selected: preference === language }}
          onPress={() => choose(language)}
          style={{ minHeight: 44, minWidth: 44, justifyContent: "center", paddingHorizontal: 9 }}>
          <Txt role="footnote" weight="medium" color={preference === language ? c.emerald : c.muted}>
            {names[language]}
          </Txt>
        </Pressable>
      ))}
    </View>
  );
}
