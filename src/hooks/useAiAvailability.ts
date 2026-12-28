import { useCallback, useEffect, useState } from "react";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { tauriCommands } from "@/lib/tauri";
import type { InternalAiAvailability } from "@/types/ai";

/**
 * 读取已保存的内置 AI 配置是否可用，并监听配置保存后的广播。
 * 返回 null 表示尚未检查完成。
 */
export function useAiAvailability(): InternalAiAvailability | null {
  const [availability, setAvailability] = useState<InternalAiAvailability | null>(null);

  const refresh = useCallback(async () => {
    const next = await tauriCommands.ai.internalAvailability().catch(() => null);
    setAvailability(next && typeof next === "object" ? next : null);
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useTauriEvent<InternalAiAvailability>("ai-internal-availability", (next) => {
    if (!next || typeof next !== "object") return;
    setAvailability(next);
  });

  return availability;
}
