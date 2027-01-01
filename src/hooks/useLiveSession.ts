import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { toast } from "sonner";
import { useDanmakuStream } from "@/hooks/useDanmakuStream";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { tauriCommands } from "@/lib/tauri";
import { useAuthStore } from "@/stores/auth-store";
import { useRoomStore } from "@/stores/room-store";
import { useSettingsStore } from "@/stores/settings-store";

/** 直播中改标题/分区（ROOM_CHANGE）的载荷，字段来自共享核心的事件扩展。 */
interface LiveRoomChange {
  title: string;
  area?: string;
  parentArea?: string;
  areaId?: number;
  parentAreaId?: number;
}

/** 连接、会话切换、进房上报和房间标题均属于直播会话，独立于窗口的展开/紧凑状态。 */
export function useLiveSession(roomId: number | null) {
  useDanmakuStream(roomId);
  const navigate = useNavigate();
  // 常驻弹幕窗口不销毁：托盘/页内切换直播间时原地切路由，
  // 所有按 roomId 挂钩的副作用（弹幕流/表情/音频/AI/STT）自动重置
  useTauriEvent<number>("room-switched", (payload) => {
    // 连续 A → B → A 时不能用上次渲染的 roomId 过滤最后一次切换。
    navigate(`/danmaku/${payload}`, { replace: true, flushSync: true });
  });

  const activeAccountId = useAuthStore((state) => state.activeAccountId);
  const isAnonymous = useAuthStore((state) => state.isAnonymous);
  const currentRoom = useRoomStore(s => s.rooms.find(room => room.roomId === roomId));

  // 进入直播间上报（可选）：观看时长/粉丝团亲密度等以 B 站收到 room_entry_action 为准。
  // 匿名模式无凭据、房间号 0 是虚拟直播间，均跳过；失败静默（不阻塞进入流程）。
  const entryActionEnabled = useSettingsStore((state) => state.settings.receive?.entryAction ?? false);
  useEffect(() => {
    if (!entryActionEnabled || roomId === null || roomId <= 0) return;
    if (!activeAccountId || isAnonymous) return;
    tauriCommands.room.entryAction(roomId).catch(() => {});
  }, [entryActionEnabled, roomId, activeAccountId, isAnonymous]);

  // 匿名模式下，房间可能不在 room store 中，需要从 API 获取房间信息
  const { data: fallback } = useQuery({
    queryKey: ["live-room-info", roomId],
    enabled: !currentRoom && roomId !== null,
    queryFn: () => tauriCommands.room.getInfo(roomId!),
    retry: false,
  });

  const [change, setChange] = useState<LiveRoomChange & { roomId: number } | null>(null);
  useTauriEvent<LiveRoomChange & { roomId: number }>("room-title-changed", payload => {
    if (payload.roomId === roomId && payload.title) setChange(payload);
  });
  useEffect(() => setChange(null), [roomId]);
  const room = currentRoom ?? fallback;
  const title = change?.roomId === roomId ? change.title : room?.title;

  async function exit() {
    // 断开连接，最多等 1 秒
    const timeout = new Promise((r) => setTimeout(r, 1000));
    await Promise.race([
      tauriCommands.ws.disconnect().catch(() => {}),
      timeout,
    ]);
    if (useSettingsStore.getState().sttAvailable) {
      tauriCommands.stt.stop().catch(() => {});
    }
    if (roomId !== null) {
      // 若尚未创建主窗，保留当前窗口以便重试。
      void tauriCommands.room.exitRoom(roomId).catch((error) => toast.error(String(error)));
    } else {
      // 房间号解析失败（异常路由）时没有可退出的直播间，直接隐藏到托盘
      void getCurrentWindow().close().catch(() => {});
    }
  }

  return {
    activeAccountId, isAnonymous, exit,
    anchorId: currentRoom?.uid ?? 0,
    displayTitle: room ? `${room.uname} - ${title}` : null,
  };
}
