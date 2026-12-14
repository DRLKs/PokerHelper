import { useWagerQuery } from '../../application/useWagerQuery';
import type { Chips, Recommendation, WagerBounds } from '../../domain/advisor';
import { describeWagerResponse, recommendationTone } from '../format';

interface Props {
  action: Recommendation;
  bounds: WagerBounds;
  bigBlind: Chips;
}

export const CustomWager = ({ action, bounds, bigBlind }: Props) => {
  const { input, edit, query, submit, valid } = useWagerQuery(bounds, action);
  const invalid = input !== '' && !valid;
  const pending = query.kind === 'pending';
  const range = bounds.min_to === bounds.max_to
    ? `${bounds.min_to} ${bounds.min_to === 1 ? 'chip' : 'chips'} only`
    : `${bounds.min_to} to ${bounds.max_to} chips`;

  return (
    <form
      className="mt-4 rounded-xl border border-white/10 bg-white/[0.03] p-3"
      onSubmit={(event) => {
        event.preventDefault();
        void submit();
      }}
    >
      <div className="flex flex-wrap items-baseline justify-between gap-1 text-xs">
        <label htmlFor="opponent-total" className="font-semibold text-slate-200">
          {action.kind === 'check' ? 'Opponent bets' : 'Opponent raises to'}
        </label>
        <span id="wager-range" className="text-slate-400">{range}</span>
      </div>
      <div className="mt-2 flex gap-2">
        <input
          id="opponent-total"
          className="chip-input"
          inputMode="numeric"
          autoComplete="off"
          value={input}
          onChange={(event) => edit(event.target.value)}
          aria-describedby="wager-range"
          aria-invalid={invalid}
        />
        <button type="submit" className="secondary-button shrink-0 disabled:opacity-50" disabled={!valid || pending}>
          {pending ? 'Checking…' : 'Get response'}
        </button>
      </div>
      {invalid && <p className="mt-2 text-xs text-rose-300">Enter a whole number in the legal range.</p>}
      {query.kind === 'error' && <p className="mt-2 text-xs text-rose-300" role="alert">{query.message}</p>}
      {query.kind === 'ready' && (
        <output className={`mt-3 block rounded-lg border p-2 text-sm font-semibold ${recommendationTone(query.reply.recommendation.kind)}`}>
          {describeWagerResponse(query.reply, bigBlind)}
        </output>
      )}
    </form>
  );
};
