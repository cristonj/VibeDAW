// Welcome, list rows and header menu adapted from T3 Code mobile. See THIRD_PARTY.md.
import { LanguagePicker, useLanguage } from "./Language";
import { deviceUnlinked } from "./continuity";
import { onReturn } from "./lifecycle";
import { Usage } from "./Usage";
import React, { useEffect, useState, useCallback } from "react";
import {
  Linking,
  Platform,
  Pressable,
  RefreshControl,
  FlatList,
  ScrollView,
  StatusBar,
  useWindowDimensions,
  TextInput,
  View,
} from "react-native";
import { PlaybackProvider, MiniPlayer, useLibraryPlayer } from "./Playback";
import { Playlists, forgetPlaylists } from "./Playlists";
import {
  NavigationContainer,
  DarkTheme,
  useFocusEffect,
  useNavigationContainerRef,
} from "@react-navigation/native";
import { createNativeStackNavigator } from "@react-navigation/native-stack";
import { SafeAreaProvider, SafeAreaView } from "react-native-safe-area-context";
import { CameraView, useCameraPermissions } from "expo-camera";
import { useFonts } from "expo-font";
import {
  advertised,
  supports,
  status,
  pair,
  unlink,
  call,
  demo,
  setDemo,
} from "./connect";
import {
  Button,
  EmptyState,
  Sheet,
  IconButton,
  Menu,
  Notice,
  Search,
  Txt,
  explain,
  s,
  type Routes,
  type Screen,
} from "./ui";
import { c, font, type } from "./theme";
import {
  IconChevronRight,
  icons,
  IconExternalLink,
  IconLogout,
  IconPlay,
  IconQrcode,
  IconUnlink,
  IconX,
} from "./icons";
import {
  formatBytes,
  indexById,
  mergeCatalog,
  offlineStatus,
  playableItem,
  playableQueue,
  totalBytes,
} from "./offlineLibrary";
import { downloadLabel, useDownloads } from "./useDownloads";
import { library, ago, type Item } from "./state";
import { Wordmark, Launch, headerMark } from "./Brand";
import * as SplashScreen from "expo-splash-screen";
import { NewSong } from "./NewSong";
import { SongMenu } from "./SongMenu";
import Song from "./Song";
import Thread from "./Thread";
void SplashScreen.preventAutoHideAsync().catch(() => {});
const PRIVACY =
  "https://github.com/cristonj/VibeDAW/blob/main/docs/guide.md#privacy-and-provider-terms";
