import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent as ReactMouseEvent,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { createPortal } from "react-dom";
import {
  AtSign,
  Clock,
  Copy,
  ExternalLink,
  ShieldBan,
  ShieldCheck,
  User,
} from "lucide-react";
import { GloryLevelBadge, LightMedalBadge, type BadgeStyle } from "@/components/danmaku/Badges";
import {
  ARCHIVE_TIME_ZONE,
  DanmakuImage,
  InlineEmotText,
  MedalBadge as ClassicMedalBadge,
  formatDateTime,
  formatMessagePrice,
  formatTimestamp,
  isEmoticonOnlyContent,
  parseBubbleColor,
  resolveMessageAccent,
  type DanmakuImageOptions,
  type DanmakuMessage,
  type EmoticonStyle,
  type PriceColors,
} from "@danmaku-kit/ui";

/** 本地消息渲染组件：沿用共享组件能力，但按客户端布局调整了徽章顺序、
 *  并把房管标识换成盾牌图标（见 JSX 中 wealth → medal → username → rank/admin → body）。 */
function resolveEmoticonIdentity(source?: {
  emoticonId?: number;
  emoticon_id?: number;
  emoticonUnique?: string;
  emoticon_unique?: string;
}): { emoticonId?: number; emoticonUnique?: string } {
  if (!source) return {};
  return {
    emoticonId: source.emoticonId ?? source.emoticon_id,
    emoticonUnique: source.emoticonUnique ?? source.emoticon_unique,
  };
}

export interface DanmakuMessageAppearance {
  showMedal?: boolean;
  badgeStyle?: BadgeStyle;
  hideGloryLevel?: boolean;
  hideFanMedal?: boolean;
  hideAdminBadge?: boolean;
  hideUserIdColor?: boolean;
  hideUsername?: boolean;
  hideContributionRank?: boolean;
  hideBubbleColor?: boolean;
  emoticonStyle?: EmoticonStyle;
  /** 行内表情图片相对字号的高度百分比（100 = 与文字等高） */
  emoticonSize?: number;
  plainPriceMessages?: boolean;
  priceColors?: Partial<PriceColors>;
}

export interface DanmakuMessageActions {
  onMention?: (username: string) => void;
  onBlockUser?: (uid: number, username: string) => void;
  onOpenUrl?: (url: string) => void | Promise<void>;
  onCopy?: (text: string) => void | Promise<void>;
}

export interface DanmakuMessageLabels {
  contextMenu: string;
  copyUsername: string;
  copyContent: string;
  blockUser: string;
  openProfile: string;
  moderator: string;
  contributionRank: (rank: number) => string;
  wealthLevel: (level: number) => string;
}

const defaultLabels: DanmakuMessageLabels = {
  contextMenu: "弹幕操作",
  copyUsername: "复制昵称",
  copyContent: "复制内容",
  blockUser: "屏蔽此用户",
  openProfile: "打开主页",
  moderator: "房",
  contributionRank: (rank) => `榜${rank}`,
  wealthLevel: (level) => `荣耀等级 ${level}`,
};

export interface DanmakuMessageItemProps
  extends DanmakuImageOptions,
    DanmakuMessageActions {
  item: DanmakuMessage;
  fontSize?: number;
  cachedEmotUrls?: ReadonlySet<string>;
  appearance?: DanmakuMessageAppearance;
  labels?: Partial<DanmakuMessageLabels>;
  /** 缺省时跟随调用方的 .dark 主题。 */
  theme?: "light" | "dark";
  /**
   * 时间显示时区（IANA 名称），默认 `Asia/Shanghai`。
   *
   * 归档场景固定北京时间：不传（或传 `undefined`）时按上海时区显示，
   * 否则同一场直播在不同观众的本地时区下会变成不同时刻；显式传入其他时区
   * （如 `UTC`、`America/New_York`）即可自定义，非法值回退到归档时区。
   */
  timeZone?: string;
}

