import { lazy, useEffect, useRef, useState } from "react";
import { SlideGroup } from "./SlideGroup";
import { OutlineRail, OutlineStrip, useSectionOutline } from "./SectionOutline";
import { VisitedPanel } from "./VisitedPanel";
import { Legend } from "./Panel";
import { useAutosaveSettings } from "../lib/useAutosaveSettings";
import { onTabKeyDown } from "../lib/tabKeys";
import { searchSettings, type SettingMatch } from "../lib/settingsSearch";
import { SetupHealth } from "./SetupHealth";
import type { ExtensionUpdates } from "../lib/useExtensionUpdates";
import type { ToastItem } from "./Toast";
const AboutView = lazy(() => import("./AboutView").then(m => ({ default: m.AboutView })));
const AppearanceView = lazy(() => import("./AppearanceView").then(m => ({ default: m.AppearanceView })));
const ExtensionSettings = lazy(() => import("./ExtensionSettings").then(m => ({ default: m.ExtensionSettings })));
const SchedulerView = lazy(() => import("./SchedulerView").then(m => ({ default: m.SchedulerView })));
const SettingsView = lazy(() => import("./SettingsView").then(m => ({ default: m.SettingsView })));
const UpdatesView = lazy(() => import("./UpdatesView").then(m => ({ default: m.UpdatesView })));
import {
  SETTINGS_TABS,
  type SettingsTab,
  type OutlineItem,
  TAB_OUTLINES,
} from "../lib/settingsOutlines";

export {
  SETTINGS_TABS,
  type SettingsTab,
  type OutlineItem,
  TAB_OUTLINES,
};

/**
 * Settings and everything configuration-shaped, behind one destination.
 */
