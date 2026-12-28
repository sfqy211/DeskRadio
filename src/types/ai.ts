/**
 * AI 工具层类型。与 Rust 侧 `src-tauri/src/ai/spec.rs` 一一对应。
 *
 * 工具规格由 Rust 单一真源生成（MCP tools/list 直接返回给客户端），前端不再
 * 展示工具清单与调用记录——那些记在 AI 专用日志（ai.log）里。
 */

export type AiRisk = "read" | "write" | "costly" | "destructive";

export type AiPermissionMode = "confirmAll" | "autonomous" | "full";

export interface McpStatus {
  running: boolean;
  port: number;
  endpoint: string;
  error?: string | null;
}

/** 直播记忆条目（Rust 侧 `ai/memory.rs`） */
export interface AiMemoryEntry {
  scope: "global" | "room";
  roomId: number;
  content: string;
  updatedAt: number;
  chars: number;
}

/** 实时解读结果（Rust 侧 `ai/insights.rs`） */
export interface AiInsight {
  id: string;
  roomId: number;
  createdAt: number; // unix secs
  updatedAt?: number; // 最近一次原位修订的 Unix 秒
  kind: string;      // "summary" | "note" | "alert"
  text: string;
  history?: AiInsightRevision[];
  source: "internal" | "mcp" | string;
  model?: string;
}

export interface AiInsightRevision {
  text: string;
  updatedAt: number;
}

export interface AiQuestionTurn {
  question: string;
  answer: string;
}

/** 最近一次内置解读请求的 token 用量 */
export interface InternalAiUsage {
  promptTokens: number;
  /** 提供方报告的缓存命中输入 token */
  cacheHitTokens: number;
  completionTokens: number;
  reasoningTokens: number;
}

/** 内置 AI 解读配置 */
export interface InternalAiConfig {
  enabled: boolean;
  baseUrl: string;
  apiKey: string;
  model: string;
  inputMode: "danmaku" | "danmaku+transcript";
  intervalSeconds: number;
  smartTrigger: boolean;
  minDanmaku: number;
  maxDanmaku: number;
  /** 每次解读时附带当前直播画面帧（需多模态模型） */
  includeFrame: boolean;
  /** 自定义内置解读提示词；空字符串使用默认模板 */
  systemPrompt: string;
  /** 思考等级：default / off / minimal / low / medium / high / xhigh / max */
  thinkingLevel: string;
  /** 是否启用上下文缓存优化（会话亲和 / prompt cache key） */
  promptCache: boolean;
}

/** 内置 AI 运行状态 */
export interface InternalAiStatus {
  lastRunAt?: number | null;
  lastError?: string | null;
  lastRoomId?: number | null;
  lastUsage?: InternalAiUsage | null;
  pendingDanmaku?: number | null;
  lastTrigger?: "interval" | "speech" | "limit" | "peak" | "end" | null;
  lastTranscriptCount?: number | null;
}

/** 内置 AI 连接测试结果 */
export interface InternalAiTestResult {
  model: string;
  reply: string;
  latencyMs: number;
}

/** 已保存的内置 AI 配置是否可用（弹幕页 AI 面板用） */
export interface InternalAiAvailability {
  available: boolean;
  enabled: boolean;
  model: string;
}

/** 确认弹窗收到的事件载荷 */
export interface AiConfirmRequest {
  id: string;
  tool: string;
  title: string;
  message: string;
  risk: AiRisk;
}
