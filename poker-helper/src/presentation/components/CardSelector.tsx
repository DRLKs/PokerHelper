import React, { useMemo, useState } from 'react';
import { Card, Rank, Suit } from '../../domain/types';

interface Props {
  onSelect: (card: Card) => void;
  unavailableCards?: Card[];
  destinationLabel: string;
  inline?: boolean;
}

const ranks: Rank[] = ['A', 'K', 'Q', 'J', 'T', '9', '8', '7', '6', '5', '4', '3', '2'];
const suits: { value: Suit; symbol: string; name: string; className: string }[] = [
  { value: 'h', symbol: '♥', name: 'Hearts', className: 'suit-hearts' },
  { value: 'd', symbol: '♦', name: 'Diamonds', className: 'suit-diamonds' },
  { value: 'c', symbol: '♣', name: 'Clubs', className: 'suit-clubs' },
  { value: 's', symbol: '♠', name: 'Spades', className: 'suit-spades' },
];

const rankSet = new Set<string>(ranks);
const suitSet = new Set<string>(suits.map((suit) => suit.value));

const parseTypedCards = (text: string): Card[] => {
  const normalized = text.replace(/10/g, 'T').replace(/\s+/g, '');
  const parsed: Card[] = [];
  for (let index = 0; index + 1 < normalized.length; index += 2) {
    const rank = normalized[index].toUpperCase();
    const suit = normalized[index + 1].toLowerCase();
    if (rankSet.has(rank) && suitSet.has(suit)) {
      parsed.push({ rank: rank as Rank, suit: suit as Suit });
    }
  }
  return parsed;
};

export const CardSelector = React.memo<Props>(({
  onSelect,
  unavailableCards = [],
  destinationLabel,
  inline = false,
}) => {
  const [selectedRank, setSelectedRank] = useState<Rank>('A');
  const [quickInput, setQuickInput] = useState('');
  const unavailable = useMemo(
    () => new Set(unavailableCards.map((card) => `${card.rank}${card.suit}`)),
    [unavailableCards],
  );

  const handleQuickSubmit = (event: React.FormEvent) => {
    event.preventDefault();
    const cards = parseTypedCards(quickInput);
    if (cards.length === 0) return;
    const seen = new Set(unavailable);
    for (const card of cards) {
      const code = `${card.rank}${card.suit}`;
      if (seen.has(code)) continue;
      seen.add(code);
      onSelect(card);
    }
    setQuickInput('');
  };

  return (
    <section
      className={inline ? 'card-picker-inline' : 'panel p-4'}
      aria-labelledby="card-picker-title"
    >
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <h3 id="card-picker-title" className="text-xs font-semibold text-emerald-50/90">
            Add to <span className="text-emerald-300">{destinationLabel}</span>
          </h3>
          <span className="selection-chip">{selectedRank}</span>
        </div>

        <form onSubmit={handleQuickSubmit} className="flex items-center gap-1.5">
          <input
            type="text"
            value={quickInput}
            onChange={(event) => setQuickInput(event.target.value)}
            placeholder="Quick: Ah Ks"
            aria-label="Type cards like Ah Ks and press Enter"
            className="quick-card-input"
          />
          <button
            type="submit"
            disabled={parseTypedCards(quickInput).length === 0}
            className="quick-card-submit"
          >
            Add
          </button>
        </form>
      </div>

      <div className="rank-grid" aria-label="Select a rank">
        {ranks.map((rank) => (
          <button
            type="button"
            key={rank}
            onClick={() => setSelectedRank(rank)}
            className={`rank-button ${selectedRank === rank ? 'rank-button-active' : ''}`}
            aria-pressed={selectedRank === rank}
          >
            {rank}
          </button>
        ))}
      </div>

      <div className="mt-2 grid grid-cols-4 gap-1.5" aria-label="Select a suit">
        {suits.map((suit) => {
          const disabled = unavailable.has(`${selectedRank}${suit.value}`);
          return (
            <button
              type="button"
              key={suit.value}
              onClick={() => onSelect({ rank: selectedRank, suit: suit.value })}
              disabled={disabled}
              className={`suit-button ${suit.className}`}
              aria-label={`${selectedRank} of ${suit.name}`}
            >
              <span className="text-lg leading-none" aria-hidden="true">{suit.symbol}</span>
              <span className="hidden text-xs font-medium sm:block">{suit.name}</span>
            </button>
          );
        })}
      </div>
    </section>
  );
});
