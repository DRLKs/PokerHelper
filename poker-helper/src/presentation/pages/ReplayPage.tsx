import { useState } from 'react';
import { REPLAY_HAND_LIMIT, selectReplayStep, type ReplayHand, type ReplayPosition } from '../../domain/replay';
import { cardCode } from '../../domain/tableDraft';
import { AdvicePanel } from '../components/AdvicePanel';
import { HandHistory } from '../components/HandHistory';
import { ReplayTable } from '../components/ReplayTable';

const handLabel = (hand: ReplayHand) => {
  const cards = hand.steps[0].table.heroCards.map(cardCode).join(' ');
  return `Hand ${hand.id} · ${cards}`;
};

const EmptyReplay = () => (
  <section className="panel px-6 py-12 text-center">
    <p className="eyebrow">Session replay</p>
    <h2 className="mt-2 text-xl font-semibold">No hands recorded yet</h2>
    <p className="mx-auto mt-3 max-w-md text-sm leading-6 text-slate-400">
      Press Get advice in the Advisor tab to record a step. You can review the last {REPLAY_HAND_LIMIT} hands
      until you reload or close the app.
    </p>
  </section>
);

interface ControlsProps {
  hands: readonly ReplayHand[];
  hand: ReplayHand;
  stepIndex: number;
  onSelect: (position: ReplayPosition) => void;
}

const ReplayControls = ({ hands, hand, stepIndex, onSelect }: ControlsProps) => {
  const goTo = (index: number) => onSelect({ handId: hand.id, stepIndex: index });
  return (
    <div className="panel flex flex-wrap items-center justify-between gap-4 p-4">
      <label className="flex flex-wrap items-center gap-3">
        <span className="eyebrow">Session replay</span>
        <select
          className="control-select max-w-full text-slate-100"
          aria-label="Recorded hand"
          value={hand.id}
          onChange={(event) => onSelect({ handId: Number(event.target.value), stepIndex: 0 })}
        >
          {hands.map((item) => (
            <option key={item.id} value={item.id}>{handLabel(item)}{item === hands[0] ? ' (current)' : ''}</option>
          ))}
        </select>
      </label>
      <div className="flex items-center gap-2 max-sm:w-full max-sm:justify-between">
        <button
          type="button"
          className="secondary-button disabled:opacity-40"
          disabled={stepIndex === 0}
          onClick={() => goTo(stepIndex - 1)}
        >
          Previous
        </button>
        <span className="text-center text-xs tabular-nums text-slate-200 sm:px-2 sm:text-sm" aria-live="polite">
          <span className="block sm:inline">{hand.steps[stepIndex].update.street}</span>
          <span className="hidden sm:inline"> · </span>
          <span className="block sm:inline">Step {stepIndex + 1} of {hand.steps.length}</span>
        </span>
        <button
          type="button"
          className="secondary-button disabled:opacity-40"
          disabled={stepIndex === hand.steps.length - 1}
          onClick={() => goTo(stepIndex + 1)}
        >
          Next
        </button>
      </div>
    </div>
  );
};

export const ReplayPage = ({ hands }: { hands: readonly ReplayHand[] }) => {
  const [position, setPosition] = useState<ReplayPosition | null>(null);
  const selected = selectReplayStep(hands, position);
  if (!selected) return <EmptyReplay />;

  const { hand, stepIndex } = selected;
  const { table, update } = hand.steps[stepIndex];

  return (
    <div className="space-y-5">
      <ReplayControls hands={hands} hand={hand} stepIndex={stepIndex} onSelect={setPosition} />
      <div className="grid gap-5 lg:grid-cols-[minmax(0,1.42fr)_minmax(330px,0.8fr)]">
        <div className="space-y-5">
          <ReplayTable table={table} />
          <HandHistory history={update.history} />
        </div>
        <aside>
          <AdvicePanel key={`${hand.id}-${stepIndex}`} update={update} bigBlind={table.blinds.big} status="replay" />
        </aside>
      </div>
      <p className="text-center text-xs text-slate-400">
        Replay keeps up to {REPLAY_HAND_LIMIT} hands in this session. Each step shows the table and advice as recorded.
      </p>
    </div>
  );
};
