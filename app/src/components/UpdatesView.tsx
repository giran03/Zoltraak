import { useCallback, useEffect, useState } from "react";
import { Section } from "./Controls";
import { UpdateBehaviorSection } from "./UpdateBehaviorSection";
import { ExtensionUpdatesSection } from "./ExtensionUpdatesSection";
import { ChangelogSection } from "./ChangelogSection";
import type { useAutosaveSettings } from "../lib/useAutosaveSettings";
import type { ExtensionUpdates } from "../lib/useExtensionUpdates";
import { DownloadGlyph, RotateCcw } from "./Icons";
import { formatBytes } from "../lib/format";
import {
  engine,
  hasEngine,
  onUpdateAvailable,
  onUpdateProgress,
  onUpdateReady,
  type UpdateInfo,
  type UpdateProgress,
} from "../lib/engine";

/**
 * Application update status, download progress, and install controls.
 */
export function UpdatesView({ settingsState, extensionUpdates, onOpenExtension }: {
  settingsState: ReturnType<typeof useAutosaveSettings>;
  extensionUpdates?: ExtensionUpdates;
  onOpenExtension: () => void;
}) {
  const [lastChecked, setLastChecked] = useState<number | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [updateStatus, setUpdateStatus] = useState<UpdateInfo | null>(null);
  const [updateDownloading, setUpdateDownloading] = useState(false);
  const [updateDownloadInfo, setUpdateDownloadInfo] = useState<UpdateProgress | null>(null);
  const [updateReadyVer, setUpdateReadyVer] = useState<string | null>(null);
  const [updateInstallScheduled, setUpdateInstallScheduled] = useState(false);
  const [appVer, setAppVer] = useState<string>("0.1.0");
  const [updateProgressDismissed, setUpdateProgressDismissed] = useState(false);

  useEffect(() => {
    void engine.getAppVersion().then(setAppVer).catch(() => {});
  }, []);

  // Background checks happen in the app itself, so read what they found.
  const readStatus = useCallback(async () => {
    if (!hasEngine()) return;
    const status = await engine.updateStatus();
    setLastChecked(status.lastChecked);
    const found = status.available;
    if (found) setUpdateStatus((current) => current?.available ? current : {
      available: true, currentVersion: "", latestVersion: found.version, body: found.body, date: null, error: null,
    });
  }, []);

  useEffect(() => {
    const read = () => void readStatus().catch(console.error);
    read();
    const timer = window.setInterval(read, 60_000);
    const unlisten = onUpdateAvailable(read);
    return () => { window.clearInterval(timer); unlisten(); };
  }, [readStatus]);

  useEffect(() => {
    if (!hasEngine()) return;

    const applyProgress = (prog: UpdateProgress) => {
      setUpdateDownloading(prog.phase === "downloading");
      setUpdateDownloadInfo(prog);
      setUpdateProgressDismissed(false);
      if (prog.phase === "ready") {
        setUpdateReadyVer(prog.version);
      }
    };

    void engine.updateProgress().then((progress) => {
      if (progress) applyProgress(progress);
    }).catch(() => {});

    const unlistenProgress = onUpdateProgress(applyProgress);

    const unlistenReady = onUpdateReady((p) => {
      setUpdateDownloading(false);
      setUpdateReadyVer(p.version);
      setUpdateDownloadInfo({
        phase: "ready",
        percent: 100,
        downloaded: 0,
        total: 0,
        version: p.version,
        message: null,
      });
      setUpdateProgressDismissed(false);
    });

    return () => {
      unlistenProgress();
      unlistenReady();
    };
  }, []);

  const handleCheckUpdates = async () => {
    setCheckingUpdates(true);
    try {
      const res = await engine.checkForUpdates();
      setUpdateStatus(res);
    } catch (e) {
      setUpdateStatus({
        available: false,
        currentVersion: appVer,
        latestVersion: null,
        body: null,
        date: null,
        error: e instanceof Error ? e.message : String(e),
      });
    } finally {
      void readStatus().catch(console.error);
      setCheckingUpdates(false);
    }
  };

  const handleDownloadUpdate = async () => {
    setUpdateDownloading(true);
    try {
      await engine.downloadUpdate();
    } catch (e) {
      setUpdateDownloading(false);
      setUpdateDownloadInfo({
        phase: "error",
        percent: 0,
        downloaded: 0,
        total: 0,
        version: updateStatus?.latestVersion ?? "",
        message: e instanceof Error ? e.message : String(e),
      });
    }
  };

  const handleInstallNextStart = async () => {
    try {
      await engine.installOnNextStart();
      setUpdateInstallScheduled(true);
    } catch (e) {
      setUpdateDownloadInfo({
        phase: "error",
        percent: 0,
        downloaded: 0,
        total: 0,
        version: updateReadyVer ?? "",
        message: e instanceof Error ? e.message : String(e),
      });
    }
  };

  return (
    <div className="flex flex-col gap-10">
      <Section title="Application Updates">
        <div className="flex flex-col gap-3 py-2">
          <div className="flex items-start justify-between gap-6">
            <div className="min-w-0">
              <div className="flex items-center gap-2.5">
                <p className="text-[13px] text-ink font-medium">Zoltraak Auto-Updater</p>
                {updateReadyVer ? (
                  <span className="inline-flex items-center gap-1.5 border border-route/40 bg-route/15 px-2 py-0.5 text-[11px] legend text-route">
                    <span className="size-1.5 rounded-hw-sm bg-route" />
                    Ready to install ({updateReadyVer})
                  </span>
                ) : updateStatus?.available ? (
                  <span className="inline-flex items-center gap-1.5 border border-route/40 bg-route/15 px-2 py-0.5 text-[11px] legend text-route animate-pulse">
                    <span className="size-1.5 rounded-hw-sm bg-route" />
                    New version available ({updateStatus.latestVersion})
                  </span>
                ) : updateStatus ? (
                  <span className="inline-flex items-center gap-1.5 border border-clear/30 bg-clear/10 px-2 py-0.5 text-[11px] legend text-clear">
                    <span className="size-1.5 rounded-hw-sm bg-clear" />
                    Up to date ({updateStatus.currentVersion})
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-1.5 border border-edge bg-recess px-2 py-0.5 text-[11px] legend text-ink-dim">
                    Channel: Zoltraak (v{appVer})
                  </span>
                )}
              </div>
              <p className="mt-1 max-w-[65ch] text-[12px] leading-relaxed text-ink-dim">
                Installed version v{appVer}. {lastChecked ? `Last checked ${new Date(lastChecked).toLocaleString()}.` : "Not checked yet."}
              </p>
              {updateStatus?.available && updateStatus.body && (
                <p className="mt-2 max-h-32 max-w-[65ch] overflow-y-auto whitespace-pre-line text-[12px] leading-relaxed text-ink-dim">{updateStatus.body}</p>
              )}
            </div>

            <div className="flex items-center gap-2 shrink-0">
              {updateReadyVer ? (
                <>
                  <button
                    type="button"
                    onClick={() => void handleInstallNextStart()}
                    disabled={updateInstallScheduled}
                    className="focus-ring flex items-center gap-2 border border-edge-strong bg-face px-3.5 py-1.5 text-[11px] legend text-ink hover:bg-recess transition-colors disabled:opacity-50"
                  >
                    <span>{updateInstallScheduled ? "Scheduled for Next Start" : "Install Next Start"}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void engine.installAndRestart()}
                    className="focus-ring flex items-center gap-2 border border-route bg-route px-3.5 py-1.5 text-[11px] legend text-paper hover:bg-route-hover transition-colors"
                  >
                    <RotateCcw className="size-3.5" />
                    <span>Install Now</span>
                  </button>
                </>
              ) : updateStatus?.available ? (
                <button
                  type="button"
                  onClick={() => void handleDownloadUpdate()}
                  disabled={updateDownloading}
                  className="focus-ring flex items-center gap-2 border border-route bg-route px-3.5 py-1.5 text-[11px] legend text-paper hover:bg-route-hover transition-colors disabled:opacity-50"
                >
                  <DownloadGlyph className="size-3.5" />
                  <span>{updateDownloading ? "Downloading..." : "Download Update"}</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void handleCheckUpdates()}
                  disabled={checkingUpdates || updateDownloading}
                  className="focus-ring flex items-center gap-2 border border-edge-strong bg-face px-3.5 py-1.5 text-[11px] legend text-ink hover:bg-recess transition-colors disabled:opacity-50"
                >
                  <RotateCcw className={`size-3.5 ${checkingUpdates ? "animate-spin" : ""}`} />
                  <span>{checkingUpdates ? "Checking..." : updateDownloading ? "Downloading..." : "Check for Updates"}</span>
                </button>
              )}
            </div>
          </div>

          {updateDownloadInfo && !updateProgressDismissed && (() => {
            const phase = updateDownloadInfo.phase;
            const pct = updateDownloadInfo.percent ?? 0;
            const isDownloading = phase === "downloading";
            const isReady = phase === "ready";
            const isError = phase === "error";

            // Indeterminate until the engine starts reporting real progress
            const indeterminate = isDownloading && pct === 0;

            const meterColor = isError
              ? "text-danger"
              : isReady
                ? "text-clear"
                : "text-route";

            const labelColor = isError
              ? "text-danger"
              : isReady
                ? "text-clear"
                : "text-ink-dim";

            const borderColor = isError
              ? "border-danger/30"
              : isReady
                ? "border-clear/30"
                : "border-edge";

            const sizeLabel =
              isDownloading && updateDownloadInfo.total > 0
                ? `${formatBytes(updateDownloadInfo.downloaded)} / ${formatBytes(updateDownloadInfo.total)}`
                : null;

            const statusLabel = isError
              ? `Update download failed${updateDownloadInfo.message ? ` — ${updateDownloadInfo.message}` : ""}`
              : isReady
                ? `Ready to install (${updateDownloadInfo.version})`
                : `Downloading update${updateDownloadInfo.version ? ` (${updateDownloadInfo.version})` : ""}…`;

            return (
              <div className={`flex flex-col gap-1.5 border ${borderColor} bg-recess/40 p-2.5 rounded-hw`}>
                <div className={`flex items-center justify-between text-[11px] legend ${labelColor}`}>
                  <span>{statusLabel}</span>
                  <span className="flex items-center gap-3">
                    {sizeLabel && (
                      <span className="describer text-[11px] text-ink-faint">{sizeLabel}</span>
                    )}
                    {!indeterminate && <span>{pct}%</span>}
                    {(isReady || isError) && (
                      <button
                        type="button"
                        onClick={() => setUpdateProgressDismissed(true)}
                        className="focus-ring text-[11px] legend text-ink-faint hover:text-ink transition-colors"
                      >
                        Dismiss
                      </button>
                    )}
                  </span>
                </div>
                <progress
                  className={`update-progress ${meterColor}`}
                  max={100}
                  value={indeterminate ? undefined : pct}
                  aria-label={statusLabel}
                />
              </div>
            );
          })()}

          {updateStatus?.error && (
            <p className="text-[12px] text-ink-faint">
              Notice: {updateStatus.error}
            </p>
          )}
        </div>
      </Section>
      <UpdateBehaviorSection settingsState={settingsState} />
      <ExtensionUpdatesSection updates={extensionUpdates} onOpenExtension={onOpenExtension} />
      <ChangelogSection />
    </div>
  );
}
