import React, { useEffect, useRef, useState } from "react";
import { ActivityIndicator, Pressable, View } from "react-native";
import { createAudioPlayer } from "expo-audio";
import { audioMode, audioSource } from "./audio";
import Svg, { Polyline, Rect } from "react-native-svg";
import { call, demo } from "./connect";
import { clock } from "./motion";
import { Lane, Roll } from "./Arrange";
import { Txt, explain, s } from "./ui";
import { c, tabular } from "./theme";
import { changeDetails, changeSummary, type Part } from "./state";
import ScoreView from "./score/ScoreView";

type Context = {
  id: string;
  revision: string;
  duration: number;
  thread: string | null;
  jump: (track: number) => void;
};
type Props = { context: Context };
type Kind<K> = Extract<Part, { kind: K }>;
const card = {
  padding: 10,
  gap: 6,
  backgroundColor: "#1a1a1a",
  borderRadius: 10,
  overflow: "hidden",
} as const;

function Chart({ part: p }: { part: Kind<"chart"> }) {
  const values = p.values,
    all = [...values, ...(p.before ?? []), 0];
  const lo = Math.min(...all),
    hi = Math.max(...all);
  const y = (v: number) => 5 + (70 * (hi - v)) / (hi - lo || 1);
  const step = 300 / Math.max(1, values.length);
  const points = (data: number[]) =>
    data.map((v, i) => [step * (i + 0.5), y(v)].join(",")).join(" ");
  const [selected, select] = useState(0);
  const width = useRef(300);
  const pick = (i: number) =>
    select(Math.max(0, Math.min(values.length - 1, i)));
  const at = (x: number) =>
    pick(Math.floor((x / Math.max(1, width.current)) * values.length));
  return (
    <View style={card}>
      <View style={s.row}>
        <Txt weight="bold" role="label" style={s.fill}>
          {p.title}
        </Txt>
        <Txt role="caption" color="#8cd3ff">
          {p.labels[selected]}{" "}
          {p.before?.[selected] != null ? p.before[selected] + " → " : ""}
          {values[selected]} {p.unit}
        </Txt>
      </View>
      <View
        accessible
        accessibilityRole="adjustable"
        accessibilityLabel={p.title}
        accessibilityValue={{
          text: [p.labels[selected], values[selected], p.unit].join(" "),
        }}
        accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
        onAccessibilityAction={(e) =>
          pick(selected + (e.nativeEvent.actionName === "increment" ? 1 : -1))
        }
        onLayout={(e) => {
          width.current = e.nativeEvent.layout.width;
        }}
        onStartShouldSetResponder={() => true}
        onResponderGrant={(e) => at(e.nativeEvent.locationX)}
        onResponderMove={(e) => at(e.nativeEvent.locationX)}
        style={{ width: 300, maxWidth: "100%", alignSelf: "center" }}
      >
        <Svg
          pointerEvents="none"
          width="100%"
          height={80}
          viewBox="0 0 300 80"
          preserveAspectRatio="none"
        >
          <Rect y={y(0)} width={300} height={1} fill="#535b73" />
          {p.before && (
            <Polyline
              points={points(p.before)}
              fill="none"
              stroke="#adadad"
              strokeWidth={2}
            />
          )}
          {p.style === "line" ? (
            <Polyline
              points={points(values)}
              strokeWidth={2}
              stroke="#14b0ff"
              fill="none"
            />
          ) : (
            values.map((v, i) => (
              <Rect
                key={i}
                x={step * (i + 0.15)}
                width={step * 0.7}
                height={Math.max(1, Math.abs(y(v) - y(0)))}
                y={Math.min(y(v), y(0))}
                rx={2}
                fill={i === selected ? "#14b0ff" : "#14649a"}
              />
            ))
          )}
        </Svg>
        {values.length <= 6 && (
          <View pointerEvents="none" style={{ flexDirection: "row" }}>
            {p.labels.map((label, i) => (
              <Txt
                key={i}
                style={{ textAlign: "center", flex: 1 }}
                numberOfLines={1}
                role="micro"
                color="#cacaca"
              >
                {label}
              </Txt>
            ))}
          </View>
        )}
      </View>
    </View>
  );
}
function Notes({
  part: p,
  context,
  color,
}: Props & { part: Kind<"notes">; color: string }) {
  const [score, show] = useState(false),
    [xml, set] = useState(""),
    [error, fail] = useState("");
  useEffect(() => {
    if (!score || xml) return;
    let alive = true;
    fail("");
    call<{ musicxml: string }>({
      type: "score",
      id: context.id,
      tracks: [p.track],
      from: p.from,
      to: p.to,
    })
      .then((r) => {
        if (alive) set(r.musicxml);
      })
      .catch((e) => {
        if (alive) fail(explain(e));
      });
    return () => {
      alive = false;
    };
  }, [score, xml, context.id, p.from, p.to, p.track]);
  return (
    <View style={card}>
      <View style={s.row}>
        <Txt role="label" weight="bold" style={s.fill}>
          {score ? "Sheet Music" : "Piano Roll"}
        </Txt>
        <Pressable
          accessibilityRole="button"
          hitSlop={8}
          onPress={() => show(!score)}
        >
          <Txt role="label" color={color}>
            {score ? "Piano Roll" : "Sheet Music"}
          </Txt>
        </Pressable>
      </View>
      {score ? (
        error ? (
          <Txt style={s.error}>{error}</Txt>
        ) : xml ? (
          <View style={{ height: 177 }}>
            <ScoreView musicxml={xml} dark />
          </View>
        ) : (
          <ActivityIndicator />
        )
      ) : (
        <View style={{ backgroundColor: "#0f0f0f" }}>
          {[0, 1, 2, 3, 4, 5, 6, 7].map((i) => (
            <View
              key={i}
              style={{
                position: "absolute",
                left: (i * 12.5 + "%") as `${number}%`,
                height: 80,
                width: 1,
                backgroundColor: "#313131",
              }}
            />
          ))}
          <Roll {...p} color={color} />
        </View>
      )}
    </View>
  );
}
function Audition({
  part: p,
  context,
}: Props & { part: Kind<"edit" | "audio"> }) {
  // A long thread can have many clips. Open a native player only on Play.
  const audio = useRef<ReturnType<typeof createAudioPlayer> | null>(null);
  const subscription = useRef<{ remove: () => void } | null>(null);
  const [status, update] = useState({ playing: false, currentTime: 0 });
  const [loading, wait] = useState(false),
    [error, fail] = useState("");
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      subscription.current?.remove();
      audio.current?.remove();
      audio.current = null;
    };
  }, []);
  const end = Math.min(p.to, p.from + 60);
  async function play() {
    if (loading) return;
    if (audio.current?.playing) {
      audio.current.pause();
      return;
    }
    wait(true);
    fail("");
    try {
      const snippet = (revision: string) =>
        call<{ path: number | string }>({
          type: "snippet",
          id: context.id,
          revision,
          track: p.track,
          from: p.from,
          to: end,
          version: "current",
        });
      const r = await snippet(context.revision).catch(async (e) => {
        if (!alive.current || !/song changed/i.test(explain(e))) throw e;
        const latest = await call<{ song: { revision: string } }>({
          type: "song",
          id: context.id,
        });
        if (!alive.current) throw e;
        return snippet(latest.song.revision);
      });
      if (!alive.current) return;
      await audioMode();
      if (!alive.current) return;
      if (!audio.current) {
        audio.current = createAudioPlayer(null, { updateInterval: 100 });
        subscription.current = audio.current.addListener(
          "playbackStatusUpdate",
          update,
        );
      }
      audio.current.replace(audioSource(r.path));
      audio.current.play();
    } catch (e) {
      if (alive.current) fail(explain(e));
    } finally {
      if (alive.current) wait(false);
    }
  }
  useEffect(() => {
    if (demo && status.playing && status.currentTime >= end - p.from)
      audio.current?.pause();
  }, [status.currentTime, status.playing, end, p.from]);
  const length = Math.max(context.duration, p.to, 0.01);
  return (
    <View style={card}>
      <View style={s.row}>
        <Txt role="caption" style={[s.fill, tabular]}>
          {clock(p.from)} – {clock(end)}
        </Txt>
        <Pressable
          disabled={loading}
          hitSlop={7}
          accessibilityRole="button"
          onPress={play}
          style={{
            paddingVertical: 8,
            paddingHorizontal: 9,
            borderRadius: 6,
            backgroundColor: status.playing ? "#364c64" : "#2e2e2e",
          }}
        >
          <Txt role="caption" weight="bold">
            {loading ? "Loading…" : status.playing ? "Pause" : "Play"}
          </Txt>
        </Pressable>
      </View>
      <View
        style={{
          backgroundColor: "#3e3e3e",
          height: 6,
          overflow: "hidden",
          borderRadius: 3,
        }}
      >
        <View
          style={{
            left: `${(100 * p.from) / length}%`,
            width: `${(100 * (end - p.from)) / length}%`,
            backgroundColor: "#14b0ff",
            height: 6,
          }}
        >
          <View
            style={{
              backgroundColor: "#f5f5f5",
              width: `${Math.min(100, (100 * status.currentTime) / Math.max(0.001, end - p.from))}%`,
              height: 6,
            }}
          />
        </View>
      </View>
      {!!error && <Txt style={s.error}>{error}</Txt>}
    </View>
  );
}
function TrackCard({
  part,
  context,
}: {
  part: Kind<"track">;
  context: Context;
}) {
  const [width, set] = useState(1);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={"Show " + part.name + " in arrangement"}
      style={card}
      onPress={() => context.jump(part.track)}
    >
      <Txt weight="bold" color={part.color} role="label">
        @{part.name}
      </Txt>
      <View onLayout={(e) => set(e.nativeEvent.layout.width)}>
        <Lane
          clips={part.clips}
          width={width}
          duration={context.duration}
          color={part.color}
          small
        />
      </View>
    </Pressable>
  );
}
export function Parts({
  parts = [],
  summary,
  ...props
}: Props & { parts?: Part[]; summary?: string | null }) {
  const [expanded, toggle] = useState(false);
  const { count, visible } = changeDetails(parts, expanded);
  const changes =
    summary?.trim() ||
    [
      ...new Set(
        parts.flatMap((p) =>
          p.kind === "edit" && p.summary ? [p.summary] : [],
        ),
      ),
    ].join(" · ");
  if (!parts.length && !changes) return null;
  return (
    <View style={{ gap: 6 }}>
      {count > 0 ? (
        <Pressable
          accessibilityRole="button"
          accessibilityState={{ expanded }}
          onPress={() => toggle((value) => !value)}
          style={[card, s.row, { minHeight: 46 }]}
        >
          <Txt role="footnote" style={s.fill}>
            {changes
              ? changeSummary(changes)
              : count + (count === 1 ? " track" : " tracks")}
          </Txt>
          <Txt role="label" color={c.muted} weight="bold">
            {expanded ? "Hide details" : "Show details"}
          </Txt>
        </Pressable>
      ) : (
        !!changes && (
          <View style={card}>
            <Txt role="footnote">{changeSummary(changes)}</Txt>
          </View>
        )
      )}
      {visible.map((p, i) => {
        switch (p.kind) {
          case "track":
            return <TrackCard key={i} part={p} context={props.context} />;
          case "notes": {
            const t = parts.find(
              (t) => t.kind === "track" && t.track === p.track,
            );
            return (
              <Notes
                key={i}
                part={p}
                {...props}
                color={t?.kind === "track" ? t.color : "#14b0ff"}
              />
            );
          }
          case "chart":
            return <Chart key={i} part={p} />;
          case "audio":
            if (
              parts.some(
                (t) =>
                  t.kind === "edit" && t.track === p.track && t.from === p.from,
              )
            )
              return null;
          case "edit":
            return <Audition key={i} part={p} {...props} />;
          default:
            return null;
        }
      })}
    </View>
  );
}
