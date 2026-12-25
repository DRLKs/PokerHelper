import React, { useState } from 'react';
import { Population } from '../../domain/advisor';

interface Props {
  population: Population | null;
  saving: boolean;
  onChangePopulation: (population: Population) => void;
  onForgetOpponents: () => void;
  error: string | null;
}

const populations: { value: Population; label: string; hint: string }[] = [
  { value: 'play_money', label: 'Play money', hint: 'Loose, passive players' },
  { value: 'regular', label: 'Regular', hint: 'Tighter, folds more often' },
];

export const OpponentSettings = React.memo<Props>(({ population, saving, onChangePopulation, onForgetOpponents, error }) => {
  const [confirmingReset, setConfirmingReset] = useState(false);
  const activeLabel = populations.find((item) => item.value === population)?.label ?? 'Loading…';

  return (
    <details className="panel compact-details">
      <summary className="compact-details-summary">
        <span className="text-xs font-semibold text-slate-200">Opponents</span>
        <span className="text-xs text-slate-400">{activeLabel}</span>
      </summary>
      <div className="px-3.5 pb-3.5 pt-2">
        <div className="grid grid-cols-2 gap-2" role="radiogroup" aria-label="Unknown players are like">
          {populations.map((option) => (
            <button
              key={option.value}
              type="button"
              role="radio"
              aria-checked={population === option.value}
              disabled={saving || population === null}
              onClick={() => onChangePopulation(option.value)}
              className={`population-option ${population === option.value ? 'population-option-on' : ''}`}
            >
              <span className="block text-xs font-semibold">{option.label}</span>
              <span className="mt-0.5 block text-[11px] text-slate-500">{option.hint}</span>
            </button>
          ))}
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-2">
          {!confirmingReset && (
            <button type="button" className="secondary-button" disabled={saving} onClick={() => setConfirmingReset(true)}>
              Reset opponent stats
            </button>
          )}
          {confirmingReset && (
            <>
              <span className="text-xs text-slate-400">Forget every player's stats?</span>
              <button
                type="button"
                disabled={saving}
                className="secondary-button secondary-button-danger"
                onClick={() => {
                  onForgetOpponents();
                  setConfirmingReset(false);
                }}
              >
                Reset
              </button>
              <button type="button" className="secondary-button" onClick={() => setConfirmingReset(false)}>
                Cancel
              </button>
            </>
          )}
        </div>
        {error && <div className="error-message mt-2.5" role="alert">{error}</div>}
      </div>
    </details>
  );
});