function getMessageTextClass(type: string): string {
  // 礼物/舰长文字本身不再整段染金色：金额在胶囊里，礼物名单独强调，
  // 通体金黄在深色弹幕窗里反而糊成一片。保留兜底给未预期的类型。
  if (type === "entry") {
    return "danmaku-body danmaku-body-entry";
  }

  return "danmaku-body";
}

function getGuardUsernameClass(guardLevel?: number): string {
  switch (guardLevel) {
    case 1: // 总督 Governor
      return "danmaku-username-governor";
    case 2: // 提督 Admiral
      return "danmaku-username-admiral";
    case 3: // 舰长 Captain
      return "danmaku-username-captain";
    default:
      return "danmaku-username-default";
  }
}

function getBigEmoticonSize(
  emoticon: DanmakuMessage["emoticonOptions"],
  height: number,
) {
  // 高度统一由「表情大小」相对弹幕字号决定；宽度按 B 站原始宽高比还原
  const sourceWidth = emoticon?.width ?? 0;
  const sourceHeight = emoticon?.height ?? 0;
  const ratio = sourceWidth > 0 && sourceHeight > 0 ? sourceWidth / sourceHeight : 1;
  const resolvedHeight = Math.max(1, Math.round(height));
  return {
    width: Math.max(1, Math.round(resolvedHeight * ratio)),
    height: resolvedHeight,
  };
}