export function SettingsShell({
  tab: controlledTab,
  onTabChange,
  onOpenExtension,
  extensionUpdates,
  onAddToast,
}: {
  tab?: SettingsTab;
  onTabChange?: (tab: SettingsTab) => void;
  onOpenExtension?: () => void;
  extensionUpdates?: ExtensionUpdates;
  onAddToast?: (toast: ToastItem) => void;
}) {
  const [internalTab, setInternalTab] = useState<SettingsTab>("General");
  const tab = controlledTab ?? internalTab;
  const setTab = onTabChange ?? setInternalTab;
  const settings = useAutosaveSettings();

  const shellRef = useRef<HTMLDivElement>(null);
  const outline = useSectionOutline(shellRef, tab, TAB_OUTLINES[tab]);
  const { setActiveSectionId } = outline;
  const [search, setSearch] = useState("");
  const [jump, setJump] = useState<SettingMatch | null>(null);
  const [searchFeedback, setSearchFeedback] = useState<string | null>(null);
  const matches = searchSettings(search);
  const requestJump = (next: SettingMatch) => { setSearch(""); setSearchFeedback(null); setTab(next.tab); setJump(next); };
  useEffect(() => {
    if (!jump || tab !== jump.tab) return;
    let observer: MutationObserver | undefined;
    let finished = false;
    const reveal = () => {
      if (finished) return;
      const target = document.getElementById(jump.id);
      if (!target) return;
      finished = true;
      observer?.disconnect();
      setActiveSectionId(jump.id);
      target.scrollIntoView({ block: "start", behavior: "instant" });
      const control = jump.control ? target.querySelector<HTMLElement>(`[aria-label="${CSS.escape(jump.control)}"]`) : null;
      const focus = control || target;
      if (!control) target.tabIndex = -1;
      focus.focus({ preventScroll: true });
      shellRef.current?.querySelectorAll(".settings-search-hit").forEach(el => el.classList.remove("settings-search-hit"));
      target.classList.add("settings-search-hit");
      setJump(null);
    };
    observer = new MutationObserver(reveal);
    if (shellRef.current) observer.observe(shellRef.current, { childList: true, subtree: true });
    const frame = requestAnimationFrame(reveal);
    const timeout = window.setTimeout(() => { if (!finished) { setSearchFeedback("This setting is unavailable until its panel finishes loading. Try again or check the engine connection."); setJump(null); } }, 3000);
    return () => { cancelAnimationFrame(frame); clearTimeout(timeout); observer?.disconnect(); };
  }, [jump, tab, setActiveSectionId]);
  useEffect(() => { if (jump) return; const timer = window.setTimeout(() => shellRef.current?.querySelectorAll(".settings-search-hit").forEach(el => el.classList.remove("settings-search-hit")), 2500); return () => clearTimeout(timer); }, [jump]);

  return (
    <div ref={shellRef} className="mx-auto w-full max-w-6xl px-4 py-6 sm:px-6">
      {/* Header & Tabs bar */}
      <div className="mb-6 flex flex-col gap-4 border-b border-edge pb-4 sm:flex-row sm:items-center sm:justify-between">
        <div>
          <div className="flex items-center gap-2">
            <Legend className="text-[13px] font-bold uppercase tracking-[0.16em] text-ink">
              Settings Panel
            </Legend>
            <span className="text-[11px] font-mono text-ink-faint">//</span>
            <span className="text-[11px] font-mono font-medium uppercase text-route">{tab}</span>
          </div>
          <p className="mt-0.5 text-[12px] text-ink-dim">
            Configure system parameters, display hardware acceleration, dispatch timetable, and security leases.
          </p>
        </div>

        <SlideGroup
          role="tablist"
          aria-label="Settings sections"
          onKeyDown={onTabKeyDown}
          className="settings-tablist-glass flex w-fit max-w-full overflow-x-auto rounded-hw border border-edge-strong bg-face/50"
        >
          {SETTINGS_TABS.map((t) => (
            <button
              key={t}
              type="button"
              role="tab"
              aria-selected={tab === t}
              tabIndex={tab === t ? 0 : -1}
              onClick={() => setTab(t)}
              className={`focus-ring legend shrink-0 border-r border-edge px-3.5 py-1.5 text-[11px] transition-colors last:border-r-0 ${
                tab === t ? "text-on-signal" : "text-ink-dim hover:bg-face hover:text-ink"
              }`}
            >
              {t}
            </button>
          ))}
        </SlideGroup>
      </div>

      {/* Mobile / Tablet Horizontal Outline Strip */}
      <div className="mb-5">
        <label htmlFor="settings-search" className="mb-2 block text-[12px] text-ink-dim">Find a setting</label>
        <input id="settings-search" type="search" autoComplete="off" spellCheck={false} value={search} onChange={e => setSearch(e.target.value)} placeholder="Search delete, sound, folder, extension…" className="recess focus-ring w-full rounded-hw px-3 py-2 text-[13px] text-ink" aria-controls="settings-search-results" onKeyDown={e => { if (e.key === "Escape") setSearch(""); if (e.key === "Enter" && matches[0]) { e.preventDefault(); requestJump(matches[0]); } }} />
        {searchFeedback && <p role="status" className="mt-2 text-[12px] text-danger">{searchFeedback}</p>}
        {search.trim() && <div id="settings-search-results" className="mt-2 border border-edge bg-face p-2">
          <p role="status" className="px-2 py-1 text-[11px] text-ink-dim">{matches.length ? `${matches.length} settings found. Choose a result to jump to it.` : "No settings found. Try another term."}</p>
          {matches.map((match, i) => <button key={`${match.tab}-${match.id}-${i}`} type="button" className="focus-ring flex w-full items-center justify-between gap-4 px-2 py-2 text-left text-[12px] text-ink hover:bg-recess" onClick={() => requestJump(match)}><span>{match.label}</span><span className="text-ink-dim">{match.tab}</span></button>)}
        </div>}
      </div>
      <OutlineStrip outline={outline} />

      {/* Two-column layout: Left Outline Rail + Right Content Area */}
      <div className="flex flex-col gap-8 lg:flex-row lg:items-start">
        <OutlineRail name={tab} outline={outline} />

        {/* Right Side Settings Panels */}
        <div className="min-w-0 flex-1 pb-48">
          <VisitedPanel active={tab === "General"}><div className="mb-7"><SetupHealth directory={settings.settings?.defaultDirectory} onJump={(tab, id) => requestJump({ tab, id, label: "Setup" })} onOpenExtension={onOpenExtension} /></div><SettingsView settingsState={settings} /></VisitedPanel>
          <VisitedPanel active={tab === "Appearance"}><AppearanceView /></VisitedPanel>
          <VisitedPanel active={tab === "Timetable"}><SchedulerView settingsState={settings} /></VisitedPanel>
          <VisitedPanel active={tab === "Extension"}><ExtensionSettings updates={extensionUpdates} onAddToast={onAddToast} /></VisitedPanel>
          <VisitedPanel active={tab === "Updates"}><UpdatesView settingsState={settings} extensionUpdates={extensionUpdates} onOpenExtension={() => setTab("Extension")} /></VisitedPanel>
          <VisitedPanel active={tab === "About"}><AboutView onAddToast={onAddToast} /></VisitedPanel>
        </div>
      </div>
    </div>
  );
}
