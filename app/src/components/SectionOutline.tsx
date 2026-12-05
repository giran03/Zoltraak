import { useEffect, useRef, useState, type RefObject } from "react";
import { SlideGroup } from "./SlideGroup";
import type { OutlineItem } from "../lib/settingsOutlines";

/**
 * "On this page" navigation shared by Settings and Discord delivery: which
 * sections exist, which one is on screen, and how to scroll to another.
 * `rootRef` is any element inside the page's scroll container.
 */
export function useSectionOutline(rootRef: RefObject<HTMLElement | null>, page: string, outline: OutlineItem[]) {
  const [activeSectionId, setActiveSectionId] = useState<string>("");
  const [availableSectionIds, setAvailableSectionIds] = useState<Set<string>>(new Set());
  const isClickingRef = useRef<string | null>(null);
  const clickTimeoutRef = useRef<number | null>(null);
  useEffect(() => () => { if (clickTimeoutRef.current) clearTimeout(clickTimeoutRef.current); }, []);

  // Filter sections for the current page based on what is currently present in the DOM
  const visibleSections = outline.filter(
    (item) => availableSectionIds.size === 0 || availableSectionIds.has(item.id)
  );

  // Discover sections present in the DOM on page switch / render
  useEffect(() => {
    const checkSections = () => {
      const existing = new Set<string>();
      for (const item of outline) {
        if (document.getElementById(item.id)) {
          existing.add(item.id);
        }
      }
      setAvailableSectionIds(existing.size > 0 ? existing : new Set(outline.map((o) => o.id)));
    };

    checkSections();
    const timer = window.setTimeout(checkSections, 80);
    return () => window.clearTimeout(timer);
    // `page` names the outline; the array itself may be rebuilt on any render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [page]);

  // Set default active section when the page switches
  useEffect(() => {
    const first = outline[0];
    if (first) {
      setActiveSectionId(first.id);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [page]);

  // Scroll spy: observe visible section elements to update active outline item dynamically
  useEffect(() => {
    const shown = visibleSections;
    if (shown.length === 0) return;

    const shellEl = rootRef.current;
    const scrollContainer = shellEl?.closest(".overflow-y-auto") || window;

    const handleScroll = () => {
      if (isClickingRef.current) return;

      const containerEl = scrollContainer instanceof HTMLElement ? scrollContainer : document.documentElement;
      // When reached the bottom-most part of the scroll container, highlight the last outline section
      const isAtBottom = containerEl.scrollHeight - containerEl.scrollTop - containerEl.clientHeight < 40;

      if (isAtBottom) {
        const last = shown[shown.length - 1];
        if (last) {
          setActiveSectionId(last.id);
          return;
        }
      }

      const elements = shown
        .map((item) => ({ id: item.id, el: document.getElementById(item.id) }))
        .filter((item): item is { id: string; el: HTMLElement } => item.el !== null);

      if (elements.length === 0) return;

      const containerTop = scrollContainer instanceof HTMLElement ? scrollContainer.getBoundingClientRect().top : 0;
      const topThreshold = containerTop + 140;

      const first = elements[0];
      if (!first) return;

      let currentActiveId = first.id;
      for (const item of elements) {
        const rect = item.el.getBoundingClientRect();
        if (rect.top <= topThreshold) {
          currentActiveId = item.id;
        } else {
          break;
        }
      }

      setActiveSectionId(currentActiveId);
    };

    scrollContainer.addEventListener("scroll", handleScroll, { passive: true });
    handleScroll();

    return () => {
      scrollContainer.removeEventListener("scroll", handleScroll);
    };
  }, [page, visibleSections]);

  // Highlight a section and pause the scroll spy while the smooth scroll settles
  const lockActiveSection = (sectionId: string) => {
    setActiveSectionId(sectionId);
    isClickingRef.current = sectionId;
    if (clickTimeoutRef.current) window.clearTimeout(clickTimeoutRef.current);
    clickTimeoutRef.current = window.setTimeout(() => {
      isClickingRef.current = null;
    }, 1200);
  };

  const handleScrollToSection = (sectionId: string) => {
    lockActiveSection(sectionId);
    const target = document.getElementById(sectionId);
    if (target) {
      target.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  };

  // Scroll the page's own scroll container to its very top, not just the first section
  const handleScrollToTop = () => {
    const first = visibleSections[0];
    if (first) lockActiveSection(first.id);
    const scrollContainer = rootRef.current?.closest(".overflow-y-auto") || window;
    scrollContainer.scrollTo({ top: 0, behavior: "smooth" });
  };

  return { sections: visibleSections, activeSectionId, setActiveSectionId, scrollToSection: handleScrollToSection, scrollToTop: handleScrollToTop };
}

type Outline = ReturnType<typeof useSectionOutline>;

/** Horizontal outline for windows too narrow for the side rail. */
export function OutlineStrip({ outline }: { outline: Outline }) {
  const { sections: visibleSections, activeSectionId, scrollToSection: handleScrollToSection } = outline;
  return (
    <div className="settings-outline-strip mb-5 overflow-x-auto pb-1 lg:hidden">
      <div className="flex min-w-max items-center gap-1.5">
        <span className="px-1 text-[11px] font-mono uppercase text-ink-faint">Outline:</span>
        {visibleSections.map((item, idx) => {
          const isCurrent = activeSectionId === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => handleScrollToSection(item.id)}
              className={`focus-ring flex items-center gap-1.5 rounded-hw border px-2.5 py-1 font-mono text-[11px] transition-colors ${
                isCurrent
                  ? "border-route bg-route font-semibold text-on-signal"
                  : "border-edge-strong bg-face text-ink-dim hover:text-ink"
              }`}
            >
              <span className="opacity-70">{String(idx + 1).padStart(2, "0")}</span>
              <span>{item.label}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** Sticky numbered outline beside the page content on wide windows. */
export function OutlineRail({ name, outline }: { name: string; outline: Outline }) {
  const { sections: visibleSections, activeSectionId, scrollToSection: handleScrollToSection, scrollToTop: handleScrollToTop } = outline;
  return (
    <aside className="hidden lg:sticky lg:top-4 lg:block lg:w-56 lg:shrink-0 self-start">
      <div className="settings-outline-card rounded-hw border border-edge bg-face/80 p-2.5 shadow-xs backdrop-blur-sm">
        <div className="mb-2 flex items-center justify-between border-b border-edge/60 px-1.5 pb-2">
          <div className="flex items-center gap-2">
            <span className="size-1.5 rounded-full bg-route animate-pulse" />
            <span className="text-[11px] font-mono uppercase tracking-[0.14em] text-ink-dim">
              Outline // {name}
            </span>
          </div>
          <span className="text-[11px] font-mono tabular-nums text-ink-faint">
            {visibleSections.length}
          </span>
        </div>

        <SlideGroup as="nav" aria-label={`${name} section navigation`} className="flex flex-col gap-0.5" indicatorClassName="rounded-hw border-l-2 border-route bg-route/15 shadow-xs">
          {visibleSections.map((item, idx) => {
            const isCurrent = activeSectionId === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => handleScrollToSection(item.id)}
                aria-current={isCurrent ? "true" : undefined}
                className={`focus-ring group flex w-full items-center gap-2 rounded-hw px-2 py-1.5 text-left font-mono text-[11px] transition-colors ${
                  isCurrent
                    ? "border-l-2 border-transparent pl-2 font-semibold text-route"
                    : "border-l-2 border-transparent text-ink-dim hover:border-edge-strong hover:bg-face/80 hover:text-ink"
                }`}
              >
                <span
                  className={`text-[11px] tabular-nums transition-colors ${
                    isCurrent ? "font-bold text-route" : "text-ink-faint group-hover:text-ink-dim"
                  }`}
                >
                  {String(idx + 1).padStart(2, "0")}
                </span>
                <span className="truncate">{item.label}</span>
                {isCurrent && (
                  <span className="ml-auto size-1 shrink-0 rounded-full bg-route" />
                )}
              </button>
            );
          })}
        </SlideGroup>

        {/* Quick Scroll To Top shortcut */}
        <div className="mt-3 border-t border-edge/60 px-1 pt-2">
          <button
            type="button"
            onClick={handleScrollToTop}
            className="focus-ring flex w-full items-center justify-between px-1 py-1 text-[11px] font-mono text-ink-faint transition-colors hover:text-ink"
          >
            <span>Scroll To Top</span>
            <span className="text-[11px]">↑</span>
          </button>
        </div>
      </div>
    </aside>
  );
}
