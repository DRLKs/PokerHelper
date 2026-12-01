import { useEffect, useState } from "react";
import type { Chapter } from "../chapters";
import { ScrollCard } from "./ScrollCard";

const REPOSITORY_URL = "https://github.com/DRLKs/PokerHelper";

function useClock(): string {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 15_000);
    return () => window.clearInterval(timer);
  }, []);
  return now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

export function BottomBar({ activeChapter }: { activeChapter: Chapter }) {
  const time = useClock();
  return (
    <nav
      aria-label="Page"
      className="fixed inset-x-0 bottom-0 z-40 border-t border-console-rim bg-gradient-to-b from-[#f4f6f8] to-[#dfe3e7] shadow-[0_-8px_24px_rgba(60,65,72,.08)]"
    >
      <div className="mx-auto flex h-20 max-w-6xl items-center justify-between gap-4 px-4">
        <a href="#start" className="round-button" aria-label="Back to the top">
          <svg viewBox="0 0 24 24" className="h-6 w-6" aria-hidden="true">
            <path d="M12 5l7 8h-4v6H9v-6H5z" fill="currentColor" />
          </svg>
        </a>
        <div className="flex min-w-0 items-center gap-3">
          <ScrollCard chapterCard={activeChapter.card} chapterTitle={activeChapter.title} compact />
          <div className="flex min-w-0 flex-col items-center">
          <span className="font-mono text-2xl font-normal tabular-nums tracking-wider text-console-steel sm:text-3xl">{time}</span>
            <span className="truncate text-xs font-bold uppercase tracking-[0.2em] text-sky-deep">{activeChapter.title}</span>
          </div>
        </div>
        <a href={REPOSITORY_URL} className="round-button" aria-label="Source code on GitHub">
          <svg viewBox="0 0 24 24" className="h-6 w-6" aria-hidden="true">
            <path
              fill="currentColor"
              d="M12 2a10 10 0 0 0-3.16 19.49c.5.09.68-.22.68-.48v-1.7c-2.78.6-3.37-1.34-3.37-1.34-.45-1.16-1.11-1.47-1.11-1.47-.91-.62.07-.6.07-.6 1 .07 1.53 1.03 1.53 1.03.9 1.52 2.34 1.08 2.91.83.09-.65.35-1.09.63-1.34-2.22-.25-4.56-1.11-4.56-4.94 0-1.09.39-1.98 1.03-2.68-.1-.25-.45-1.27.1-2.65 0 0 .84-.27 2.75 1.02a9.5 9.5 0 0 1 5 0c1.91-1.29 2.75-1.02 2.75-1.02.55 1.38.2 2.4.1 2.65.64.7 1.03 1.59 1.03 2.68 0 3.84-2.34 4.69-4.57 4.93.36.31.68.92.68 1.85v2.75c0 .27.18.58.69.48A10 10 0 0 0 12 2z"
            />
          </svg>
        </a>
      </div>
    </nav>
  );
}