function ContextMenu({
  item,
  x,
  y,
  onClose,
  onMention,
  onBlockUser,
  onOpenUrl,
  onCopy,
  theme,
  labels,
  timeZone,
}: {
  item: DanmakuMessage;
  x: number;
  y: number;
  onClose: (restoreFocus?: boolean) => void;
  theme?: "light" | "dark";
  labels?: Partial<DanmakuMessageLabels>;
  timeZone: string;
} & DanmakuMessageActions) {
  const menuNodeRef = useRef<HTMLDivElement | null>(null);

  // 定位、显示和聚焦在同一布局阶段完成。
  useLayoutEffect(() => {
    const node = menuNodeRef.current;
    if (!node) return;
    const rect = node.getBoundingClientRect();
    const vw = document.documentElement.clientWidth || window.innerWidth;
    const vh = document.documentElement.clientHeight || window.innerHeight;
    const margin = 8;

    // 水平：右侧空间不足则向左翻转
    let left = x;
    if (x + rect.width + margin > vw) {
      left = x - rect.width;
    }
    left = Math.max(margin, Math.min(left, vw - rect.width - margin));

    // 垂直：下方空间不足则向上翻转
    let top = y;
    if (y + rect.height + margin > vh) {
      top = y - rect.height;
    }
    top = Math.max(margin, Math.min(top, vh - rect.height - margin));

    node.style.left = `${left}px`;
    node.style.top = `${top}px`;
    node.style.visibility = "visible";
    node
      .querySelector<HTMLButtonElement>('button[role="menuitem"]')
      ?.focus({ preventScroll: true });
  }, [x, y]);

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (
        menuNodeRef.current &&
        !menuNodeRef.current.contains(e.target as Node)
      ) {
        onClose();
      }
    };
    document.addEventListener("mousedown", handleClickOutside);
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose(true);
        return;
      }
      if (event.key === "Tab") {
        onClose();
        return;
      }
      const menu = menuNodeRef.current;
      if (!menu?.contains(document.activeElement)) return;
      const buttons = Array.from(
        menu.querySelectorAll<HTMLButtonElement>('button[role="menuitem"]'),
      );
      const current = buttons.findIndex(
        (button) => button === document.activeElement,
      );
      let next = current;
      switch (event.key) {
        case "ArrowDown":
          next = (current + 1) % buttons.length;
          break;
        case "ArrowUp":
          next = (current - 1 + buttons.length) % buttons.length;
          break;
        case "Home":
          next = 0;
          break;
        case "End":
          next = buttons.length - 1;
          break;
        default:
          return;
      }
      event.preventDefault();
      buttons[next]?.focus();
    };
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handleClickOutside);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [onClose]);

  const copyToClipboard = useCallback(
    async (text: string) => {
      if (onCopy) {
        await onCopy(text);
        onClose();
        return;
      }
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        // fallback
        const textarea = document.createElement("textarea");
        textarea.value = text;
        document.body.appendChild(textarea);
        textarea.select();
        document.execCommand("copy");
        document.body.removeChild(textarea);
      }
      onClose();
    },
    [onClose, onCopy],
  );

  const openHomepage = useCallback(() => {
    if (item.uid) {
      const url = `https://space.bilibili.com/${item.uid}`;
      if (onOpenUrl) void onOpenUrl(url);
      else window.open(url, "_blank", "noopener,noreferrer");
    }
    onClose();
  }, [item.uid, onClose, onOpenUrl]);

  const handleBlockUser = useCallback(() => {
    if (item.uid) onBlockUser?.(item.uid, item.username);
    onClose();
  }, [item.uid, item.username, onClose, onBlockUser]);

  const handleMention = useCallback(() => {
    if (onMention) {
      onMention(item.username);
    }
    onClose();
  }, [item.username, onMention, onClose]);

  return (
    <div
      data-interactive=""
      data-theme={theme}
      role="menu"
      aria-label={labels?.contextMenu ?? defaultLabels.contextMenu}
      ref={menuNodeRef}
      className="danmaku-context-menu"
      style={{ left: x, top: y, visibility: "hidden" }}
    >
      {onMention && item.type === "danmaku" && (
        <button
          type="button"
          role="menuitem"
          onClick={handleMention}
          className="danmaku-context-action"
        >
          <AtSign className="danmaku-context-icon" />
          <span className="danmaku-context-label">{item.username}</span>
        </button>
      )}
      <button
        type="button"
        role="menuitem"
        onClick={() => void copyToClipboard(item.username)}
        className="danmaku-context-action"
      >
        <User className="danmaku-context-icon" />
        <span className="danmaku-context-label">{labels?.copyUsername ?? defaultLabels.copyUsername}</span>
      </button>
      {item.content && (
        <button
          type="button"
          role="menuitem"
          onClick={() => void copyToClipboard(item.content)}
          className="danmaku-context-action"
        >
          <Copy className="danmaku-context-icon" />
          <span className="danmaku-context-label">{labels?.copyContent ?? defaultLabels.copyContent}</span>
        </button>
      )}
      {item.uid !== undefined && item.uid > 0 && (
        <>
          {onBlockUser && (
            <button
              type="button"
              role="menuitem"
              onClick={handleBlockUser}
              className="danmaku-context-action"
            >
              <ShieldBan className="danmaku-context-icon" />
              <span className="danmaku-context-label">{labels?.blockUser ?? defaultLabels.blockUser}</span>
            </button>
          )}
          <button
            type="button"
            role="menuitem"
            onClick={openHomepage}
            className="danmaku-context-action"
          >
            <ExternalLink className="danmaku-context-icon" />
            <span className="danmaku-context-label">{labels?.openProfile ?? defaultLabels.openProfile}</span>
          </button>
        </>
      )}
      {/* 时间只在右键时展示：行内常驻时间会挤占窄弹幕窗的正文宽度 */}
      {item.timestamp > 0 && (
        <>
          <div className="danmaku-context-divider" />
          <div className="danmaku-context-time">
            <Clock className="danmaku-context-icon" />
            <span className="danmaku-time-value">
              {formatDateTime(item.timestamp, timeZone)}
            </span>
          </div>
        </>
      )}
    </div>
  );
}

