import { invoke } from "@tauri-apps/api/core";
import type { BackgroundGrid } from "./background-theme";
import type { Locale } from "@/i18n/languages";
import type {
  AiInsight,
  AiMemoryEntry,
  AiPermissionMode,
  AiQuestionTurn,
  InternalAiAvailability,
  InternalAiConfig,
  InternalAiStatus,
  InternalAiTestResult,
  McpStatus,
} from "@/types/ai";
import type {
  AudioStreamInfo,
  CommentPage,
  Credential,
  FavFolder,
  FavResourcePage,
  GiftBagItem,
  GiftConfig,
  LiveSnapshot,
  SearchVideoPage,
  SubtitleLine,
  VideoComment,
  WatchLaterItem,
  Emoticon,
  EmoticonPackage,
  MessageTemplate,
  QrPollResult,
  Room,
  RoomInfo,
  SttCatalogEntry,
  SearchRoomMode,
  SearchRoomResult,
  Settings,
  StreamInfo,
  SttTranscript,
  UpdateInfo,
  VideoInfo,
  VideoSttTrack,
  WalletInfo
} from "@/types/bilibili";

import type { VideoDanmaku, VideoPlaybackAction, VideoPlaybackSnapshot } from "@/types/video-window";

export interface SendOptions {
  color?: number;
  mode?: number;
  dmType?: number;
}

export interface SendEmoticonOptions extends SendOptions {
  accountId?: string;
  emoticonOptions?: string;
}

export interface SendGiftOptions {
  /** 背包条目 id，> 0 时走背包不扣费 */
  bagId?: number;
  /** gold 金瓜子（真实扣费）/ silver 银瓜子 */
  coinType?: string;
  /** 礼物单价（瓜子数），背包礼物填 0 */
  price?: number;
}

export interface AutoSendEntry {
  message: string;
  dmType: number;
  emoticonOptions?: string;
}

export interface BiliResponse {
  code: number;
  message: string;
}

export interface FullscreenInputRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface FullscreenInputRequest {
  rect: FullscreenInputRect;
  /** 来源窗口的 devicePixelRatio，供输入层首帧布局使用 */
  scale?: number;
  submit?: { rect: FullscreenInputRect; label: string };
  text: string;
  maxLength: number;
  multiline: boolean;
  label: string;
  placeholder?: string;
  style: Record<string, string>;
  /** 当前房间会话内成功发送过的文字（旧→新），全屏输入层内可上下方向键回溯。 */
  history?: string[];
}

export interface FullscreenInputResult {
  text: string;
  send: boolean;
}

export interface FullscreenInputDraft {
  text: string;
  scrollTop: number;
  scrollLeft: number;
  selectionStart: number;
  selectionEnd: number;
}

export interface FullscreenInputSession {
  id: string;
  input: FullscreenInputRequest;
  position: FullscreenInputRect;
  submitPosition?: FullscreenInputRect | null;
}

