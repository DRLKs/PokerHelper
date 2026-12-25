import React from 'react';
import type { TableSnapshot } from '../../domain/advisor';
import { MAX_BOARD_CARDS } from '../../domain/tableDraft';
import type { Card, Rank, Suit } from '../../domain/types';
import { chipsWithBigBlinds, seatLabel, seatStatusLabels } from '../format';
import { CardView } from './CardView';

const parseCard = (code: string): Card => ({
  rank: (code.startsWith('10') ? 'T' : code[0]) as Rank,
  suit: code.slice(-1) as Suit,
});

const Cards = ({ label, cards, slots = cards.length }: { label: string; cards: string[]; slots?: number }) => (
  <div>
    <p className="zone-label">{label}</p>
    <div className="flex gap-1.5">
      {cards.map((code) => <CardView key={code} card={parseCard(code)} />)}
      {Array.from({ length: slots - cards.length }, (_, index) => (
        <span key={index} className="card-slot" aria-hidden="true" />
      ))}
    </div>
  </div>
);

const Seats = ({ table }: { table: TableSnapshot }) => (
  <div className="overflow-x-auto">
    <table className="w-full text-left text-xs tabular-nums text-emerald-50/80" aria-label="Recorded seats">
      <thead>
        <tr className="border-b border-white/15 text-emerald-100/60">
          <th className="py-2">Seat</th>
          <th>Status</th>
          <th className="text-right">Stack</th>
          <th className="pl-4 text-right">Bet</th>
        </tr>
      </thead>
      <tbody className="divide-y divide-white/10">
        {table.seats.map((seat, index) => {
          if (seat.status === 'empty') return null;
          const hero = index === table.hero_seat;
          return (
            <tr key={index} className={hero ? 'font-semibold text-emerald-200' : ''}>
              <th scope="row" className="py-2 pr-2 font-medium">
                {seatLabel(index)}{hero && ' · You'}{index === table.button_seat && ' · Dealer'}
                {seat.name && <span className="ml-2 break-all font-normal">{seat.name}</span>}
              </th>
              <td className="whitespace-nowrap">{seatStatusLabels[seat.status]}</td>
              <td className="pl-3 text-right">{seat.stack}</td>
              <td className="pl-4 text-right">{seat.committed_this_street}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  </div>
);

export const ReplayTable = React.memo(({ table }: { table: TableSnapshot }) => {
  const { blinds, pot, seats } = table;
  const bets = seats.reduce((sum, seat) => sum + seat.committed_this_street, 0);
  return (
    <section className="table-surface table-surface-compact replay-table" aria-label="Recorded table">
      <div className="relative space-y-5">
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div>
            <p className="zone-label">Total pot</p>
            <h2 className="text-xl font-semibold">{chipsWithBigBlinds(pot + bets, blinds.big)}</h2>
            <p className="mt-1 text-xs text-emerald-50/70">{pot} in the pot + {bets} on this street</p>
          </div>
          <p className="text-xs text-emerald-50/80">
            Blinds {blinds.small}/{blinds.big} · Ante {blinds.ante}
          </p>
        </div>
        <div className="flex flex-wrap justify-between gap-4">
          <Cards label="Your hand" cards={table.hero_cards} />
          <Cards label="Board" cards={table.board} slots={MAX_BOARD_CARDS} />
        </div>
        <Seats table={table} />
      </div>
    </section>
  );
});
