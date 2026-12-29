import { useTranslation } from "@/i18n";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useParams } from "react-router-dom";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ClipboardList, Expand, Gift, Keyboard, Plus, Send, Settings, ShieldBan, Smile, Zap } from "lucide-react";
import { AccountSwitcher } from "@/components/danmaku/AccountSwitcher";
import { RoomSwitcher } from "@/components/danmaku/RoomSwitcher";
import { AutoSendPanel } from "@/components/danmaku/AutoSendPanel";
import { InlineMessage } from "@/components/ui/InlineMessage";
import { MessageClipboardPanel } from "@/components/danmaku/MessageClipboardPanel";
import { ShortcutsPanel } from "@/components/danmaku/ShortcutsPanel";
import { EmoticonPickerPanel } from "@/components/danmaku/EmoticonPickerPanel";
import { GiftPanel } from "@/components/danmaku/GiftPanel";
import { PanelShell } from "@/components/ui/DanmakuPanel";
import { LiveAppearancePanel } from "@/components/danmaku/LiveAppearancePanel";
import { FilterPanel } from "@/components/danmaku/FilterPanel";
import { LiveCaptions } from "@/components/danmaku/LiveCaptions";
import { LiveSnapshotButton } from "@/components/danmaku/LiveSnapshotButton";
import { DanmakuStreamStatus } from "@/components/danmaku/DanmakuStreamStatus";
import {
  LiveRoomContent,
  LiveRoomTabs,
  WIDE_LAYOUT_QUERY,
  type LiveRoomTab,
} from "@/components/danmaku/LiveRoomContent";
import { useMediaQuery } from "@/hooks/useMediaQuery";
import { useDanmaku } from "@/hooks/useDanmaku";
import { useAutoLike } from "@/hooks/useAutoLike";
import { useAutoSend } from "@/hooks/useAutoSend";
import { useLiveSession } from "@/hooks/useLiveSession";
import { useLivePlayback } from "@/hooks/useLivePlayback";
import { useLiveEmoticons } from "@/hooks/useLiveEmoticons";
import { useDanmakuWindowAppearance } from "@/hooks/useDanmakuWindowAppearance";
import { usePanelDismiss } from "@/hooks/usePanelDismiss";
import { DanmakuInput } from "@/components/danmaku/DanmakuInput";
import { AiQuestionInput } from "@/components/danmaku/AiQuestionInput";
import { DanmakuWindow } from "@/components/danmaku/DanmakuWindow";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { tauriCommands } from "@/lib/tauri";
import { useDanmakuStore } from "@/stores/danmaku-store";
import { useAiQuestionStore } from "@/stores/ai-question-store";
import { useSettingsStore } from "@/stores/settings-store";
import type { Emoticon } from "@/types/bilibili";

const appWindow = getCurrentWindow();

function serializeEmoticonOptions(emoticon: Emoticon): string | undefined {
  if (emoticon.emoticonOptions) {
    return JSON.stringify(emoticon.emoticonOptions);
  }

  if (!emoticon.emoticonUnique) {
    return undefined;
  }

  return JSON.stringify({ emoticon_unique: emoticon.emoticonUnique });
}

/** 本次房间会话内保留的已发送文字条数上限（仅内存缓存，退出房间/切房清空）。 */
const MAX_SEND_HISTORY = 100;
const EMPTY_SEND_HISTORY: string[] = [];

const PANEL = {
  AUTO_SEND: "autoSend",
  EMOTICON: "emoticon",
  GIFT: "gift",
  FILTER: "filter",
  SETTINGS: "settings",
  CLIPBOARD: "clipboard",
  SHORTCUTS: "shortcuts",
} as const;

