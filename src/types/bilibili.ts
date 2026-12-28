import type { PriceColors } from "@danmaku-kit/ui/types";
import type { Locale } from "@/i18n/languages";

export type SearchRoomMode = "name" | "roomId" | "link" | "uid";

/** 视频的一个分 P（听视频模式里的"一首歌"） */
export interface VideoPage {
  cid: number;
  page: number;
  part: string;
  duration: number;
}

export interface VideoInfo {
  bvid: string;
  aid: number;
  title: string;
  ownerName: string;
  ownerAvatar?: string;
  cover?: string;
  duration: number;
  pages: VideoPage[];
  /** 视频所属的合集/系列（联播用，可能为空） */
  season?: SeasonInfo;
}

export interface SeasonInfo {
  id: number;
  title: string;
  episodes: SeasonEpisode[];
}

export interface SeasonEpisode {
  bvid: string;
  cid: number;
  title: string;
  ownerName: string;
  cover?: string;
  duration: number;
}

/** 字幕行（听视频模式右侧字幕面板） */
export interface SubtitleLine {
  from: number;
  to: number;
  content: string;
}

/** 视频语音转字幕的阶段 */
export type VideoSttPhase =
  | "downloading"
  | "decoding"
  | "recognizing"
  | "done"
  | "cancelled"
  | "error";

/** 整段识别完成的字幕轨道（仅当前会话内缓存） */
export interface VideoSttTrack {
  bvid: string;
  cid: number;
  modelId: string;
  /** 音轨总时长（秒） */
  duration: number;
  lines: SubtitleLine[];
}

/** `video-stt` 事件载荷 */
export interface VideoSttEvent {
  bvid: string;
  cid: number;
  phase: VideoSttPhase;
  /** 当前阶段内的进度（0~1）；带 line 的事件不更新进度 */
  progress: number;
  line?: SubtitleLine;
  message?: string;
}

/** 视频评论（只读） */
export interface VideoComment {
  rpid: number;
  memberName: string;
  memberAvatar?: string;
  content: string;
  like: number;
  ctime: number;
  replyCount: number;
  /** 当前用户是否已点赞（>=1 已点赞；未登录恒为 0） */
  action: number;
}

export interface CommentPage {
  total: number;
  list: VideoComment[];
}

export interface SearchVideoItem {
  bvid: string;
  title: string;
  author: string;
  cover?: string;
  duration: number;
}

export interface SearchVideoPage {
  total: number;
  keyword: string;
  list: SearchVideoItem[];
}

export interface WatchLaterItem {
  /** 视频 avid（从稍后再看移除时用） */
  aid: number;
  bvid: string;
  cid: number;
  title: string;
  ownerName: string;
  ownerAvatar?: string;
  cover?: string;
  duration: number;
}

export interface AudioStreamInfo {
  /** 本地代理 URL（Range/206 直通，可直接作为 audio src） */
  url: string;
  codec: string;
}

/** 我创建的收藏夹（听视频模式里的"专辑列表"入口） */
export interface FavFolder {
  id: number;
  title: string;
  mediaCount: number;
}

/** 收藏夹内的一个视频 */
export interface FavResource {
  bvid: string;
  title: string;
  upperName: string;
  upperAvatar?: string;
  cover?: string;
  duration: number;
}

export interface FavResourcePage {
  total: number;
  list: FavResource[];
}

export interface Credential {
  accountId: string;
  uid: number;
  username: string;
  avatar?: string;
  /** Cookie 过期时间（Unix 时间戳，秒） */
  expiresAt?: number;
}

/** 礼物面板中的单个礼物配置 */
export interface GiftConfig {
  id: number;
  name: string;
  /** 单价：金瓜子 price/1000 元；银瓜子为瓜子数 */
  price: number;
  /** gold 金瓜子 / silver 银瓜子 */
  coinType: "gold" | "silver" | string;
  desc: string;
  imgBasic: string;
}

/** 背包中的礼物条目 */
export interface GiftBagItem {
  bagId: number;
  giftId: number;
  giftName: string;
  giftNum: number;
}

/** 瓜子余额（金瓜子 1000 = 1 元） */
export interface WalletInfo {
  gold: number;
  silver: number;
}

