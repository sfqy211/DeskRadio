import { useTranslation as useDesktopTranslation } from "@/i18n";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Bot,
  Brain,
  Check,
  Clock,
  Copy,
  FlaskConical,
  Loader2,
  RefreshCw,
  RotateCcw,
  Settings2,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  X,
} from "lucide-react";
import { PageHeader } from "@/components/layout/PageHeader";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
} from "@/components/ui/select";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { useSttModelReady } from "@/hooks/useSttModelReady";
import { useSettingsStore } from "@/stores/settings-store";
import { tauriCommands } from "@/lib/tauri";
import type {
  AiPermissionMode,
  InternalAiConfig,
  InternalAiStatus,
  McpStatus,
} from "@/types/ai";
import { formatDate } from "@/i18n/format";
import type { Room } from "@/types/bilibili";


function Modal({
  title,
  onClose,
  children,
  wide = false,
}: {
  title: string;
  onClose: () => void;
  children: React.ReactNode;
  wide?: boolean;
}) {
  const { t: translate } = useDesktopTranslation("desktop");
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className={`workspace-dialog flex max-h-[85vh] w-full flex-col rounded-lg bg-app-surface p-6 shadow-lg dark:bg-app-surface dark:ring-1 dark:ring-white/[0.06] ${
          wide ? "max-w-2xl" : "max-w-lg"
        }`}
        role="dialog"
        aria-modal="true"
        aria-label={title}
      >
        <div className="mb-4 flex items-center justify-between gap-4">
          <h3 className="text-base font-semibold text-ink">{title}</h3>
          <button
            type="button"
            onClick={onClose}
            className="rounded-md p-1 text-ink-muted transition hover:bg-ink/[0.06] hover:text-ink"
            aria-label={translate("mcp.close")}
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
      </div>
    </div>
  );
}

