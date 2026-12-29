import { useTranslation as useDesktopTranslation } from "@/i18n";
import { FloatingPanel } from "@/components/danmaku/FloatingPanel";
import { PanelListRow, PanelSection } from "@/components/ui/DanmakuPanel";
import { COMPOSER_KEYS, GLOBAL_SHORTCUT_ACTIONS, ZOOM_SHORTCUT_ACTIONS } from "@/lib/shortcuts";
import { useSettingsStore } from "@/stores/settings-store";

interface ShortcutsPanelProps {
  onClose: () => void;
}

function ShortcutKey({ value, unassigned }: { value: string | null; unassigned: string }) {
  if (!value) {
    return <span className="text-[10.5px] text-ink-muted">{unassigned}</span>;
  }
  return (
    <kbd className="inline-flex h-5 items-center rounded-md border border-[var(--panel-border)] bg-[var(--panel-control-bg)] px-1.5 font-mono text-[10.5px] font-medium leading-none text-ink">
      {value}
    </kbd>
  );
}

/** 弹幕窗里的只读快捷键查看面板：展示当前配置，不提供任何修改入口。 */
export function ShortcutsPanel({ onClose }: ShortcutsPanelProps) {
  const { t: translate } = useDesktopTranslation("desktop");
  const shortcuts = useSettingsStore((state) => state.settings.shortcuts);
  const unassigned = translate("shortcuts.unassigned");

  return (
    <FloatingPanel
      title={translate("liveWindow.shortcuts")}
      onClose={onClose}
      extra={
        <span className="rounded-full bg-[var(--panel-control-bg)] px-2 py-0.5 text-[10px] text-ink-muted">
          {translate("liveWindow.shortcutsReadOnly")}
        </span>
      }
    >
      <div className="space-y-1">
        <p className="panel-note mb-2">{translate("liveWindow.shortcutsHint")}</p>

        <PanelSection title={translate("shortcuts.global")}>
          <div className="panel-list">
            {GLOBAL_SHORTCUT_ACTIONS.map((action) => {
              const value = shortcuts[action.key] ?? null;
              return (
                <PanelListRow
                  key={action.key}
                  label={translate(action.title)}
                  right={<ShortcutKey value={value} unassigned={unassigned} />}
                />
              );
            })}
          </div>
        </PanelSection>

        <PanelSection title={translate("shortcuts.app")}>
          <div className="panel-list">
            {ZOOM_SHORTCUT_ACTIONS.map((action) => {
              const value = shortcuts[action.key] ?? null;
              return (
                <PanelListRow
                  key={action.key}
                  label={translate(action.title)}
                  right={<ShortcutKey value={value} unassigned={unassigned} />}
                />
              );
            })}
            <PanelListRow
              label={translate("shortcuts.composer")}
              right={<ShortcutKey value={COMPOSER_KEYS} unassigned={unassigned} />}
            />
            <PanelListRow
              label={translate("shortcuts.danmakuSize")}
              right={<ShortcutKey value={translate("shortcuts.wheel")} unassigned={unassigned} />}
            />
          </div>
        </PanelSection>

      </div>
    </FloatingPanel>
  );
}
