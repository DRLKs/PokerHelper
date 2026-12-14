import React from 'react';
import type { AdviceStatus } from '../../application/useAdvisor';
import { ActionValue, Chips, Confidence, PlannedResponse, TableUpdate } from '../../domain/advisor';
import {
  describeIssue,
  plannedResponseLabels,
  recommendationTone,
  signedChips,
} from '../format';
import { ResponsePlanView } from './ResponsePlanView';

interface Props {
  update: Pick<TableUpdate, 'advice' | 'advice_error' | 'street'> & { recorded_a_finished_hand?: boolean } | null;
  status: AdviceStatus | 'replay';
  bigBlind: Chips;
}

const ConfidenceNotice = ({ confidence }: { confidence: Confidence }) => {
  if (confidence.level === 'high') return null;
  const title = confidence.level === 'low' ? 'Low confidence' : 'Medium confidence';
  return (
    <div className={`confidence-notice confidence-${confidence.level}`} role="status">
      <p className="font-semibold">{title}</p>
      <ul className="mt-1 space-y-1">
        {confidence.issues.map((issue) => (
          <li key={JSON.stringify(issue)}>{describeIssue(issue)}</li>
        ))}
      </ul>
    </div>
  );
};

const ReraisePlan = ({ response }: { response: PlannedResponse }) => (
  <div className="advice-section">
    <p className="eyebrow">If someone raises</p>
    <p className="mt-2 text-sm font-semibold text-slate-100">{plannedResponseLabels[response]}</p>
  </div>
);

const EvBreakdown = ({ values, replay }: { values: ActionValue[]; replay: boolean }) => (
  <details className="advice-section ev-details" open={replay}>
    <summary>{replay ? 'Expected value by action' : 'Compare actions'}</summary>
    <p className="mt-2 text-xs text-slate-500">Chips won from here on compared with folding, best first.</p>
    <ul className="mt-2 space-y-1">
      {values.map((value, index) => (
        <li key={index} className="plan-row">
          <span>{value.instruction}</span>
          <span className="font-mono">{signedChips(value.ev)}</span>
        </li>
      ))}
    </ul>
  </details>
);

const UpdateBody = ({ update, bigBlind, status }: Props) => {
  if (status === 'requesting') {
    return <p className="text-sm text-slate-400">Calculating advice…</p>;
  }
  if (!update) {
    return <p className="text-sm text-slate-400">Enter the table and press Get advice.</p>;
  }
  const { advice, advice_error } = update;
  if (advice_error) {
    return <div className="error-message" role="alert">{advice_error}</div>;
  }
  if (!advice) {
    const message = status === 'replay' ? 'No decision was needed at this step.' : 'You have no decision to make right now.';
    return <p className="text-sm text-slate-400">{message}</p>;
  }
  return (
    <>
      <div className={`advice-instruction ${recommendationTone(advice.recommendation.kind)}`}>
        {advice.instruction}
      </div>
      <p className="mt-3 text-sm leading-relaxed text-slate-300">{advice.reason}</p>
      <ConfidenceNotice confidence={advice.confidence} />
      {advice.response_plan && (
        <ResponsePlanView
          plan={advice.response_plan}
          action={advice.recommendation}
          bounds={status === 'current' ? advice.response_plan.wager_bounds : null}
          bigBlind={bigBlind}
        />
      )}
      {!advice.response_plan && advice.if_reraised && <ReraisePlan response={advice.if_reraised} />}
      {advice.ev_by_action.length > 0 && <EvBreakdown values={advice.ev_by_action} replay={status === 'replay'} />}
      {status === 'replay' && update.street === 'Preflop' && advice.ev_by_action.length === 0 && (
        <p className="mt-3 text-xs text-slate-400">Preflop charts give an action without expected values.</p>
      )}
    </>
  );
};

export const AdvicePanel = React.memo<Props>(({ update, status, bigBlind }) => {
  const titleId = React.useId();
  const replay = status === 'replay';
  return (
    <section className="result-panel" aria-live="polite" aria-labelledby={titleId}>
      <div className="flex items-center justify-between gap-3">
        <div>
          <p className="eyebrow">{replay ? 'Replay' : 'Advice'}</p>
          <h2 id={titleId} className="mt-1 text-lg font-semibold text-white">{replay ? 'Recorded advice' : 'What to do'}</h2>
        </div>
        {update && <span className="street-chip">{update.street}</span>}
      </div>
      <div className="mt-4">
        {update && status === 'stale' && (
          <p className="stale-note">This advice is out of date. Press Get advice again.</p>
        )}
        <UpdateBody update={update} bigBlind={bigBlind} status={status} />
        {!replay && update?.recorded_a_finished_hand && (
          <p className="mt-4 text-xs text-slate-500">The previous hand was added to the opponent stats.</p>
        )}
      </div>
    </section>
  );
});