export function AIPage() {
  const { t: translate } = useDesktopTranslation("desktop");
  const WATCH_MINUTES: Array<{ value: number; label: string }> = [
    { value: 60, label: translate("mcp.hour1") },
    { value: 120, label: translate("mcp.hour2") },
    { value: 240, label: translate("mcp.hour4") },
    { value: 480, label: translate("mcp.hour8") },
    { value: 0, label: translate("mcp.unlimited") },
  ];

  const MODES: Array<{ value: AiPermissionMode; label: string; description: string }> = [
    {
      value: "confirmAll",
      label: translate("mcp.confirm"),
      description: translate("mcp.confirmHint"),
    },
    {
      value: "autonomous",
      label: translate("mcp.autonomous"),
      description: translate("mcp.autonomousHint"),
    },
    {
      value: "full",
      label: translate("mcp.full"),
      description: translate("mcp.fullHint"),
    },
  ];
  const THINKING_LEVELS: Array<{ value: string; label: string }> = [
    { value: "default", label: translate("mcp.thinkingDefault") },
    { value: "off", label: translate("mcp.thinkingOff") },
    { value: "low", label: translate("mcp.thinkingLow") },
    { value: "medium", label: translate("mcp.thinkingMedium") },
    { value: "high", label: translate("mcp.thinkingHigh") },
    { value: "max", label: translate("mcp.thinkingMax") },
  ];
  const [status, setStatus] = useState<McpStatus | null>(null);
  const [token, setToken] = useState<string | null>(null);
  const [mode, setMode] = useState<AiPermissionMode>("autonomous");
  const [watchMinutes, setWatchMinutes] = useState(240);
  const [memoryRooms, setMemoryRooms] = useState<Room[]>([]);
  const [memoryScope, setMemoryScope] = useState("global");
  const [memoryContent, setMemoryContent] = useState("");
  const [memoryMeta, setMemoryMeta] = useState<{ chars: number; updatedAt: number } | null>(null);
  const [memoryBusy, setMemoryBusy] = useState(false);
  const [memorySaved, setMemorySaved] = useState(false);
  const [internalDraft, setInternalDraft] = useState<InternalAiConfig | null>(null);
  const withSpeech = internalDraft?.inputMode === "danmaku+transcript";
  const modelReady = useSttModelReady(withSpeech);
  const speechEnabled = useSettingsStore((state) => state.settings.stt.enabled);
  const [internalDefaultPrompt, setInternalDefaultPrompt] = useState("");
  const [internalPromptInput, setInternalPromptInput] = useState("");
  const [internalStatus, setInternalStatus] = useState<InternalAiStatus | null>(null);
  const [internalBusy, setInternalBusy] = useState(false);
  const [internalSaved, setInternalSaved] = useState(false);
  const [internalTesting, setInternalTesting] = useState(false);
  const [internalTestResult, setInternalTestResult] = useState<{ ok: boolean; message: string } | null>(null);
  const [internalModels, setInternalModels] = useState<string[] | null>(null);
  const [internalModelsLoading, setInternalModelsLoading] = useState(false);
  const [internalModelsError, setInternalModelsError] = useState<string | null>(null);
  const [mcpDialogOpen, setMcpDialogOpen] = useState(false);
  const [permissionDialogOpen, setPermissionDialogOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setError(null);
    setInternalTestResult(null);
    try {
      const [mcpStatus, permissionMode, watchMaxMinutes, internalConfig, internalState, defaultPrompt] =
        await Promise.all([
          tauriCommands.ai.mcpStatus(),
          tauriCommands.ai.getPermissionMode(),
          tauriCommands.ai.getWatchMaxMinutes(),
          tauriCommands.ai.internalConfigGet().catch(() => null),
          tauriCommands.ai.internalStatus().catch(() => null),
          tauriCommands.ai.internalDefaultPrompt().catch(() => ""),
        ]);
      setStatus(mcpStatus);
      setMode(permissionMode);
      setWatchMinutes(watchMaxMinutes);
      const defaultPromptText = typeof defaultPrompt === "string" ? defaultPrompt : "";
      if (internalConfig) {
        const systemPrompt = internalConfig.systemPrompt ?? "";
        setInternalDraft({
          ...internalConfig,
          systemPrompt,
          thinkingLevel: internalConfig.thinkingLevel ?? "default",
          promptCache: internalConfig.promptCache ?? true,
        });
        setInternalPromptInput(systemPrompt || defaultPromptText);
      }
      if (internalState) setInternalStatus(internalState);
      setInternalDefaultPrompt(defaultPromptText);
    } catch (reason) {
      setError(String(reason));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    void tauriCommands.state.getRooms().then(setMemoryRooms).catch(() => {});
  }, []);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void tauriCommands.ai.internalStatus().then(setInternalStatus).catch(() => {});
    }, 5000);
    return () => window.clearInterval(timer);
  }, []);

  const updateInternal = (patch: Partial<InternalAiConfig>) => {
    setInternalDraft((draft) => (draft ? { ...draft, ...patch } : draft));
    if ("baseUrl" in patch || "apiKey" in patch || "model" in patch) {
      setInternalTestResult(null);
    }
    if ("baseUrl" in patch || "apiKey" in patch) {
      setInternalModels(null);
      setInternalModelsError(null);
    }
  };

  const fetchInternalModels = async () => {
    if (!internalDraft || internalModelsLoading) return;
    if (!internalDraft.baseUrl.trim()) {
      setInternalModelsError(translate("mcp.internalModelsNeedUrl"));
      return;
    }
    setInternalModelsLoading(true);
    setInternalModels(null);
    setInternalModelsError(null);
    try {
      const list = await tauriCommands.ai.internalModels(internalDraft);
      const models = Array.isArray(list) ? list : [];
      setInternalModels(models);
      if (models.length === 0) {
        setInternalModelsError(translate("mcp.internalModelsEmpty"));
      }
    } catch (reason) {
      setInternalModelsError(translate("mcp.internalModelsFailed", { error: String(reason) }));
    } finally {
      setInternalModelsLoading(false);
    }
  };

  const testInternal = async () => {
    if (!internalDraft || internalTesting) return;
    if (!internalDraft.baseUrl.trim() || !internalDraft.model.trim()) {
      setInternalTestResult({ ok: false, message: translate("mcp.internalTestEmpty") });
      return;
    }
    setInternalTesting(true);
    setInternalTestResult(null);
    try {
      const result = await tauriCommands.ai.internalConfigTest(internalDraft);
      setInternalTestResult({
        ok: true,
        message: translate("mcp.internalTestSuccess", {
          model: result.model,
          latency: result.latencyMs,
          reply: result.reply,
        }),
      });
    } catch (reason) {
      setInternalTestResult({
        ok: false,
        message: translate("mcp.internalTestFailed", { error: String(reason) }),
      });
    } finally {
      setInternalTesting(false);
    }
  };

  const saveInternal = async () => {
    if (!internalDraft) return;
    setInternalBusy(true);
    setError(null);
    try {
      const saved = await tauriCommands.ai.internalConfigSet(internalDraft);
      setInternalDraft(saved);
      setInternalPromptInput(saved.systemPrompt || internalDefaultPrompt);
      setInternalSaved(true);
      setTimeout(() => setInternalSaved(false), 1500);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setInternalBusy(false);
    }
  };

  const loadMemory = useCallback(async (scopeValue: string) => {
    const global = scopeValue === "global";
    try {
      const entry = await tauriCommands.ai.memoryGet(
        global ? "global" : "room",
        global ? undefined : Number(scopeValue),
      );
      setMemoryContent(entry?.content ?? "");
      setMemoryMeta(entry ? { chars: entry.chars, updatedAt: entry.updatedAt } : null);
    } catch (reason) {
      setError(String(reason));
    }
  }, []);

  useEffect(() => {
    void loadMemory(memoryScope);
  }, [memoryScope, loadMemory]);

  const saveMemory = async () => {
    if (!memoryContent.trim()) {
      setError(translate("mcp.emptyMemory"));
      return;
    }
    setMemoryBusy(true);
    setError(null);
    try {
      const global = memoryScope === "global";
      const entry = await tauriCommands.ai.memorySet(
        global ? "global" : "room",
        global ? undefined : Number(memoryScope),
        memoryContent,
      );
      setMemoryMeta({ chars: entry.chars, updatedAt: entry.updatedAt });
      setMemorySaved(true);
      setTimeout(() => setMemorySaved(false), 1500);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setMemoryBusy(false);
    }
  };

  const deleteMemory = async () => {
    if (!window.confirm(translate("mcp.confirmDelete"))) return;
    setMemoryBusy(true);
    setError(null);
    try {
      const global = memoryScope === "global";
      await tauriCommands.ai.memoryDelete(
        global ? "global" : "room",
        global ? undefined : Number(memoryScope),
      );
      setMemoryContent("");
      setMemoryMeta(null);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setMemoryBusy(false);
    }
  };

  useTauriEvent<AiPermissionMode>("ai-permission-changed", (next) => {
    setMode(next);
  });

  useTauriEvent<{ scope: string; roomId?: number; updatedAt?: number }>(
    "ai-memory-changed",
    (payload) => {
      if (
        (payload.scope === "global" && memoryScope === "global") ||
        (payload.scope === "room" && memoryScope === String(payload.roomId ?? ""))
      ) {
        void loadMemory(memoryScope);
      }
    },
  );

  const copy = async (text: string, key: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(key);
      setTimeout(() => setCopied(null), 1500);
    } catch {
      setError(translate("mcp.clipboardFailed"));
    }
  };

  const loadToken = async () => {
    try {
      setToken(await tauriCommands.ai.mcpToken());
    } catch (reason) {
      setError(String(reason));
    }
  };

  const toggleServer = async (start: boolean) => {
    setBusy(true);
    try {
      setStatus(start ? await tauriCommands.ai.mcpStart() : await tauriCommands.ai.mcpStop());
      if (start) await loadToken();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  };

  const regenerate = async () => {
    setBusy(true);
    try {
      setToken(await tauriCommands.ai.mcpRegenerateToken());
      setCopied(null);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  };

  const selectMode = async (next: AiPermissionMode) => {
    setBusy(true);
    try {
      await tauriCommands.ai.setPermissionMode(next);
      setMode(next);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  };

  const selectWatchMinutes = async (minutes: number) => {
    setBusy(true);
    try {
      await tauriCommands.ai.setWatchMaxMinutes(minutes);
      setWatchMinutes(minutes);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  };

  const clientConfig = useMemo(() => {
    if (!status?.endpoint) return "";
    return JSON.stringify(
      {
        mcpServers: {
          deskradio: {
            type: "http",
            url: status.endpoint,
            headers: { Authorization: `Bearer ${token ?? translate("mcp.tokenPlaceholder")}` },
          },
        },
      },
      null,
      2,
    );
  }, [status?.endpoint, token, translate]);

  const usingCustomInternalPrompt = Boolean(internalDraft?.systemPrompt);
  const invalidTrigger = internalDraft && (
    internalDraft.intervalSeconds < 10 || internalDraft.intervalSeconds > 600 ||
    (internalDraft.smartTrigger && (
      internalDraft.minDanmaku < 1 || internalDraft.maxDanmaku > 2000 ||
      internalDraft.minDanmaku > internalDraft.maxDanmaku
    ))
  );

  return (
    <section className="flex h-full min-h-0 select-none flex-col">
      <PageHeader
        title={translate("mcp.title")}
        description={translate("mcp.description")}
        actions={
          <button
            type="button"
            className="settings-action inline-flex items-center gap-1.5"
            onClick={() => void refresh()}
            disabled={busy}
          >
            <RefreshCw className="h-3.5 w-3.5" />{translate("mcp.refresh")}
          </button>
        }
      />

      <div className="min-h-0 flex-1 overflow-y-auto pb-8">
        {error && (
          <p className="mb-4 rounded-md bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:bg-rose-500/10 dark:text-rose-300" role="alert">
            {error}
          </p>
        )}

        {/* ── MCP 服务概览 ─────────────────────────────────── */}
        <section className="border-t border-subtle py-5">
          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0">
              <h3 className="flex items-center gap-2 text-[13px] font-medium text-ink">
                <Terminal className="h-4 w-4" />{translate("mcp.server")}
              </h3>
              <p className="mt-1 text-xs text-ink-muted">
                {status?.running
                  ? translate("mcp.running", { value: status.endpoint })
                  : status?.error
                    ? status.error
                    : translate("mcp.stopped")}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-2">
              <button
                type="button"
                className="settings-action inline-flex items-center gap-1.5"
                onClick={() => setMcpDialogOpen(true)}
              >
                <Settings2 className="h-3.5 w-3.5" />{translate("mcp.config")}
              </button>
              <button
                type="button"
                className="settings-action shrink-0"
                disabled={busy}
                onClick={() => void toggleServer(!status?.running)}
              >
                {status?.running ? translate("mcp.stop") : translate("mcp.start")}
              </button>
            </div>
          </div>
        </section>

        {/* ── 权限模式概览 ─────────────────────────────────── */}
        <section className="border-t border-subtle py-5">
          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0">
              <h3 className="flex items-center gap-2 text-[13px] font-medium text-ink">
                <ShieldCheck className="h-4 w-4" />{translate("mcp.mode")}
              </h3>
              <p className="mt-1 text-xs text-ink-muted">
                {translate("mcp.current")} {MODES.find((item) => item.value === mode)?.label ?? mode}
                {" · "}
                {MODES.find((item) => item.value === mode)?.description}
              </p>
            </div>
            <button
              type="button"
              className="settings-action inline-flex shrink-0 items-center gap-1.5"
              onClick={() => setPermissionDialogOpen(true)}
            >
              <Settings2 className="h-3.5 w-3.5" />{translate("mcp.edit")}
            </button>
          </div>
        </section>

        {/* ── 内置解读 ───────────────────────────────────── */}
        <section className="border-t border-subtle py-5">
          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0">
              <h3 className="flex items-center gap-2 text-[13px] font-medium text-ink">
                <Bot className="h-4 w-4" />{translate("mcp.internalAi")}
              </h3>
              <p className="mt-1 text-xs text-ink-muted">
                {translate("mcp.internalAiHint")}
              </p>
            </div>
            {internalDraft && (
              <button
                type="button"
                disabled={internalBusy}
                aria-pressed={internalDraft.enabled}
                onClick={() => updateInternal({ enabled: !internalDraft.enabled })}
                className={
                  internalDraft.enabled
                    ? "shrink-0 rounded-md border border-brand/30 bg-brand/10 px-3 py-1.5 text-[12px] font-medium text-brand"
                    : "shrink-0 rounded-md border border-subtle px-3 py-1.5 text-[12px] text-ink-muted hover:bg-slate-50 dark:hover:bg-white/[0.03]"
                }
              >
                {translate(internalDraft.enabled ? "mcp.enabled" : "mcp.disabled")}
              </button>
            )}
          </div>
          {internalDraft && (
            <>
              <div className="mt-3 space-y-3">
                <label className="block">
                  <span className="mb-1.5 block text-xs font-medium text-ink">{translate("mcp.baseUrl")}</span>
                  <input
                    type="text"
                    value={internalDraft.baseUrl}
                    onChange={(event) => updateInternal({ baseUrl: event.target.value })}
                    placeholder={translate("mcp.baseUrlPlaceholder")}
                    className="w-full rounded-md border border-subtle bg-transparent px-3 py-2 text-[12px] text-ink outline-none focus:border-brand/50"
                  />
                </label>
                <div className="grid gap-3 sm:grid-cols-2">
                  <label className="block">
                    <span className="mb-1.5 block text-xs font-medium text-ink">{translate("mcp.apiKey")}</span>
                    <input
                      type="password"
                      autoComplete="off"
                      value={internalDraft.apiKey}
                      onChange={(event) => updateInternal({ apiKey: event.target.value })}
                      placeholder={translate("mcp.apiKeyPlaceholder")}
                      className="w-full rounded-md border border-subtle bg-transparent px-3 py-2 text-[12px] text-ink outline-none focus:border-brand/50"
                    />
                  </label>
                  <label className="block">
                    <span className="mb-1.5 block text-xs font-medium text-ink">{translate("mcp.model")}</span>
                    <input
                      type="text"
                      value={internalDraft.model}
                      onChange={(event) => updateInternal({ model: event.target.value })}
                      placeholder={translate("mcp.modelPlaceholder")}
                      className="w-full rounded-md border border-subtle bg-transparent px-3 py-2 text-[12px] text-ink outline-none focus:border-brand/50"
                    />
                  </label>
                </div>
                <div className="rounded-md border border-subtle bg-black/[0.02] p-3 dark:bg-white/[0.03]">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="min-w-0">
                      <p className="text-xs font-medium text-ink">{translate("mcp.internalTestTitle")}</p>
                      <p className="mt-0.5 text-[11px] leading-relaxed text-ink-muted">
                        {translate("mcp.internalTestHint")}
                      </p>
                    </div>
                    <div className="flex shrink-0 flex-wrap items-center gap-2">
                      <button
                        type="button"
                        disabled={internalModelsLoading || internalBusy}
                        onClick={() => void fetchInternalModels()}
                        className="settings-action shrink-0"
                        title={translate("mcp.internalModelsHint")}
                      >
                        {internalModelsLoading ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <RefreshCw className="h-3.5 w-3.5" />
                        )}
                        {internalModelsLoading
                          ? translate("mcp.internalModelsLoading")
                          : translate("mcp.internalModelsFetch")}
                      </button>
                      <button
                        type="button"
                        disabled={internalTesting || internalBusy}
                        onClick={() => void testInternal()}
                        className="settings-action shrink-0"
                      >
                        {internalTesting ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <FlaskConical className="h-3.5 w-3.5" />
                        )}
                        {internalTesting ? translate("mcp.internalTesting") : translate("mcp.internalTest")}
                      </button>
                    </div>
                  </div>
                  {internalModels && internalModels.length > 0 && (
                    <div className="mt-2">
                      <div className="settings-select-wrap" style={{ width: "100%" }}>
                        <Select
                          value={internalModels.includes(internalDraft.model) ? internalDraft.model : ""}
                          onValueChange={(value) => updateInternal({ model: value })}
                        >
                          <SelectTrigger
                            aria-label={translate("mcp.internalModelsPick")}
                            className="settings-select-trigger"
                          >
                            {internalDraft.model || translate("mcp.internalModelsPick")}
                          </SelectTrigger>
                          <SelectContent>
                            {internalModels.map((model) => (
                              <SelectItem key={model} value={model}>
                                {model}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      </div>
                      <p className="mt-1 text-[11px] text-ink-muted">
                        {translate("mcp.internalModelsPickHint", { count: internalModels.length })}
                      </p>
                    </div>
                  )}
                  {internalModelsError && (
                    <p className="mt-2 break-words rounded-md bg-rose-50 px-2.5 py-2 text-[11px] leading-relaxed text-rose-700 dark:bg-rose-500/10 dark:text-rose-300">
                      {internalModelsError}
                    </p>
                  )}
                  {internalTestResult && (
                    <p
                      role="status"
                      className={`mt-2 break-words rounded-md px-2.5 py-2 text-[11px] leading-relaxed ${
                        internalTestResult.ok
                          ? "bg-emerald-50 text-emerald-700 dark:bg-emerald-500/10 dark:text-emerald-300"
                          : "bg-rose-50 text-rose-700 dark:bg-rose-500/10 dark:text-rose-300"
                      }`}
                    >
                      {internalTestResult.message}
                    </p>
                  )}
                </div>
                <div>
                  <span className="block text-xs font-medium text-ink">{translate("mcp.inputContent")}</span>
                  <div className="mt-1.5 flex flex-wrap gap-2">
                    {(["danmaku", "danmaku+transcript"] as const).map((value) => {
                      const active = internalDraft.inputMode === value;
                      return (
                        <button
                          key={value}
                          type="button"
                          disabled={internalBusy}
                          aria-pressed={active}
                          onClick={() => updateInternal({ inputMode: value })}
                          className={
                            active
                              ? "rounded-md border border-brand/30 bg-brand/10 px-3 py-1.5 text-[12px] font-medium text-brand"
                              : "rounded-md border border-subtle px-3 py-1.5 text-[12px] text-ink-muted hover:bg-slate-50 dark:hover:bg-white/[0.03]"
                          }
                        >
                          {translate(value === "danmaku" ? "mcp.inputDanmaku" : "mcp.inputDanmakuTranscript")}
                        </button>
                      );
                    })}
                  </div>
                  {withSpeech && (
                    <p role="status" className="mt-1.5 text-[11px] leading-relaxed text-ink-muted">
                      {modelReady === false
                        ? translate("mcp.asrMissing")
                        : !speechEnabled
                          ? translate("mcp.asrDisabled")
                          : translate("mcp.asrHint")}
                    </p>
                  )}
                </div>
                <fieldset disabled={internalBusy} className="min-w-0">
                  <legend className="text-xs font-medium text-ink">{translate("mcp.triggerMode")}</legend>
                  <div className="mt-1.5 flex flex-wrap gap-2">
                    {[true, false].map((smart) => (
                      <button
                        key={String(smart)}
                        type="button"
                        aria-pressed={internalDraft.smartTrigger === smart}
                        onClick={() => updateInternal({ smartTrigger: smart })}
                        className={
                          internalDraft.smartTrigger === smart
                            ? "rounded-md border border-brand/30 bg-brand/10 px-3 py-1.5 text-[12px] font-medium text-brand"
                            : "rounded-md border border-subtle px-3 py-1.5 text-[12px] text-ink-muted hover:bg-slate-50 dark:hover:bg-white/[0.03]"
                        }
                      >
                        {translate(smart ? "mcp.smartTrigger" : "mcp.fixedTrigger")}
                      </button>
                    ))}
                  </div>
                  <div className="mt-2 flex flex-wrap gap-3">
                    {(["intervalSeconds", "minDanmaku", "maxDanmaku"] as const).map((key) => {
                      const interval = key === "intervalSeconds";
                      if (!interval && !internalDraft.smartTrigger) return null;
                      return (
                        <label key={key} className="flex items-center gap-1.5">
                          <span className="text-xs text-ink">{translate(`mcp.${key}`)}</span>
                          <input
                            type="number"
                            min={interval ? 10 : 1}
                            max={interval ? 600 : 2000}
                            value={internalDraft[key] || ""}
                            onChange={(event) => {
                              const next = Math.trunc(Number(event.target.value));
                              updateInternal({ [key]: Math.max(0, Math.min(9999, next)) });
                            }}
                            className="numeric w-20 rounded-md border border-subtle bg-transparent px-2 py-1.5 text-[12px] text-ink outline-none focus:border-brand/50"
                          />
                          {interval && <span className="text-xs text-ink-muted">{translate("mcp.secondsUnit")}</span>}
                        </label>
                      );
                    })}
                  </div>
                  <p className="mt-1.5 text-[11px] leading-relaxed text-ink-muted">
                    {internalDraft.smartTrigger
                      ? translate(withSpeech ? "mcp.smartSpeechHint" : "mcp.smartHint")
                      : translate("mcp.fixedHint")}
                  </p>
                  {invalidTrigger && (
                    <p role="alert" className="mt-1 text-[11px] text-rose-600 dark:text-rose-400">
                      {translate("mcp.triggerError")}
                    </p>
                  )}
                </fieldset>
                <div>
                  <span className="block text-xs font-medium text-ink">{translate("mcp.thinkingLevel")}</span>
                  <div className="mt-1.5 flex flex-wrap gap-2">
                    {THINKING_LEVELS.map((option) => {
                      const active = (internalDraft.thinkingLevel ?? "default") === option.value;
                      return (
                        <button
                          key={option.value}
                          type="button"
                          disabled={internalBusy}
                          aria-pressed={active}
                          onClick={() => updateInternal({ thinkingLevel: option.value })}
                          className={
                            active
                              ? "rounded-md border border-brand/30 bg-brand/10 px-3 py-1.5 text-[12px] font-medium text-brand"
                              : "rounded-md border border-subtle px-3 py-1.5 text-[12px] text-ink-muted hover:bg-slate-50 dark:hover:bg-white/[0.03]"
                          }
                        >
                          {option.label}
                        </button>
                      );
                    })}
                  </div>
                  <p className="mt-1.5 text-[11px] leading-relaxed text-ink-muted">
                    {translate("mcp.thinkingHint")}
                  </p>
                </div>
                <div>
                  <button
                    type="button"
                    disabled={internalBusy}
                    aria-pressed={internalDraft.includeFrame}
                    aria-describedby="internal-include-frame-hint"
                    onClick={() => updateInternal({ includeFrame: !internalDraft.includeFrame })}
                    className={
                      internalDraft.includeFrame
                        ? "rounded-md border border-brand/30 bg-brand/10 px-3 py-1.5 text-[12px] font-medium text-brand"
                        : "rounded-md border border-subtle px-3 py-1.5 text-[12px] text-ink-muted hover:bg-slate-50 dark:hover:bg-white/[0.03]"
                    }
                  >
                    {translate("mcp.includeFrame")}
                  </button>
                  <p id="internal-include-frame-hint" className="mt-1.5 text-[11px] text-ink-muted">
                    {translate("mcp.includeFrameHint")}
                  </p>
                </div>
                <div>
                  <button
                    type="button"
                    disabled={internalBusy}
                    aria-pressed={internalDraft.promptCache !== false}
                    aria-describedby="internal-prompt-cache-hint"
                    onClick={() =>
                      updateInternal({ promptCache: internalDraft.promptCache === false })
                    }
                    className={
                      internalDraft.promptCache !== false
                        ? "rounded-md border border-brand/30 bg-brand/10 px-3 py-1.5 text-[12px] font-medium text-brand"
                        : "rounded-md border border-subtle px-3 py-1.5 text-[12px] text-ink-muted hover:bg-slate-50 dark:hover:bg-white/[0.03]"
                    }
                  >
                    {translate("mcp.promptCache")}
                  </button>
                  <p id="internal-prompt-cache-hint" className="mt-1.5 text-[11px] text-ink-muted">
                    {translate("mcp.promptCacheHint")}
                  </p>
                </div>
                <div>
                  <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1.5">
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                      <label
                        htmlFor="internal-system-prompt"
                        className="text-xs font-medium text-ink"
                      >
                        {translate("mcp.internalPrompt")}
                      </label>
                      <span
                        className={
                          usingCustomInternalPrompt
                            ? "rounded-md border border-brand/30 bg-brand/10 px-1.5 py-0.5 text-[10px] font-medium text-brand"
                            : "rounded-md border border-subtle px-1.5 py-0.5 text-[10px] text-ink-muted"
                        }
                      >
                        {translate(
                          usingCustomInternalPrompt
                            ? "mcp.internalPromptCustom"
                            : "mcp.internalPromptDefault",
                        )}
                      </span>
                    </div>
                    <button
                      type="button"
                      disabled={internalBusy || !usingCustomInternalPrompt}
                      onClick={() => {
                        updateInternal({ systemPrompt: "" });
                        setInternalPromptInput(internalDefaultPrompt);
                      }}
                      className="rounded-md border border-subtle px-2.5 py-1 text-[11px] text-ink-muted hover:bg-slate-50 hover:text-ink disabled:cursor-not-allowed disabled:opacity-50 dark:hover:bg-white/[0.03]"
                    >
                      {translate("mcp.internalPromptReset")}
                    </button>
                  </div>
                  <textarea
                    id="internal-system-prompt"
                    rows={10}
                    maxLength={8000}
                    value={internalPromptInput}
                    onChange={(event) => {
                      const next = event.target.value;
                      setInternalPromptInput(next);
                      updateInternal({ systemPrompt: next });
                    }}
                    className="mt-1.5 w-full resize-y rounded-md border border-subtle bg-transparent px-3 py-2 text-[12px] leading-relaxed text-ink outline-none focus:border-brand/50"
                  />
                  <div className="mt-1.5 flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
                    <p className="min-w-0 flex-1 basis-60 text-[11px] leading-relaxed text-ink-muted">
                      {translate("mcp.internalPromptHint")}
                    </p>
                    <span className="numeric shrink-0 text-[11px] text-ink-muted">
                      {internalPromptInput.length}{" " + translate("mcp.characterLimit")}
                    </span>
                  </div>
                </div>
              </div>
              <div className="mt-3 flex flex-wrap items-center justify-between gap-3">
                <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-4 gap-y-1 text-[11px] text-ink-muted">
                  <span>
                    {translate("mcp.lastRunAt") + " "}
                    {internalStatus?.lastRunAt
                      ? formatDate(new Date(internalStatus.lastRunAt * 1000), {
                          dateStyle: "short",
                          timeStyle: "short",
                        })
                      : translate("mcp.neverRun")}
                    {internalStatus?.lastTrigger && ` · ${translate(`mcp.trigger.${internalStatus.lastTrigger}`)}`}
                  </span>
                  {internalStatus?.lastTranscriptCount != null && (
                    <span>{translate("mcp.lastTranscriptCount", { amount: internalStatus.lastTranscriptCount })}</span>
                  )}
                  {internalStatus?.pendingDanmaku != null && (
                    <span>{translate("mcp.pendingDanmaku", { amount: internalStatus.pendingDanmaku })}</span>
                  )}
                  {internalStatus?.lastError && (
                    <span className="text-rose-600 dark:text-rose-400">
                      {translate("mcp.lastError") + " "}{internalStatus.lastError}
                    </span>
                  )}
                  {internalStatus?.lastUsage && (
                    <span className="numeric tabular-nums">
                      {translate("mcp.usageLine", {
                        prompt: internalStatus.lastUsage.promptTokens,
                        cache: internalStatus.lastUsage.cacheHitTokens,
                        completion: internalStatus.lastUsage.completionTokens,
                        reasoning: internalStatus.lastUsage.reasoningTokens,
                      })}
                    </span>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-2">
                  <button
                    type="button"
                    disabled={internalBusy || internalTesting || Boolean(invalidTrigger)}
                    onClick={() => void saveInternal()}
                    className="workspace-button"
                  >
                    {internalSaved ? translate("mcp.saved") : translate("mcp.save")}
                  </button>
                </div>
              </div>
            </>
          )}
        </section>

        {/* ── 长会话 ─────────────────────────────────────── */}
        <section className="border-t border-subtle py-5">
          <h3 className="flex items-center gap-2 text-[13px] font-medium text-ink">
            <Clock className="h-4 w-4" />{translate("mcp.watchLimit")}
          </h3>
          <p className="mt-1 text-xs text-ink-muted">
            {translate("mcp.watchHint")}
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            {WATCH_MINUTES.map((item) => {
              const active = watchMinutes === item.value;
              return (
                <button
                  key={item.value}
                  type="button"
                  disabled={busy}
                  onClick={() => void selectWatchMinutes(item.value)}
                  aria-pressed={active}
                  className={
                    active
                      ? "rounded-md border border-brand/30 bg-brand/10 px-3 py-1.5 text-[12px] font-medium text-brand"
                      : "rounded-md border border-subtle px-3 py-1.5 text-[12px] text-ink-muted hover:bg-slate-50 dark:hover:bg-white/[0.03]"
                  }
                >
                  {item.label}
                </button>
              );
            })}
          </div>
          <p className="mt-2 text-[11px] text-ink-muted">
            {translate("mcp.bufferHint")}
          </p>
        </section>

        {/* ── 直播记忆 ───────────────────────────────────── */}
        <section className="border-t border-subtle py-5">
          <h3 className="flex items-center gap-2 text-[13px] font-medium text-ink">
            <Brain className="h-4 w-4" />{translate("mcp.memory")}
          </h3>
          <p className="mt-1 text-xs text-ink-muted">
            {translate("mcp.memoryHint")}
          </p>
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <div className="settings-select-wrap" style={{ width: 240 }}>
              <Select value={memoryScope} onValueChange={setMemoryScope}>
                <SelectTrigger aria-label={translate("mcp.scope")} className="settings-select-trigger" />
                <SelectContent>
                  <SelectItem value="global">{translate("mcp.global")}</SelectItem>
                  {memoryRooms.map((room) => (
                    <SelectItem key={room.roomId} value={String(room.roomId)}>
                      {room.roomId} · {room.uname}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            {memoryMeta && (
              <span className="text-[11px] text-ink-muted">
                {translate("mcp.updatedAt") + " "}{formatDate(new Date(memoryMeta.updatedAt * 1000), { dateStyle: "short", timeStyle: "short" })}
              </span>
            )}
          </div>
          <textarea
            rows={8}
            value={memoryContent}
            onChange={(event) => setMemoryContent(event.target.value)}
            placeholder={translate("mcp.memoryPlaceholder")}
            className="mt-2 w-full resize-y rounded-md border border-subtle bg-transparent px-3 py-2 text-[12px] leading-relaxed text-ink outline-none focus:border-brand/50"
          />
          <div className="mt-2 flex items-center justify-between gap-3">
            <span className="numeric text-[11px] text-ink-muted">{memoryContent.length}{" " + translate("mcp.characterLimit")}</span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={memoryBusy}
                onClick={() => void deleteMemory()}
                className="rounded-md border border-subtle px-3 py-1.5 text-[12px] text-ink-muted hover:bg-rose-50 hover:text-rose-600 disabled:opacity-50 dark:hover:bg-rose-500/10"
              >
                {translate("mcp.delete")}
              </button>
              <button
                type="button"
                disabled={memoryBusy}
                onClick={() => void saveMemory()}
                className="workspace-button"
              >
                {memorySaved ? translate("mcp.saved") : translate("mcp.save")}
              </button>
            </div>
          </div>
        </section>

      </div>

      {mcpDialogOpen && (
        <Modal title={translate("mcp.mcpConfig")} onClose={() => setMcpDialogOpen(false)} wide>
          <div className="space-y-4">
            <div className="flex items-start justify-between gap-4">
              <div className="min-w-0">
                <p className="text-xs text-ink-muted">
                  {status?.running
                    ? translate("mcp.running", { value: status.endpoint })
                    : status?.error
                      ? status.error
                      : translate("mcp.stopped")}
                </p>
                <p className="mt-1 text-[11px] text-ink-muted">
                  {translate("mcp.transport")}
                </p>
              </div>
              <button
                type="button"
                className="settings-action shrink-0"
                disabled={busy}
                onClick={() => void toggleServer(!status?.running)}
              >
                {status?.running ? translate("mcp.stop") : translate("mcp.start")}
              </button>
            </div>

            {status?.running && (
              <>
                <div>
                  <div className="mb-1.5 flex items-center justify-between">
                    <span className="text-xs font-medium text-ink">{translate("mcp.token")}</span>
                    <div className="flex gap-2">
                      <button
                        type="button"
                        className="settings-action text-[11px]"
                        onClick={() => void (token ? copy(token, "token") : loadToken())}
                      >
                        {token ? (copied === "token" ? translate("mcp.copied") : translate("mcp.copy")) : translate("mcp.show")}
                      </button>
                      <button
                        type="button"
                        className="settings-action inline-flex items-center gap-1 text-[11px]"
                        disabled={busy}
                        onClick={() => void regenerate()}
                      >
                        <RotateCcw className="h-3 w-3" />{translate("mcp.reset")}
                      </button>
                    </div>
                  </div>
                  <code className="block break-all rounded-md bg-slate-100 px-2.5 py-2 font-mono text-[11px] text-ink dark:bg-white/[0.06]">
                    {token ?? "••••••••••••••••••••••••••••••••••"}
                  </code>
                  <p className="mt-1.5 text-[11px] text-ink-muted">
                    {translate("mcp.clientRequires") + " "}<code className="font-mono">Authorization: Bearer &lt;token&gt;</code>{translate("mcp.resetWarning")}
                  </p>
                </div>

                <div>
                  <div className="mb-1.5 flex items-center justify-between">
                    <span className="text-xs font-medium text-ink">{translate("mcp.clientConfig")}</span>
                    <button
                      type="button"
                      className="settings-action inline-flex items-center gap-1 text-[11px]"
                      onClick={() => void copy(clientConfig, "config")}
                    >
                      {copied === "config" ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
                      {copied === "config" ? translate("mcp.copied") : translate("mcp.copy")}
                    </button>
                  </div>
                  <pre className="max-h-56 overflow-auto rounded-md bg-slate-100 px-2.5 py-2 font-mono text-[11px] leading-relaxed text-ink dark:bg-white/[0.06]">
                    {clientConfig}
                  </pre>
                  <p className="mt-1.5 text-[11px] text-ink-muted">
                    {translate("mcp.clientHint")}
                  </p>
                </div>
              </>
            )}

            <p className="text-[11px] text-ink-muted">
              {translate("mcp.audit") + " "}<code className="font-mono">ai.log</code>
              {translate("mcp.auditHint")}
            </p>
          </div>
        </Modal>
      )}

      {permissionDialogOpen && (
        <Modal title={translate("mcp.mode")} onClose={() => setPermissionDialogOpen(false)}>
          <p className="text-xs text-ink-muted">
            {translate("mcp.rules")}
          </p>
          <div className="mt-3 space-y-2">
            {MODES.map((item) => {
              const active = mode === item.value;
              return (
                <button
                  key={item.value}
                  type="button"
                  disabled={busy}
                  onClick={() => void selectMode(item.value)}
                  className={
                    active
                      ? "flex w-full items-start gap-3 rounded-md border border-brand/30 bg-brand/10 px-3 py-2.5 text-left"
                      : "flex w-full items-start gap-3 rounded-md border border-subtle px-3 py-2.5 text-left hover:bg-slate-50 dark:hover:bg-white/[0.03]"
                  }
                >
                  <span
                    className={
                      active
                        ? "mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-brand text-white"
                        : "mt-0.5 h-4 w-4 shrink-0 rounded-full border border-slate-300 dark:border-white/20"
                    }
                  >
                    {active && <Check className="h-2.5 w-2.5" />}
                  </span>
                  <span className="min-w-0">
                    <span className="block text-[13px] font-medium text-ink">{item.label}</span>
                    <span className="mt-0.5 block text-[11px] text-ink-muted">{item.description}</span>
                  </span>
                </button>
              );
            })}
          </div>
          {mode === "full" && (
            <p className="mt-3 flex items-start gap-1.5 rounded-md bg-rose-50 px-2.5 py-2 text-[11px] text-rose-700 dark:bg-rose-500/10 dark:text-rose-300">
              <ShieldAlert className="mt-px h-3.5 w-3.5 shrink-0" />
              {translate("mcp.fullWarning")}
            </p>
          )}
        </Modal>
      )}
    </section>
  );
}