export function DanmakuPage() {
  const { t: translate } = useTranslation("desktop");
  const { t } = useTranslation("danmaku");
  const { roomId: roomIdParam } = useParams();
  // 房间号 0 是合法值（虚拟直播间），仅 NaN/缺失视为无房间
  const roomId = useMemo(() => {
    if (roomIdParam == null) return null;
    const parsed = Number(roomIdParam);
    return Number.isFinite(parsed) ? parsed : null;
  }, [roomIdParam]);
  const [message, setMessage] = useState("");
  // 当前房间会话内成功发送的文字，供输入栏 Alt+↑ / Alt+↓ 回溯；退出房间（窗口销毁）自然清空
  const [sendHistory, setSendHistory] = useState<{ roomId: number | null; items: string[] }>({
    roomId,
    items: [],
  });
  useEffect(() => {
    setSendHistory({ roomId, items: [] });
  }, [roomId]);
  const sendHistoryItems = sendHistory.roomId === roomId ? sendHistory.items : EMPTY_SEND_HISTORY;
  const recordSendHistory = useCallback((room: number, text: string) => {
    setSendHistory((prev) => {
      const items = prev.roomId === room ? prev.items : [];
      // 连续重复发送不重复入栈，避免要按两次上键才换到下一条
      if (items[items.length - 1] === text) return { roomId: room, items };
      return { roomId: room, items: [...items, text].slice(-MAX_SEND_HISTORY) };
    });
  }, []);
  const inputBarRef = useRef<HTMLDivElement | null>(null);
  const panelHostRef = useRef<HTMLDivElement | null>(null);
  const panelIgnoreRefs = useMemo(() => [inputBarRef, panelHostRef], []);
  const [activePanel, setActivePanel] = useState<string | null>(null);
  const togglePanel = useCallback((name: string) => {
    setActivePanel((prev) => (prev === name ? null : name));
  }, []);
  const emoticonPickerOpen = activePanel === PANEL.EMOTICON;
  const giftPanelOpen = activePanel === PANEL.GIFT;

  const autoSendOpen = activePanel === PANEL.AUTO_SEND;
  const settingsOpen = activePanel === PANEL.SETTINGS;
  const filterOpen = activePanel === PANEL.FILTER;
  const clipboardOpen = activePanel === PANEL.CLIPBOARD;
  const shortcutsOpen = activePanel === PANEL.SHORTCUTS;
  // 仅输入框紧凑模式：Rust 侧管窗口尺寸/约束/吸附互斥，前端只切渲染形态
  const [inputOnly, setInputOnly] = useState(false);
  useEffect(() => {
    void tauriCommands.room.getInputOnly().then(setInputOnly).catch(() => {});
  }, []);
  useTauriEvent<boolean>("danmaku-input-only", setInputOnly);
  const toggleInputOnly = useCallback(() => {
    // 进入紧凑模式时收起已打开的浮层面板
    setActivePanel(null);
    void tauriCommands.room.setInputOnly(!inputOnly).catch(() => {});
  }, [inputOnly]);
  const inputOnlyGripCleanupRef = useRef<(() => void) | null>(null);
  // 仅输入框模式右侧的二合一控件：拖动＝移动窗口，点按＝回到完整窗口。
  // 位移超过阈值才交给系统拖动；一旦 startDragging 交出去，mouseup 未必还能回到本窗口，
  // 所以调用前先摘掉监听，避免松手时被当成一次点击。
  const handleInputOnlyGrip = useCallback(
    (event: React.MouseEvent<HTMLButtonElement>, locked: boolean) => {
      if (event.button !== 0) return;
      // 上一次的监听若因鼠标移出窗口没收到 mouseup，先清掉，避免残留的 mousemove 误触发拖动
      inputOnlyGripCleanupRef.current?.();
      const startX = event.clientX;
      const startY = event.clientY;
      let moved = false;
      const cleanup = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
        inputOnlyGripCleanupRef.current = null;
      };
      const onMove = (move: MouseEvent) => {
        if (moved) return;
        if (Math.hypot(move.clientX - startX, move.clientY - startY) < 4) return;
        moved = true;
        // 锁定位置时只记录位移，不发起拖动：这样松手不会被当成点击而误恢复窗口
        if (locked) return;
        cleanup();
        void appWindow.startDragging();
      };
      const onUp = () => {
        cleanup();
        // 全程没位移就是一次点击：回到完整窗口
        if (!moved) toggleInputOnly();
      };
      inputOnlyGripCleanupRef.current = cleanup;
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    },
    [appWindow, toggleInputOnly],
  );
  const { activeAccountId, isAnonymous, displayTitle, anchorId, exit } = useLiveSession(roomId);
  const { audioRef, audio, captionsEnabled, captionModelId, playbackSession } = useLivePlayback(roomId);
  const [captionHost, setCaptionHost] = useState<HTMLDivElement | null>(null);
  const emotes = useLiveEmoticons(roomId, activeAccountId, emoticonPickerOpen);
  const { cachedEmotUrls, emoticonPackages } = emotes;
  const { send, sendEmoticon, sendGift, sending } = useDanmaku();

  const fontSize = useSettingsStore((s) => s.settings.appearance.fontSize);

  const opacity = useSettingsStore((s) => s.settings.appearance.opacity);
  // 弹幕窗外观：功能栏形态与收起条样式（旧数据缺字段时按默认）
  const danmakuWindow = useSettingsStore((s) => s.settings.appearance.danmakuWindow);
  const compactBar = (danmakuWindow?.functionBar ?? "pinned") === "compact";
  const isWideLayout = useMediaQuery(WIDE_LAYOUT_QUERY);
  const [activeRoomTab, setActiveRoomTab] = useState<LiveRoomTab>("danmaku");
  const askingAi = activeRoomTab === "ai";
  const [barMenuOpen, setBarMenuOpen] = useState(false);
  useEffect(() => { setBarMenuOpen(false); }, [roomId]);
  const liveMarker = useDanmakuStore((state) => state.liveMarkerTs);
  useLayoutEffect(() => {
    useAiQuestionStore.getState().reset(roomId);
  }, [roomId, liveMarker]);

  const changeRoomTab = (tab: LiveRoomTab) => {
    setActivePanel(null);
    setBarMenuOpen(false);
    setActiveRoomTab(tab);
  };

  // 直播与视频弹幕窗共用背景自适应配色和独立强调色。
  const appearanceStyle = useDanmakuWindowAppearance();

  // 窗口尺寸持久化已迁移到 Rust 侧（app_metadata 表）；清理旧版 localStorage 里的物理像素脏数据
  useEffect(() => {
    localStorage.removeItem("danmaku-window-width");
    localStorage.removeItem("danmaku-window-height");
  }, []);

  const {
    isRunning: autoSendRunning,
    lastSentMessage,
    lastError: autoSendError,
    lastIndex,
    sentCount,
    stopReason,
    start: startAutoSend,
    stop: stopAutoSend
  } = useAutoSend(roomId);

  const {
    isRunning: likeIsRunning,
    sentTotal: likeSentTotal,
    targetTotal: likeTargetTotal,
    lastError: likeError,
    stopReason: likeStopReason,
    start: startAutoLike,
    stop: stopAutoLike,
  } = useAutoLike(roomId);

  // 循环发送（文字/表情）或自动点赞任一在跑，入口闪电都保持点亮
  const autoLoopRunning = autoSendRunning || likeIsRunning;

  usePanelDismiss({
    open: activePanel !== null || barMenuOpen,
    onClose: () => {
      setActivePanel(null);
      setBarMenuOpen(false);
    },
    ignoreRef: panelIgnoreRefs,
  });

  const [sendError, setSendError] = useState<string | null>(null);
  const [sendErrorKey, setSendErrorKey] = useState(0);
  const [fullscreenInputActive, setFullscreenInputActive] = useState(false);
  const sendButton = useRef<HTMLButtonElement>(null);
  const fullscreenSessionKey = `${roomId ?? ""}:${activeAccountId ?? ""}`;

  const handleSend = async (draft = message) => {
    if (!roomId || !draft.trim()) return;
    const text = draft.trim().slice(0, 40);
    try {
      await send(roomId, text);
      recordSendHistory(roomId, text);
      setMessage((current) => current === draft ? "" : current);
      setSendError(null);
    } catch (error) {
      // 从 danmaku store 获取错误消息（useDanmaku 已经设置了）
      const storeError = useDanmakuStore.getState().lastError;
      setSendError(storeError ?? translate("liveWindow.sendFailed"));
      setSendErrorKey((k) => k + 1);
    }
  };

  const handleMention = useCallback((username: string) => {
    setMessage(`@${username} `);
  }, []);

  const handleSendText = useCallback(
    async (text: string) => {
      if (!roomId || !text.trim()) return;
      await send(roomId, text.trim().slice(0, 40));
    },
    [roomId, send]
  );

  const handleSendEmoticon = useCallback(
    async (emoticon: Emoticon) => {
      if (!roomId || !emoticon.emoticonUnique || (emoticon.perm ?? 1) === 0) return;

      await sendEmoticon(roomId, emoticon.emoticonUnique, serializeEmoticonOptions(emoticon));
      setActivePanel(null);
    },
    [roomId, sendEmoticon]
  );

  const bgAlpha = opacity / 100;
  // 仅输入框模式的描边强度跟背景不透明度反向联动：不透明度越高（窗口越实）描边越浅，
  // 越低（越透）描边越深。紧凑栏本身没有底色，描边是唯一的视觉边界，所以留 0.15 作为下限
  const inputOnlyRingAlpha = Math.round((0.15 + (1 - bgAlpha) * 0.3) * 100) / 100;

  return (
    <>
    {/* audio 元素通过 portal 挂载到 body，跨 dockPhase / 仅输入框模式切换时不会被 React 卸载，避免 mpegts 断流 */}
    {createPortal(<audio ref={audioRef} className="hidden" />, document.body)}
    {captionsEnabled && <LiveCaptions key={[roomId, captionModelId, playbackSession].join(":")} player={audioRef} target={captionHost} />}
    <DanmakuWindow
      className="danmaku-bg-main select-none"
      style={{ ...appearanceStyle, "--bg-a": bgAlpha } as React.CSSProperties}
      title={displayTitle ?? t("room", { id: roomId ?? "" })}
      exitLabel={t("exitRoom")}
      onExit={exit}
      inputOnly={{
        active: inputOnly,
        onToggle: toggleInputOnly,
        barStyle: appearanceStyle,
        renderBar: ({ locked }) => (
          <>
            {/* 紧凑栏没有底色，输入框只靠一圈中性浅灰描边划出边界；描边深浅由 --field-ring-a
                跟着「不透明度」设置走：设置越高（窗口越实）描边越浅，越低（越透）描边越深 */}
            {askingAi ? <AiQuestionInput key={roomId} roomId={roomId ?? 0} compact /> : (
              <DanmakuInput value={message} onChange={setMessage} onSend={(draft) => void handleSend(draft)} maxLength={40}
                history={sendHistoryItems}
                fullscreenSessionKey={fullscreenSessionKey} onFullscreenInputActiveChange={setFullscreenInputActive}
                aria-label={t("sendLive")} disabled={isAnonymous}
                style={{ "--field-ring-a": inputOnlyRingAlpha } as React.CSSProperties}
                className="min-w-0 flex-1 rounded bg-transparent px-2 py-1.5 text-sm outline-none ring-1 ring-inset ring-[rgb(148_163_184_/_var(--field-ring-a))] focus:ring-brand/70"
              />
            )}
            {/* 拖动 + 恢复完整窗口二合一：按住移动超过 4px 就走系统拖动，
                松手前没产生位移就算一次点击，回到完整窗口 */}
            <button
              type="button"
              onMouseDown={(event) => handleInputOnlyGrip(event, locked)}
              className="flex h-7 w-6 shrink-0 cursor-grab items-center justify-center rounded bg-black/5 text-ink-muted transition hover:bg-black/10 hover:text-ink active:cursor-grabbing dark:bg-white/10 dark:hover:bg-white/[0.18]"
              title={t(locked ? "restoreLockedHint" : "restoreDragHint")}
              aria-label={t("restoreWindow")}
            >
              {/* 必须是看得见的图标：紧凑栏没有底色，一根 25% 透明度的细竖条在桌面上等于隐形 */}
              <Expand className="h-3.5 w-3.5" />
            </button>
          </>
        ),
      }}
      switcher={<RoomSwitcher roomId={roomId} />}
      audio={{
        ...audio,
        tabs: (
          <>
            {roomId !== null && <LiveSnapshotButton key={roomId} roomId={roomId} />}
            {isWideLayout ? (
              <button
                type="button"
                aria-label={translate("liveWindow.aiTab")}
                aria-pressed={askingAi}
                onClick={() => changeRoomTab(askingAi ? "danmaku" : "ai")}
                className={`rounded px-2 py-1 text-xs ${askingAi ? "bg-brand/10 text-brand" : "text-ink-muted hover:bg-brand/10"}`}
                title={askingAi ? translate("liveWindow.aiBack") : translate("liveWindow.aiTitle")}
              >
                {translate("liveWindow.aiTab")}
              </button>
            ) : (
              <LiveRoomTabs activeTab={activeRoomTab} onChange={changeRoomTab} />
            )}
          </>
        ),
        status: <DanmakuStreamStatus roomId={roomId} showMessageCounts={isWideLayout} />,
      }}
      footer={askingAi ? <AiQuestionInput key={roomId} roomId={roomId ?? 0} /> : (
        /* 发送栏 */
        <div data-interactive="" className="danmaku-bg-panel relative px-3 py-2">
          {sendError && (
            <InlineMessage key={sendErrorKey} type="error" className="mb-2">{sendError}</InlineMessage>
          )}

          {/* 功能按钮行（compact 模式收纳进输入行左侧的 + 菜单） */}
          <div ref={inputBarRef} className={`${compactBar ? "hidden" : "mb-2 flex"} items-center gap-2`}>
            <button
              type="button"
              onClick={() => { if (!isAnonymous) togglePanel(PANEL.AUTO_SEND); }}
              disabled={isAnonymous}
              title={isAnonymous ? translate("liveWindow.anonymousUnavailable") : translate("liveWindow.autoSend")}
              className={`rounded inline-flex items-center p-1.5 text-xs transition ${
                isAnonymous ? "cursor-not-allowed opacity-40"
                  : autoLoopRunning ? "danmaku-btn-active text-brand"
                  : activePanel === PANEL.AUTO_SEND ? "bg-brand/10 text-brand"
                  : "danmaku-bg-bar text-ink-muted hover:bg-[#ebebeb] text-ink dark:hover:bg-white/[0.04]"
              }`}
            >
              <Zap className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => { if (!isAnonymous) togglePanel(PANEL.EMOTICON); }}
              disabled={isAnonymous}
              title={isAnonymous ? translate("liveWindow.anonymousUnavailable") : translate("liveWindow.emotes")}
              className={`rounded inline-flex items-center p-1.5 text-xs transition ${
                isAnonymous ? "cursor-not-allowed opacity-40"
                  : activePanel === PANEL.EMOTICON ? "bg-brand/10 text-brand"
                  : "danmaku-bg-bar text-ink-muted hover:bg-[#ebebeb] text-ink dark:hover:bg-white/[0.04]"
              }`}
            >
              <Smile className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => { if (!isAnonymous) togglePanel(PANEL.GIFT); }}
              disabled={isAnonymous}
              title={isAnonymous ? translate("liveWindow.anonymousUnavailable") : translate("liveWindow.sendGift")}
              className={`rounded inline-flex items-center p-1.5 text-xs transition ${
                isAnonymous ? "cursor-not-allowed opacity-40"
                  : activePanel === PANEL.GIFT ? "bg-brand/10 text-brand"
                  : "danmaku-bg-bar text-ink-muted hover:bg-[#ebebeb] text-ink dark:hover:bg-white/[0.04]"
              }`}
            >
              <Gift className="h-3.5 w-3.5" />
            </button>
            <AccountSwitcher viewingAccountId={activeAccountId} />
            <button
              type="button"
              onClick={() => togglePanel(PANEL.FILTER)}
              title={translate("liveWindow.filters")}
              className={`danmaku-bg-bar rounded inline-flex items-center p-1.5 text-xs transition ${
                activePanel === PANEL.FILTER ? "bg-brand/10 text-brand"
                  : "text-ink-muted hover:bg-[#ebebeb] text-ink dark:hover:bg-white/[0.04]"
              }`}
            >
              <ShieldBan className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => togglePanel(PANEL.SETTINGS)}
              title={translate("liveWindow.settings")}
              className={`danmaku-bg-bar rounded inline-flex items-center p-1.5 text-xs transition ${
                activePanel === PANEL.SETTINGS ? "bg-brand/10 text-brand"
                  : "text-ink-muted hover:bg-[#ebebeb] text-ink dark:hover:bg-white/[0.04]"
              }`}
            >
              <Settings className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => togglePanel(PANEL.SHORTCUTS)}
              title={translate("liveWindow.shortcuts")}
              className={`danmaku-bg-bar rounded inline-flex items-center p-1.5 text-xs transition ${
                activePanel === PANEL.SHORTCUTS ? "bg-brand/10 text-brand"
                  : "text-ink-muted hover:bg-[#ebebeb] text-ink dark:hover:bg-white/[0.04]"
              }`}
            >
              <Keyboard className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => togglePanel(PANEL.CLIPBOARD)}
              title={translate("liveWindow.quickMessages")}
              className={`danmaku-bg-bar rounded inline-flex items-center p-1.5 text-xs transition ${
                activePanel === PANEL.CLIPBOARD ? "bg-brand/10 text-brand"
                  : "text-ink-muted hover:bg-[#ebebeb] text-ink dark:hover:bg-white/[0.04]"
              }`}
            >
              <ClipboardList className="h-3.5 w-3.5" />
            </button>
          </div>

          {/* 弹幕输入行 */}
          <div className="danmaku-bg-bar danmaku-compose-field rounded flex items-center pr-1">
            {compactBar && (
              <div className="relative shrink-0">
                <button
                  type="button"
                  onClick={() => setBarMenuOpen((v) => !v)}
                  title={translate("liveWindow.more")}
                  aria-expanded={barMenuOpen}
                  className={`ml-1 flex h-7 w-7 items-center justify-center rounded transition ${
                    barMenuOpen ? "bg-brand/10 text-brand" : "text-ink-muted hover:bg-[#ebebeb] hover:text-ink dark:hover:bg-white/[0.06]"
                  }`}
                >
                  <Plus className={`h-4 w-4 transition-transform ${barMenuOpen ? "rotate-45" : ""}`} />
                </button>
                {barMenuOpen && (
                  <PanelShell
                    variant="menu"
                    hideHeader
                    ariaLabel={translate("liveWindow.more")}
                    className="absolute bottom-full left-0 z-30 mb-1"
                  >
                    <div className="flex items-center gap-1">
                      {[
                        { key: PANEL.AUTO_SEND, label: translate("liveWindow.autoSend"), Icon: Zap, disabled: isAnonymous },
                        { key: PANEL.EMOTICON, label: translate("liveWindow.emotes"), Icon: Smile, disabled: isAnonymous },
                        { key: PANEL.GIFT, label: translate("liveWindow.gifts"), Icon: Gift, disabled: isAnonymous },
                        { key: PANEL.FILTER, label: translate("liveWindow.filters"), Icon: ShieldBan, disabled: false },
                        { key: PANEL.SETTINGS, label: translate("liveWindow.settings"), Icon: Settings, disabled: false },
                        { key: PANEL.SHORTCUTS, label: translate("liveWindow.shortcuts"), Icon: Keyboard, disabled: false },
                        { key: PANEL.CLIPBOARD, label: translate("liveWindow.quickMessages"), Icon: ClipboardList, disabled: false },
                      ].map(({ key, label, Icon, disabled }) => (
                        <button
                          key={key}
                          type="button"
                          disabled={disabled}
                          title={label}
                          onClick={() => {
                            togglePanel(key);
                            setBarMenuOpen(false);
                          }}
                          className={`flex h-8 w-8 items-center justify-center rounded-md transition ${
                            disabled ? "cursor-not-allowed opacity-40"
                              : key === PANEL.AUTO_SEND && autoLoopRunning ? "danmaku-btn-active text-brand"
                              : activePanel === key ? "bg-brand/10 text-brand"
                              : "text-ink-muted hover:bg-[var(--panel-hover)] hover:text-ink"
                          }`}
                        >
                          <Icon className="h-4 w-4" />
                        </button>
                      ))}
                    </div>
                  </PanelShell>
                )}
              </div>
            )}
            <DanmakuInput multiline value={message} onChange={setMessage} onSend={(draft) => void handleSend(draft)} maxLength={40}
              history={sendHistoryItems}
              fullscreenSessionKey={fullscreenSessionKey} onFullscreenInputActiveChange={setFullscreenInputActive}
              fullscreenSubmit={{ button: sendButton, label: translate("liveWindow.send") }}
              aria-label={t("sendLive")} disabled={isAnonymous}
              placeholder={isAnonymous ? translate("liveWindow.anonymousCannotSend") : translate("liveWindow.input")}
              className={`min-h-[40px] flex-1 resize-none bg-transparent py-2.5 pl-3 pr-0 text-sm outline-none ${
                isAnonymous ? "cursor-not-allowed text-ink-muted placeholder:text-ink-muted" : "text-ink placeholder:text-ink-muted"
              }`}
              style={{ maxHeight: "120px" }}
            />
              <button
                ref={sendButton}
                onClick={() => { if (!fullscreenInputActive) void handleSend(); }}
                disabled={!roomId || sending || isAnonymous || (!fullscreenInputActive && !message.trim())}
                className={`m-1 flex h-8 w-8 shrink-0 items-center justify-center rounded transition ${
                  isAnonymous
                    ? "cursor-not-allowed text-ink-muted opacity-40"
                    : "text-brand hover:bg-brand/10 disabled:cursor-not-allowed disabled:opacity-60 dark:hover:bg-brand/10"
                }`}
                title={isAnonymous ? translate("liveWindow.anonymousUnavailable") : sending ? translate("liveWindow.sending") : translate("liveWindow.send")}
              >
                <Send className="h-4 w-4" />
              </button>
            </div>
          </div>
      )}
    >
      {(win) => (
      <>
      <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
      {/* 上方区域：宽度足够时弹幕/礼物左右并排；小窗单列 + 顶部按钮切换 */}
      <LiveRoomContent
        roomId={roomId ?? 0}
        fontSize={fontSize}
        cachedEmotUrls={cachedEmotUrls}
        onMention={handleMention}
        locked={win.locked}
        passthrough={win.passthrough}
        activeTab={activeRoomTab}
        overlay={captionsEnabled ? <div ref={setCaptionHost} className="contents" /> : null}
      />

      {/* 浮动面板（占据内容区底部，压缩上方列表；背景透明以复用窗口背景色与透明度） */}
      {activePanel && (
      <div ref={panelHostRef} className="relative z-20 w-full min-w-0 shrink-0">
        {settingsOpen && <LiveAppearancePanel audioPlaying={audio.playing} onClose={() => setActivePanel(null)} />}

        {filterOpen && (
          <FilterPanel onClose={() => setActivePanel(null)} />
        )}

        {emoticonPickerOpen && (
          <EmoticonPickerPanel
            roomId={roomId ?? 0}
            accountId={activeAccountId}
            loading={emotes.loading}
            error={emotes.error}
            packages={emoticonPackages}
            activePkgKey={emotes.activePkgKey}
            sending={sending}
            favoriteUniques={emotes.favoriteUniques}
            hasCustomOrder={emotes.hasCustomOrder}
            onClose={() => setActivePanel(null)}
            onReload={emotes.reload}
            onSelectPackage={emotes.selectPackage}
            onSelectEmoticon={(emoticon) => void handleSendEmoticon(emoticon)}
            onToggleFavorite={(emoticon) => void emotes.toggleFavorite(emoticon)}
            onReorderPackages={emotes.reorderPackages}
            onResetPackageOrder={emotes.resetPackageOrder}
          />
        )}

        {giftPanelOpen && (
          <GiftPanel
            roomId={roomId ?? 0}
            ruid={anchorId}
            onSend={(giftId, giftNum, options) =>
              sendGift(roomId ?? 0, anchorId, giftId, giftNum, options)
            }
            onClose={() => setActivePanel(null)}
          />
        )}

        {autoSendOpen && (
          <AutoSendPanel
            isRunning={autoSendRunning}
            lastSentMessage={lastSentMessage}
            lastIndex={lastIndex}
            sentCount={sentCount}
            stopReason={stopReason}
            error={autoSendError}
            emoticonPackages={emoticonPackages}
            onStart={startAutoSend}
            onStop={() => void stopAutoSend()}
            like={{
              anchorId,
              isRunning: likeIsRunning,
              sentTotal: likeSentTotal,
              targetTotal: likeTargetTotal,
              error: likeError,
              stopReason: likeStopReason,
              onStart: (target, batch, interval) => startAutoLike(anchorId, target, batch, interval),
              onStop: () => void stopAutoLike(),
            }}
            onClose={() => setActivePanel(null)}
          />
        )}

        {shortcutsOpen && (
          <ShortcutsPanel onClose={() => setActivePanel(null)} />
        )}

        {clipboardOpen && (
          <MessageClipboardPanel
            onClose={() => setActivePanel(null)}
            onLoad={(content) => {
              setMessage(content);
              setActivePanel(null);
            }}
          />
        )}
      </div>
      )}
      </div>
      </>
      )}
    </DanmakuWindow>
    </>
  );
}