export const tauriCommands = {
  fullscreenInput: {
    canBegin: (request: FullscreenInputRequest) =>
      invoke<boolean>("can_begin_fullscreen_input", { request }),
    begin: (request: FullscreenInputRequest) =>
      invoke<FullscreenInputResult | null>("begin_fullscreen_input", { request }),
    ready: (id: string) => invoke<boolean>("ready_fullscreen_input", { id }),
    updateDraft: (id: string, draft: FullscreenInputDraft) =>
      invoke<boolean>("update_fullscreen_input_draft", { id, draft }),
    finish: (id: string, result: FullscreenInputResult) =>
      invoke<void>("finish_fullscreen_input", { id, result }),
    cancel: () => invoke<void>("cancel_fullscreen_input")
  },
  auth: {
    loginByTvQr: () => invoke<{ url: string; authCode: string }>("login_by_tv_qr"),
    pollTvQr: (authCode: string) => invoke<QrPollResult & { accessKey?: string }>("poll_tv_qr", { authCode }),
    restoreLogin: () => invoke<Credential | null>("restore_login"),
    removeAccount: (accountId: string) => invoke<string | null>("remove_account", { accountId }),
    switchAccount: (accountId: string) => invoke<Credential>("switch_account", { accountId }),
    switchSendingAccount: (accountId: string) => invoke<Credential>("switch_sending_account", { accountId }),
    getSendingAccountId: () => invoke<string | null>("get_sending_account_id"),
    listAccounts: () => invoke<Credential[]>("list_accounts"),
    switchToAnonymous: () => invoke<Credential>("switch_to_anonymous"),
    refreshAccountInfo: (accountId: string) => invoke<Credential>("refresh_account_info", { accountId }),
    refreshCookie: (accountId: string) => invoke<Credential>("refresh_cookie", { accountId })
  },
  room: {
    search: (query: string, mode: SearchRoomMode) =>
      invoke<SearchRoomResult[]>("search_room", { query, mode }),
    add: (roomId: number) => invoke<RoomInfo>("add_room", { roomId }),
    remove: (roomId: number) => invoke<void>("remove_room", { roomId }),
    reorderRooms: (roomIds: number[]) => invoke<void>("reorder_rooms", { roomIds }),
    getFollowLives: () => invoke<SearchRoomResult[]>("get_follow_lives"),
    getInfo: (roomId: number) => invoke<RoomInfo>("get_room_info", { roomId }),
    captureSnapshot: (roomId: number) => invoke<LiveSnapshot>("capture_live_snapshot", { roomId }),
    copySnapshot: (imageBase64: string) => invoke<void>("copy_live_snapshot", { imageBase64 }),
    openDanmaku: (roomId: number) => invoke<void>("open_danmaku_window", { roomId }),
    /** 进入直播间上报（设置 receive.entryAction 开启时生效；虚拟直播间与匿名模式在 Rust/前端侧跳过） */
    entryAction: (roomId: number) => invoke<void>("room_entry_action", { roomId }),
    switchRoom: (roomId: number) => invoke<void>("switch_room", { roomId }),
    exitRoom: (roomId: number) => invoke<void>("exit_room", { roomId }),
    getEmoticons: (roomId: number, force?: boolean, accountId?: string) =>
      invoke<EmoticonPackage[]>("get_emoticons", { roomId, force: force ?? false, accountId: accountId ?? null }),
    clearEmoticonCache: () => invoke<void>("clear_emoticon_cache"),
    clearRoomEmoticonCache: (roomId: number) => invoke<void>("clear_room_emoticon_cache", { roomId }),
    clearRoomSpecificEmoticons: () => invoke<void>("clear_room_specific_emoticons"),
    getFavoriteEmoticons: (accountId: string) =>
      invoke<Emoticon[]>("get_favorite_emoticons", { accountId }),
    addFavoriteEmoticon: (accountId: string, emoticon: Emoticon) =>
      invoke<void>("add_favorite_emoticon", { accountId, emoticon }),
    removeFavoriteEmoticon: (accountId: string, emoticonUnique: string) =>
      invoke<void>("remove_favorite_emoticon", { accountId, emoticonUnique }),
    updateFavoriteOrder: (accountId: string, emoticonUnique: string, sortOrder: number) =>
      invoke<void>("update_favorite_order", { accountId, emoticonUnique, sortOrder }),
    getAudioStreamUrl: (roomId: number) =>
      invoke<StreamInfo>("get_audio_stream_url", { roomId }),
    clearAudioStream: () =>
      invoke<void>("clear_audio_stream"),
    getInputOnly: () => invoke<boolean>("get_danmaku_input_only"),
    /** 采样当前弹幕窗下方的分区颜色，原始画面不进入 WebView。 */
    sampleBackgroundGrid: () => invoke<BackgroundGrid | null>("sample_background_grid"),
    setDanmakuGlassClip: (progress: number, radius: number) =>
      invoke<boolean>("set_danmaku_glass_clip", { progress, radius }),
    setDanmakuGlass: (enabled: boolean, refresh = false) =>
      invoke<boolean>("set_danmaku_glass", { enabled, refresh }),
    setInputOnly: (enabled: boolean) =>
      invoke<boolean>("set_danmaku_input_only", { enabled }),
    getRoomsLiveStatus: () =>
      invoke<
        Record<string, { isLive: boolean; title: string; liveStartTime: number | null }>
      >("get_rooms_live_status"),
    getLiveTime: (roomId: number) =>
      invoke<number | null>("get_live_time", { roomId }),
    isMockEnabled: () => invoke<boolean>("is_mock_enabled")
  },
  danmaku: {
    send: (roomId: number, msg: string, options?: SendOptions) =>
      invoke<BiliResponse>("send_danmaku", { roomId, msg, ...options }),
    sendEmoticon: (roomId: number, emoticonUnique: string, options?: SendEmoticonOptions) =>
      invoke<BiliResponse>("send_emoticon", {
        roomId,
        emoticonUnique,
        ...options
      }),
    sendLike: (roomId: number, anchorId: number, clickTime: number) =>
      invoke<BiliResponse>("send_like", { roomId, anchorId, clickTime }),
    startAutoSend: (roomId: number, entries: AutoSendEntry[], intervalMs: number, timeLimitSecs?: number, accountId?: string) =>
      invoke<void>("start_auto_send", { roomId, entries, accountId, intervalMs, timeLimitSecs: timeLimitSecs ?? null }),
    stopAutoSend: () => invoke<void>("stop_auto_send"),
    startAutoLike: (roomId: number, anchorId: number, targetTotal: number, batchSize: number, intervalMs: number) =>
      invoke<void>("start_auto_like", { roomId, anchorId, targetTotal, batchSize, intervalMs }),
    stopAutoLike: () => invoke<void>("stop_auto_like")
  },
  gift: {
    getRoomGifts: (roomId: number) => invoke<GiftConfig[]>("get_room_gifts", { roomId }),
    getGiftBag: (roomId: number) => invoke<GiftBagItem[]>("get_gift_bag", { roomId }),
    getGiftWallet: (roomId: number) => invoke<WalletInfo>("get_gift_wallet", { roomId }),
    sendGift: (roomId: number, ruid: number, giftId: number, giftNum: number, options?: SendGiftOptions) =>
      invoke<BiliResponse>("send_gift", {
        roomId,
        ruid,
        giftId,
        giftNum,
        bagId: options?.bagId ?? null,
        coinType: options?.coinType ?? null,
        price: options?.price ?? null
      })
  },
  ws: {
    connect: (roomId: number) => invoke<void>("connect_danmaku_stream", { roomId }),
    disconnect: () => invoke<void>("disconnect_danmaku_stream")
  },
  video: {
    getDanmaku: (cid: number, segment: number) => invoke<VideoDanmaku[]>("get_video_danmaku", { cid, segment }),
    sendDanmaku: (bvid: string, cid: number, message: string, progress: number) =>
      invoke<VideoDanmaku>("send_video_danmaku", { bvid, cid, message, progress }),
    getInfo: (bvid: string) => invoke<VideoInfo>("get_video_info", { bvid }),
    getAudio: (bvid: string, cid: number) => invoke<AudioStreamInfo>("get_video_audio", { bvid, cid }),
    stopAudio: () => invoke<void>("stop_video_audio"),
    listFavFolders: () => invoke<FavFolder[]>("list_fav_folders"),
    listFavResources: (mediaId: number, page?: number, size?: number) =>
      invoke<FavResourcePage>("list_fav_resources", { mediaId, page: page ?? 1, size: size ?? 20 }),
    getSubtitle: (bvid: string, cid: number) => invoke<SubtitleLine[]>("get_video_subtitle", { bvid, cid }),
    getStt: (bvid: string, cid: number) => invoke<VideoSttTrack | null>("get_video_stt", { bvid, cid }),
    startStt: (bvid: string, cid: number) => invoke<void>("start_video_stt", { bvid, cid }),
    stopStt: () => invoke<void>("stop_video_stt"),
    clearStt: (bvid: string, cid: number) => invoke<void>("clear_video_stt", { bvid, cid }),
    getComments: (aid: number, page?: number, sort?: number) =>
      invoke<CommentPage>("get_video_comments", { aid, page: page ?? 1, sort: sort ?? 1 }),
    searchVideos: (keyword: string, page?: number) => invoke<SearchVideoPage>("search_videos", { keyword, page: page ?? 1 }),
    listWatchLater: () => invoke<WatchLaterItem[]>("list_watch_later"),
    removeWatchLater: (aid: number) => invoke<void>("remove_watch_later", { aid }),
    likeComment: (oid: number, rpid: number, like: boolean) =>
      invoke<void>("like_comment", { oid, rpid, like }),
    addComment: (oid: number, message: string, root?: number, parent?: number) =>
      invoke<VideoComment>("add_video_comment", { oid, message, root: root ?? null, parent: parent ?? null }),
    getCommentReplies: (oid: number, root: number, page?: number) =>
      invoke<CommentPage>("get_comment_replies", { oid, root, page: page ?? 1 }),
  },
  videoWindow: {
    open: () => invoke<void>("open_video_danmaku_window"),
    close: (restoreMain = true) => invoke<void>("close_video_danmaku_window", { restoreMain }),
    publish: (snapshot: VideoPlaybackSnapshot) => invoke<void>("publish_video_playback", { snapshot }),
    getPlayback: () => invoke<VideoPlaybackSnapshot | null>("get_video_playback"),
    control: (bvid: string | null, cid: number | null, control: VideoPlaybackAction) =>
      invoke<void>("control_video_playback", { bvid, cid, control }),
  },
  settings: {
    setLocale: (locale: Locale) => invoke<Locale>("set_locale", { locale }),
    get: () => invoke<Settings>("get_settings"),
    update: (settings: Settings) => invoke<void>("update_settings", { settings }),
    isSttAvailable: () => invoke<boolean>("is_stt_available"),
    getShortcutErrors: () => invoke<string[]>("get_shortcut_errors")
  },
  state: {
    getRooms: () => invoke<Room[]>("get_rooms")
  },
  selections: {
    load: (keys: string[]) => invoke<Record<string, unknown>>("load_selections", { keys }),
    save: (entries: Record<string, unknown>) => invoke<void>("save_selections", { entries })
  },
  dock: {
    expand: (label: string) => invoke<void>("dock_expand", { label }),
    applyExpand: (label: string) => invoke<void>("dock_apply_expand", { label }),
    collapse: (label: string) => invoke<void>("dock_collapse", { label }),
    exit: (label: string) => invoke<void>("dock_exit", { label }),
    getState: (label: string) =>
      invoke<{ phase: "normal" | "collapsed" | "expanded" | "collapsing"; side?: "left" | "right" | "top" }>("get_dock_state", { label })
  },
  stealth: {
    set: (enabled: boolean) => invoke<boolean>("set_danmaku_stealth", { enabled }),
    get: () => invoke<{ enabled: boolean; visible: boolean }>("get_danmaku_stealth")
  },
  /** 弹幕窗音频控制（AI/MCP 用）：Rust 发事件，弹幕窗监听执行播放/停止 */
  audio: {
    setPlayback: (play: boolean) => invoke<void>("set_live_audio_playback", { play }),
    /** 允许 WebView2 暴露音频输出设备的 deviceId/label（静默写 profile 权限，不启动采集） */
    prepareDeviceList: () => invoke<void>("prepare_audio_device_list")
  },
  proxy: {
    image: (url: string, persistent?: boolean) =>
      invoke<string>("proxy_image", { url, persistent: persistent ?? false }),
    clearImageCache: () => invoke<void>("clear_image_cache"),
    getCacheStats: () => invoke<{ imageSize: number; imageCount: number; emoticonPkgCount: number; emoticonCount: number; emoticonImageSize: number }>("get_cache_stats")
  },
  stt: {
    start: () => invoke<void>("start_stt"),
    stop: () => invoke<void>("stop_stt"),
    switchModel: (modelId: string) => invoke<void>("switch_stt_model", { modelId }),
    getModelDir: () => invoke<string>("get_stt_model_dir"),
    listModels: () => invoke<string[]>("list_stt_models"),
    openModelDir: () => invoke<void>("open_stt_model_dir"),
    /** 设置自定义模型目录（null = 恢复默认目录）；STT 管线运行中会被停止 */
    setModelDir: (dir: string | null) => invoke<void>("set_stt_model_dir", { dir }),
    getXAsrHotwordInfo: () => invoke<{ characters: string[]; builtin: string[] }>("get_x_asr_hotword_info"),
    listAvailableModels: () => invoke<SttCatalogEntry[]>("list_available_stt_models"),
    getDownloadStatus: () => invoke<string | null>("get_stt_model_download_status"),
    startModelDownload: (modelId: string) => invoke<void>("start_stt_model_download", { modelId }),
    cancelModelDownload: (modelId: string) => invoke<void>("cancel_stt_model_download", { modelId })
  },
  messageTemplate: {
    list: () => invoke<MessageTemplate[]>("list_message_templates"),
    create: (title: string, content: string) =>
      invoke<number>("create_message_template", { title, content }),
    update: (id: number, title: string, content: string) =>
      invoke<void>("update_message_template", { id, title, content }),
    delete: (id: number) =>
      invoke<void>("delete_message_template", { id }),
  },
  update: {
    check: () => invoke<UpdateInfo>("check_update"),
    download: (url: string, filename: string) => invoke<string>("download_file", { url, filename }),
    openFile: (path: string) => invoke<void>("open_file_path", { path }),
  },
  log: {
    openDir: () => invoke<void>("open_log_dir"),
  },
  ai: {
    getPermissionMode: () => invoke<AiPermissionMode>("ai_get_permission_mode"),
    setPermissionMode: (mode: AiPermissionMode) =>
      invoke<void>("ai_set_permission_mode", { mode }),
    getWatchMaxMinutes: () => invoke<number>("ai_get_watch_max_minutes"),
    setWatchMaxMinutes: (minutes: number) =>
      invoke<void>("ai_set_watch_max_minutes", { minutes }),
    confirmResponse: (id: string, approved: boolean) =>
      invoke<boolean>("ai_confirm_response", { id, approved }),
    /** AI 抓帧：前端隐藏 video 解码完成后回传 JPEG（base64，无 data URL 前缀） */
    submitLiveFrame: (requestId: string, imageBase64: string, width: number, height: number) =>
      invoke<boolean>("ai_submit_live_frame", { requestId, imageBase64, width, height }),
    /** AI 抓帧失败：唤醒 Rust 侧走关键帧回退 */
    liveFrameFailed: (requestId: string, error: string) =>
      invoke<boolean>("ai_live_frame_failed", { requestId, error }),
    mcpStatus: () => invoke<McpStatus>("ai_mcp_status"),
    mcpStart: () => invoke<McpStatus>("ai_mcp_start"),
    mcpStop: () => invoke<McpStatus>("ai_mcp_stop"),
    mcpToken: () => invoke<string>("ai_mcp_token"),
    mcpRegenerateToken: () => invoke<string>("ai_mcp_regenerate_token"),
    memoryGet: (scope: "global" | "room", roomId?: number) =>
      invoke<AiMemoryEntry | null>("ai_memory_get", { scope, roomId: roomId ?? null }),
    memorySet: (scope: "global" | "room", roomId: number | undefined, content: string) =>
      invoke<AiMemoryEntry>("ai_memory_set", { scope, roomId: roomId ?? null, content }),
    memoryDelete: (scope: "global" | "room", roomId?: number) =>
      invoke<boolean>("ai_memory_delete", { scope, roomId: roomId ?? null }),
    insightsList: (roomId: number) => invoke<AiInsight[]>("ai_insights_list", { roomId }),
    insightsClear: (roomId: number) => invoke<void>("ai_insights_clear", { roomId }),
    ask: (roomId: number, question: string, history: AiQuestionTurn[]) =>
      invoke<string>("ai_ask", { roomId, question, history }),
    internalConfigGet: () => invoke<InternalAiConfig>("ai_internal_config_get"),
    internalDefaultPrompt: () => invoke<string>("ai_internal_default_prompt"),
    internalConfigSet: (config: InternalAiConfig) =>
      invoke<InternalAiConfig>("ai_internal_config_set", { config }),
    internalConfigTest: (config: InternalAiConfig) =>
      invoke<InternalAiTestResult>("ai_internal_test", { config }),
    internalAvailability: () => invoke<InternalAiAvailability>("ai_internal_availability"),
    internalModels: (config: InternalAiConfig) =>
      invoke<string[]>("ai_internal_models", { config }),
    internalStatus: () => invoke<InternalAiStatus>("ai_internal_status"),
  },
  brand: {
    setAccent: (accent: string) => invoke<void>("set_brand_accent", { accent }),
  },
  app: {
    quit: () => invoke<void>("quit_app_cmd"),
    mainWindowEventsReady: (event: string) => invoke<void>("main_window_events_ready", { event }),
  }
};
