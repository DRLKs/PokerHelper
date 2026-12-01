import { useEffect, useRef, useState } from "react";
import { type Card, isRedSuit, rankLabel, suitSymbol } from "../lib/cards";

type ScrollDirection = "down" | "up";

const DIRECTION_THRESHOLD_PX = 6;
const MAX_TILT_DEGREES = 14;

interface ScrollCardProps {
  chapterCard: Card;
  chapterTitle: string;
  compact?: boolean;
}

function useScrollDirection(): { direction: ScrollDirection; tilt: number } {
  const [direction, setDirection] = useState<ScrollDirection>("down");
  const [tilt, setTilt] = useState(0);
  const lastScrollY = useRef(0);
  const settleTimer = useRef<number>();

  useEffect(() => {
    lastScrollY.current = window.scrollY;
    const onScroll = () => {
      const delta = window.scrollY - lastScrollY.current;
      if (Math.abs(delta) < DIRECTION_THRESHOLD_PX) {
        return;
      }
      lastScrollY.current = window.scrollY;
      setDirection(delta > 0 ? "down" : "up");
      setTilt(Math.max(-MAX_TILT_DEGREES, Math.min(MAX_TILT_DEGREES, delta * 0.4)));
      window.clearTimeout(settleTimer.current);
      settleTimer.current = window.setTimeout(() => setTilt(0), 160);
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScroll);
      window.clearTimeout(settleTimer.current);
    };
  }, []);

  return { direction, tilt };
}

/**
 * The card that follows the reader. Scrolling down shows the face, which names
 * the current chapter; scrolling up turns it over to the back.
 */
export function ScrollCard({ chapterCard, chapterTitle, compact = false }: ScrollCardProps) {
  const { direction, tilt } = useScrollDirection();
  const flipDegrees = direction === "down" ? 0 : 180;
  const colorClass = isRedSuit(chapterCard.suit) ? "text-suit-red" : "text-suit-black";

  return (
    <div
      className={
        compact
          ? "pointer-events-none h-14 w-10 shrink-0 [perspective:600px] lg:hidden"
          : "pointer-events-none fixed right-8 top-1/2 z-30 hidden h-60 w-44 -translate-y-1/2 [perspective:900px] lg:block xl:right-12"
      }
      aria-hidden="true"
    >
      <div
        className="relative h-full w-full transition-transform duration-700 ease-[cubic-bezier(.34,1.56,.64,1)] [transform-style:preserve-3d]"
        style={{ transform: `rotateY(${flipDegrees}deg) rotateX(${compact ? 0 : tilt}deg)` }}
      >
        <div
          className={`absolute inset-0 flex flex-col justify-between rounded-[14%/10%] border border-console-rim bg-white shadow-[0_3px_0_#d5d9de,0_18px_40px_rgba(60,65,72,.25)] [backface-visibility:hidden] ${compact ? "items-center justify-center p-1" : "p-4"} ${colorClass}`}
        >
          {compact ? (
            <span className="text-center text-base font-extrabold leading-none">
              {rankLabel(chapterCard.rank)}
              <br />
              {suitSymbol(chapterCard.suit)}
            </span>
          ) : (
            <>
              <span className="text-left text-2xl font-extrabold leading-none">
                {rankLabel(chapterCard.rank)}
                <br />
                {suitSymbol(chapterCard.suit)}
              </span>
              <span className="text-center text-7xl leading-none">{suitSymbol(chapterCard.suit)}</span>
              <span className="text-center text-[11px] font-bold uppercase tracking-widest text-console-soft">{chapterTitle}</span>
              <span className="rotate-180 text-left text-2xl font-extrabold leading-none">
                {rankLabel(chapterCard.rank)}
                <br />
                {suitSymbol(chapterCard.suit)}
              </span>
            </>
          )}
        </div>
        <div
          className="absolute inset-0 flex items-center justify-center rounded-[14%/10%] border-4 border-white bg-sky shadow-[0_3px_0_#0b8cc4,0_18px_40px_rgba(60,65,72,.25)] [backface-visibility:hidden] [transform:rotateY(180deg)]"
          style={{
            backgroundImage:
              "repeating-linear-gradient(45deg, rgba(255,255,255,.16) 0 6px, transparent 6px 12px), repeating-linear-gradient(-45deg, rgba(255,255,255,.16) 0 6px, transparent 6px 12px)",
          }}
        >
          <span className={`flex h-3/5 w-4/5 items-center justify-center rounded-full border-2 border-white/80 bg-white/20 font-extrabold tracking-tight text-white ${compact ? "text-[10px]" : "text-3xl"}`}>
            PH
          </span>
        </div>
      </div>
    </div>
  );
}
