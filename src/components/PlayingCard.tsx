import { type Card, isRedSuit, rankLabel, suitName, suitSymbol } from "../lib/cards";

export type CardSize = "xs" | "sm" | "md" | "lg";

const SIZE_CLASSES: Record<CardSize, string> = {
  xs: "h-10 w-7 rounded-md text-[11px]",
  sm: "h-14 w-10 rounded-lg text-sm",
  md: "h-20 w-14 rounded-xl text-lg",
  lg: "h-28 w-20 rounded-2xl text-2xl",
};

interface PlayingCardProps {
  card?: Card;
  size?: CardSize;
  highlighted?: boolean;
}

export function PlayingCard({ card, size = "md", highlighted = false }: PlayingCardProps) {
  const sizeClasses = SIZE_CLASSES[size];
  if (!card) {
    return <CardBack className={sizeClasses} />;
  }
  const colorClass = isRedSuit(card.suit) ? "text-suit-red" : "text-suit-black";
  const ringClass = highlighted ? "ring-4 ring-sky-light" : "";
  return (
    <span
      role="img"
      aria-label={`${rankLabel(card.rank)} of ${suitName(card.suit)}`}
      className={`relative inline-flex shrink-0 flex-col items-center justify-center border border-console-rim bg-white font-extrabold leading-none shadow-[0_2px_0_#d5d9de,0_4px_10px_rgba(60,65,72,.15)] ${sizeClasses} ${colorClass} ${ringClass}`}
    >
      <span>{rankLabel(card.rank)}</span>
      <span aria-hidden="true">{suitSymbol(card.suit)}</span>
    </span>
  );
}

function CardBack({ className }: { className: string }) {
  return (
    <span
      role="img"
      aria-label="Face-down card"
      className={`inline-flex shrink-0 border-2 border-white bg-sky shadow-[0_2px_0_#0b8cc4,0_4px_10px_rgba(60,65,72,.15)] ${className}`}
      style={{
        backgroundImage:
          "radial-gradient(circle at 50% 50%, rgba(255,255,255,.35) 0 18%, transparent 19%), repeating-linear-gradient(45deg, rgba(255,255,255,.18) 0 4px, transparent 4px 8px)",
      }}
    />
  );
}
