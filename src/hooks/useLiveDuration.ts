import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "@/i18n";
import { tauriCommands } from "@/lib/tauri";

const REFRESH_MS = 5 * 60_000;

export function useLiveDuration(roomId: number | null) {
  const { t } = useTranslation("desktop");
  const { data: liveTime } = useQuery({
    queryKey: ["live-time", roomId],
    queryFn: () => tauriCommands.room.getLiveTime(roomId!),
    enabled: roomId !== null,
    staleTime: REFRESH_MS,
    refetchInterval: REFRESH_MS,
    retry: false,
  });
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (liveTime == null) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 60_000);
    return () => clearInterval(timer);
  }, [liveTime]);

  if (liveTime == null || now < liveTime * 1000) return null;
  const minutes = Math.floor((now - liveTime * 1000) / 60_000);
  if (!minutes) return t("liveWindow.justLive");
  return minutes >= 60 ? `${Math.floor(minutes / 60)}h${minutes % 60}m` : `${minutes}m`;
}