export interface QrLoginResult {
  url: string;
  qrcodeKey: string;
}

export interface QrPollResult {
  status: "pending" | "scanned" | "expired" | "success";
  message?: string;
  credential?: Credential;
}

export interface Room {
  id: string;
  roomId: number;
  uid?: number;
  title: string;
  uname: string;
  cover?: string;
  avatar?: string;
  /** 显示排序值：越小越靠前（直播中分组优先，组内默认后添加在前，拖拽可改） */
  sortOrder: number;
  /** 最近一次观察到的开播时间（秒级时间戳）；未开播时展示"上次直播"用，未观察到过为 null */
  lastLiveStart: number | null;
}

export interface RoomInfo extends Room {
  areaName?: string;
  parentAreaName?: string;
  description?: string;
}

export interface SearchRoomResult {
  roomId: number;
  uid?: number;
  uname: string;
  title: string;
  cover?: string;
  avatar?: string;
  isLive: boolean;
}

export interface Emoticon {
  emoji?: string;
  descript?: string;
  url: string;
  perm?: number;
  emoticonUnique?: string;
  emoticonId?: number;
  pkgId?: number;
  height?: number;
  width?: number;
  isDynamic?: number;
  unlockShowText?: string;
  emoticonOptions?: unknown;
}

export interface EmoticonPackage {
  pkgId: number;
  pkgName: string;
  pkgType?: number;
  currentCover?: string;
  emoticons: Emoticon[];
}

export interface UrlInfo {
  host: string;
  extra: string;
}

export interface LiveSnapshot {
  roomId: number;
  source: "live" | "keyframe";
  capturedAt: number | null;
  imageBase64: string;
}

export interface StreamInfo {
  currentQn: number;
  acceptQn: number[];
  baseUrl: string;
  urlInfo: UrlInfo[];
  streamUrl: string;
  proxyUrl: string;
}

export function makePkgKey(pkg: EmoticonPackage): string {
  return `${pkg.pkgId}-${pkg.pkgType ?? 0}`;
}

export interface MessageTemplate {
  id: number;
  title: string;
  content: string;
  createdAt: number;
}

export interface UpdateInfo {
  latestVersion: string;
  currentVersion: string;
  hasUpdate: boolean;
  changelog: string;
  releaseUrl: string;
  publishedAt: string;
  assets: Array<{ name: string; downloadUrl: string; size: number }>;
}

/** 快捷键绑定（null = 未绑定/停用），格式如 "Ctrl+Alt+B" */
export interface ShortcutsSetting {
  /** 显示/隐藏应用窗口（全局，与托盘左键同语义） */
  toggleWindow: string | null;
  /** 弹幕窗进入/退出仅输入框模式（全局） */
  toggleInputOnly: string | null;
  /** 直播音频播放/暂停（全局） */
  toggleAudio: string | null;
  /** 直播音频静音（全局） */
  toggleMute: string | null;
  /** 界面放大（应用内） */
  uiZoomIn: string | null;
  /** 界面缩小（应用内） */
  uiZoomOut: string | null;
  /** 重置界面缩放（应用内） */
  uiZoomReset: string | null;
}

/** 弹幕窗口外观设置 */
export interface DanmakuWindowStyle {
  /** 强调色模式：follow 跟随全局主题 / custom 独立色 */
  accentMode: "follow" | "custom";
  /** 独立强调色 hex（accentMode = custom 时生效） */
  accentColor: string;
  /** 功能栏形态：pinned 常驻 / compact 收纳 */
  functionBar: "pinned" | "compact";
  /** 收起条开关：关闭后窗口贴边不再收缩成小条 */
  dockEnabled?: boolean;
  /** 收起条中央是否显示提示线（样式与尺寸固定，仅此项可配） */
  dockIndicator?: boolean;
}

export type { PriceColors } from "@danmaku-kit/ui/types";

