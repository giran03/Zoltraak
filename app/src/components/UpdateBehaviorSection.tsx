import { Section, SelectInput, ErrorStrip } from "./Controls";
import type { useAutosaveSettings } from "../lib/useAutosaveSettings";
import type { UpdateMode } from "../lib/engine";

const MODES: Record<UpdateMode, { label: string; description: string }> = {
  off: { label: "Off", description: "Zoltraak makes no update requests on its own. Check for Updates still works when you press it." },
  notify: { label: "Notify me", description: "Zoltraak checks shortly after launch and every 4 hours, then tells you. It downloads and installs only when you ask." },
  automatic: { label: "Automatic", description: "Zoltraak checks and downloads in the background. It installs and restarts only after 10 minutes without keyboard or mouse input, with no downloads, conversions or Discord uploads running." },
};

export function UpdateBehaviorSection({ settingsState }: { settingsState: ReturnType<typeof useAutosaveSettings> }) {
  const { settings, error, clearError, commit } = settingsState;
  const mode = settings?.updateMode ?? "notify";
  return (
    <Section title="Update Behavior">
      {error && <ErrorStrip message={error} onDismiss={clearError} />}
      <div className="flex flex-wrap items-start justify-between gap-4 py-2">
        <div className="min-w-0">
          <p className="text-[13px] text-ink">Update mode</p>
          <p className="mt-0.5 max-w-[65ch] text-[12px] leading-relaxed text-ink-dim">{MODES[mode].description}</p>
        </div>
        <SelectInput<UpdateMode>
          ariaLabel="Update mode"
          className="!w-44"
          value={mode}
          disabled={!settings}
          onChange={(next) => void commit({ updateMode: next })}
          options={(Object.keys(MODES) as UpdateMode[]).map((value) => ({ value, label: MODES[value].label }))}
        />
      </div>
    </Section>
  );
}
