import { memo, useMemo } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  MessageItemView,
  type DanmakuMessageItemProps,
} from "@/components/danmaku/MessageItemView";
import { ProxiedImage } from "@/components/ui/ProxiedImage";
import { useDanmakuStore } from "@/stores/danmaku-store";
import { useSettingsStore } from "@/stores/settings-store";
import { useTranslation } from "@/i18n";

function blockUser(uid: number, username: string) {
  const { patchSettings, settings } = useSettingsStore.getState();
  const currentFilter = settings.filter;
  if (currentFilter.blockedUsers.some((user) => user.uid === uid)) return;

  const blockedUsers = [...currentFilter.blockedUsers, { uid, username }];
  patchSettings({ filter: { ...currentFilter, blockedUsers } });
  useDanmakuStore.getState().setBlockFilter(blockedUsers, currentFilter.blockedKeywords);
  void useSettingsStore.getState().saveSettings();
}

type ClientMessageProps = Pick<
  DanmakuMessageItemProps,
  "item" | "fontSize" | "cachedEmotUrls" | "onMention"
>;

/**
 * 弹幕窗跟随观众本机时区显示时刻。
 *
 * 共享组件为归档场景把默认时区固定成 `Asia/Shanghai`；客户端是实时观看，
 * 时刻应当与本机时钟一致，所以这里显式传入浏览器解析出的 IANA 时区。
 * 解析失败（极老的内核）返回 undefined，交给共享组件回退到归档时区。
 */
function resolveLocalTimeZone(): string | undefined {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || undefined;
  } catch {
    return undefined;
  }
}

const LOCAL_TIME_ZONE = resolveLocalTimeZone();

export const DanmakuMessageItem = memo(function DanmakuMessageItem(props: ClientMessageProps) {
  const { t } = useTranslation("desktop");
  const showMedal = useSettingsStore((state) => state.settings.appearance.showMedal);
  const badgeStyle = useSettingsStore((state) => state.settings.appearance.badgeStyle ?? "light");
  const hideGloryLevel = useSettingsStore((state) => state.settings.appearance.hideGloryLevel);
  const hideFanMedal = useSettingsStore((state) => state.settings.appearance.hideFanMedal);
  const hideAdminBadge = useSettingsStore((state) => state.settings.appearance.hideAdminBadge);
  const hideUserIdColor = useSettingsStore((state) => state.settings.appearance.hideUserIdColor);
  const hideUsername = useSettingsStore((state) => state.settings.appearance.hideUsername);
  const hideContributionRank = useSettingsStore((state) => state.settings.appearance.hideContributionRank);
  const hideBubbleColor = useSettingsStore((state) => state.settings.appearance.hideBubbleColor);
  const emoticonStyle = useSettingsStore((state) => state.settings.appearance.emoticonStyle);
  const emoticonSize = useSettingsStore((state) => state.settings.appearance.emoticonSize);
  const plainPriceMessages = useSettingsStore((state) => state.settings.appearance.plainPriceMessages);
  const priceColors = useSettingsStore((state) => state.settings.appearance.priceColors);
  const appearance = useMemo(() => ({
    showMedal, badgeStyle, hideGloryLevel, hideFanMedal, hideAdminBadge, hideUserIdColor,
    hideUsername, hideContributionRank, hideBubbleColor, emoticonStyle, emoticonSize,
    plainPriceMessages, priceColors,
  }), [
    showMedal, badgeStyle, hideGloryLevel, hideFanMedal, hideAdminBadge, hideUserIdColor,
    hideUsername, hideContributionRank, hideBubbleColor, emoticonStyle, emoticonSize,
    plainPriceMessages, priceColors,
  ]);

  const labels = useMemo(() => ({
    contextMenu: t("message.contextMenu"),
    copyUsername: t("message.copyUsername"),
    copyContent: t("message.copyContent"),
    blockUser: t("message.blockUser"),
    openProfile: t("message.openProfile"),
    moderator: t("message.moderator"),
    contributionRank: (rank: number) => t("message.contributionRank", { rank }),
    wealthLevel: (level: number) => t("message.wealthLevel", { level }),
  }), [t]);
  const item = props.item.type === "live" || props.item.type === "preparing"
    ? { ...props.item, content: t(props.item.type === "live" ? "message.live" : "message.preparing") }
    : props.item;

  return (
    <MessageItemView
      {...props}
      item={item}
      labels={labels}
      appearance={appearance}
      imageComponent={ProxiedImage}
      timeZone={LOCAL_TIME_ZONE}
      onBlockUser={blockUser}
      onOpenUrl={openUrl}
    />
  );
});