const Stack = createNativeStackNavigator<Routes>();
function Pair({ done }: { done: () => void }) {
  const { t } = useLanguage();
  const [code, set] = useState(""),
    [scan, show] = useState(false),
    [permission, request] = useCameraPermissions(),
    [error, fail] = useState(""),
    [busy, wait] = useState(false);
  const lock = React.useRef(false);
  const scanner = Platform.OS !== "web" || "BarcodeDetector" in globalThis;
  async function submit(value: string) {
    if (lock.current) return;
    value = value.trim();
    if (!value.startsWith("vibe1-")) {
      show(false);
      fail(t("Use the Vibe pairing code from Projects → Connect."));
      return;
    }
    lock.current = true;
    wait(true);
    show(false);
    fail("");
    try {
      await pair(value);
      done();
    } catch (e) {
      fail(explain(e));
    } finally {
      lock.current = false;
      wait(false);
    }
  }
  return (
    <SafeAreaView style={[s.fill, { backgroundColor: c.screen }]}>
      <ScrollView
        contentContainerStyle={{
          flexGrow: 1,
          justifyContent: "center",
          padding: 24,
          gap: 12,
        }}
        automaticallyAdjustKeyboardInsets
        keyboardShouldPersistTaps="handled"
      >
        <View style={{ alignItems: "center", paddingBottom: 20 }}>
          {!scan && (
            <View style={{ marginBottom: 24 }}>
              <Wordmark width={156} />
            </View>
          )}
          <Txt accessibilityRole="header" role="display" weight="bold">
            {t("Pair with Vibe")}
          </Txt>
          <Txt
            color={c.muted}
            style={{ textAlign: "center", marginTop: 12, maxWidth: 310 }}
          >
            {t("On your computer, open Projects, then Connect. Turn on Host on this computer and choose Pair a device. A paired device can read and edit every project in that library.")}
          </Txt>
        </View>
        {scan && (
          <CameraView
            style={{ height: 300, borderRadius: 24, overflow: "hidden" }}
            barcodeScannerSettings={{ barcodeTypes: ["qr"] }}
            onBarcodeScanned={({ data }) => submit(data)}
          />
        )}
        {scanner && <Button
          full
          light={!scan}
          icon={IconQrcode}
          label={scan ? t("Close Scanner") : t("Scan QR Code")}
          on={async () => {
            if (scan) return show(false);
            fail("");
            if (permission?.granted || (await request()).granted) show(true);
            else fail(t("Allow camera access in Settings or paste a code."));
          }}
        />}
        <TextInput
          accessibilityLabel={t("Pairing code")}
          autoCapitalize="none"
          autoCorrect={false}
          keyboardAppearance="dark"
          selectionColor={c.foreground}
          style={{
            minHeight: 52,
            borderRadius: 16,
            borderWidth: 1,
            borderColor: c.border,
            backgroundColor: c.card,
            paddingHorizontal: 16,
            fontFamily: font.regular,
            fontSize: type.body.fontSize,
            color: c.foreground,
          }}
          placeholder={scanner ? t("Or paste the pairing code") : t("Pairing code")}
          placeholderTextColor={c.muted}
          value={code}
          onChangeText={set}
          onSubmitEditing={() => submit(code.trim())}
        />
        <Button
          full
          label={t("Pair")}
          loading={busy}
          disabled={!code.trim().startsWith("vibe1-")}
          on={() => submit(code.trim())}
        />
        {!!error && <Notice message={error} />}
        <Pressable
          accessibilityRole="button"
          onPress={() => {
            setDemo(true);
            done();
          }}
          style={({ pressed }) => ({
            minHeight: 48,
            alignItems: "center",
            justifyContent: "center",
            opacity: pressed ? 0.7 : 1,
          })}
        >
          <Txt
            role="footnote"
            color={c.muted}
            style={{ textDecorationLine: "underline" }}
          >
            {t("Try the demo")}
          </Txt>
        </Pressable>
        <LanguagePicker />
      </ScrollView>
    </SafeAreaView>
  );
}
function Songs({ navigation, route, reset }: Screen<"Songs"> & { reset: () => void }) {
  const { t } = useLanguage();
  const { play, close } = useLibraryPlayer();
  const [settings, openSettings] = useState(false);
  const [query, search] = useState(""),
    [byName, sort] = useState(false),
    [offlineOnly, setOfflineOnly] = useState(false);
  const [liveItems, setLiveItems] = useState<Item[]>([]),
    [online, setOnline] = useState(false),
    [busy, wait] = useState(false),
    [error, fail] = useState("");
  const canMatch = !online || supports("matchLoudness");
  const offline = useDownloads(canMatch);
  const {
    downloads,
    refreshDownloads,
    transfer,
    offlineError,
    setOfflineError,
    matchLoudness,
    toggleMatchLoudness,
  } = offline;
  const liveById = React.useMemo(() => indexById(liveItems), [liveItems]);
  const savedById = React.useMemo(() => indexById(downloads), [downloads]);
  const catalog = React.useMemo(
    () => mergeCatalog(liveItems, downloads),
    [liveItems, downloads],
  );
  const showingOffline = !demo && offlineOnly && downloads.length > 0;
  useEffect(() => {
    if (offlineOnly && !downloads.length) setOfflineOnly(false);
  }, [offlineOnly, downloads.length]);
  const sourceItems = React.useMemo(
    () =>
      showingOffline
        ? catalog.filter((item) => savedById.has(item.id))
        : catalog,
    [showingOffline, catalog, savedById],
  );
  const results = React.useMemo(
    () => library(sourceItems, query, byName),
    [sourceItems, query, byName],
  );
  const playOpts = React.useMemo(
    () => ({ online, matchLoudness, preferSaved: showingOffline || !online }),
    [online, matchLoudness, showingOffline],
  );
  const visiblePlayable = React.useMemo(
    () => playableQueue(results, liveById, savedById, playOpts),
    [results, liveById, savedById, playOpts],
  );
  const savedSize = React.useMemo(
    () => formatBytes(totalBytes(downloads)),
    [downloads],
  );
  const duplicates = React.useMemo(() => {
    const seen = new Set<string>(),
      repeated = new Set<string>();
    for (const item of catalog) {
      if (seen.has(item.name)) repeated.add(item.name);
      seen.add(item.name);
    }
    return repeated;
  }, [catalog]);

  const generation = React.useRef(0);
  const load = useCallback(async () => {
    const token = ++generation.current;
    wait(true);
    fail("");
    setOfflineError("");
    void refreshDownloads();
    try {
      const result = await call<{ items: Item[]; capabilities?: string[] }>({
        type: "list",
      });
      if (token === generation.current) {
        advertised(result.capabilities);
        setLiveItems(result.items);
        setOnline(true);
      }
    } catch (e) {
      if (token === generation.current) {
        setOnline(false);
        fail(explain(e));
      }
    } finally {
      if (token === generation.current) wait(false);
    }
  }, [refreshDownloads, setOfflineError]);

  useFocusEffect(
    useCallback(() => {
      void load();
      const stop = onReturn(load);
      return () => {
        stop();
        generation.current++;
      };
    }, [load]),
  );
  const revoked = deviceUnlinked(error);
  const [confirm, ask] = useState(false);
  useEffect(() => {
    if (route.params?.pairAgain) {
      ask(true);
      navigation.setParams({ pairAgain: undefined });
    }
  }, [route.params?.pairAgain, navigation]);
  async function leave() {
    ask(false);
    try {
      close();
      const real = !demo;
      await unlink();
      if (real) forgetPlaylists();
      reset();
    } catch (e) {
      fail(explain(e));
    }
  }
  const usage = supports("usage"),
    manage = supports("songs");
  const names = React.useMemo(
    () => liveItems.map((item) => item.name),
    [liveItems],
  );
  React.useLayoutEffect(
    () =>
      navigation.setOptions({
        headerRight: () => (
          <Menu
            actions={[
              {
                id: "match-loudness",
                title: t("Match Loudness"),
                disabled: !canMatch,
                detail: !canMatch
                  ? "Requires desktop Vibe 0.14 or later"
                  : demo
                    ? "Balance listening volume"
                    : "Future streams & new downloads",
                icon: icons.AudioLines,
                selected: matchLoudness,
                on: toggleMatchLoudness,
              },
              ...(usage
                ? [
                    {
                      id: "usage",
                      title: t("Settings"),
                      detail: "Cue usage",
                      icon: icons.Settings,
                      on: () => openSettings(true),
                    },
                  ]
                : []),
              {
                id: "privacy",
                title: t("Privacy"),
                icon: IconExternalLink,
                on: () => {
                  Linking.openURL(PRIVACY).catch((e) => fail(explain(e)));
                },
              },
              {
                id: "icons",
                title: t("Icon Credits"),
                icon: IconExternalLink,
                on: () => {
                  Linking.openURL(
                    "https://github.com/cristonj/shared-icons",
                  ).catch((e) => fail(explain(e)));
                },
              },
              {
                id: "leave",
                title: demo ? t("Exit Demo") : t("Unlink This Device"),
                icon: demo ? IconLogout : IconUnlink,
                danger: true,
                on: demo ? leave : () => ask(true),
              },
            ]}
          >
            {(open) => (
              <IconButton
                icon={icons.Ellipsis}
                label="Song Menu"
                size={36}
                on={open}
              />
            )}
          </Menu>
        ),
      }),
    [t, navigation, reset, usage, close, canMatch, matchLoudness, toggleMatchLoudness],
  );
  return (
    <>
      <Sheet open={confirm} close={() => ask(false)}>
        <Txt role="title">{t("Unlink This Device")}</Txt>
        <Txt>{t("Unlinking removes this device’s downloads, playlists and unsent drafts. Projects on the computer stay in place.")}</Txt>
        <Button label={t("Cancel")} on={() => ask(false)} />
        <Button danger label={t("Unlink This Device")} on={leave} />
      </Sheet>
      {settings && <Usage close={() => openSettings(false)} />}
      <FlatList
        data={results}
        ListFooterComponent={<LanguagePicker />}
        keyExtractor={(item) => item.id}
        automaticallyAdjustKeyboardInsets
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode="on-drag"
        contentContainerStyle={{ flexGrow: 1, paddingBottom: 108 }}
        refreshControl={
          <RefreshControl
            refreshing={busy}
            onRefresh={load}
            tintColor={c.muted}
          />
        }
        ListHeaderComponent={
          <>
            <NewSong navigation={navigation} online={online} />
            <Playlists
              items={catalog}
              visibleItems={visiblePlayable}
              play={play}
              liveMap={liveById}
              savedMap={savedById}
              playOpts={playOpts}
              offline={offline}
            />
            {demo && (
              <Txt
                role="footnote"
                color={c.muted}
                style={{ paddingHorizontal: 20, paddingBottom: 6 }}
              >
                {t("Demo Library")}
              </Txt>
            )}
            <Search value={query} change={search} label={t("Search songs")}>
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={byName ? "Sort by newest" : "Sort by name"}
                style={{
                  minHeight: 44,
                  justifyContent: "center",
                  paddingHorizontal: 8,
                }}
                onPress={() => sort(!byName)}
              >
                <Txt role="footnote" weight="medium">
                  {byName ? "A–Z" : t("Recent")}
                </Txt>
              </Pressable>
            </Search>
            {!demo && downloads.length > 0 && (
              <View
                style={[
                  s.row,
                  { paddingHorizontal: 16, paddingBottom: 6, gap: 8 },
                ]}
              >
                <Button
                  compact
                  label="All"
                  hint="Show all songs"
                  selected={!showingOffline}
                  on={() => setOfflineOnly(false)}
                />
                <Button
                  compact
                  label={`Offline (${downloads.length})`}
                  hint="Show downloaded songs"
                  selected={showingOffline}
                  on={() => setOfflineOnly(true)}
                />
                {!!savedSize && (
                  <Txt
                    role="caption"
                    color={c.muted}
                    style={{ marginLeft: "auto" }}
                    numberOfLines={1}
                  >
                    {savedSize}
                  </Txt>
                )}
              </View>
            )}
            {!!offlineError && !demo && (
              <View
                style={[
                  s.row,
                  { marginHorizontal: 16, marginBottom: 8, gap: 6 },
                ]}
              >
                <View style={s.fill}>
                  <Notice message={offlineError} />
                </View>
                <IconButton
                  icon={IconX}
                  label="Dismiss download error"
                  size={36}
                  glyph={18}
                  color={c.muted}
                  on={() => setOfflineError("")}
                />
              </View>
            )}
            {error && downloads.length > 0 && (
              <View
                style={[
                  s.row,
                  {
                    marginHorizontal: 16,
                    marginBottom: 8,
                    paddingHorizontal: 12,
                    paddingVertical: 10,
                    borderRadius: 14,
                    backgroundColor: c.card,
                    borderWidth: 1,
                    borderColor: c.border,
                    gap: 10,
                  },
                ]}
              >
                <View style={s.fill}>
                  <Txt role="footnote" weight="medium">
                    {revoked ? t("Device Unlinked") : t("Computer Offline")}
                  </Txt>
                  <Txt role="caption" color={c.muted} numberOfLines={2}>
                    Saved songs stay playable. {error}
                  </Txt>
                </View>
                <Button compact light label={revoked ? t("Pair Again") : t("Retry")} on={revoked ? () => ask(true) : load} />
              </View>
            )}
            {error && !downloads.length ? (
              <EmptyState title={revoked ? t("Device Unlinked") : t("Open Vibe on That Computer")} detail={error}>
                <Button light label={revoked ? t("Pair Again") : t("Retry")} on={revoked ? () => ask(true) : load} />
              </EmptyState>
            ) : !busy && !catalog.length ? (
              <EmptyState
                title={t("No Songs Yet")}
                detail={t("Create a song here or save a project on your computer.")}
              />
            ) : !busy && !results.length ? (
              <EmptyState
                title={t("No Matching Songs")}
                detail={t("Try another name.")}
              />
            ) : null}
          </>
        }
        renderItem={({ item, index: i }) => {
          const status = offlineStatus(
            item.id,
            liveById,
            savedById,
            matchLoudness,
          );
          const playable = playableItem(item, liveById, savedById, playOpts);
          const isRowTransfer = !!transfer?.ids.has(item.id);
          const openTarget = status.live ?? status.saved ?? item;
          const showMenu = !demo || manage;
          const badge = downloadLabel(item.id, status, online, transfer);
          return (
            <View>
              <View
                style={[
                  s.row,
                  {
                    paddingLeft: 16,
                    paddingRight: showMenu ? 8 : 16,
                    paddingVertical: 8,
                    gap: 10,
                  },
                ]}
              >
                <IconButton
                  icon={IconPlay}
                  label={`Play ${item.name}`}
                  glyph={18}
                  color={playable ? c.foreground : c.muted}
                  disabled={!playable}
                  style={{
                    width: 44,
                    height: 44,
                    borderRadius: 12,
                    overflow: "hidden",
                    backgroundColor: c.subtle,
                  }}
                  on={() => {
                    if (playable) play([playable], 0);
                  }}
                />
                <Pressable
                  accessibilityRole="button"
                  accessibilityLabel={`Open ${item.name}`}
                  accessibilityHint={badge.text || undefined}
                  onPress={() => {
                    close();
                    navigation.navigate("Song", openTarget);
                  }}
                  style={({ pressed }) => [
                    s.fill,
                    { minHeight: 44, justifyContent: "center" },
                    pressed && { opacity: 0.72 },
                  ]}
                >
                  <Txt weight="medium" numberOfLines={2}>
                    {item.name}
                  </Txt>
                  <Txt
                    role="label"
                    color={c.muted}
                    style={{ marginTop: 2 }}
                    numberOfLines={1}
                  >
                    {item.bpm} BPM
                    {!status.savedOnly ? " · " + ago(item.updatedAt) : ""}
                    {duplicates.has(item.name)
                      ? " · " + new Date(item.updatedAt).toLocaleString()
                      : ""}
                  </Txt>
                  {!demo && !!badge.text && (
                    <Txt
                      role="caption"
                      color={badge.color}
                      style={{ marginTop: 2 }}
                      numberOfLines={2}
                    >
                      {badge.text}
                    </Txt>
                  )}
                </Pressable>
                {showMenu ? (
                  <SongMenu
                    item={item}
                    names={names}
                    reload={load}
                    canManage={manage}
                    online={online}
                    offline={demo ? undefined : status}
                    busyOffline={isRowTransfer}
                    downloads={offline}
                    onPlaySaved={(saved) => play([saved])}
                  />
                ) : (
                  <IconChevronRight size={16} color={c.muted} />
                )}
              </View>
              {i < results.length - 1 && (
                <View
                  style={{
                    marginLeft: 70,
                    height: 1,
                    backgroundColor: c.border,
                  }}
                />
              )}
            </View>
          );
        }}
      />
    </>
  );
}
export default function App() {
  const [paired, set] = useState<boolean>(),
    [error, fail] = useState("");
  // A font that fails to load falls back to the system font.
  const [loaded, fontError] = useFonts({
    [font.regular]: require("@expo-google-fonts/dm-sans/400Regular/DMSans_400Regular.ttf"),
    [font.medium]: require("@expo-google-fonts/dm-sans/500Medium/DMSans_500Medium.ttf"),
    [font.heading]: require("@expo-google-fonts/dm-sans/800ExtraBold/DMSans_800ExtraBold.ttf"),
    [font.bold]: require("@expo-google-fonts/dm-sans/700Bold/DMSans_700Bold.ttf"),
  });
  const [attempt, retry] = useState(0);
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    let current = true;
    status()
      .then((x) => {
        if (current) set(x.paired);
      })
      .catch((e) => {
        if (current) fail(explain(e));
      });
    return () => {
      current = false;
    };
  }, [attempt]);
  const { width } = useWindowDimensions();
  // A slow font can finish after first paint. A stalled pairing check must
  // leave the user a way to retry even when the native promise never settles.
  const ready =
    slow || !!error || ((loaded || !!fontError) && paired !== undefined);
  useEffect(() => {
    if (ready) {
      void SplashScreen.hideAsync().catch(() => {});
      return;
    }
    const timer = setTimeout(() => setSlow(true), 6000);
    return () => clearTimeout(timer);
  }, [ready]);
  const navRef = useNavigationContainerRef<Routes>();
  const [routeName, setRouteName] = useState("Songs");
  return (
    <SafeAreaProvider style={{ backgroundColor: c.screen }}>
      <StatusBar barStyle="light-content" />
      {!ready ? (
        <Launch />
      ) : paired === undefined ? (
        <SafeAreaView style={[s.fill, { justifyContent: "center" }]}>
          <EmptyState
            title="Couldn't check pairing"
            detail={
              error ||
              "Checking this phone’s pairing is taking longer than expected."
            }
          >
            <Button
              light
              label="Retry"
              on={() => {
                fail("");
                setSlow(false);
                retry((n) => n + 1);
              }}
            />
          </EmptyState>
        </SafeAreaView>
      ) : !paired ? (
        <Pair done={() => set(true)} />
      ) : (
        <PlaybackProvider>
          <View style={s.fill}>
            <NavigationContainer
              ref={navRef}
              onReady={() =>
                setRouteName(navRef.getCurrentRoute()?.name ?? "Songs")
              }
              onStateChange={() =>
                setRouteName(navRef.getCurrentRoute()?.name ?? "Songs")
              }
              theme={{
                ...DarkTheme,
                colors: {
                  ...DarkTheme.colors,
                  background: c.screen,
                  card: c.screen,
                  border: c.border,
                  primary: c.foreground,
                  text: c.foreground,
                },
              }}
            >
              <Stack.Navigator
                screenOptions={{
                  headerShadowVisible: false,
                  headerStyle: { backgroundColor: c.screen },
                  headerTintColor: c.foreground,
                  headerTitleStyle: { fontFamily: font.heading, fontSize: 20 },
                  headerBackButtonDisplayMode: "minimal",
                }}
              >
                <Stack.Screen
                  name="Songs"
                  options={{ headerTitle: () => <Wordmark width={94} /> }}
                >
                  {(props) => <Songs {...props} reset={() => set(false)} />}
                </Stack.Screen>
                <Stack.Screen
                  name="Song"
                  component={Song}
                  options={({ route }) => ({
                    title: route.params.name,
                    ...headerMark(width < 360 ? 72 : 82),
                  })}
                />
                <Stack.Screen
                  name="Thread"
                  component={Thread}
                  options={({ route }) => ({
                    title: route.params.title,
                    ...headerMark(width < 360 ? 66 : 76),
                    headerTitle: () => (
                      <View style={{ maxWidth: Math.min(240, width - 190) }}>
                        <Txt weight="bold" numberOfLines={1}>
                          {route.params.title}
                        </Txt>
                        {!!route.params.song && (
                          <Txt role="caption" color={c.muted} numberOfLines={1}>
                            {route.params.song}
                          </Txt>
                        )}
                      </View>
                    ),
                  })}
                />
              </Stack.Navigator>
            </NavigationContainer>
            {routeName === "Songs" && (
              <MiniPlayer
                onOpen={(activeSong, startTime) => {
                  if (navRef.isReady()) {
                    navRef.navigate("Song", {
                      id: activeSong.id,
                      name: activeSong.name,
                      revision: activeSong.revision,
                      bpm: activeSong.bpm,
                      updatedAt: activeSong.updatedAt,
                      startTime,
                    });
                  }
                }}
              />
            )}
          </View>
        </PlaybackProvider>
      )}
    </SafeAreaProvider>
  );
}
