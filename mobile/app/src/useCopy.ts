import { useEffect, useState } from "react";
import * as Clipboard from "expo-clipboard";
import { feel } from "./Hardware";

// Keep confirmation local to the action that wrote the clipboard.
export function useCopy(onError?: (message: string) => void) {
  const [copied, setCopied] = useState<string>();
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(undefined), 1500);
    return () => clearTimeout(timer);
  }, [copied]);

  async function copy(label: string, text: string) {
    try {
      const ok = await Clipboard.setStringAsync(text);
      if (!ok) throw new Error("Could not copy to the clipboard.");
      setCopied(label);
      feel("pick");
    } catch (error) {
      setCopied(undefined);
      onError?.(error instanceof Error ? error.message : String(error));
    }
  }
  return { copied, copy };
}
