import { useTranslation as useDesktopTranslation, i18n as desktopI18n } from "@/i18n";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { useNavigate } from "react-router-dom";
import {
  ChevronDown,
  ChevronUp,
  Clock,
  LayoutGrid,
  List,
  ListChecks,
  MonitorPlay,
  Plus,
  RefreshCw,
  Search,
  Star,
  Trash2,
  X,
} from "lucide-react";
import { FavoriteManageDialog } from "@/components/rooms/FavoriteManageDialog";
import { CoverCard } from "@/components/CoverCard";
import { PageHeader } from "@/components/layout/PageHeader";
import { useReducedMotion } from "@/hooks/useReducedMotion";
import { tauriCommands } from "@/lib/tauri";
import { useRoomStore } from "@/stores/room-store";
import { useSettingsStore } from "@/stores/settings-store";
import type { Room } from "@/types/bilibili";
import { formatDate } from "@/i18n/format";

// 计数与序号统一两位数字（01、03），对齐分区头与筛选胶囊的排版
const pad2 = (value: number) => String(value).padStart(2, "0");

type StatusTab = "all" | "live" | "offline";

type RoomLiveStatusMap = Record<string, { isLive: boolean; liveStartTime: number | null }>;

const roomIsLive = (room: Room, liveStatusMap: RoomLiveStatusMap) =>
  room.uid != null && Boolean(liveStatusMap[String(room.uid)]?.isLive);

// 已播时长：分钟粒度（30s ticker 驱动刷新），跨天降级为"天+小时"
const formatDuration = (elapsedMs: number) => {
  const totalMinutes = Math.floor(elapsedMs / 60_000);
  const days = Math.floor(totalMinutes / 1440);
  const hours = Math.floor((totalMinutes % 1440) / 60);
  const minutes = totalMinutes % 60;
  if (days > 0) return desktopI18n.t("desktop:rooms.durationDays", { days, hours });
  if (hours > 0) return desktopI18n.t("desktop:rooms.durationHours", { hours, minutes: pad2(minutes) });
  return desktopI18n.t("desktop:rooms.durationMinutes", { minutes });
};

// 上次直播时间：今天/昨天带时刻，更早只到日期
const formatLastLive = (startSec: number) => {
  const date = new Date(startSec * 1000);
  const nowDate = new Date();
  const hhmm = formatDate(date, { hour: "2-digit", minute: "2-digit" });
  const sameDay = (a: Date, b: Date) =>
    a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
  const yesterday = new Date(nowDate);
  yesterday.setDate(nowDate.getDate() - 1);
  if (sameDay(date, nowDate)) return desktopI18n.t("desktop:rooms.today", { value: hhmm });
  if (sameDay(date, yesterday)) return desktopI18n.t("desktop:rooms.yesterday", { value: hhmm });
  return formatDate(date, {
    month: "short",
    day: "numeric",
    year: date.getFullYear() === nowDate.getFullYear() ? undefined : "numeric",
  });
};

const formatFullTime = (startSec: number) => {
  return formatDate(new Date(startSec * 1000), { dateStyle: "short", timeStyle: "short" });
};

