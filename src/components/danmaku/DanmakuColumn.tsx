import { memo, useCallback, useMemo, useRef } from "react";
import { useTranslation } from "@/i18n";
import { DanmakuMessageItem } from "@/components/danmaku/DanmakuMessageItem";
import { ActivityActionIcon, describeActivity } from "@/components/danmaku/ActivityActionIcon";
import { VirtualMessageList, type MessageListCommonProps } from "@/components/danmaku/VirtualMessageList";
import { useDividerDrag } from "@/hooks/useDividerDrag";
import { useDanmakuStore } from "@/stores/danmaku-store";
import { useSettingsStore } from "@/stores/settings-store";

const DANMAKU_LIST_CLASS = "px-2.5 py-1";

/** 弹幕栏本体：只订阅弹幕数组与裁剪计数 */
const DanmakuStreamList = memo(function DanmakuStreamList(props: MessageListCommonProps) {
  const { t } = useTranslation("danmaku");
  const messages = useDanmakuStore((state) => state.danmakuMessages);
  const dropped = useDanmakuStore((state) => state.droppedDanmaku);
  return (
    <VirtualMessageList
      {...props}
      messages={messages}
      dropped={dropped}
      emptyText={t("noMessages")}
      scrollClassName={DANMAKU_LIST_CLASS}
      disableBlankContextMenu
    />
  );
});

/** 活动栏「最新一行」形态：只订阅活动数组与过滤设置 */
const ActivityLatestContent = memo(function ActivityLatestContent(props: MessageListCommonProps) {
  const { t: translate } = useTranslation("desktop");
  const raw = useDanmakuStore((state) => state.activityMessages);
  const filter = useSettingsStore((state) => state.settings.appearance.activityFilter);
  const latest = useMemo(() => {
    for (let index = raw.length - 1; index >= 0; index -= 1) {
      const item = raw[index];
      if (filter === "all" || (filter === "entry" ? item.type === "entry" : item.type === "like")) {
        return item;
      }
    }
    return null;
  }, [raw, filter]);

  return (
    <div
      className="danmaku-activity-latest flex w-full items-center overflow-hidden px-2.5 py-1"
      onMouseDown={props.onBlankMouseDown}
      onContextMenu={(event) => {
        if (!import.meta.env.DEV && event.target === event.currentTarget) event.preventDefault();
      }}
    >
      {latest ? (
        <div
          className="flex min-w-0 flex-1 items-center gap-1.5 pointer-events-none"
          title={describeActivity(latest)}
        >
          <ActivityActionIcon item={latest} />
          <div className="min-w-0 flex-1">
            <DanmakuMessageItem
              item={latest}
              fontSize={props.fontSize}
              cachedEmotUrls={props.cachedEmotUrls}
              onMention={props.onMention}
            />
          </div>
        </div>
      ) : (
        <span className="text-xs text-ink-muted select-none pointer-events-none">
          {translate("liveWindow.noActivity")}
        </span>
      )}
    </div>
  );
});

