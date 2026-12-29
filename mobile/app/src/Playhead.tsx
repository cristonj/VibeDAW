import React, { useRef, useState } from "react";
import { View } from "react-native";
import { c } from "./theme";
import { clockLabel } from "./spoken";

/** Preview a drag locally and ask for just one seek on release. */
export function Playhead({
  time,
  duration,
  seek,
  compact = false,
}: {
  time: number;
  duration: number;
  seek: (at: number) => void;
  compact?: boolean;
}) {
  const width = useRef(1);
  const [drag, preview] = useState<number>();
  // Touch-end coordinates can be zero once the last finger has lifted.
  const target = useRef(0);
  const move = (x: number) => {
    target.current = Math.max(0, Math.min(1, x / width.current));
    preview(target.current);
  };
  const progress =
    drag ?? Math.max(0, Math.min(1, time / Math.max(duration, 0.01)));
  return (
    <View
      accessible
      accessibilityRole="adjustable"
      accessibilityLabel="Playhead"
      accessibilityValue={{
        text: clockLabel(time) + " of " + clockLabel(duration),
      }}
      accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
      onAccessibilityAction={(e) =>
        seek(
          Math.max(
            0,
            Math.min(
              duration,
              time + (e.nativeEvent.actionName === "increment" ? 5 : -5),
            ),
          ),
        )
      }
      onLayout={(e) => {
        width.current = Math.max(1, e.nativeEvent.layout.width);
      }}
      onStartShouldSetResponder={() => duration > 0}
      onResponderGrant={(e) => move(e.nativeEvent.locationX)}
      onResponderMove={(e) => move(e.nativeEvent.locationX)}
      onResponderRelease={() => {
        preview(undefined);
        seek(duration * target.current);
      }}
      onResponderTerminate={() => preview(undefined)}
      style={[
        { height: 44, justifyContent: "center" },
        compact && { marginTop: -12, marginBottom: -10 },
      ]}
    >
      <View
        pointerEvents="none"
        style={{
          height: 5,
          borderRadius: 3,
          backgroundColor: compact ? c.subtle : c.border,
        }}
      >
        <View
          style={{
            height: 5,
            borderRadius: 3,
            width: `${progress * 100}%`,
            backgroundColor: c.primary,
          }}
        />
        {(!compact || drag !== undefined) && (
          <View
            style={{
              position: "absolute",
              top: -4,
              left: `${progress * 100}%`,
              marginLeft: -6,
              width: 13,
              height: 13,
              borderRadius: 7,
              backgroundColor: c.primary,
            }}
          />
        )}
      </View>
    </View>
  );
}
