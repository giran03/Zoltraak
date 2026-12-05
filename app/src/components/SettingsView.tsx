import { useEffect, useState } from "react";
import { Button, ErrorStrip, Field, Section, Switch, TextInput } from "./Controls";
import { ArrowUpRight, BookOpen, Check, DownloadGlyph, RotateCcw } from "./Icons";
import { Legend } from "./Panel";
import { SaveIndicator } from "./SaveIndicator";
import { useAutosaveSettings } from "../lib/useAutosaveSettings";
import {
  engine,
  hasEngine,
  openGuide,
  onFfmpegInstallProgress,
  type EngineSettings,
  type FfmpegInstallProgress,
  type MusicTools,
} from "../lib/engine";
import { CompletionSoundControl } from "./CompletionSoundControl";
import { useAppearance } from "../lib/useAppearance";
import { removeCustomSound, setSoundVolume } from "../lib/completionSound";

/** A named behaviour with its lever. The lever states its own position. */
function ToggleRow({
  title,
  description,
  checked,
  onChange,
}: {
  title: string;
  description: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <div className="flex items-start justify-between gap-6 border-b border-edge py-3 last:border-b-0">
      <div className="min-w-0">
        <p className="text-[13px] font-medium text-ink">{title}</p>
        <p className="mt-0.5 max-w-[65ch] text-[12px] leading-relaxed text-ink-dim">
          {description}
        </p>
      </div>
      <Switch label={title} checked={checked} onChange={onChange} />
    </div>
  );
}

/**
 * Engine defaults, committed as you go.
 *
 * Every field writes on blur; the toggle writes on change. There is no Save
 * button, no dirty flag, and no navigation guard — see `useAutosaveSettings`
 * for why that machinery was removed rather than repaired.
 */
