import { useState } from "react";
import { Button, Section } from "./Controls";
import { ReleaseNotesDialog } from "./ReleaseNotesDialog";
import { releaseHistory, releaseVersion } from "../lib/releaseNotes";

export function ChangelogSection() {
  const [notesOpen, setNotesOpen] = useState(false);
  return (
    <Section title="Changelog" aside={<Button tone="ghost" onClick={() => setNotesOpen(true)}>What's new in this version</Button>}>
      {notesOpen && <ReleaseNotesDialog onClose={() => setNotesOpen(false)} />}
      <div className="border border-edge bg-face">
        {releaseHistory.map(release => (
          <details key={release.version} open={release.version === releaseVersion} className="border-b border-edge last:border-b-0">
            <summary className="focus-ring cursor-pointer px-4 py-2.5 text-[13px] text-ink hover:bg-recess">
              <span className="font-mono">v{release.version}</span>
              <span className="ml-2 text-[11px] text-ink-dim">
                {release.version === releaseVersion ? "This version · " : ""}{release.changes.length} {release.changes.length === 1 ? "change" : "changes"}
              </span>
            </summary>
            <ul className="flex flex-col gap-1 px-4 pb-3">
              {release.changes.map(change => (
                <li key={change.brief}>
                  <details>
                    <summary className="focus-ring cursor-pointer py-1 text-[12px] leading-relaxed text-ink">
                      <span className="legend mr-2 text-[11px] text-ink-dim">{change.category}</span>{change.brief}
                    </summary>
                    <ul className="list-disc space-y-1 py-1 pl-8 text-[12px] leading-relaxed text-ink-dim">
                      {change.details.map(detail => <li key={detail}>{detail}</li>)}
                    </ul>
                  </details>
                </li>
              ))}
            </ul>
          </details>
        ))}
      </div>
    </Section>
  );
}
