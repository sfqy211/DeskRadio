import { memo, useMemo, useState } from "react";
import { useTranslation } from "@/i18n";
import { VirtualMessageList, type MessageListCommonProps } from "@/components/danmaku/VirtualMessageList";
import { useDanmakuStore } from "@/stores/danmaku-store";

export interface GiftFilterState {
  showGift: boolean;
  showSuperChat: boolean;
  showGuard: boolean;
  batteryFilter: number;
}

export interface GiftColumnProps extends MessageListCommonProps {
  filter: GiftFilterState;
  onFilterChange: (next: GiftFilterState) => void;
}

/**
 * 礼物栏：自带筛选条 + 虚拟列表。只订阅礼物数组，
 * 普通弹幕/活动消息到达不会触发本栏重渲染或重测行高。
 */
export const GiftColumn = memo(function GiftColumn({
  fontSize,
  cachedEmotUrls,
  onMention,
  onBlankMouseDown,
  scrollResetKey,
  suppressResizeUntilRef,
  filter,
  onFilterChange,
}: GiftColumnProps) {
  const { t: translate } = useTranslation("desktop");
  const storeGiftMessages = useDanmakuStore((state) => state.giftMessages);
  const droppedGift = useDanmakuStore((state) => state.droppedGift);
  const [batteryInput, setBatteryInput] = useState("");
  const [showBatteryFilter, setShowBatteryFilter] = useState(false);

  const giftMessages = useMemo(() => storeGiftMessages.filter((m) => {
    const isGiftType = (m.type === "gift" && filter.showGift) ||
      (m.type === "superChat" && filter.showSuperChat) ||
      (m.type === "guard" && filter.showGuard);
    if (!isGiftType) return false;
    if (filter.batteryFilter > 0) {
      // 电池筛选：10 电池 = 1 元。礼物 price 单位是金瓜子（1元=1000金瓜子），
      // SC 的 price 是人民币直传，两者口径不同需分开折算
      const yuan =
        m.type === "superChat" ? (m.price ?? 0) : ((m.price ?? 0) / 1000);
      return yuan * 10 >= filter.batteryFilter;
    }
    return true;
  }), [storeGiftMessages, filter]);

  return (
    <div className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <div data-interactive="" className="flex shrink-0 items-center gap-1 px-2.5 py-1">
        {showBatteryFilter ? (
          <div className="flex w-full items-center gap-1">
            <span className="shrink-0 text-xs text-ink-muted">{translate("liveWindow.batteryMinimum")}</span>
            <input
              type="number"
              min={0}
              step={1}
              value={batteryInput}
              onChange={(e) => setBatteryInput(e.target.value.replace(/\D/g, ""))}
              placeholder="0"
              className="h-5 min-w-0 flex-1 appearance-none rounded border border-neutral-200 bg-[#f8f8f8] px-1.5 text-xs text-ink-muted outline-none focus:ring-2 focus:ring-brand/30 dark:border-neutral-700 dark:bg-[#1a1c24] text-ink"
            />
            <button
              type="button"
              onClick={() => {
                const val = Math.max(0, Math.floor(Number(batteryInput) || 0));
                onFilterChange({ ...filter, batteryFilter: val });
                setShowBatteryFilter(false);
              }}
              className="shrink-0 rounded px-1.5 py-0.5 text-xs text-brand transition hover:bg-brand/10"
            >
              {translate("liveWindow.confirm")}
            </button>
            <button
              type="button"
              onClick={() => {
                onFilterChange({ ...filter, batteryFilter: 0 });
                setBatteryInput("");
                setShowBatteryFilter(false);
              }}
              className="shrink-0 rounded px-1.5 py-0.5 text-xs text-ink-muted transition hover:bg-[#ebebeb] dark:hover:bg-white/[0.04]"
            >
              {translate("liveWindow.cancel")}
            </button>
          </div>
        ) : (
          <>
            <button
              type="button"
              onClick={() => onFilterChange({ ...filter, showGift: !filter.showGift })}
              className={`rounded px-1.5 py-0.5 text-xs transition ${filter.showGift ? "bg-brand/10 text-brand" : "text-ink-muted"} hover:bg-[#ebebeb] dark:hover:bg-white/[0.04]`}
            >
              {translate("liveWindow.giftFilter")}
            </button>
            <button
              type="button"
              onClick={() => onFilterChange({ ...filter, showGuard: !filter.showGuard })}
              className={`rounded px-1.5 py-0.5 text-xs transition ${filter.showGuard ? "bg-brand/10 text-brand" : "text-ink-muted"} hover:bg-[#ebebeb] dark:hover:bg-white/[0.04]`}
            >
              {translate("liveWindow.guardFilter")}
            </button>
            <button
              type="button"
              onClick={() => onFilterChange({ ...filter, showSuperChat: !filter.showSuperChat })}
              className={`rounded px-1.5 py-0.5 text-xs transition ${filter.showSuperChat ? "bg-brand/10 text-brand" : "text-ink-muted"} hover:bg-[#ebebeb] dark:hover:bg-white/[0.04]`}
            >
              {translate("liveWindow.superChat")}
            </button>
            <button
              type="button"
              onClick={() => setShowBatteryFilter(true)}
              className={`ml-auto inline-flex items-center gap-0.5 rounded px-1.5 py-0.5 text-xs transition ${filter.batteryFilter > 0 ? "bg-brand/10 text-brand" : "text-ink-muted"} hover:bg-[#ebebeb] dark:hover:bg-white/[0.04]`}
              title={translate("liveWindow.filterByPrice")}
            >
              {translate("liveWindow.priceFilter")}
            </button>
          </>
        )}
      </div>
      <VirtualMessageList
        messages={giftMessages}
        dropped={droppedGift}
        fontSize={fontSize}
        cachedEmotUrls={cachedEmotUrls}
        onMention={onMention}
        emptyText={translate("liveWindow.noGifts")}
        scrollClassName="pt-2.5 pr-2.5 pb-1 pl-1"
        scrollResetKey={scrollResetKey}
        suppressResizeUntilRef={suppressResizeUntilRef}
        onBlankMouseDown={onBlankMouseDown}
      />
    </div>
  );
});
