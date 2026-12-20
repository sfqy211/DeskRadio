import { Sparkles } from "lucide-react";
import { useTranslation } from "@/i18n";

/**
 * 直播弹幕窗「AI」页占位组件。
 * 预留用于后续展示 AI 对实时弹幕与 ASR 语音字幕的解读结果。
 */
export function AiInsightsPanel({
  onBlankMouseDown,
}: {
  onBlankMouseDown?: (event: React.MouseEvent<HTMLDivElement>) => void;
}) {
  const { t } = useTranslation("desktop");
  return (
    <div
      className="flex min-h-0 min-w-0 flex-1 flex-col items-center justify-center gap-2 px-5 text-center"
      onMouseDown={onBlankMouseDown}
    >
      <Sparkles className="h-6 w-6 text-ink-muted opacity-60" />
      <p className="text-xs text-ink-muted">{t("liveWindow.aiReservedTitle")}</p>
      <p className="text-[11px] leading-relaxed text-ink-muted opacity-70">{t("liveWindow.aiReservedHint")}</p>
    </div>
  );
}