/** 弹幕窗口标题栏按钮显隐（false = 从标题栏移除） */
export interface TitleBarButtons {
  /** 置顶 */
  pin: boolean;
  /** 锁定位置 */
  lock: boolean;
  /** 仅输入框模式 */
  inputOnly: boolean;
  /** 窗口透传 */
  passthrough: boolean;
  /** 隐身（鼠标离开自动隐藏） */
  stealth: boolean;
  /** 隐藏到托盘（关闭按钮） */
  close: boolean;
  /** 房间切换胶囊 */
  roomSwitcher: boolean;
}

/** 界面动效偏好：连接系统「减少动态效果」/ 强制开启 / 强制关闭 */
export type MotionSetting = "system" | "enabled" | "reduced";

/** 右上角信息栏各项的合并/单独显示配置（true = 合并到弹出面板，false = 单独显示在栏上） */
export interface StatusBarMerged {
  danmakuCount: boolean;
  giftTotal: boolean;
  superChatCount: boolean;
  guardCount: boolean;
  liveDuration: boolean;
  onlineCount: boolean;
  watchedCount: boolean;
  totalLikeCount: boolean;
}

export interface Settings {
  locale: Locale;
  visual: VisualSetting;
  sendInterval: { min: number; max: number };
  rateLimit: { maxPerWindow: number; windowSec: number };
  riskControl: {
    randomInterval: boolean;
    jitter: boolean;
    autoPauseOnMute: boolean;
    appendRandomSuffix: boolean;
  };
  receive: {
    autoConnect: boolean;
    autoReconnect: boolean;
    reconnectInterval: number;
    maxReconnectInterval: number;
    /** 进入直播间上报（room_entry_action）：观看时长/粉丝团亲密度等统计以此为准 */
    entryAction: boolean;
  };
  appearance: {
    theme: "light" | "dark" | "system";
    /** 弹幕窗按位置跟随下方画面的颜色和亮度 */
    autoThemeFromBackground?: boolean;
    /** 界面动效：system 跟随系统「减少动态效果」/ enabled 强制开启 / reduced 强制关闭 */
    motion: MotionSetting;
    fontSize: number;
    showMedal: boolean;
    showLevel: boolean;
    hideGloryLevel: boolean;
    hideFanMedal: boolean;
    hideAdminBadge: boolean;
    hideUserIdColor: boolean;
    hideUsername: boolean;
    hideContributionRank: boolean;
    /** 关闭后不渲染 B 站「气泡」聊天皮肤的半透明渐变背景 */
    hideBubbleColor: boolean;
    opacity: number;
    emoticonStyle: "hidden" | "text" | "image";
    /** 弹幕正文行内表情图片相对字号的高度百分比（100 = 与文字等高） */
    emoticonSize: number;
    /** 活动栏（进场/点赞）显示模式：hidden 隐藏 / latest 只看最新一条 / scroll 滚动列表 */
    activityBarMode: "hidden" | "latest" | "scroll";
    /** 活动栏过滤：all 全部 / entry 只看进场 / like 只看点赞 */
    activityFilter: "all" | "entry" | "like";
    /** 右上角信息栏各项的合并/单独显示：true = 合并进弹出面板，false = 单独显示在栏上 */
    statusBarMerged: StatusBarMerged;
    /** 是否在弹幕栏额外显示简化版醒目留言（礼物栏完整卡片不受影响） */
    scInDanmaku: boolean;
    /** 关闭后 SC/礼物/舰长与普通弹幕一致：无价格胶囊与着色，只保留纯文字 */
    plainPriceMessages: boolean;
    /** 礼物面板是否展示礼物图标（关闭后只显示名称与价格） */
    showGiftIcons: boolean;
    /** 金额档位配色（SC 六档 / 礼物 / 舰长三档）；缺项回退内置默认色 */
    priceColors: PriceColors;
    /** 侧边吸附收起/展开动画时长（毫秒），0 为关闭动画 */
    dockAnimMs: number;
    /** 自定义主题色（亮色模式 hex，空 = 默认石墨） */
    themeAccentLight: string;
    /** 自定义主题色（暗色模式 hex，空 = 默认石墨） */
    themeAccentDark: string;
    /** 弹幕窗口标题栏各按钮显隐（false = 移除） */
    titleBarButtons: TitleBarButtons;
    /** 弹幕窗口外观 */
    danmakuWindow: DanmakuWindowStyle;
  };
  notification: {
    muteAlert: boolean;
    cookieExpiry: boolean;
    sendSuccess: boolean;
    scAlert: boolean;
  };
  cache: {
    /** 三栏（弹幕/礼物/动态消息）共用的消息缓存上限，0 表示无限制（整场保留在内存） */
    messageLimit: number;
  };
  audio: AudioSetting;
  listen: ListenSetting;
  stt: SttSetting;
  filter: {
    blockedUsers: BlockedUser[];
    blockedKeywords: string[];
  };
  /** 关闭主窗口行为：ask（每次询问）/ hide（隐藏到托盘）/ exit（退出程序） */
  shortcuts: ShortcutsSetting;
  closeBehavior: "ask" | "hide" | "exit";
  /** 静默启动：启动时不显示主页面，只在系统托盘常驻 */
  silentStart: boolean;
  /** 启动时显示的窗口：danmaku（弹幕窗口）/ main（主页面）。静默启动时不弹任何窗口 */
  startupView: "danmaku" | "main";
  /** 在直播间列表、添加主播、账号与视频评论中展示头像 */
  showAvatars: boolean;
}