// memo：分割栏拖动/新消息到达引发的重渲染中，props 未变的行直接跳过
export const MessageItemView = memo(function MessageItemView({
  item,
  fontSize = 14,
  cachedEmotUrls,
  onMention,
  onBlockUser,
  onOpenUrl,
  onCopy,
  appearance = {},
  theme,
  labels,
  timeZone = ARCHIVE_TIME_ZONE,
  imageComponent: Image = DanmakuImage,
  resolveImageUrl,
}: DanmakuMessageItemProps) {
  const {
    showMedal = true,
    badgeStyle = "classic",
    hideGloryLevel = false,
    hideFanMedal = false,
    hideAdminBadge = false,
    hideUserIdColor = false,
    hideUsername = false,
    hideContributionRank = false,
    emoticonStyle = "image",
    emoticonSize = 150,
    plainPriceMessages = false,
    hideBubbleColor = false,
    priceColors,
  } = appearance;
  const scale = fontSize / 14;
  // 行内统一基准高度：荣耀等级图标、粉丝牌、昵称与表情 100% 都取这个高度
  // （14px 字号下 18px），由 CSS 变量共享给本地样式覆盖共享组件。
  const metaHeight = Math.round(18 * scale);
  // 表情图片高度统一按行内基准高度等比缩放：100% = 荣耀等级/粉丝牌等高，
  // 150% 约为 2 倍字号，接近旧版行内表情的观感。
  // 行内表情由共享组件写死像素宽高，这里通过 CSS 变量覆盖；大表情直接按同一高度计算。
  const emoticonScalePercent = Math.min(250, Math.max(100, emoticonSize));
  const emoticonHeight = Math.round((metaHeight * emoticonScalePercent) / 100 * 10) / 10;
  const bigEmoticonSize =
    item.type === "danmaku" &&
    item.dmType === 1 &&
    item.emoticonOptions &&
    emoticonStyle === "image"
      ? getBigEmoticonSize(item.emoticonOptions, emoticonHeight)
      : null;
  // alt 也使用归一化后的身份：归档里大表情只有 snake_case 的 emoticon_unique
  const bigEmoticonUnique = resolveEmoticonIdentity(
    item.emoticonOptions,
  ).emoticonUnique;

  // 大表情是否在已加载的表情包中（优先本地缓存）
  const bigEmotPersistent =
    bigEmoticonSize && item.emoticonOptions?.url
      ? (cachedEmotUrls?.has(item.emoticonOptions.url) ?? false)
      : false;

  // 醒目留言/礼物/舰长共用一套金额胶囊与强调色，颜色来自外观设置里的档位配色；
  // 用户勾选「与普通弹幕一致」后去掉彩色胶囊与着色，金额仍以普通文字显示
  const accent = plainPriceMessages
    ? undefined
    : resolveMessageAccent(item, priceColors);
  const priceChip = formatMessagePrice(item);

  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
  } | null>(null);
  const contentRef = useRef<HTMLSpanElement | null>(null);

  // 气泡聊天皮肤：颜色随 DANMU_MSG 的 info[0][11] 一起下发，只有普通文本弹幕参与
  // （礼物/SC/舰长已有自己的金额胶囊与强调色，再套气泡会打架）
  const bubble =
    item.type === "danmaku" && !accent && !hideBubbleColor
      ? parseBubbleColor(item.bubbleColor)
      : undefined;
  const bubbleStyle = bubble
    ? ({
        "--bubble-start": bubble.start,
        "--bubble-end": bubble.end,
        ...(bubble.border ? { "--bubble-border": bubble.border } : {}),
      } as CSSProperties)
    : undefined;
  // 气泡是深色渐变底，默认黑字正文会看不清；用户名/勋章保留各自的档位色，
  // 只有正文需要提亮，这里跟着正文一起切换

  const handleContextMenu = useCallback((e: ReactMouseEvent) => {
    e.preventDefault();
    setContextMenu({ x: e.clientX, y: e.clientY });
  }, []);
  const closeContextMenu = useCallback((restoreFocus = false) => {
    setContextMenu(null);
    if (restoreFocus) contentRef.current?.focus();
  }, []);
  const handleContextKeyDown = useCallback(
    (event: ReactKeyboardEvent<HTMLSpanElement>) => {
      if (
        event.key === "ContextMenu" ||
        (event.shiftKey && event.key === "F10") ||
        event.key === "Enter" ||
        event.key === " "
      ) {
        event.preventDefault();
        const bounds = event.currentTarget.getBoundingClientRect();
        setContextMenu({ x: bounds.left, y: bounds.bottom });
      }
    },
    [],
  );

  // 表情弹幕在"不显示"模式下整条隐藏：大表情整条消息，
  // 以及去掉表情 token 后没有正文的纯小表情弹幕（否则会渲染成空行）
  if (
    emoticonStyle === "hidden" &&
    item.type === "danmaku" &&
    ((item.dmType === 1 && item.emoticonOptions) ||
      isEmoticonOnlyContent(item.content, item.emots))
  ) {
    return null;
  }

  // 开播/下播场次标记：文字与时间合成一行居中（开播红色、下播灰色），时间恒用中性灰。
  // 整行 pointer-events-none，让空白区域的 mousedown 穿透到滚动容器以支持拖动窗口。
  if (item.type === "live" || item.type === "preparing") {
    return (
      <div
        className="danmaku-message danmaku-system-message"
        data-theme={theme}
        style={{ fontSize: Math.round(12 * scale) }}
      >
        <span
          className={
            item.type === "live"
              ? "danmaku-system-live"
              : "danmaku-system-muted"
          }
        >
          {item.content}
        </span>
        <span className="danmaku-system-muted">
          {formatTimestamp(item.timestamp, true, timeZone)}
        </span>
      </div>
    );
  }

  return (
    <div
      className={`danmaku-message${bubble ? " danmaku-message-bubble" : ""}`}
      data-theme={theme}
      data-badge-style={badgeStyle}
      style={
        {
          fontSize,
          ...bubbleStyle,
          "--danmaku-meta-height": `${metaHeight}px`,
          "--danmaku-inline-emot-height": `${emoticonHeight}px`,
        } as CSSProperties
      }
    >
      <span
        ref={contentRef}
        className="danmaku-message-content"
        role="button"
        tabIndex={0}
        aria-haspopup="menu"
        aria-expanded={contextMenu !== null}
        onContextMenu={handleContextMenu}
        onKeyDown={handleContextKeyDown}
      >
        {item.wealthLevel && showMedal && !hideGloryLevel ? (
          badgeStyle === "light" ? (
            <GloryLevelBadge
              variant="light"
              level={item.wealthLevel}
              metaHeight={metaHeight}
              scale={scale}
              label={(labels?.wealthLevel ?? defaultLabels.wealthLevel)(item.wealthLevel)}
            />
          ) : item.wealthLevel >= 80 ? (
            <Image
              src={
                resolveImageUrl?.(`wealth-level://${item.wealthLevel}`) ??
                `wealth-level://${item.wealthLevel}`
              }
              alt={(labels?.wealthLevel ?? defaultLabels.wealthLevel)(item.wealthLevel)}
              persistent
              className="danmaku-wealth-image"
              style={{ height: metaHeight }}
            />
          ) : (
            <GloryLevelBadge
              variant="classic"
              level={item.wealthLevel}
              metaHeight={metaHeight}
              scale={scale}
              label={(labels?.wealthLevel ?? defaultLabels.wealthLevel)(item.wealthLevel)}
            />
          )
        ) : null}
        {item.medal && showMedal && !hideFanMedal ? (
          badgeStyle === "light" ? (
            <LightMedalBadge medal={item.medal} scale={scale} />
          ) : (
            <ClassicMedalBadge medal={item.medal} scale={scale} />
          )
        ) : null}
        {!hideUsername ? (
          <span
          className={`danmaku-username ${hideUserIdColor ? "danmaku-username-plain" : getGuardUsernameClass(item.guardLevel)}`}
          >
            {item.username}
          </span>
        ) : null}
        {item.contributionRank &&
        item.contributionRank <= 3 &&
        !hideContributionRank &&
        item.type !== "superChat" ? (
          <span
            className={`danmaku-contribution-rank danmaku-contribution-rank-${item.contributionRank}`}
            style={{
              fontSize: Math.round(11 * scale),
              height: metaHeight,
              padding: `0 ${Math.round(4 * scale)}px`,
            }}
          >
            {(labels?.contributionRank ?? defaultLabels.contributionRank)(item.contributionRank)}
          </span>
        ) : null}
        {item.isAdmin && !hideAdminBadge ? (
          <span
            className="danmaku-admin-badge"
            role="img"
            title={labels?.moderator ?? defaultLabels.moderator}
            aria-label={labels?.moderator ?? defaultLabels.moderator}
          >
            <ShieldCheck aria-hidden="true" />
          </span>
        ) : null}
        {/* 金额胶囊前置：醒目留言、礼物、舰长共用同一套视觉语言。
          关闭彩色样式后退化为普通文字金额，信息不丢、观感与普通弹幕一致 */}
        {priceChip && !plainPriceMessages ? (
          <span
            className={`danmaku-price-chip${badgeStyle === "light" ? " danmaku-price-chip-light" : ""}`}
            style={{ "--sc-accent": accent } as CSSProperties}
          >
            {priceChip}
          </span>
        ) : null}
        {priceChip && plainPriceMessages ? (
          <span className="danmaku-plain-price">{priceChip}</span>
        ) : null}
        {item.type === "entry" ? (
          <span className="danmaku-entry-mark">↪</span>
        ) : null}
        {item.replyUsername && (
          <span className="danmaku-reply">回复 @{item.replyUsername}</span>
        )}
        <span
          className={
            accent
              ? "danmaku-body danmaku-accent-text"
              : bubble
                ? "danmaku-body"
                : getMessageTextClass(item.type)
          }
          style={
            accent ? ({ "--sc-accent": accent } as CSSProperties) : undefined
          }
        >
          {item.type === "danmaku" &&
          item.dmType === 1 &&
          item.emoticonOptions &&
          bigEmoticonSize ? (
            <span className="danmaku-big-emoticon">
              <Image
                src={
                  resolveImageUrl?.(item.emoticonOptions.url) ??
                  item.emoticonOptions.url
                }
                alt={bigEmoticonUnique}
                persistent={bigEmotPersistent}
                className="danmaku-big-emoticon-image"
                style={{
                  width: bigEmoticonSize.width,
                  height: bigEmoticonSize.height,
                }}
              />
            </span>
          ) : item.type === "danmaku" &&
            item.dmType === 1 &&
            item.emoticonOptions &&
            emoticonStyle === "text" ? (
            item.content
          ) : item.type === "danmaku" ? (
            <InlineEmotText
              content={item.content}
              emots={item.emots}
              cachedEmotUrls={cachedEmotUrls}
              emoticonStyle={emoticonStyle}
              imageComponent={Image}
              resolveImageUrl={resolveImageUrl}
            />
          ) : item.type === "gift" || item.type === "guard" ? (
            // 礼物/舰长：金额已在胶囊里，正文只留「名称 ×数量」，与 SC 的正文同位。
            // 舰长的档位名（舰长/提督/总督）本身已说明行为，不再加「开通了」这类动词。
            <>
              <span className="danmaku-gift-name">
                {item.giftName ?? item.content}
              </span>
              {item.count && item.count > 1 ? (
                <span className="danmaku-gift-count"> ×{item.count}</span>
              ) : null}
            </>
          ) : (
            <>
              {item.content}
              {item.type === "superChat" && item.contentTrans ? (
                <span className="danmaku-translation">
                  {" ／ "}
                  {item.contentTrans}
                </span>
              ) : null}
            </>
          )}
        </span>
      </span>
      {contextMenu &&
        createPortal(
          <ContextMenu
            item={item}
            x={contextMenu.x}
            y={contextMenu.y}
            onClose={closeContextMenu}
            onMention={onMention}
            onBlockUser={onBlockUser}
            onOpenUrl={onOpenUrl}
            onCopy={onCopy}
            labels={labels}
            theme={theme}
            timeZone={timeZone}
          />,
          document.body,
        )}
    </div>
  );
});
