import { icons } from "./icons";
import { useLanguage } from "./Language";
import { wholeNumber } from "./numbers";
import React, { useState } from "react";
import { View, ScrollView, TextInput } from "react-native";
import { Txt, Button, Notice, explain, s, Sheet, type Screen } from "./ui";
import { c, font } from "./theme";
import type { Song } from "./state";
import { call } from "./connect";
export function NewSong({
  navigation,
  online,
}: {
  online: boolean;
  navigation: Screen<"Songs">["navigation"];
}) {
  const { t } = useLanguage();
  const form = React.useRef<React.ComponentRef<typeof ScrollView>>(null);
  const [open, show] = useState(false),
    [name, setName] = useState(""),
    [tempo, setTempo] = useState("100"),
    [busy, setBusy] = useState(false),
    [error, fail] = useState("");
  const bpm = wholeNumber(tempo),
    valid = bpm >= 30 && bpm <= 300;
  const field = {
    color: c.foreground,
    backgroundColor: c.screen,
    borderRadius: 12,
    padding: 12,
    fontSize: 17,
    fontFamily: font.medium,
  };
  async function create() {
    if (!online || busy || !valid || !name.trim()) return;
    setBusy(true);
    fail("");
    try {
      const { song } = await call<{ song: Song }>({
        type: "song.new",
        name: name.trim(),
        bpm,
      });
      const { id, name: title, revision, updatedAt } = song;
      show(false);
      setName("");
      navigation.navigate("Song", {
        id,
        name: title,
        revision,
        updatedAt,
        bpm: song.bpm,
      });
    } catch (e) {
      fail(explain(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <View style={[s.row, { paddingHorizontal: 20, paddingVertical: 14 }]}>
      <Txt role="largeTitle" weight="bold" style={s.fill}>
        {t("Songs")}
      </Txt>
      <Button
        compact
        label={t("New Song")}
        disabled={!online}
        icon={icons.Plus}
        on={() => {
          fail("");
          show(true);
        }}
      />
      <Sheet open={open} locked={busy} close={() => show(false)}>
        <ScrollView
          ref={form}
          keyboardShouldPersistTaps="handled"
          keyboardDismissMode="interactive"
          contentContainerStyle={{ gap: 12 }}
        >
          <Txt role="title" weight="bold">
            {t("New Song")}
          </Txt>
          <TextInput
            style={field}
            accessibilityLabel={t("Song name")}
            onFocus={() => form.current?.scrollTo({ y: 0, animated: false })}
            placeholder={t("Song name")}
            placeholderTextColor={c.muted}
            value={name}
            onChangeText={setName}
            maxLength={100}
            editable={!busy}
            autoFocus
            returnKeyType="done"
            onSubmitEditing={create}
          />
          <View style={s.row}>
            <Txt style={s.fill}>{t("Tempo (BPM)")}</Txt>
            <TextInput
              accessibilityLabel="Tempo"
              onFocus={() => form.current?.scrollToEnd({ animated: false })}
              style={[field, { width: 90 }]}
              value={tempo}
              onChangeText={setTempo}
              keyboardType="number-pad"
              maxLength={3}
              editable={!busy}
            />
          </View>
          {!valid && (
            <Txt color={c.warning}>{t("Choose a tempo from 30 to 300 BPM.")}</Txt>
          )}
          {!!error && <Notice message={error} />}
          <Button
            light
            label={t("Create Song")}
            on={create}
            disabled={!valid || !name.trim() || busy}
            loading={busy}
          />
        </ScrollView>
      </Sheet>
    </View>
  );
}