export type VisualFont = "system" | "yahei" | "dengxian" | "serif";

export interface VisualProfile {
  accent: string;
  /** 页面主背景（卡片外围、侧栏后的底色） */
  background: string;
  /** 卡片/面板底色。留空时由 background 自动推导，用于营造层次 */
  card: string;
  foreground: string;
  fontFamily: VisualFont;
  contentFontFamily: VisualFont | "inherit";
}
export interface VisualSetting {
  light: VisualProfile;
  dark: VisualProfile;
  uiFontSize: number;
  contentFontSize: number;
  contrast: number;
}

export interface AudioSetting {
  defaultVolume: number;
  muted: boolean;
  autoPlay: boolean;
  /** 音频输出设备（WebView2 deviceId）；空字符串 = 跟随系统默认设备 */
  outputDeviceId: string;
  /** 输出设备被拔出 / 系统默认输出变化时：continue 回退系统默认继续播放，disconnect 断开音频流 */
  outputDeviceLostAction: "continue" | "disconnect";
}

export interface ListenSetting {
  autoNext: boolean;
  subtitleFontSize: number;
  subtitleAutoFollow: boolean;
  subtitleShowTime: boolean;
}

export interface BlockedUser {
  uid: number;
  username: string;
}

export interface SttSetting {
  enabled: boolean;
  modelId: string;
  xAsrHotwords: string[];
  syncDelayMs: number;
  /** 自定义模型目录（null/空 = 默认 {app_data_dir}/models/stt） */
  customModelDir: string | null;
}

export interface SttTranscript {
  text: string;
  /** 当前直播管线只发送定稿。兼容旧版事件，忽略临时结果。 */
  isFinal: boolean;
  /** 音频流内时间戳（毫秒，自当前 tee 连接起点起算），用于与播放进度对齐 */
  audioTsMs: number;
  /** 预缓冲播放时的原始语音片段，毫秒。 */
  startMs?: number;
  endMs?: number;
  /** 管线收到了音频连接的开头，时间轴与播放器同源。 */
  fromStreamStart?: boolean;
  /** 时间轴世代：tee 连接切换时递增，变化即需重新锚定 */
  epoch: number;
}

/** 精选可下载模型目录条目（来自 Rust 内置 catalog） */
export interface SttCatalogEntry {
  /** 模型 id = 压缩包内顶层目录名 = 安装后的子目录名 */
  id: string;
  /** release asset 文件名（.tar.bz2） */
  filename: string;
  /** asset 大小（字节） */
  sizeBytes: number;
  mode: "general" | "chinese" | "lite";
  description: string;
  /** streaming（增量解码）| offline（先切句再识别），均按句显示。 */
  group: "streaming" | "offline";
  /** transducer | paraformer | ctc | sensevoice | firered | qwen3 */
  kind: string;
}

/** `stt-model-download` 事件载荷：模型下载进度与状态 */
export interface SttModelDownloadEvent {
  modelId: string;
  status: "downloading" | "decompressing" | "done" | "cancelled" | "error";
  downloaded: number;
  total: number;
  error: string | null;
}
