import { useCallback, useEffect, useMemo, useState } from 'react';
import { useAdvisor } from '../../application/useAdvisor';
import { useOpponentSettings } from '../../application/useOpponentSettings';
import { HOLE_CARD_COUNT, MAX_BOARD_CARDS } from '../../domain/tableDraft';
import { Card } from '../../domain/types';
import { AdvicePanel } from '../components/AdvicePanel';
import { CardSelector } from '../components/CardSelector';
import { CardSlot } from '../components/CardSlot';
import { CardView } from '../components/CardView';
import { ChipInput } from '../components/ChipInput';
import { HandHistory } from '../components/HandHistory';
import { OpponentSettings } from '../components/OpponentSettings';
import { ScreenshotReview } from '../components/ScreenshotReview';
import { SeatEditor } from '../components/SeatEditor';

type CardTarget = 'hand' | 'board';

export const AdvisorPage = ({ onObserved }: { onObserved: () => void }) => {
  const opponents = useOpponentSettings();
  const advisor = useAdvisor(opponents.revision, onObserved);
  const requesting = advisor.status === 'requesting';
  const { draft, addHeroCard, addBoardCard, updateBlinds, requestAdvice } = advisor;
  const [target, setTarget] = useState<CardTarget>('hand');

  const updateSmallBlind = useCallback((small: number) => updateBlinds({ small }), [updateBlinds]);
  const updateBigBlind = useCallback((big: number) => updateBlinds({ big }), [updateBlinds]);
  const updateAnte = useCallback((ante: number) => updateBlinds({ ante }), [updateBlinds]);

  const usedCards = useMemo(() => [...draft.heroCards, ...draft.board], [draft.heroCards, draft.board]);
  const betsOnTheTable = draft.seats.reduce((total, seat) => total + seat.committed, 0);
  const readsBySeat = useMemo(
    () => new Map((advisor.update?.opponents ?? []).map((read) => [read.seat, read])),
    [advisor.update],
  );
  const canRequestAdvice = !requesting && !opponents.saving && advisor.snapshotResult.kind === 'ready';

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key === 'Enter' && canRequestAdvice) {
        event.preventDefault();
        void requestAdvice();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [canRequestAdvice, requestAdvice]);

  const handleCardSelect = useCallback((card: Card) => {
    if (target === 'hand' && draft.heroCards.length < HOLE_CARD_COUNT) {
      addHeroCard(card);
      if (draft.heroCards.length === HOLE_CARD_COUNT - 1) setTarget('board');
      return;
    }
    if (target === 'board' && draft.board.length < MAX_BOARD_CARDS) addBoardCard(card);
  }, [target, draft.heroCards.length, draft.board.length, addHeroCard, addBoardCard]);

  return (
    <div className="grid items-start gap-3 lg:grid-cols-[minmax(0,1.45fr)_minmax(310px,0.75fr)]">
      <div className="space-y-3">
        <section className="table-surface table-surface-compact">
          <div className="table-vignette" aria-hidden="true" />
          <div className="relative z-10 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-baseline gap-2.5">
                <h2 className="text-base font-semibold">Table</h2>
                <span className="text-xs tabular-nums text-emerald-100/60">
                  Pot {draft.pot} + {betsOnTheTable} on street
                </span>
              </div>
              <div className="flex flex-wrap gap-1.5">
                {import.meta.env.DEV && <ScreenshotReview disabled={requesting} blinds={draft.blinds} onApply={reviewed => {
                  advisor.importDraft(reviewed);
                  setTarget('board');
                }} />}
                <button type="button" className="secondary-button" onClick={advisor.nextStreet}>Next street</button>
                <button type="button" className="secondary-button" onClick={advisor.newHand}>New hand</button>
              </div>
            </div>

            <div className="grid gap-2 sm:grid-cols-[auto_minmax(0,1fr)]">
              <div
                className={`card-zone ${target === 'hand' ? 'card-zone-active' : ''}`}
                onClick={() => setTarget('hand')}
              >
                <button type="button" className="zone-label" onClick={() => setTarget('hand')}>Your hand</button>
                <span className="card-row">
                  {draft.heroCards.map((card, index) => (
                    <CardView key={`${card.rank}${card.suit}`} card={card} onClick={() => advisor.removeHeroCard(index)} />
                  ))}
                  {Array.from({ length: HOLE_CARD_COUNT - draft.heroCards.length }, (_, index) => <CardSlot key={index} />)}
                </span>
              </div>

              <div
                className={`card-zone ${target === 'board' ? 'card-zone-active' : ''}`}
                onClick={() => setTarget('board')}
              >
                <button type="button" className="zone-label" onClick={() => setTarget('board')}>Board</button>
                <span className="card-row">
                  {draft.board.map((card, index) => (
                    <CardView key={`${card.rank}${card.suit}`} card={card} onClick={() => advisor.removeBoardCard(index)} />
                  ))}
                  {Array.from({ length: MAX_BOARD_CARDS - draft.board.length }, (_, index) => <CardSlot key={index} />)}
                </span>
              </div>
            </div>

            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              <ChipInput id="small-blind" label="Small blind" value={draft.blinds.small} onChange={updateSmallBlind} />
              <ChipInput id="big-blind" label="Big blind" value={draft.blinds.big} onChange={updateBigBlind} />
              <ChipInput id="ante" label="Ante" value={draft.blinds.ante} onChange={updateAnte} />
              <ChipInput id="pot" label="Pot" value={draft.pot} onChange={advisor.setPot} />
            </div>

            <CardSelector
              inline
              onSelect={handleCardSelect}
              unavailableCards={usedCards}
              destinationLabel={target === 'hand' ? 'your hand' : 'the board'}
            />
          </div>
        </section>

        <section className="panel p-3 sm:p-4" aria-labelledby="seats-title">
          <div className="mb-2 flex items-center justify-between gap-2">
            <h2 id="seats-title" className="text-sm font-semibold">Seats</h2>
            <span className="text-[11px] text-slate-400">
              D = Dealer · You = Hero · Tab across inputs
            </span>
          </div>

          <div className="seat-header" aria-hidden="true">
            <span>Seat</span>
            <span>Player</span>
            <span>Status</span>
            <span className="text-right">Stack</span>
            <span className="text-right">Bet</span>
          </div>

          <div className="space-y-1.5">
            {draft.seats.map((seat, index) => (
              <SeatEditor
                key={index}
                index={index}
                seat={seat}
                isButton={draft.buttonSeat === index}
                isHero={draft.heroSeat === index}
                read={readsBySeat.get(index)}
                onChange={advisor.updateSeat}
                onMakeButton={advisor.setButtonSeat}
                onMakeHero={advisor.setHeroSeat}
              />
            ))}
          </div>
        </section>
      </div>

      <aside className="space-y-3 lg:sticky lg:top-3">
        <button
          type="button"
          onClick={advisor.requestAdvice}
          disabled={!canRequestAdvice}
          className="calculate-button"
        >
          <span>{requesting ? 'Thinking…' : 'Get advice'}</span>
          {!requesting && <span className="text-xs font-semibold opacity-70" aria-hidden="true">Ctrl+↵</span>}
        </button>
        {advisor.snapshotResult.kind === 'incomplete' && (
          <p className="-mt-1 text-center text-xs text-slate-400">{advisor.snapshotResult.problem}</p>
        )}
        {advisor.error && <div className="error-message" role="alert">{advisor.error}</div>}

        <AdvicePanel
          update={advisor.update}
          status={advisor.status}
          bigBlind={draft.blinds.big}
        />
        {advisor.update && <HandHistory history={advisor.update.history} />}
        <OpponentSettings
          population={opponents.population}
          saving={opponents.saving}
          onChangePopulation={opponents.changePopulation}
          onForgetOpponents={opponents.forgetOpponents}
          error={opponents.error}
        />
      </aside>
    </div>
  );
};
