import React, { type ComponentType } from "react";
import { View } from "react-native";
import Svg, { Path } from "react-native-svg";
import { glyphs } from "./glyphs";
import { c } from "./theme";

type Props = { size?: number; color?: string; strokeWidth?: number };
export type Icon = ComponentType<Props>;
type Shape = {
  d: string;
  transform?: string;
  opacity?: number;
  filled?: boolean;
  weight?: number;
};

function icon(name: string, shapes: Shape[]): Icon {
  function Glyph({ size = 22, color = c.foreground, strokeWidth = 2 }: Props) {
    // A positioned layer above the key's animated fill and bevel on web and iOS.
    return (
      <View
        pointerEvents="none"
        accessible={false}
        style={{ width: size, height: size, flexShrink: 0 }}
      >
        <Svg width={size} height={size} viewBox="0 0 24 24">
          {shapes.map(({ d, transform, opacity, filled, weight = 1 }, i) => (
            <Path
              key={i}
              d={d}
              transform={transform}
              opacity={opacity ?? 1}
              fill={filled ? color : "none"}
              stroke={weight ? color : "none"}
              strokeWidth={strokeWidth * weight}
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          ))}
        </Svg>
      </View>
    );
  }
  Glyph.displayName = name;
  return React.memo(Glyph);
}

export const icons = Object.fromEntries(
  (Object.keys(glyphs) as (keyof typeof glyphs)[]).map((name) => [
    name,
    icon(name, glyphs[name]),
  ]),
) as Record<keyof typeof glyphs, Icon>;

// Four phone-only drawings from Tabler 3.61.0 (MIT, see THIRD_PARTY.md).
export const IconQrcode = icon("Qrcode", [
  { d: "M4 5a1 1 0 0 1 1 -1h4a1 1 0 0 1 1 1v4a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1l0 -4 M7 17l0 .01 M14 5a1 1 0 0 1 1 -1h4a1 1 0 0 1 1 1v4a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1l0 -4 M7 7l0 .01 M4 15a1 1 0 0 1 1 -1h4a1 1 0 0 1 1 1v4a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1l0 -4 M17 7l0 .01 M14 14l3 0 M20 14l0 .01 M14 14l0 3 M14 20l3 0 M17 17l3 0 M20 17l0 3" },
]);
export const IconExternalLink = icon("ExternalLink", [
  { d: "M12 6h-6a2 2 0 0 0 -2 2v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2 -2v-6 M11 13l9 -9 M15 4h5v5" },
]);
export const IconLogout = icon("Logout", [
  { d: "M14 8v-2a2 2 0 0 0 -2 -2h-7a2 2 0 0 0 -2 2v12a2 2 0 0 0 2 2h7a2 2 0 0 0 2 -2v-2 M9 12h12l-3 -3 M18 15l3 -3" },
]);
export const IconUnlink = icon("Unlink", [
  { d: "M17 22v-2 M11 6l.463 -.536a5 5 0 0 1 7.071 7.072l-.534 .464 M13 18l-.397 .534a5.068 5.068 0 0 1 -7.127 0a4.972 4.972 0 0 1 0 -7.071l.524 -.463 M20 17h2 M2 7h2 M7 2v2" },
]);

export function instrument(sound?: string) {
  switch (sound?.toLowerCase()) {
    case "keys":
      return icons.Piano;
    case "bass":
      return icons.Bass;
    case "lead":
      return icons.Lead;
    case "pad":
      return icons.Layers;
    case "strings":
    case "pluck":
    case "guitar":
      return icons.Guitar;
    case "bell":
      return icons.Bell;
    case "drums":
      return icons.Drum;
    case "audio":
      return icons.AudioLines;
    default:
      return icons.Music;
  }
}

export const {
  ArrowUp: IconArrowUp,
  Brain: IconBrain,
  Check: IconCheck,
  ChevronDown: IconChevronDown,
  ChevronRight: IconChevronRight,
  Copy: IconCopy,
  Ellipsis: IconDots,
  Music: IconMusic,
  Pause: IconPause,
  Pencil: IconPencil,
  Play: IconPlay,
  Repeat: IconRepeat,
  SkipBack: IconSkipBack,
  SkipForward: IconSkipForward,
  Stop: IconStop,
  X: IconX,
} = icons;
