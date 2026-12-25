import type { Blinds, SeatStatus, Street, TableSnapshot } from './advisor';
import type { TableDraft } from './tableDraft';
import { parseCard } from './types.ts';

const REVIEW_SEAT_COUNT = 6;

export interface Region {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type Evidence = 'cards_visible' | 'occupied' | 'dimmed' | 'empty' | 'unknown';

export interface TableReading {
  hero_seat: number | null;
  button_seat: number | null;
  collected_pot: string | null;
  seats: { stack: string | null; bet: string | null; evidence: Evidence }[];
}

export const emptyTableReading = (): TableReading => ({
  hero_seat: null,
  button_seat: null,
  collected_pot: null,
  seats: Array.from({ length: REVIEW_SEAT_COUNT }, () => ({
    stack: null,
    bet: null,
    evidence: 'unknown' as const,
  })),
});

export const inferredStreet = (board: string[] | null): Street | '' => {
  const count = board?.length ?? 0;
  if (count === 0) return 'Preflop';
  if (count === 3) return 'Flop';
  if (count === 4) return 'Turn';
  if (count === 5) return 'River';
  return '';
};

const isZeroAmount = (amount: string | null): boolean =>
  amount !== null && /^[$€£]?0(?:\.0+)?$/.test(amount.trim());

export const inferredSeatStatus = (evidence: Evidence, stack: string | null): SeatStatus | '' => {
  switch (evidence) {
    case 'cards_visible':
      return isZeroAmount(stack) ? 'all_in' : 'active';
    case 'dimmed':
      return 'folded';
    case 'empty':
      return 'empty';
    case 'occupied':
    case 'unknown':
      return '';
  }
};

interface Observation {
  hero_candidate: string[] | null;
  board_candidate: string[] | null;
  displayed_pot: string | null;
  call: string | null;
  table: TableReading | null;
}

export interface Screenshot extends Observation {
  width: number;
  height: number;
  elapsed_ms: number;
  raise_to: string | null;
  table_region: Region | null;
  detections: { card: string | null; similarity: number; region: Region }[];
  attempts?: number;
  duplicates_skipped?: number;
  hand_reset?: boolean;
  needs_review?: boolean;
}

export interface CaptureWindow {
  id: string;
  title: string;
  width: number;
  height: number;
}

export interface CapturedScreenshot extends Screenshot {
  image: string;
}

export interface ScreenshotReview {
  observation: Observation;
  review: { street: Street; statuses: SeatStatus[]; blinds: Blinds };
}

const cards = (text: string) => text.split(/\s+/).filter(Boolean);

export const correctedReading = (
  table: TableReading | null,
  fields: Record<string, string>,
): ScreenshotReview => {
  const baseTable = table ?? emptyTableReading();
  const required = (name: string) => {
    const value = fields[name]?.trim();
    if (!value) throw new Error('Complete all required fields. Enter 0 only for a confirmed zero.');
    return value;
  };
  const integer = (name: string) => {
    const value = required(name);
    if (!/^\d+$/.test(value) || !Number.isSafeInteger(Number(value))) {
      throw new Error('Enter whole numbers within the editor’s supported range.');
    }
    return Number(value);
  };
  const hero = cards(required('hero'));
  if (hero.length !== 2) throw new Error('Enter two cards separated by a space, such as Js 9d.');
  return {
    observation: {
      hero_candidate: hero,
      board_candidate: cards(fields.board ?? ''),
      displayed_pot: required('pot'),
      call: required('call'),
      table: {
        hero_seat: integer('heroSeat'),
        button_seat: integer('dealer'),
        collected_pot: baseTable.collected_pot === null ? null : required('collected'),
        seats: baseTable.seats.map(({ evidence }, index) => {
          const status = required(`status-${index}`) as SeatStatus;
          if (status === 'empty') {
            return { evidence, stack: null, bet: null };
          }
          return {
            evidence,
            stack: required(`stack-${index}`),
            bet: required(`bet-${index}`),
          };
        }),
      },
    },
    review: {
      street: required('street') as Street,
      blinds: { small: integer('small'), big: integer('big'), ante: integer('ante') },
      statuses: baseTable.seats.map((_, index) => required(`status-${index}`) as SeatStatus),
    },
  };
};

export const reviewedDraft = (snapshot: TableSnapshot): TableDraft => ({
  heroCards: snapshot.hero_cards.map(parseCard),
  board: snapshot.board.map(parseCard),
  blinds: snapshot.blinds,
  pot: snapshot.pot,
  heroSeat: snapshot.hero_seat,
  buttonSeat: snapshot.button_seat,
  seats: snapshot.seats.map(({ stack, committed_this_street, status }) => ({
    name: '',
    stack,
    committed: committed_this_street,
    status,
  })),
});
