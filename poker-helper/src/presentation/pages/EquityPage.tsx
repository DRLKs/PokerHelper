import { useCallback, useMemo, useState } from 'react';
import { usePoker } from '../../application/usePoker';
import { Card } from '../../domain/types';
import { AmountInput } from '../components/AmountInput';
import { CardSelector } from '../components/CardSelector';
import { CardSlot } from '../components/CardSlot';
import { CardView } from '../components/CardView';
import { EquityChart } from '../components/EquityChart';

type CardTarget = 'hand' | 'community';

export const EquityPage = () => {
  const {
    myCards, addMyCard, removeMyCard,
    communityCards, addCommunityCard, removeCommunityCard,
    numOpponents, setNumOpponents,
    potSize, setPotSize, callAmount, setCallAmount,
    equity, calculate, loading, error,
  } = usePoker();
  const [target, setTarget] = useState<CardTarget>('hand');

  const allCards = useMemo(() => [...myCards, ...communityCards], [myCards, communityCards]);
  const potOdds = callAmount > 0 ? (callAmount / (potSize + callAmount)) * 100 : 0;
  const hasRecommendation = equity !== null && callAmount > 0;
  const isProfitableCall = equity !== null && equity >= potOdds;

  const handleCardSelect = useCallback((card: Card) => {
    if (target === 'hand' && myCards.length < 2) {
      addMyCard(card);
      if (myCards.length === 1) setTarget('community');
      return;
    }
    if (target === 'community' && communityCards.length < 5) addCommunityCard(card);
  }, [target, myCards.length, communityCards.length, addMyCard, addCommunityCard]);

  return (
    <div className="grid items-start gap-3 lg:grid-cols-[minmax(0,1.45fr)_minmax(310px,0.75fr)]">
      <div className="space-y-3">
        <section className="table-surface table-surface-compact">
          <div className="table-vignette" aria-hidden="true" />
          <div className="relative z-10 space-y-2.5">
            <div className="flex items-center justify-between gap-2">
              <h2 className="text-base font-semibold">Table</h2>
              <div className="rounded-full border border-white/10 bg-black/30 px-2.5 py-1 text-xs text-emerald-50/80">
                {numOpponents} {numOpponents === 1 ? 'opponent' : 'opponents'}
              </div>
            </div>

            <div className="grid gap-2 sm:grid-cols-[auto_minmax(0,1fr)]">
              <div
                className={`card-zone hand-zone ${target === 'hand' ? 'card-zone-active' : ''}`}
                onClick={() => setTarget('hand')}
              >
                <button type="button" className="zone-label" onClick={() => setTarget('hand')}>Your hand</button>
                <span className="card-row">
                  {myCards.map((card, index) => (
                    <CardView key={`${card.rank}${card.suit}`} card={card} onClick={() => removeMyCard(index)} />
                  ))}
                  {Array.from({ length: 2 - myCards.length }, (_, index) => <CardSlot key={index} />)}
                </span>
              </div>

              <div
                className={`card-zone community-zone ${target === 'community' ? 'card-zone-active' : ''}`}
                onClick={() => setTarget('community')}
              >
                <button type="button" className="zone-label" onClick={() => setTarget('community')}>Community cards</button>
                <span className="card-row">
                  {communityCards.map((card, index) => (
                    <CardView key={`${card.rank}${card.suit}`} card={card} onClick={() => removeCommunityCard(index)} />
                  ))}
                  {Array.from({ length: 5 - communityCards.length }, (_, index) => <CardSlot key={index} />)}
                </span>
              </div>
            </div>

            <CardSelector
              inline
              onSelect={handleCardSelect}
              unavailableCards={allCards}
              destinationLabel={target === 'hand' ? 'your hand' : 'the board'}
            />
          </div>
        </section>
      </div>

      <aside className="space-y-3 lg:sticky lg:top-3">
        <section className="panel p-4" aria-labelledby="game-details-title">
          <div className="flex items-center justify-between">
            <h2 id="game-details-title" className="text-sm font-semibold">Game details</h2>
            <span className="font-mono text-xs text-slate-300">Required: {potOdds.toFixed(1)}%</span>
          </div>

          <div className="mt-3">
            <div className="mb-1.5 flex items-center justify-between">
              <label htmlFor="opponents" className="text-xs font-semibold text-slate-200">Opponents</label>
              <output htmlFor="opponents" className="opponent-count">{numOpponents}</output>
            </div>
            <input
              id="opponents"
              type="range"
              min="1"
              max="9"
              value={numOpponents}
              onChange={(event) => setNumOpponents(Number(event.target.value))}
              className="range-input"
            />
            <div className="mt-1 flex justify-between text-[10px] text-slate-500"><span>1</span><span>9</span></div>
          </div>

          <div className="mt-3 space-y-2.5">
            <AmountInput id="pot-size" label="Pot size" hint="Before your call" value={potSize} onChange={setPotSize} />
            <AmountInput id="to-call" label="Amount to call" hint="Additional chips" value={callAmount} onChange={setCallAmount} />
          </div>
        </section>

        <button
          type="button"
          onClick={calculate}
          disabled={loading || myCards.length !== 2}
          className="calculate-button"
        >
          <span>{loading ? 'Calculating…' : 'Calculate equity'}</span>
          {!loading && <span aria-hidden="true">→</span>}
        </button>
        {myCards.length !== 2 && (
          <p className="-mt-1 text-center text-xs text-slate-400">Select both hole cards to continue.</p>
        )}

        {equity !== null && (
          <section className="result-panel" aria-live="polite">
            <div className="flex items-center justify-between gap-4">
              <div>
                <p className="eyebrow">Win probability</p>
                <h2 className="mt-0.5 text-base font-semibold text-white">Equity analysis</h2>
              </div>
              {hasRecommendation && (
                <span className={`recommendation ${isProfitableCall ? 'recommendation-call' : 'recommendation-fold'}`}>
                  {isProfitableCall ? 'Call' : 'Fold'}
                </span>
              )}
            </div>
            <EquityChart equity={equity} requiredEquity={potOdds} />
          </section>
        )}

        {error && <div className="error-message" role="alert">{error}</div>}
      </aside>
    </div>
  );
};
