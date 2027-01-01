import { useCallback, useRef, useState } from "react";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { tauriCommands } from "@/lib/tauri";
import { useAuthStore } from "@/stores/auth-store";

/** 直播窗与视频窗共用发送凭据，观看账号只在未指定发送账号时生效。 */
export function useSendingAccountId() {
  const viewingId = useAuthStore(s => s.activeAccountId);
  const anonymous = useAuthStore(s => s.isAnonymous);
  // undefined 表示尚未确认发送账号，此时不要用观看账号加载权限。
  const [override, setOverride] = useState<string | null>();
  const revision = useRef(0);

  function switched(id: string | null) {
    revision.current++;
    setOverride(id);
  }

  const restoreSender = useCallback(async () => {
    const current = revision.current;
    const sender = await tauriCommands.auth.getSendingAccountId();
    if (revision.current === current) setOverride(sender);
  }, []);

  useTauriEvent("account-switched", () => switched(null));
  useTauriEvent<string | null>("sending-account-switched", switched, { onReady: restoreSender });

  return anonymous || override === undefined ? null : override ?? viewingId;
}