export function RoomPage() {
  const { t: translate } = useDesktopTranslation("desktop");
  const navigate = useNavigate();
  const { rooms, currentRoomId, viewMode, favoriteIds, setFavoriteIds, toggleFavorite, removeRoom, setCurrentRoomId, setViewMode } =
    useRoomStore();
  // 只看收藏：过滤开关（与搜索框、状态筛选可叠加）
  const [favoriteOnly, setFavoriteOnly] = useState(false);
  const [manageOpen, setManageOpen] = useState(false);
  const [filterText, setFilterText] = useState("");
  const [refreshing, setRefreshing] = useState(false);
  // 按直播状态筛选：全部 / 直播中 / 未开播
  const [statusTab, setStatusTab] = useState<StatusTab>("all");
  // 筛选切换的滑动方向：点右侧 tab 新内容从右侧滑入，点左侧 tab 从左侧滑入
  const [paneSlide, setPaneSlide] = useState<"left" | "right" | null>(null);
  // 筛选切换后列表从顶部重新开始，避免沿用上一个筛选的滚动位置
  const contentScrollRef = useRef<HTMLDivElement>(null);
  // 筛选胶囊的滑动指示器：前缘先到、后缘拖尾，形成黏滞的水滴感
  const reducedMotion = useReducedMotion();
  const tabListRef = useRef<HTMLDivElement>(null);
  const tabButtonRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const tabIndicatorRef = useRef<HTMLSpanElement>(null);
  const tabIndicatorState = useRef({ left: 0, right: 0, vLeft: 0, vRight: 0, raf: 0, ready: false });
  // 分区折叠：正在直播 / 未开播各自独立收起展开（会话内状态，不持久化）
  const [liveExpanded, setLiveExpanded] = useState(true);
  const [offlineExpanded, setOfflineExpanded] = useState(true);
  // 拖拽排序用指针事件实现（mousedown/mousemove/mouseup）：WebView2 的原生文件
  // 拖放处理器会拦截 HTML5 DnD 事件（draggable/dragstart 不触发），指针事件绕开
  // 该限制。draggingId 为拖动中的房间；dragOrderIds 为拖拽预览顺序（房间 id 列表）。
  // 注意：封面卡里的图片默认原生可拖，拖动图片会进入 WebView2 原生拖放并吞掉 mouseup，
  // 因此卡片图片禁用 draggable 并在 mousedown 时阻止默认拖拽，同时监听 blur/cancel 兜底。
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [dragOrderIds, setDragOrderIds] = useState<string[] | null>(null);
  const dragStateRef = useRef<{
    roomId: string;
    startX: number;
    startY: number;
    active: boolean;
    baseIds: string[];
  } | null>(null);
  const dragOrderIdsRef = useRef<string[] | null>(null);
  const dragCleanupRef = useRef<(() => void) | null>(null);
  const showAvatars = useSettingsStore((state) => state.settings.showAvatars);

  // 组件卸载时摘掉可能残留的拖拽监听
  useEffect(() => () => dragCleanupRef.current?.(), []);

  const [liveStatusMap, setLiveStatusMap] = useState<RoomLiveStatusMap>({});
  const [mockEnabled, setMockEnabled] = useState(false);
  // 已播时长的计时基准：30s 粒度刷新（展示到分钟，足够精确且避免每秒重渲染）
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    tauriCommands.room.isMockEnabled().then(setMockEnabled).catch(() => {});
  }, []);

  const liveCount = useMemo(
    () => rooms.filter((r) => roomIsLive(r, liveStatusMap)).length,
    [rooms, liveStatusMap]
  );

  const refreshLiveStatus = async () => {
    try {
      const status = await tauriCommands.room.getRoomsLiveStatus();
      // 状态与开播时间一起用；开播中的场次已由 Rust 侧回填 rooms.last_live_start，
      // 回读一次房间列表让未开播房间的"上次直播时间"跟上最新记录
      setLiveStatusMap(status);
      const savedRooms = await tauriCommands.state.getRooms();
      useRoomStore.setState({ rooms: savedRooms });
    } catch {
      // 忽略刷新失败
    }
  };

  const handleRefreshLiveStatus = async () => {
    if (refreshing) return;
    setRefreshing(true);
    await refreshLiveStatus();
    setRefreshing(false);
  };

  // 显示顺序：sort_order 升序（默认后添加在前），直播中优先分组、组内顺序稳定
  const displayRooms = useMemo(() => {
    const ordered = [...rooms].sort((a, b) => a.sortOrder - b.sortOrder);
    return [...ordered.filter((r) => roomIsLive(r, liveStatusMap)), ...ordered.filter((r) => !roomIsLive(r, liveStatusMap))];
  }, [rooms, liveStatusMap]);

  // 模糊筛选：一并匹配 uid / 房间号 / 主播名 / 直播间标题
  const filterQuery = filterText.trim().toLowerCase();
  const filterActive = filterQuery.length > 0;
  const visibleRooms = useMemo(() => {
    let base = displayRooms;
    if (favoriteOnly) base = base.filter((room) => favoriteIds.includes(room.roomId));
    if (statusTab === "live") base = base.filter((room) => roomIsLive(room, liveStatusMap));
    else if (statusTab === "offline") base = base.filter((room) => !roomIsLive(room, liveStatusMap));
    if (!filterActive) return base;
    return base.filter(
      (room) =>
        room.uname.toLowerCase().includes(filterQuery) ||
        room.title.toLowerCase().includes(filterQuery) ||
        String(room.roomId).includes(filterQuery) ||
        (room.uid != null && String(room.uid).includes(filterQuery))
    );
  }, [displayRooms, favoriteOnly, favoriteIds, filterActive, filterQuery, statusTab, liveStatusMap]);

  // 拖拽预览：拖拽中按预览顺序渲染，否则按筛选后的显示顺序
  const previewRooms = useMemo(() => {
    if (!dragOrderIds) return visibleRooms;
    const byId = new Map(rooms.map((r) => [r.id, r] as const));
    return dragOrderIds
      .map((id) => byId.get(id))
      .filter((r): r is Room => r != null);
  }, [dragOrderIds, visibleRooms, rooms]);

  // 分区渲染：拖拽预览顺序组内稳定，仍按开播状态拆成两组
  const liveRooms = useMemo(() => previewRooms.filter((r) => roomIsLive(r, liveStatusMap)), [previewRooms, liveStatusMap]);
  const offlineRooms = useMemo(() => previewRooms.filter((r) => !roomIsLive(r, liveStatusMap)), [previewRooms, liveStatusMap]);

  // 拖拽在三个标签页里都能用：可见集合只是完整列表的一部分时，落手时把可见顺序
  // 按位写回完整顺序（见 onUp）。搜索与只看收藏仍禁用，那两种筛选下顺序语义太弱。
  const canDrag = !filterActive && !favoriteOnly;

  const handleDragMouseDown = (room: Room, event: React.MouseEvent) => {
    // 按在按钮上不启动拖拽，避免误触发点击
    if (!canDrag || event.button !== 0) return;
    if ((event.target as HTMLElement).closest("button")) return;
    // 阻止图片原生拖拽：WebView2 进入原生拖放后会吞掉 mousemove/mouseup，
    // 导致松手后拖拽状态无法复位。click 事件不受 mousedown 的 preventDefault 影响。
    event.preventDefault();
    // 上一次拖拽若因鼠标移出窗口没收到 mouseup，先清掉残留监听和状态
    dragCleanupRef.current?.();

    const setPreviewOrder = (ids: string[] | null) => {
      dragOrderIdsRef.current = ids;
      setDragOrderIds(ids);
    };
    const applyPreview = (targetId: string) => {
      const current = dragOrderIdsRef.current;
      if (!current) return;
      const from = current.indexOf(room.id);
      const to = current.indexOf(targetId);
      if (from < 0 || to < 0 || from === to) return;
      const next = [...current];
      next.splice(from, 1);
      next.splice(to, 0, room.id);
      setPreviewOrder(next);
    };

    const cleanup = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp, true);
      window.removeEventListener("blur", onCancel);
      window.removeEventListener("contextmenu", onCancel, true);
      document.removeEventListener("visibilitychange", onVisibilityChange);
      dragCleanupRef.current = null;
      dragStateRef.current = null;
    };

    const resetDrag = () => {
      cleanup();
      setDraggingId(null);
      setPreviewOrder(null);
    };

    const onMove = (move: MouseEvent) => {
      const state = dragStateRef.current;
      if (!state) return;
      // 左键已在窗口外松开（mouseup 丢失）：回到窗口时按取消处理
      if ((move.buttons & 1) === 0) {
        resetDrag();
        return;
      }
      if (!state.active) {
        // 位移超过阈值才算拖拽，与普通点击区分
        if (Math.hypot(move.clientX - state.startX, move.clientY - state.startY) < 6) return;
        state.active = true;
        setDraggingId(room.id);
        setPreviewOrder(state.baseIds);
      }
      move.preventDefault();
      const hovered = document
        .elementFromPoint(move.clientX, move.clientY)
        ?.closest<HTMLElement>("[data-room-id]");
      if (hovered?.dataset.roomId) applyPreview(hovered.dataset.roomId);
    };

    const onUp = (upEvent: MouseEvent) => {
      if (upEvent.button !== 0) return;
      const state = dragStateRef.current;
      const visibleIds = state?.active ? dragOrderIdsRef.current : null;
      cleanup();
      if (visibleIds) {
        // 状态筛选下可见集合只是完整顺序的一段：把重排后的可见顺序按位写回，
        // 被筛掉的房间在完整顺序里的位置保持不变，否则它们的 sort_order 会被挤乱
        const visibleSet = new Set(visibleIds);
        let cursor = 0;
        const ids = displayRooms.map((item) => (visibleSet.has(item.id) ? visibleIds[cursor++] : item.id));
        // 持久化完整显示顺序（直播中在前），后续开播状态变化时组内仍按该顺序排列
        void tauriCommands.room.reorderRooms(ids.map(Number));
        const indexOf = new Map(ids.map((id, i) => [id, i] as const));
        useRoomStore.setState((store) => ({
          rooms: store.rooms.map((r) => {
            const idx = indexOf.get(r.id);
            return idx != null ? { ...r, sortOrder: idx } : r;
          })
        }));
      }
      setDraggingId(null);
      setPreviewOrder(null);
    };

    const onCancel = () => {
      resetDrag();
    };

    const onVisibilityChange = () => {
      if (document.hidden) resetDrag();
    };

    dragStateRef.current = {
      roomId: room.id,
      startX: event.clientX,
      startY: event.clientY,
      active: false,
      baseIds: visibleRooms.map((r) => r.id),
    };
    dragCleanupRef.current = resetDrag;
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp, true);
    window.addEventListener("blur", onCancel);
    window.addEventListener("contextmenu", onCancel, true);
    document.addEventListener("visibilitychange", onVisibilityChange);
  };

  // 收藏切换：更新本地状态并持久化到 selections（本地数据，与账号无关）
  const handleToggleFavorite = (room: Room) => {
    const nowFavorite = toggleFavorite(room.roomId);
    void tauriCommands.selections.save({ favoriteRoomIds: useRoomStore.getState().favoriteIds });
    if (!nowFavorite && favoriteOnly) {
      // 只看收藏模式下取消收藏，该房间立即从列表消失
      setFavoriteIds(useRoomStore.getState().favoriteIds);
    }
  };

  const handleSetViewMode = (mode: "card" | "list") => {
    if (mode === viewMode) return;
    setViewMode(mode);
    void tauriCommands.selections.save({ roomViewMode: mode });
  };

  useEffect(() => {
    let cancelled = false;

    const loadRooms = async () => {
      try {
        const savedRooms = await tauriCommands.state.getRooms();
        if (!cancelled) {
          useRoomStore.setState({ rooms: savedRooms });
        }
        if (!cancelled) {
          await refreshLiveStatus();
        }
      } catch {
        // 忽略初始化读取失败
      }
    };

    void loadRooms();

    return () => {
      cancelled = true;
    };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const statusTabs: { value: StatusTab; label: string; count: number }[] = [
    { value: "all", label: translate("rooms.all"), count: rooms.length },
    { value: "live", label: translate("rooms.live"), count: liveCount },
    { value: "offline", label: translate("rooms.offline"), count: rooms.length - liveCount },
  ];

  // 胶囊指示器：两条边各用一条弹簧追随目标，出发侧（后缘）比前缘慢，
  // 滑动时会先被拉长、把旧位置「拽」一段再回弹，形成黏滞的水滴感。
  useLayoutEffect(() => {
    const indicator = tabIndicatorRef.current;
    if (!indicator) return;
    const state = tabIndicatorState.current;

    const target = () => {
      const index = statusTabs.findIndex((tab) => tab.value === statusTab);
      const button = tabButtonRefs.current[index];
      if (!button) return null;
      return { left: button.offsetLeft, right: button.offsetLeft + button.offsetWidth };
    };

    const paint = () => {
      // 横向速度差越大，纵向收得越紧（水滴被拉长时的「变细」）
      const stretch = Math.abs(state.vRight - state.vLeft);
      indicator.style.transform = `translateX(${state.left}px) scaleY(${1 - Math.min(0.14, stretch * 0.007)})`;
      indicator.style.width = `${Math.max(0, state.right - state.left)}px`;
    };

    const settle = (next: { left: number; right: number }) => {
      state.left = next.left;
      state.right = next.right;
      state.vLeft = 0;
      state.vRight = 0;
      paint();
    };

    const moveTo = (next: { left: number; right: number } | null, animate: boolean) => {
      if (!next) return;
      if (state.raf) cancelAnimationFrame(state.raf);
      state.raf = 0;
      if (!animate || !state.ready) {
        state.ready = true;
        settle(next);
        return;
      }
      let frames = 0;
      // 方向在动画开始时定死：否则回弹越过目标后会中途换边、产生抖动
      const movingRight = next.left + next.right >= state.left + state.right;
      const kLeft = movingRight ? 0.2 : 0.28;
      const kRight = movingRight ? 0.28 : 0.2;
      const tick = () => {
        state.vLeft = (state.vLeft + (next.left - state.left) * kLeft) * 0.55;
        state.vRight = (state.vRight + (next.right - state.right) * kRight) * 0.55;
        state.left += state.vLeft;
        state.right += state.vRight;
        paint();
        const settled =
          Math.abs(next.left - state.left) < 0.3 &&
          Math.abs(next.right - state.right) < 0.3 &&
          Math.abs(state.vLeft) < 0.05 &&
          Math.abs(state.vRight) < 0.05;
        if (settled || frames++ > 70) {
          state.raf = 0;
          settle(next);
          return;
        }
        state.raf = requestAnimationFrame(tick);
      };
      state.raf = requestAnimationFrame(tick);
    };

    moveTo(target(), !reducedMotion);
    // 计数变化、字号调整会改变 tab 宽度：跟随重新量一次
    const observer = new ResizeObserver(() => moveTo(target(), !reducedMotion));
    tabButtonRefs.current.forEach((button) => { if (button) observer.observe(button); });
    return () => {
      observer.disconnect();
      if (state.raf) cancelAnimationFrame(state.raf);
      state.raf = 0;
    };
  // statusTabs 每次渲染都是新数组，但只有顺序参与定位，不会因计数变化改变索引；
  // rooms.length 用于「从空列表变为有列表」时重新初始化指示器。
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [statusTab, reducedMotion, rooms.length]);

  // 时间段（列表行与封面卡共用）：直播中=已播时长（开播时间取接口下发，兜底本地记录）；
  // 未开播=上次直播时间。没有可展示的时间时返回 null。
  const getRoomTimeInfo = (room: Room): { text: string; tooltip: string } | null => {
    if (roomIsLive(room, liveStatusMap)) {
      const startSec = liveStatusMap[String(room.uid ?? "")]?.liveStartTime ?? room.lastLiveStart;
      if (!startSec) return null;
      const elapsedMs = now - startSec * 1000;
      return {
        text: elapsedMs < 60_000 ? translate("rooms.justLive") : translate("rooms.elapsed", { value: formatDuration(elapsedMs) }),
        tooltip: translate("rooms.startedAt", { value: formatFullTime(startSec) }),
      };
    }
    if (!room.lastLiveStart) return null;
    return {
      text: formatLastLive(room.lastLiveStart),
      tooltip: translate("rooms.lastLive", { value: formatFullTime(room.lastLiveStart) }),
    };
  };

  // 分区头：状态点 + 标题 + 数量 + 填充线 + 收起/展开
  const renderSectionHeader = (opts: { live: boolean; label: string; count: number; expanded: boolean; onToggle: () => void }) => (
    <div className="room-section-header">
      <span className={`room-section-dot ${opts.live ? "room-section-dot-live" : "room-section-dot-offline"}`} aria-hidden="true" />
      <h3 className="room-section-title">{opts.label}</h3>
      <span className="room-section-count numeric">{pad2(opts.count)}</span>
      <span className="room-section-rule" aria-hidden="true" />
      <button
        onClick={opts.onToggle}
        className="room-section-toggle"
        aria-expanded={opts.expanded}
        aria-label={opts.expanded ? translate("rooms.collapseSection", { value: opts.label }) : translate("rooms.expandSection", { value: opts.label })}
      >
        {opts.expanded ? translate("rooms.collapse") : translate("rooms.expand")}
        {opts.expanded ? <ChevronUp className="h-3.5 w-3.5" /> : <ChevronDown className="h-3.5 w-3.5" />}
      </button>
    </div>
  );

  // 分区渲染：两个状态分组，空组不渲染；行渲染由调用方决定（列表行 / 封面卡）
  const renderGrouped = (renderItems: (list: Room[]) => ReactNode) => (
    <>
      {liveRooms.length > 0 && (
        <section className="room-section">
          {renderSectionHeader({
            live: true,
            label: translate("rooms.sectionLive"),
            count: liveRooms.length,
            expanded: liveExpanded,
            onToggle: () => setLiveExpanded((v) => !v),
          })}
          {liveExpanded && <div className="mt-2">{renderItems(liveRooms)}</div>}
        </section>
      )}
      {offlineRooms.length > 0 && (
        <section className="room-section">
          {renderSectionHeader({
            live: false,
            label: translate("rooms.offline"),
            count: offlineRooms.length,
            expanded: offlineExpanded,
            onToggle: () => setOfflineExpanded((v) => !v),
          })}
          {offlineExpanded && <div className="mt-2">{renderItems(offlineRooms)}</div>}
        </section>
      )}
    </>
  );

  const renderListRow = (room: Room) => {
    const active = currentRoomId === room.id;
    const isFavorite = favoriteIds.includes(room.roomId);
    const isLive = roomIsLive(room, liveStatusMap);
    const timeInfo = getRoomTimeInfo(room);
    return (
      <div
        key={room.id}
        data-room-id={room.id}
        onMouseDown={(e) => handleDragMouseDown(room, e)}
        className={`workspace-list-row room-list-grid ${
          draggingId === room.id
            ? "opacity-60 outline outline-2 outline-brand"
            : ""
        } ${canDrag ? "cursor-grab active:cursor-grabbing" : ""}`}
      >
        <div className="flex min-w-0 items-center gap-2">
          <p className="min-w-0 truncate text-[13px] font-medium text-ink" title={room.uname}>{room.uname}</p>
          {active && <span className="room-current-label shrink-0 text-[11px] font-medium">{translate("rooms.current")}</span>}
        </div>
        <span className="min-w-0 truncate text-[13px] text-ink-muted" title={room.title || undefined}>
          {room.title || translate("rooms.noTitle")}
        </span>
        {isLive ? (
          <span
            className="room-row-status room-row-status-live"
            title={timeInfo?.tooltip ?? translate("rooms.live")}
          >
            <span className="room-row-dot h-1.5 w-1.5 shrink-0 rounded-full bg-brand" aria-hidden="true" />
            {translate("rooms.live")}
            {timeInfo && <span className="room-row-time numeric">{timeInfo.text}</span>}
          </span>
        ) : (
          <span
            className="room-row-status"
            title={timeInfo?.tooltip ?? translate("rooms.offline")}
          >
            <Clock className="h-3 w-3 shrink-0" aria-hidden="true" />
            {translate("rooms.offline")}
            {timeInfo && <span className="room-row-time numeric">{timeInfo.text}</span>}
          </span>
        )}
        <div className="workspace-list-actions flex items-center justify-end gap-0.5">
          <button
            onClick={() => handleToggleFavorite(room)}
            className={`flex h-7 w-7 items-center justify-center rounded-full transition ${
              isFavorite
                ? "text-brand"
                : "text-slate-500 hover:bg-brand/10 hover:text-brand dark:text-slate-400 dark:hover:bg-brand/15 dark:hover:text-brand"
            }`}
            aria-pressed={isFavorite}
            aria-label={translate(isFavorite ? "rooms.unfavoriteRoom" : "rooms.favoriteRoom", { value: room.uname })}
            title={translate(isFavorite ? "rooms.unfavorite" : "rooms.favorite")}
          >
            <Star className={`h-4 w-4 ${isFavorite ? "fill-brand" : ""}`} />
          </button>
          <button
            onClick={() => {
              setCurrentRoomId(room.id);
              void tauriCommands.selections.save({ currentRoomId: room.roomId });
              void tauriCommands.room.openDanmaku(room.roomId);
            }}
            className="flex h-7 w-7 items-center justify-center rounded-full text-slate-500 transition hover:bg-brand/10 hover:text-brand dark:text-slate-400 dark:hover:bg-brand/15 dark:hover:text-brand"
            aria-label={translate("rooms.openRoom", { value: room.uname })}
            title={translate("rooms.open")}
          >
            <MonitorPlay className="h-4 w-4" />
          </button>
          <button
            onClick={async () => {
              const wasCurrent = currentRoomId === room.id;
              await tauriCommands.room.remove(room.roomId);
              removeRoom(room.roomId);
              void tauriCommands.selections.save({ favoriteRoomIds: useRoomStore.getState().favoriteIds });
              if (wasCurrent) {
                void tauriCommands.selections.save({ currentRoomId: null });
              }
            }}
            className="flex h-7 w-7 items-center justify-center rounded-full text-slate-500 transition hover:bg-rose-50 hover:text-rose-500 dark:text-slate-400 dark:hover:bg-rose-500/15 dark:hover:text-rose-300"
            aria-label={translate("rooms.deleteRoom", { value: room.uname })}
            title={translate("rooms.delete")}
          >
            <Trash2 className="h-4 w-4" />
          </button>
        </div>
      </div>
    );
  };

  const renderCoverItem = (room: Room) => {
    const active = currentRoomId === room.id;
    const isLive = roomIsLive(room, liveStatusMap);
    const timeInfo = getRoomTimeInfo(room);
    return (
      <CoverCard
        key={room.id}
        data-room-id={room.id}
        onMouseDown={(e) => handleDragMouseDown(room, e)}
        className={`${draggingId === room.id ? "opacity-60 outline outline-2 outline-brand" : ""} ${
          canDrag ? "cursor-grab active:cursor-grabbing" : ""
        }`}
        cover={room.cover}
        coverAlt={room.title}
        placeholder={<MonitorPlay className="h-10 w-10" />}
        current={active}
        badges={<>
          {active && <span className="room-cover-badge room-cover-current shrink-0 px-2 py-0.5 text-[11px] font-medium">{translate("rooms.current")}</span>}
          {isLive ? (
            <span className="room-cover-live flex shrink-0 items-center gap-1.5 px-2 py-0.5 text-[11px] font-medium" title={timeInfo?.tooltip ?? translate("rooms.live")}>
              <span className="room-cover-live-dot h-1.5 w-1.5 shrink-0 rounded-full" aria-hidden="true" />
              {translate("rooms.live")}
              {timeInfo && <span className="room-cover-time numeric">{timeInfo.text}</span>}
            </span>
          ) : (
            <span className="room-cover-badge shrink-0 px-2 py-0.5 text-[11px]" title={timeInfo?.tooltip ?? translate("rooms.offline")}>
              {translate("rooms.offline")}
              {timeInfo && <span className="room-cover-time numeric">{timeInfo.text}</span>}
            </span>
          )}
        </>}
        avatar={room.avatar}
        name={room.uname}
        title={room.title}
        titleFallback={translate("rooms.noTitle")}
        showAvatar={showAvatars}
        actions={<>
          <button
            onClick={() => handleToggleFavorite(room)}
            className={`cover-card-button ${favoriteIds.includes(room.roomId) ? "text-brand" : ""}`}
            aria-label={favoriteIds.includes(room.roomId) ? translate("rooms.unfavoriteRoom", { value: room.uname }) : translate("rooms.favoriteRoom", { value: room.uname })}
            aria-pressed={favoriteIds.includes(room.roomId)}
            title={favoriteIds.includes(room.roomId) ? translate("rooms.unfavorite") : translate("rooms.favorite")}
          >
            <Star className={`h-4 w-4 ${favoriteIds.includes(room.roomId) ? "fill-brand" : ""}`} />
          </button>
          <button
            onClick={() => {
              setCurrentRoomId(room.id);
              void tauriCommands.selections.save({ currentRoomId: room.roomId });
              void tauriCommands.room.openDanmaku(room.roomId);
            }}
            className="cover-card-button"
            aria-label={translate("rooms.openRoom", { value: room.uname })}
            title={translate("rooms.open")}
          >
            <MonitorPlay className="h-4 w-4" />
          </button>
          <button
            onClick={async () => {
              const wasCurrent = currentRoomId === room.id;
              await tauriCommands.room.remove(room.roomId);
              removeRoom(room.roomId);
              void tauriCommands.selections.save({ favoriteRoomIds: useRoomStore.getState().favoriteIds });
              if (wasCurrent) {
                void tauriCommands.selections.save({ currentRoomId: null });
              }
            }}
            className="cover-card-button is-danger"
            aria-label={translate("rooms.deleteRoom", { value: room.uname })}
            title={translate("rooms.delete")}
          >
            <Trash2 className="h-4 w-4" />
          </button>
        </>}
      />
    );
  };

  return (
    <section
      className="room-workspace flex h-full min-h-0 flex-col select-none"
      onContextMenu={(e) => {
        if (!import.meta.env.DEV) {
          e.preventDefault();
        }
      }}
    >
      <PageHeader title={translate("rooms.title")} description={
              <p className="flex items-center gap-2">
                <span className="numeric">{translate("rooms.count", { count: rooms.length })}</span>
                {liveCount > 0 && (
                  <>
                    <span aria-hidden="true">·</span>
                    <span className="numeric">{translate("rooms.liveCount", { count: liveCount })}</span>
                  </>
              )}
            </p>
      } actions={
          <div className="room-toolbar flex max-w-full flex-wrap items-center gap-1.5">
            <div className="room-search-wrap relative min-w-0">
              <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-400" />
              <input
                value={filterText}
                onChange={(event) => setFilterText(event.target.value)}
                placeholder={translate("rooms.searchShort")}
                aria-label={translate("rooms.search")}
                title={translate("rooms.searchHint")}
                className="room-search h-8 w-52 max-w-full pl-9 pr-7 text-[13px]"
              />
              {filterText && (
                <button
                  onClick={() => setFilterText("")}
                  className="absolute right-2 top-1/2 -translate-y-1/2 text-slate-400 transition hover:text-slate-600 dark:hover:text-slate-200"
                  title={translate("rooms.clear")}
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
            <button
              onClick={() => setManageOpen(true)}
              disabled={favoriteIds.length === 0}
              className="room-tool-button inline-flex h-8 w-8 shrink-0 items-center justify-center disabled:cursor-not-allowed disabled:opacity-40"
              aria-label={translate("rooms.manageFavorites")}
              title={translate("rooms.manageFavorites")}
            >
              <ListChecks className="h-4 w-4" />
            </button>
            <button
              onClick={() => setFavoriteOnly((v) => !v)}
              className={`room-tool-button inline-flex h-8 w-8 shrink-0 items-center justify-center ${
                favoriteOnly ? "text-brand" : ""
              }`}
              aria-pressed={favoriteOnly}
              aria-label={favoriteOnly ? translate("rooms.showAll") : translate("rooms.showFavorites")}
              title={favoriteOnly ? translate("rooms.showAll") : translate("rooms.favoritesOnly")}
            >
              <Star className={`h-4 w-4 ${favoriteOnly ? "fill-brand" : ""}`} />
            </button>
            <button
              onClick={() => void handleRefreshLiveStatus()}
              disabled={refreshing}
              className="room-tool-button ml-1 inline-flex h-8 w-8 shrink-0 items-center justify-center disabled:cursor-not-allowed disabled:opacity-50"
              aria-label={translate("rooms.refresh")}
              title={translate("rooms.refresh")}
            >
              <RefreshCw className={`h-4 w-4 ${refreshing ? "animate-spin" : ""}`} />
            </button>
            <div className="room-view-toggle" role="group" aria-label={translate("rooms.view")}>
              <button
                onClick={() => handleSetViewMode("list")}
                className={`room-view-option ${viewMode === "list" ? "room-view-option-active" : ""}`}
                aria-pressed={viewMode === "list"}
                aria-label={translate("rooms.switchList")}
                title={translate("rooms.list")}
              >
                <List className="h-4 w-4" />
              </button>
              <button
                onClick={() => handleSetViewMode("card")}
                className={`room-view-option ${viewMode === "card" ? "room-view-option-active" : ""}`}
                aria-pressed={viewMode === "card"}
                aria-label={translate("rooms.switchCover")}
                title={translate("rooms.cover")}
              >
                <LayoutGrid className="h-4 w-4" />
              </button>
            </div>
            <button
              onClick={() => navigate("/rooms/add")}
              className="workspace-button workspace-button-primary workspace-button-pill ml-1"
            >
              <Plus className="h-4 w-4" />
              {translate("rooms.add")}
            </button>
          </div>
      } />

      {rooms.length > 0 && (
        <div className="app-rise mb-4">
          <div ref={tabListRef} className="room-tabs" role="tablist" aria-label={translate("rooms.filter")}>
            <span ref={tabIndicatorRef} className="room-tab-indicator" aria-hidden="true" />
            {statusTabs.map((tab, index) => (
              <button
                key={tab.value}
                ref={(element) => { tabButtonRefs.current[index] = element; }}
                role="tab"
                aria-selected={statusTab === tab.value}
                onClick={() => {
                  if (statusTab === tab.value) return;
                  const from = statusTabs.findIndex((item) => item.value === statusTab);
                  const to = statusTabs.findIndex((item) => item.value === tab.value);
                  setPaneSlide(to > from ? "right" : "left");
                  setStatusTab(tab.value);
                  contentScrollRef.current?.scrollTo({ top: 0 });
                }}
                className={`room-tab ${statusTab === tab.value ? "room-tab-active" : ""}`}
              >
                {tab.label}
                <span className="room-tab-count numeric">{pad2(tab.count)}</span>
              </button>
            ))}
          </div>
        </div>
      )}

      {mockEnabled && (
        <div className="app-rise mb-4 flex items-center gap-3 rounded-lg bg-brand/[0.06] px-3 py-2.5 shadow-sm ring-1 ring-brand/20">
          <span className="h-2 w-2 shrink-0 rounded-full bg-emerald-500" />
          <div className="min-w-0 flex-1">
            <p className="truncate text-sm font-medium text-slate-900 dark:text-white">{translate("rooms.mockTitle")}</p>
            <p className="truncate text-xs text-slate-500 dark:text-slate-400">{translate("rooms.mockDescription")}</p>
          </div>
          <button
            onClick={() => {
              void tauriCommands.room.openDanmaku(0);
            }}
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded text-slate-500 transition hover:bg-brand/10 hover:text-brand dark:hover:bg-brand/15 dark:hover:text-brand"
            title={translate("rooms.open")}
          >
            <MonitorPlay className="h-4 w-4" />
          </button>
        </div>
      )}

      <div ref={contentScrollRef} className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
        {/* 首次进入沿用 app-rise；切换筛选时按方向横向滑入 */}
        <div key={`pane-${statusTab}`} className={paneSlide === null ? "app-rise" : `room-pane-slide-${paneSlide}`}>
          {rooms.length === 0 ? (
            <div className="workspace-empty">
              <div>
                <p className="text-[15px] font-medium text-slate-700 dark:text-slate-200">{translate("rooms.empty")}</p>
                <p className="mt-1.5 text-[13px] text-slate-400 dark:text-slate-500">
                  {translate("rooms.addHint")}
                </p>
              </div>
            </div>
          ) : previewRooms.length === 0 ? (
            <div className="workspace-empty">
              {favoriteOnly && !filterActive ? translate("rooms.favoritesEmpty") : translate("rooms.noMatches")}
            </div>
          ) : viewMode === "list" ? (
            <div>
              <div className="workspace-list-heading room-list-grid">
                <span>{translate("rooms.columns.streamer")}</span>
                <span>{translate("rooms.columns.title")}</span>
                <span>{translate("rooms.columns.status")}</span>
              </div>
              {renderGrouped((list) => <div className="room-list">{list.map(renderListRow)}</div>)}
            </div>
          ) : (
            <div>
              {renderGrouped((list) => <div className="room-cover-grid">{list.map(renderCoverItem)}</div>)}
            </div>
          )}
        </div>
      </div>
      <FavoriteManageDialog
        open={manageOpen}
        rooms={rooms.filter((room) => favoriteIds.includes(room.roomId))}
        onRemove={(roomId) => {
          const next = favoriteIds.filter((id) => id !== roomId);
          setFavoriteIds(next);
          void tauriCommands.selections.save({ favoriteRoomIds: next });
        }}
        onClose={() => setManageOpen(false)}
      />
    </section>
  );
}