/** 活动栏「可滚动」形态：过滤按钮 + 虚拟列表 */
const ActivityScrollContent = memo(function ActivityScrollContent(props: MessageListCommonProps) {
  const { t: translate } = useTranslation("desktop");
  const raw = useDanmakuStore((state) => state.activityMessages);
  const dropped = useDanmakuStore((state) => state.droppedActivity);
  const appearance = useSettingsStore((state) => state.settings.appearance);
  const patchSettings = useSettingsStore((state) => state.patchSettings);
  const saveSettings = useSettingsStore((state) => state.saveSettings);
  const filter = appearance.activityFilter;

  const messages = useMemo(
    () => (filter === "all" ? raw : raw.filter((m) => (filter === "entry" ? m.type === "entry" : m.type === "like"))),
    [raw, filter],
  );

  const setFilter = useCallback(
    (value: typeof filter) => {
      patchSettings({ appearance: { ...appearance, activityFilter: value } });
      void saveSettings();
    },
    [appearance, patchSettings, saveSettings],
  );

  return (
    <>
      {/* 内容过滤 — 与礼物栏过滤按钮同款式、同位置（栏内顶部左侧） */}
      <div data-interactive="" className="flex shrink-0 items-center gap-1 px-2.5 py-1">
        {([
          ["all", translate("liveWindow.all")],
          ["entry", translate("liveWindow.entries")],
          ["like", translate("liveWindow.likes")],
        ] as const).map(([value, label]) => (
          <button
            key={value}
            type="button"
            onClick={() => setFilter(value)}
            className={`rounded px-1.5 py-0.5 text-xs transition ${
              filter === value
                ? "bg-brand/10 text-brand"
                : "text-ink-muted"
            } hover:bg-[#ebebeb] dark:hover:bg-white/[0.04]`}
          >
            {label}
          </button>
        ))}
      </div>
      <VirtualMessageList
        {...props}
        messages={messages}
        dropped={dropped}
        emptyText={translate("liveWindow.noActivity")}
        scrollClassName={`${DANMAKU_LIST_CLASS} danmaku-activity-scroll`}
        activityIcons
        disableBlankContextMenu
      />
    </>
  );
});

/**
 * 弹幕主列：弹幕列表 + 活动栏（沿用「可拖拽 / 最新一行 / 隐藏」三态设置）。
 * 礼物消息只在礼物列里变化，不会触发这里重渲染。
 */
export const DanmakuColumn = memo(function DanmakuColumn(props: MessageListCommonProps) {
  const activityBarMode = useSettingsStore((state) => state.settings.appearance.activityBarMode);
  const containerRef = useRef<HTMLDivElement | null>(null);
  // 第二分割栏：弹幕栏 / 活动栏 的比例（容器为整列）
  const {
    ratio: activityRatio,
    setRatio: setActivityRatio,
    onDividerPointerDown: onActivityDividerPointerDown,
    resetDivider: resetActivityDivider,
  } = useDividerDrag(containerRef, {
    storageKey: "activity-divider-ratio",
    defaultRatio: 0.94,
  });

  return (
    <div ref={containerRef} className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <div
        className="relative flex min-h-0 flex-col overflow-hidden"
        style={{ flex: activityBarMode === "scroll" ? activityRatio : 1 }}
      >
        <DanmakuStreamList {...props} />
      </div>

      {/* 第二分割栏（弹幕栏 / 活动栏）— 仅滚动模式渲染 */}
      {activityBarMode === "scroll" && (
        <div
          data-interactive=""
          role="separator"
          aria-orientation="horizontal"
          aria-valuenow={Math.round(activityRatio * 100)}
          aria-valuemin={0}
          aria-valuemax={100}
          tabIndex={0}
          onPointerDown={onActivityDividerPointerDown}
          onDoubleClick={resetActivityDivider}
          onKeyDown={(e) => {
            if (e.key === "ArrowUp") {
              e.preventDefault();
              setActivityRatio((r: number) => Math.min(1, r + 0.05));
            } else if (e.key === "ArrowDown") {
              e.preventDefault();
              setActivityRatio((r: number) => Math.max(0, r - 0.05));
            }
          }}
          className="group flex h-2 shrink-0 cursor-row-resize items-center justify-center focus-visible:outline focus-visible:outline-2 focus-visible:outline-brand"
        >
          <div className="h-px w-full bg-subtle transition-all group-hover:h-0.5 group-hover:bg-brand/50 dark:bg-white/[0.08] dark:group-hover:bg-brand/35" />
        </div>
      )}

      {/* 活动栏（进场/点赞）— 三态：scroll 可拖拽滚动 / latest 单行 / hidden 隐藏 */}
      {activityBarMode !== "hidden" && (
        <div
          className="relative flex shrink-0 flex-col overflow-hidden"
          style={
            activityBarMode === "latest"
              ? { minHeight: 32 }
              : { flex: 1 - activityRatio, minHeight: 0 }
          }
        >
          {activityBarMode === "latest" ? (
            <ActivityLatestContent {...props} />
          ) : (
            <ActivityScrollContent {...props} />
          )}
        </div>
      )}
    </div>
  );
});