export function SettingsView({ settingsState }: { settingsState: ReturnType<typeof useAutosaveSettings> }) {
  const { settings, loading, error, clearError, commit, resetToDefaults, saveState } = settingsState;
  const {
    settings: appearanceSettings,
    setAnimationsEnabled,
    animationsEnabled,
    setHardwareAcceleration,
    setWebGpu,
    resetDefaults: resetAppearanceDefaults,
  } = useAppearance();

  const [bandwidth, setBandwidth] = useState("");
  const [connections, setConnections] = useState("");
  const [folder, setFolder] = useState("");

  const [isResetting, setIsResetting] = useState(false);
  const [resetFeedback, setResetFeedback] = useState<string | null>(null);

  const handleResetAllToDefault = async () => {
    if (
      !window.confirm(
        "Are you sure you want to reset all settings to factory new?\n\nThis will restore engine parameters, system behavior, timetable schedule, custom audio chimes, and interface appearance back to their original factory defaults. Your downloaded files will remain intact."
      )
    ) {
      return;
    }

    setIsResetting(true);
    setResetFeedback(null);
    try {
      // 1. Reset engine settings to factory defaults
      await resetToDefaults();

      // 2. Reset appearance and theme options
      resetAppearanceDefaults();

      // 3. Reset audio completion sound and volume
      await removeCustomSound();
      setSoundVolume(0.7);

      // 4. Reset local inputs
      setBandwidth("");
      setConnections("");
      setFolder("");

      setResetFeedback("All settings have been restored to factory new defaults.");
      setTimeout(() => setResetFeedback(null), 5000);
    } catch (e) {
      setResetFeedback(e instanceof Error ? `Reset failed: ${e.message}` : "Failed to reset settings.");
    } finally {
      setIsResetting(false);
    }
  };

  const [ffmpegTools, setFfmpegTools] = useState<MusicTools | null>(null);
  const [ffmpegLoading, setFfmpegLoading] = useState(true);
  const [installingFfmpeg, setInstallingFfmpeg] = useState(false);
  const [installProgress, setInstallProgress] = useState<FfmpegInstallProgress | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);

  useEffect(() => {
    if (!hasEngine()) {
      setFfmpegLoading(false);
      return;
    }
    engine
      .musicTools()
      .then(setFfmpegTools)
      .catch(() => {})
      .finally(() => setFfmpegLoading(false));

    return onFfmpegInstallProgress((prog) => {
      setInstallProgress(prog);
      if (prog.phase === "completed") {
        setInstallingFfmpeg(false);
        engine.musicTools().then(setFfmpegTools).catch(() => {});
      } else if (prog.phase === "error") {
        setInstallingFfmpeg(false);
        setInstallError(prog.message);
      }
    });
  }, []);

  const handleInstallFfmpeg = async () => {
    setInstallingFfmpeg(true);
    setInstallError(null);
    try {
      const tools = await engine.installFfmpeg();
      setFfmpegTools(tools);
    } catch (e) {
      setInstallError(e instanceof Error ? e.message : String(e));
    } finally {
      setInstallingFfmpeg(false);
    }
  };

  // Mirror the engine's values whenever they change underneath us (initial
  // load, or a save that came back normalized).
  useEffect(() => {
    if (!settings) return;
    setBandwidth(
      settings.bandwidthLimitBytesPerSec
        ? String(Math.round(settings.bandwidthLimitBytesPerSec / 1024))
        : "",
    );
    setConnections(settings.defaultConnections ? String(settings.defaultConnections) : "");
    setFolder(settings.defaultDirectory ?? "");
  }, [settings?.bandwidthLimitBytesPerSec, settings?.defaultConnections, settings?.defaultDirectory]);

  if (loading) {
    return (
      <div className="flex flex-col gap-7">
        <Legend className="text-ink-dim">reading settings…</Legend>
      </div>
    );
  }

  if (!settings) {
    return (
      <div className="flex flex-col gap-7">
        <Section title="Engine defaults">
          <div className="flex flex-col items-center gap-3 border border-edge bg-face px-6 py-12 text-center">
            <span className="h-px w-24 bg-edge" />
            <Legend className="text-ink-dim">engine detached</Legend>
            <p className="max-w-sm text-[12px] leading-relaxed text-ink-dim">
              Bandwidth, connections and folder defaults are held by the engine. Launch the desktop
              app to reach them.
            </p>
          </div>
        </Section>
      </div>
    );
  }

  const soundEnabled = settings.playSoundOnComplete ?? true;

  return (
    <div className="flex flex-col gap-7">
      {error && <ErrorStrip message={error} onDismiss={clearError} />}

      <Section
        title="Engine defaults"
        aside={<SaveIndicator state={saveState} />}
        description="Applied to every download from now on — the app, the CLI and the extension all read these values."
      >
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
          <Field
            label="bandwidth limit"
            hint="KB/s. Blank is unlimited, and the cap is shared across every concurrent download rather than applied per download."
          >
            <TextInput
              value={bandwidth}
              onChange={setBandwidth}
              onBlur={() =>
                void commit({
                  bandwidthLimitBytesPerSec: bandwidth.trim() ? Number(bandwidth) * 1024 : null,
                })
              }
              inputMode="numeric"
              placeholder="Unlimited"
              ariaLabel="Bandwidth limit in KB/s"
            />
          </Field>

          <Field label="default connections" hint="Blank uses the automatic size-based tier.">
            <TextInput
              value={connections}
              onChange={setConnections}
              onBlur={() =>
                void commit({
                  defaultConnections: connections.trim() ? Number(connections) : null,
                })
              }
              inputMode="numeric"
              placeholder="Automatic"
              ariaLabel="Default connections"
            />
          </Field>

          <Field label="default folder" hint="Where a download lands when no rule claims it.">
            <TextInput
              value={folder}
              onChange={setFolder}
              onBlur={() => void commit({ defaultDirectory: folder.trim() || null })}
              placeholder="System default"
              ariaLabel="Default folder"
            />
          </Field>
        </div>
      </Section>

      <Section title="Behaviour">
        <div>
          <ToggleRow
            title="Delete local file with trash button"
            description="The trash button removes the download entry and permanently deletes its local file after the Undo window. Turn off to keep downloaded files. Right-click always offers both choices."
            checked={settings.deleteFilesOnRemove ?? true}
            onChange={(next) => void commit({ deleteFilesOnRemove: next })}
          />
          <ToggleRow
            title="Start on launch"
            description="Launch Zoltraak silently in the system tray when you sign in to your computer (the window stays hidden)."
            checked={settings.startOnLaunch ?? false}
            onChange={(next) => void commit({ startOnLaunch: next })}
          />
          <ToggleRow
            title="Close to tray"
            description="Keep Zoltraak running in the system tray when closing the window."
            checked={settings.closeToTray ?? true}
            onChange={(next) => void commit({ closeToTray: next })}
          />
          <ToggleRow
            title="Minimize to tray"
            description="Hide Zoltraak to the system tray when the window is minimized."
            checked={settings.minimizeToTray ?? false}
            onChange={(next) => void commit({ minimizeToTray: next })}
          />
          <ToggleRow
            title="Desktop notifications"
            description="Show a system notification when a download finishes or fails."
            checked={settings.desktopNotifications ?? true}
            onChange={(next) => void commit({ desktopNotifications: next })}
          />
          <ToggleRow
            title="Completion sound"
            description="Play an audio chime when a download finishes."
            checked={soundEnabled}
            onChange={(next) => void commit({ playSoundOnComplete: next })}
          />
          <div className="mt-2 pl-0 sm:pl-1 pb-2">
            <CompletionSoundControl disabled={!soundEnabled} />
          </div>
          <ToggleRow
            title="Watch clipboard on focus"
            description="Check the clipboard for a downloadable link when Zoltraak regains window focus and offer a one-click toast."
            checked={settings.watchClipboard ?? false}
            onChange={(next) => void commit({ watchClipboard: next })}
          />
          <ToggleRow
            title="Auto-extract .zip downloads"
            description="Automatically unpack completed .zip archives into a sibling folder."
            checked={settings.autoExtractZip ?? false}
            onChange={(next) => void commit({ autoExtractZip: next })}
          />
        </div>
      </Section>

      <HostRulesAndProxySection settings={settings} commit={commit} />

      <Section
        title="Display, Motion & Hardware Acceleration"
        description="Control interface motion, glass effects and the optional WebGPU waveform."
      >
        <div>
          <ToggleRow
            title="Enable Interface Animations"
            description="Activate mechanical relay throws, block handover sweeps on THE LINE, and snappy plate transitions. Turn off for instantaneous switching and maximum power efficiency."
            checked={animationsEnabled}
            onChange={setAnimationsEnabled}
          />
          <ToggleRow
            title="Accelerated Visual Effects"
            description="Enable glass effects and waveform rendering. This leaves the desktop webview's graphics acceleration unchanged."
            checked={appearanceSettings.hardwareAcceleration}
            onChange={setHardwareAcceleration}
          />
          <ToggleRow
            title="WebGPU Shader Graphics (WGSL)"
            description="Enable native WebGPU pipelines for high-performance oscillograph telemetry. Automatically falls back to Canvas 2D when disabled or unsupported."
            checked={appearanceSettings.webGpu}
            onChange={setWebGpu}
          />
        </div>
      </Section>

      <Section title="Media Processing & Codecs (FFmpeg)">
        <div className="flex flex-col gap-3 py-2">
          <div className="flex items-start justify-between gap-6">
            <div className="min-w-0">
              <div className="flex items-center gap-2.5">
                <p className="text-[13px] text-ink font-medium">FFmpeg Media Multiplexer</p>
                {ffmpegLoading ? (
                  <span className="legend text-[11px] text-ink-faint">checking...</span>
                ) : ffmpegTools?.ffmpeg ? (
                  <span className="inline-flex items-center gap-1.5 border border-clear/30 bg-clear/10 px-2 py-0.5 text-[11px] legend text-clear">
                    <span className="size-1.5 rounded-full bg-clear" />
                    Installed ({ffmpegTools.ffmpeg})
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-1.5 border border-caution/40 bg-caution/10 px-2 py-0.5 text-[11px] legend text-caution">
                    <span className="size-1.5 rounded-full bg-caution" />
                    Not Detected
                  </span>
                )}
              </div>
              <p className="mt-1 max-w-[65ch] text-[12px] leading-relaxed text-ink-dim">
                Required to merge 1080p+ YouTube and DASH split audio/video streams, embed album art & ID3 metadata in music downloads, and repackage video containers.
              </p>
            </div>

            {!ffmpegLoading && !ffmpegTools?.ffmpeg && (
              <button
                type="button"
                onClick={() => void handleInstallFfmpeg()}
                disabled={installingFfmpeg}
                className="focus-ring flex shrink-0 items-center gap-2 border border-route bg-route/15 px-3.5 py-1.5 text-[11px] legend text-route hover:bg-route/25 transition-colors disabled:opacity-50"
              >
                <DownloadGlyph className="size-3.5" />
                <span>{installingFfmpeg ? "Installing..." : "Install Automatically"}</span>
              </button>
            )}
          </div>

          {installingFfmpeg && (
            <div className="flex flex-col gap-1.5 border border-edge bg-recess/40 p-2.5 rounded-hw">
              <div className="flex items-center justify-between text-[11px] legend text-ink-dim">
                <span>{installProgress?.message || "Preparing download..."}</span>
                <span>{installProgress?.percent || 0}%</span>
              </div>
              <div className="h-1.5 w-full bg-recess rounded-full overflow-hidden">
                <div
                  className="h-full bg-route transition-all duration-300"
                  style={{ width: `${installProgress?.percent || 0}%` }}
                />
              </div>
            </div>
          )}

          {installError && (
            <ErrorStrip message={installError} onDismiss={() => setInstallError(null)} />
          )}
        </div>
      </Section>

      <Section title="Handbook & Documentation">
        <div className="flex items-center justify-between gap-6 py-2">
          <div className="min-w-0">
            <p className="text-[13px] text-ink">User Guide & Operation Manual</p>
            <p className="mt-0.5 max-w-[65ch] text-[12px] leading-relaxed text-ink-dim">
              Explore detailed guides for segmented downloading, video extraction, gallery harvesting, routing rules, browser extensions, and keyboard shortcuts.
            </p>
          </div>
          <button
            type="button"
            onClick={() => void openGuide()}
            className="focus-ring flex shrink-0 items-center gap-2 border border-edge-strong bg-face px-3.5 py-1.5 text-[11px] legend text-ink hover:bg-recess transition-colors"
          >
            <BookOpen className="size-3.5" />
            <span>Open Guide</span>
            <ArrowUpRight className="size-3 text-ink-faint" />
          </button>
        </div>
      </Section>

      <Section
        id="section-factory-reset"
        title="Factory Reset"
        description="Revert all application parameters — engine defaults, system behavior, scheduler timetable, sound alerts, and appearance themes — back to original factory new state."
      >
        <div className="flex flex-col gap-3">
          {resetFeedback && (
            <div className="flex items-center gap-2 border border-clear/40 bg-clear/10 px-3 py-2 text-[12px] text-clear">
              <Check className="size-3.5 shrink-0" />
              <span>{resetFeedback}</span>
            </div>
          )}
          <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4 border border-edge bg-face/50 p-4">
            <div className="min-w-0">
              <p className="text-[13px] font-medium text-ink">Reset All Settings to Factory New</p>
              <p className="mt-0.5 max-w-[65ch] text-[12px] leading-relaxed text-ink-dim">
                Restores bandwidth, connections, folders, tray behavior, schedule timetables, audio alerts, and interface appearance to factory new defaults. (Your downloads are never removed.)
              </p>
            </div>
            <Button
              tone="danger"
              disabled={isResetting}
              onClick={() => void handleResetAllToDefault()}
            >
              <span className="flex items-center gap-1.5">
                <RotateCcw className={`size-3.5 ${isResetting ? "animate-spin" : ""}`} />
                <span>{isResetting ? "Resetting..." : "Reset to Default"}</span>
              </span>
            </Button>
          </div>
        </div>
      </Section>
    </div>
  );
}

