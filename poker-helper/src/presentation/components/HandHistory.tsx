import React from 'react';
import { RecordedAction, Street } from '../../domain/advisor';
import { describeAction, seatLabel } from '../format';

interface Props {
  history: RecordedAction[];
}

const streets: Street[] = ['Preflop', 'Flop', 'Turn', 'River'];

export const HandHistory = React.memo<Props>(({ history }) => {
  const playedStreets = streets.filter((street) => history.some((recorded) => recorded.street === street));

  return (
    <details className="panel compact-details">
      <summary className="compact-details-summary">
        <span className="text-xs font-semibold text-slate-200">Actions this hand</span>
        <span className="text-xs tabular-nums text-slate-400">{history.length}</span>
      </summary>
      <div className="px-3.5 pb-3.5 pt-2">
        {playedStreets.length === 0 && <p className="text-xs text-slate-500">No actions recorded yet.</p>}
        {playedStreets.map((street) => (
          <div key={street} className="mt-2 first:mt-0">
            <p className="text-[11px] font-semibold text-slate-400">{street}</p>
            <ol className="mt-0.5 space-y-0.5 text-xs text-slate-300">
              {history
                .filter((recorded) => recorded.street === street)
                .map((recorded, index) => (
                  <li key={index}>{seatLabel(recorded.seat)} {describeAction(recorded.action)}</li>
                ))}
            </ol>
          </div>
        ))}
      </div>
    </details>
  );
});
