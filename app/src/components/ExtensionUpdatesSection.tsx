import { Button, Section } from "./Controls";
import type { ExtensionUpdates } from "../lib/useExtensionUpdates";

export function ExtensionUpdatesSection({ updates, onOpenExtension }: { updates?: ExtensionUpdates; onOpenExtension: () => void }) {
  const available = updates?.rows.filter(row => row.updateAvailable && !updates.pending.some(p => p.browserId === row.browser.id)) ?? [];
  const pending = updates?.pending.length ?? 0;
  return (
    <Section title="Browser Extension Updates">
      <div className="flex flex-wrap items-center justify-between gap-3 py-2">
        <p className="min-w-0 max-w-[65ch] text-[12px] leading-relaxed text-ink-dim">
          {updates?.bundledVersion ? `Latest extension v${updates.bundledVersion}. ` : ""}
          {updates?.checkedAt ? `Last checked ${new Date(updates.checkedAt).toLocaleTimeString()}. Versions are confirmed from browser connections.` : "Not checked yet."}
        </p>
        <div className="flex flex-wrap gap-2">
          <Button tone="ghost" disabled={!updates || updates.checking || updates.busy !== null} onClick={() => void updates?.refresh(true)}>{updates?.checking ? "Checking..." : "Check extensions"}</Button>
          <Button tone="ghost" onClick={onOpenExtension}>Manage browsers</Button>
        </div>
      </div>
      {updates?.error && <p role="alert" className="border border-danger/45 bg-danger/10 px-3 py-2.5 text-[12px] text-ink">Extension updates need attention: {updates.error}</p>}
      {available.length > 0 && (
        <div role="status" className="flex flex-wrap items-center justify-between gap-3 border border-route/45 bg-route/10 px-3 py-2.5">
          <p className="text-[12px] text-ink">Extension updates available for {available.map(row => row.browser.name).join(", ")}.</p>
          {/* The hook reports failures through a toast and its error state. */}
          <Button disabled={updates?.busy !== null} onClick={() => void updates?.update("auto").catch(() => {})}>Update extensions</Button>
        </div>
      )}
      {pending > 0 && <p role="status" className="border border-caution/45 bg-caution/10 px-3 py-2.5 text-[12px] text-ink">{pending} extension {pending === 1 ? "update is" : "updates are"} waiting for confirmation. Open Manage browsers to finish.</p>}
    </Section>
  );
}
