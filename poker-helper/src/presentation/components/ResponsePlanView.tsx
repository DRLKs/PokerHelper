import { useWagerQuery } from '../../application/useWagerQuery';
import type { Chips, Recommendation, ResponsePlan, WagerBounds, WagerResponse } from '../../domain/advisor';
import {
  chipsWithBigBlinds,
  describeWagerResponse,
  plannedResponseLabels,
  recommendationTone,
  responsePlanGuidance,
} from '../format';

interface PlanProps {
  plan: ResponsePlan;
  action: Recommendation;
  bigBlind: Chips;
}

const PlanDetails = ({ plan, action, bigBlind, reply }: PlanProps & { reply?: WagerResponse }) => {
  const wagerLabel = action.kind === 'check' ? 'They bet' : 'They raise to';
  const guidance = responsePlanGuidance(plan, reply);

  return (
    <div className="advice-section">
      <p className="eyebrow">If they act</p>
      {guidance.kind === 'exact' ? (
        <div className={`mt-2 rounded-lg border p-3 ${recommendationTone(guidance.reply.recommendation.kind)}`}>
          <p className="text-xs">{wagerLabel} {chipsWithBigBlinds(guidance.reply.opponent_total, bigBlind)}</p>
          <output htmlFor="opponent-total" className="mt-1 block font-semibold">
            {describeWagerResponse(guidance.reply, bigBlind)}
          </output>
        </div>
      ) : (
        <p className="mt-2 text-sm font-semibold text-slate-100">{guidance.text}</p>
      )}
      {guidance.responses.length > 0 && (
        <ul className="mt-3 space-y-1.5">
          {guidance.responses.map((planned) => (
            <li key={planned.total} className="plan-row">
              <span>{wagerLabel} {chipsWithBigBlinds(planned.total, bigBlind)}</span>
              <span className={`plan-response plan-response-${planned.response}`}>
                {plannedResponseLabels[planned.response]}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
};

export const ResponsePlanView = ({ bounds, ...props }: PlanProps & { bounds: WagerBounds | null }) =>
  bounds ? <CustomWager {...props} bounds={bounds} /> : <PlanDetails {...props} />;

const CustomWager = ({ bounds, ...props }: PlanProps & { bounds: WagerBounds }) => {
  const { action } = props;
  const { input, edit, query, submit, valid } = useWagerQuery(bounds, action);
  const invalid = input !== '' && !valid;
  const pending = query.kind === 'pending';
  const range = bounds.min_to === bounds.max_to
    ? `${bounds.min_to} ${bounds.min_to === 1 ? 'chip' : 'chips'} only`
    : `${bounds.min_to} to ${bounds.max_to} chips`;

  return (
    <>
      <PlanDetails {...props} reply={query.kind === 'ready' ? query.reply : undefined} />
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
      </form>
    </>
  );
};