function HostRulesAndProxySection({
  settings,
  commit,
}: {
  settings: EngineSettings;
  commit: (patch: Partial<EngineSettings>) => Promise<unknown>;
}) {
  const [domain, setDomain] = useState("");
  const [maxConn, setMaxConn] = useState("4");
  const proxy = settings.proxy ?? { enabled: false, url: "", bypassHosts: [] };
  const [proxyUrl, setProxyUrl] = useState(proxy.url);
  const [bypassText, setBypassText] = useState(proxy.bypassHosts.join(", "));
  const [proxyTestMsg, setProxyTestMsg] = useState("");
  const [testingProxy, setTestingProxy] = useState(false);

  const rules = settings.hostRules ?? [];

  return (
    <>
      <Section
        title="Per-Host Connection Rules"
        description="Cap concurrent connections for rate-limited domains (exact host or subdomains)."
      >
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              value={domain}
              onChange={(e) => setDomain(e.target.value)}
              placeholder="e.g. mega.nz"
              className="recess focus-ring min-w-[180px] flex-1 rounded-hw px-2.5 py-1.5 font-mono text-[12px] text-ink outline-none"
            />
            <input
              type="number"
              min={1}
              max={32}
              value={maxConn}
              onChange={(e) => setMaxConn(e.target.value)}
              className="recess focus-ring w-20 rounded-hw px-2.5 py-1.5 font-mono text-[12px] text-ink outline-none"
            />
            <Button
              onClick={() => {
                const clean = domain.trim().toLowerCase();
                const cap = Math.min(32, Math.max(1, Number(maxConn) || 4));
                if (!clean) return;
                const next = [
                  ...rules.filter((r) => r.domain.toLowerCase() !== clean),
                  { domain: clean, maxConnections: cap, speedLimitBps: null },
                ];
                setDomain("");
                void commit({ hostRules: next });
              }}
            >
              Add rule
            </Button>
          </div>
          {rules.length > 0 && (
            <div className="divide-y divide-edge border border-edge bg-face/50">
              {rules.map((r) => (
                <div key={r.domain} className="flex items-center justify-between px-3 py-1.5 text-[12px]">
                  <span className="font-mono text-ink">{r.domain}</span>
                  <div className="flex items-center gap-3">
                    <span className="text-ink-dim">max {r.maxConnections ?? "auto"} conn</span>
                    <button
                      type="button"
                      onClick={() => void commit({ hostRules: rules.filter((x) => x.domain !== r.domain) })}
                      className="focus-ring text-[11px] text-danger hover:underline"
                    >
                      Remove
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </Section>

      <Section
        title="Network Proxy (HTTP / SOCKS5)"
        description="Route downloads and streams through an HTTP, HTTPS, or SOCKS5 proxy (applies on restart)."
      >
        <div className="flex flex-col gap-3">
          <ToggleRow
            title="Use proxy server"
            description="Send download and stream traffic through the configured proxy URL."
            checked={proxy.enabled}
            onChange={(enabled) => {
              // Turning it on uses whatever is typed, saved or not.
              const url = proxyUrl.trim();
              if (enabled && !url) {
                setProxyTestMsg("Enter a proxy URL first, then turn the proxy on.");
                return;
              }
              setProxyTestMsg("");
              void commit({ proxy: { ...proxy, enabled, url: enabled ? url : proxy.url } });
            }}
          />
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              value={proxyUrl}
              onChange={(e) => setProxyUrl(e.target.value)}
              placeholder="socks5://127.0.0.1:1080 or http://127.0.0.1:8080"
              className="recess focus-ring min-w-[240px] flex-1 rounded-hw px-2.5 py-1.5 font-mono text-[12px] text-ink outline-none"
            />
            <Button
              onClick={() => {
                const bypassHosts = bypassText
                  .split(",")
                  .map((s) => s.trim())
                  .filter(Boolean);
                void commit({ proxy: { ...proxy, url: proxyUrl.trim(), bypassHosts } });
              }}
            >
              Save proxy
            </Button>
            {hasEngine() && (
              <Button
                disabled={testingProxy || !proxyUrl.trim()}
                onClick={() => {
                  setTestingProxy(true);
                  setProxyTestMsg("");
                  void engine
                    .testProxyConnection(proxyUrl.trim())
                    .then(setProxyTestMsg)
                    .catch((err) => setProxyTestMsg(err instanceof Error ? err.message : String(err)))
                    .finally(() => setTestingProxy(false));
                }}
              >
                {testingProxy ? "Testing…" : "Test"}
              </Button>
            )}
          </div>
          <input
            type="text"
            value={bypassText}
            onChange={(e) => setBypassText(e.target.value)}
            placeholder="Bypass hosts (comma-separated, e.g. localhost, 192.168.1.0/24)"
            className="recess focus-ring rounded-hw px-2.5 py-1.5 font-mono text-[11px] text-ink-dim outline-none"
          />
          {proxyTestMsg && <p className="text-[11px] text-ink-dim">{proxyTestMsg}</p>}
        </div>
      </Section>
    </>
  );
}
