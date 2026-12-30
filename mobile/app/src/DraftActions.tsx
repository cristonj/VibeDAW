import { useLanguage } from "./Language";
import React from "react";
import { View } from "react-native";
import { Button, Txt, s } from "./ui";

export function DraftActions({ keep, discard, save, copy = false }: {
  keep: () => void;
  discard: () => void;
  save?: () => void;
  copy?: boolean;
}) {
  const { t } = useLanguage();
  return (
    <View style={s.card}>
      <Txt role="headline" weight="bold" accessibilityRole="header">{t("Unsaved Changes")}</Txt>
      <View style={[s.row, { flexWrap: "wrap" }]}>
        <Button compact label={t("Keep Editing")} on={keep} />
        <Button compact label={t("Discard")} on={discard} />
        {save && <Button compact light label={copy ? t("Save Copy") : t("Save")} on={save} />}
      </View>
    </View>
  );
}
