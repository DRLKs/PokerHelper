import { useCallback, useMemo, useState } from 'react';
import { Blinds, Chips, SeatIndex, TableUpdate } from '../domain/advisor';
import {
  collectBets,
  HOLE_CARD_COUNT,
  initialDraft,
  MAX_BOARD_CARDS,
  SeatDraft,
  startNewHand,
  TableDraft,
  toSnapshot,
} from '../domain/tableDraft';
import { Card } from '../domain/types';
import { observeTable } from '../infrastructure/advisorApi';

const replaceAt = <T,>(items: T[], index: number, replacement: T): T[] =>
  items.map((item, itemIndex) => (itemIndex === index ? replacement : item));

export type AdviceStatus = 'requesting' | 'current' | 'stale';

export const useAdvisor = (opponentRevision: number, onObserved: () => void) => {
  const [draft, setDraft] = useState<TableDraft>(initialDraft);
  const [update, setUpdate] = useState<TableUpdate | null>(null);
  const [source, setSource] = useState<{ draft: TableDraft; opponentRevision: number } | null>(null);
  const [requesting, setRequesting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const snapshotResult = useMemo(() => toSnapshot(draft), [draft]);
  const current = source?.draft === draft && source.opponentRevision === opponentRevision;
  const status: AdviceStatus = requesting ? 'requesting' : current ? 'current' : 'stale';

  const updateSeat = useCallback((index: SeatIndex, change: Partial<SeatDraft>) => {
    setDraft((current) => ({
      ...current,
      seats: replaceAt(current.seats, index, { ...current.seats[index], ...change }),
    }));
  }, []);

  const setButtonSeat = useCallback((buttonSeat: SeatIndex) => {
    setDraft((current) => ({ ...current, buttonSeat }));
  }, []);

  const setHeroSeat = useCallback((heroSeat: SeatIndex) => {
    setDraft((current) => ({ ...current, heroSeat }));
  }, []);

  const updateBlinds = useCallback((change: Partial<Blinds>) => {
    setDraft((current) => ({ ...current, blinds: { ...current.blinds, ...change } }));
  }, []);

  const setPot = useCallback((pot: Chips) => {
    setDraft((current) => ({ ...current, pot }));
  }, []);

  const addHeroCard = useCallback((card: Card) => {
    setDraft((current) =>
      current.heroCards.length < HOLE_CARD_COUNT
        ? { ...current, heroCards: [...current.heroCards, card] }
        : current,
    );
  }, []);

  const removeHeroCard = useCallback((index: number) => {
    setDraft((current) => ({
      ...current,
      heroCards: current.heroCards.filter((_, cardIndex) => cardIndex !== index),
    }));
  }, []);

  const addBoardCard = useCallback((card: Card) => {
    setDraft((current) =>
      current.board.length < MAX_BOARD_CARDS ? { ...current, board: [...current.board, card] } : current,
    );
  }, []);

  const removeBoardCard = useCallback((index: number) => {
    setDraft((current) => ({
      ...current,
      board: current.board.filter((_, cardIndex) => cardIndex !== index),
    }));
  }, []);

  const importDraft = (reviewed: TableDraft) => {
    setDraft(reviewed);
    setUpdate(null);
    setSource(null);
    setError(null);
  };

  const newHand = useCallback(() => setDraft(startNewHand), []);
  const nextStreet = useCallback(() => setDraft(collectBets), []);

  const requestAdvice = useCallback(async () => {
    if (snapshotResult.kind !== 'ready') return;
    setRequesting(true);
    setError(null);
    try {
      const observed = await observeTable(snapshotResult.snapshot);
      onObserved();
      setUpdate(observed);
      setSource({ draft, opponentRevision });
    } catch (reason: unknown) {
      setSource(null);
      setError(String(reason));
    } finally {
      setRequesting(false);
    }
  }, [draft, snapshotResult, opponentRevision, onObserved]);

  return {
    draft,
    updateSeat,
    setButtonSeat,
    setHeroSeat,
    updateBlinds,
    setPot,
    addHeroCard,
    removeHeroCard,
    addBoardCard,
    removeBoardCard,
    importDraft,
    newHand,
    nextStreet,
    snapshotResult,
    requestAdvice,
    update,
    status,
    error,
  };
};
