import { useEffect, useRef, useState } from "react";
import { type Card, isRedSuit, rankLabel, suitSymbol } from "../lib/cards";

type ScrollDirection = "down" | "up";

const DEGREES_PER_PIXEL = 0.3;
const SETTLE_DELAY_MS = 160;
const FACE_UP_OFFSET = 0;
const BACK_UP_OFFSET = 180;

interface CardTurn {
  angle: number;
  settling: boolean;
}

function restingAngle(angle: number, direction: ScrollDirection): number {
  switch (direction) {
    case "down":
      return Math.ceil((angle - FACE_UP_OFFSET) / 360) * 360 + FACE_UP_OFFSET;
    case "up":
      return Math.floor((angle - BACK_UP_OFFSET) / 360) * 360 + BACK_UP_OFFSET;
  }
}

/**
 * Turns the card in step with the scroll distance. When scrolling stops, the
 * card keeps turning the same way until it rests face up after scrolling
 * down or back up after scrolling up.
 */
function useScrollLinkedTurn(): CardTurn {
  const [turn, setTurn] = useState<CardTurn>({ angle: 0, settling: true });
  const lastScrollY = useRef(0);
  const angle = useRef(0);
  const settleTimer = useRef<number>();

  useEffect(() => {
    lastScrollY.current = window.scrollY;
    const onScroll = () => {
      const delta = window.scrollY - lastScrollY.current;
      lastScrollY.current = window.scrollY;
      if (delta === 0) {
        return;
      }
      const direction: ScrollDirection = delta > 0 ? "down" : "up";
      angle.current += delta * DEGREES_PER_PIXEL;
      setTurn({ angle: angle.current, settling: false });
      window.clearTimeout(settleTimer.current);
      settleTimer.current = window.setTimeout(() => {
        angle.current = restingAngle(angle.current, direction);
        setTurn({ angle: angle.current, settling: true });
      }, SETTLE_DELAY_MS);
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScroll);
      window.clearTimeout(settleTimer.current);
    };
  }, []);

  return turn;
}

interface ScrollCardProps {
  chapterCard: Card;
  chapterTitle: string;
  compact?: boolean;
}

/**
 * The card that follows the reader. It turns as the page scrolls and rests on
 * its face, which names the current chapter, after scrolling down, or on its
 * back after scrolling up.
 */
export function ScrollCard({ chapterCard, chapterTitle, compact = false }: ScrollCardProps) {
  const { angle, settling } = useScrollLinkedTurn();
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
        className={`relative h-full w-full transition-transform [transform-style:preserve-3d] ${
          settling ? "duration-500 ease-[cubic-bezier(.22,1,.36,1)]" : "duration-100 ease-linear"
        }`}
        style={{ transform: `rotateY(${angle}deg)` }}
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
