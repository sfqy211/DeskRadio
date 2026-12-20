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
  kind: string;      // "summary" | "note" | "alert"
  text: string;
  source: "internal" | "mcp" | string;
  model?: string;
}

/** AI 提示词（全局 / 房间级） */
export interface AiPromptEntry {
  scope: "global" | "room";
  roomId: number;
  content: string;
  updatedAt: number;
  chars: number;
}

/** 内置 AI 解读配置 */
export interface InternalAiConfig {
  enabled: boolean;
  baseUrl: string;
  apiKey: string;
  model: string;
  inputMode: "danmaku" | "danmaku+transcript";
  intervalSeconds: number;
}

/** 内置 AI 运行状态 */
export interface InternalAiStatus {
  lastRunAt?: number | null;
  lastError?: string | null;
  lastRoomId?: number | null;
}

/** 确认弹窗收到的事件载荷 */
export interface AiConfirmRequest {
  id: string;
  tool: string;
  title: string;
  message: string;
  risk: AiRisk;
}
