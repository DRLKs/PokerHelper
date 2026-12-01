import { useEffect, useRef, useState } from "react";
import { type Card, isRedSuit, rankLabel, suitSymbol } from "../lib/cards";

type ScrollDirection = "down" | "up";

const FLIP_AFTER_PIXELS = 40;
const FLIP_DURATION_MS = 700;
const FULL_TURN_DEGREES = 360;

/**
 * The direction the reader has kept scrolling for at least
 * [`FLIP_AFTER_PIXELS`], so small wheel jitters do not count as a change.
 */
function useSteadyScrollDirection(): ScrollDirection {
  const [direction, setDirection] = useState<ScrollDirection>("down");
  const lastScrollY = useRef(0);
  const distanceAgainstDirection = useRef(0);
  const currentDirection = useRef<ScrollDirection>("down");

  useEffect(() => {
    lastScrollY.current = window.scrollY;
    const onScroll = () => {
      const delta = window.scrollY - lastScrollY.current;
      lastScrollY.current = window.scrollY;
      const movingWith = currentDirection.current === "down" ? delta >= 0 : delta <= 0;
      if (movingWith) {
        distanceAgainstDirection.current = 0;
        return;
      }
      distanceAgainstDirection.current += Math.abs(delta);
      if (distanceAgainstDirection.current < FLIP_AFTER_PIXELS) {
        return;
      }
      distanceAgainstDirection.current = 0;
      currentDirection.current = currentDirection.current === "down" ? "up" : "down";
      setDirection(currentDirection.current);
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);

  return direction;
}

interface ShownChapter {
  card: Card;
  title: string;
  turns: number;
}

/**
 * Counts one full turn per chapter change and swaps the shown chapter while
 * the face is hidden: halfway through the turn when the card rests face up,
 * at once when it rests on its back.
 */
function useChapterTurns(card: Card, title: string, direction: ScrollDirection): ShownChapter {
  const [shown, setShown] = useState<ShownChapter>({ card, title, turns: 0 });
  const swapTimer = useRef<number>();
  const chapterKey = `${card.rank}${card.suit}`;
  const shownKey = `${shown.card.rank}${shown.card.suit}`;

  useEffect(() => {
    if (chapterKey === shownKey) {
      return;
    }
    window.clearTimeout(swapTimer.current);
    setShown((current) => ({ ...current, turns: current.turns + 1 }));
    const swapDelay = direction === "down" ? FLIP_DURATION_MS / 2 : 0;
    swapTimer.current = window.setTimeout(() => setShown((current) => ({ ...current, card, title })), swapDelay);
    return () => window.clearTimeout(swapTimer.current);
  }, [chapterKey]);

  return shown;
}

interface ScrollCardProps {
  chapterCard: Card;
  chapterTitle: string;
  compact?: boolean;
}

/**
 * The card that follows the reader. Scrolling down shows the face, which names
 * the current chapter; scrolling up turns it over to the back. Entering a new
 * chapter spins it once and deals that chapter's card.
 */
export function ScrollCard({ chapterCard, chapterTitle, compact = false }: ScrollCardProps) {
  const direction = useSteadyScrollDirection();
  const { card, title, turns } = useChapterTurns(chapterCard, chapterTitle, direction);
  const angle = (direction === "down" ? 0 : 180) + turns * FULL_TURN_DEGREES;
  const colorClass = isRedSuit(card.suit) ? "text-suit-red" : "text-suit-black";

  return (
    <div
      className={
        compact
          ? "pointer-events-none h-14 w-10 shrink-0 [perspective:600px] lg:hidden"
          : "pointer-events-none fixed right-8 top-[calc(50%-7.5rem)] z-30 hidden h-60 w-44 [perspective:1100px] lg:block xl:right-12"
      }
      aria-hidden="true"
    >
      {!compact && <span className="absolute -bottom-7 left-1/2 h-5 w-4/5 -translate-x-1/2 rounded-full bg-console-ink/25 blur-lg" />}
      <div
        className="relative h-full w-full ease-[cubic-bezier(.45,0,.2,1)] [transform-style:preserve-3d] [will-change:transform]"
        style={{ transform: `rotateY(${angle}deg)`, transition: `transform ${FLIP_DURATION_MS}ms` }}
      >
        <div
          className={`absolute inset-0 flex flex-col justify-between rounded-[14%/10%] border border-console-rim bg-white shadow-[0_2px_0_#d5d9de] [-webkit-backface-visibility:hidden] [backface-visibility:hidden] [transform:rotateY(0deg)_translateZ(1px)] ${compact ? "items-center justify-center p-1" : "p-4"} ${colorClass}`}
        >
          {compact ? (
            <span className="text-center text-base font-extrabold leading-none">
              {rankLabel(card.rank)}
              <br />
              {suitSymbol(card.suit)}
            </span>
          ) : (
            <>
              <span className="text-left text-2xl font-extrabold leading-none">
                {rankLabel(card.rank)}
                <br />
                {suitSymbol(card.suit)}
              </span>
              <span className="text-center text-7xl leading-none">{suitSymbol(card.suit)}</span>
              <span className="text-center text-[11px] font-bold uppercase tracking-widest text-console-soft">{title}</span>
              <span className="rotate-180 text-left text-2xl font-extrabold leading-none">
                {rankLabel(card.rank)}
                <br />
                {suitSymbol(card.suit)}
              </span>
            </>
          )}
        </div>
        <div
          className="absolute inset-0 flex items-center justify-center rounded-[14%/10%] border-4 border-white bg-sky shadow-[0_2px_0_#0b8cc4] [-webkit-backface-visibility:hidden] [backface-visibility:hidden] [transform:rotateY(180deg)_translateZ(1px)]"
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
