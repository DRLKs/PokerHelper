import { useState } from 'react';
import { useReplay } from '../../application/useReplay';
import { selectReplayStep, type ReplayHand, type ReplayPosition } from '../../domain/replay';
import { AdvicePanel } from '../components/AdvicePanel';
import { HandHistory } from '../components/HandHistory';
import { ReplayTable } from '../components/ReplayTable';

const handLabel = (hand: ReplayHand) => {
  const cards = hand.steps[0].table.hero_cards.join(' ');
  return `Hand ${hand.id} · ${cards}`;
};

const EmptyReplay = () => (
  <section className="panel px-6 py-12 text-center">
    <p className="eyebrow">Hand replay</p>
    <h2 className="mt-2 text-xl font-semibold">No hands recorded yet</h2>
    <p className="mx-auto mt-3 max-w-md text-sm leading-6 text-slate-400">
      Press Get advice in the Advisor tab to record a step. You can review up to 20 hands here.
    </p>
  </section>
);

interface ControlsProps {
  hands: readonly ReplayHand[];
  hasCurrentHand: boolean;
  hand: ReplayHand;
  stepIndex: number;
  onSelect: (position: ReplayPosition) => void;
}

const ReplayControls = ({ hands, hasCurrentHand, hand, stepIndex, onSelect }: ControlsProps) => {
  const goTo = (index: number) => onSelect({ handId: hand.id, stepIndex: index });
  return (
    <div className="panel flex flex-wrap items-center justify-between gap-4 p-4">
      <label className="flex flex-wrap items-center gap-3">
        <span className="eyebrow">Hand replay</span>
        <select
          className="control-select max-w-full text-slate-100"
          aria-label="Recorded hand"
          value={hand.id}
          onChange={(event) => onSelect({ handId: Number(event.target.value), stepIndex: 0 })}
        >
          {hands.map((item) => (
            <option key={item.id} value={item.id}>{handLabel(item)}{hasCurrentHand && item === hands[0] ? ' (current)' : ''}</option>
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
          <span className="block sm:inline">{hand.steps[stepIndex].street}</span>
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

export const ReplayPage = ({ active, revision }: { active: boolean; revision: number }) => {
  const [position, setPosition] = useState<ReplayPosition | null>(null);
  const result = useReplay(active, revision);
  if (!result) return <p role="status">Loading hands…</p>;
  if (result.kind === 'error') return <p role="alert" className="error-message">{result.message}</p>;

  const { hands, has_current_hand, warning } = result.history;
  const notice = warning && <p role="alert" className="error-message mb-5">{warning}</p>;
  const selected = selectReplayStep(hands, position);
  if (!selected) return <>{notice}<EmptyReplay /></>;

  const { hand, stepIndex } = selected;
  const step = hand.steps[stepIndex];

  return (
    <div className="space-y-5">
      {notice}
      <ReplayControls
        hands={hands}
        hasCurrentHand={has_current_hand}
        hand={hand}
        stepIndex={stepIndex}
        onSelect={setPosition}
      />
      <div className="grid gap-5 lg:grid-cols-[minmax(0,1.42fr)_minmax(330px,0.8fr)]">
        <div className="space-y-5">
          <ReplayTable table={step.table} />
          <HandHistory history={step.history} />
        </div>
        <aside>
          <AdvicePanel key={`${hand.id}-${stepIndex}`} update={step} bigBlind={step.table.blinds.big} status="replay" />
        </aside>
      </div>
      <p className="text-center text-xs text-slate-400">
        {!warning && 'Replay keeps the last 20 hands on this device. '}Each step shows the table and advice as recorded.
      </p>
    </div>
  );
};
