import React, { useCallback } from 'react';
import { SeatIndex, SeatRead, SeatStatus } from '../../domain/advisor';
import { SeatDraft } from '../../domain/tableDraft';
import { percent, playerTypeLabels, seatLabel, seatStatusLabels } from '../format';

interface Props {
  index: SeatIndex;
  seat: SeatDraft;
  isButton: boolean;
  isHero: boolean;
  read: SeatRead | undefined;
  onChange: (index: SeatIndex, change: Partial<SeatDraft>) => void;
  onMakeButton: (index: SeatIndex) => void;
  onMakeHero: (index: SeatIndex) => void;
}

const statuses: SeatStatus[] = ['active', 'folded', 'all_in', 'sitting_out', 'empty'];
const toWholeChips = (text: string): number => Math.max(0, Math.floor(Number(text) || 0));

const ProfileLine = ({ read }: { read: SeatRead }) => {
  const { profile } = read;
  const hands = profile.hands === 1 ? '1h' : `${profile.hands}h`;
  return (
    <p
      className="seat-profile"
      title={`VPIP ${percent(profile.voluntarily_played)}, PFR ${percent(profile.raised_preflop)}, 3-bet ${percent(profile.three_bet)}, fold to c-bet ${percent(profile.folded_to_continuation_bet)}`}
    >
      <span className="seat-profile-type">{playerTypeLabels[profile.player_type]}</span>
      <span>{hands} · {percent(profile.voluntarily_played)}/{percent(profile.raised_preflop)}</span>
    </p>
  );
};

export const SeatEditor = React.memo<Props>(({
  index,
  seat,
  isButton,
  isHero,
  read,
  onChange,
  onMakeButton,
  onMakeHero,
}) => {
  const isEmpty = seat.status === 'empty';
  const idPrefix = `seat-${index}`;
  const handleStackChange = useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => onChange(index, { stack: toWholeChips(event.target.value) }),
    [index, onChange],
  );
  const handleCommittedChange = useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => onChange(index, { committed: toWholeChips(event.target.value) }),
    [index, onChange],
  );

  return (
    <div className={`seat-row ${isHero ? 'seat-row-hero' : ''} ${isEmpty ? 'seat-row-empty' : ''}`}>
      <div className="seat-row-identity">
        <span className="w-6 text-xs font-semibold tabular-nums text-slate-300">S{index + 1}</span>
        <button
          type="button"
          className={`seat-toggle ${isButton ? 'seat-toggle-on' : ''}`}
          aria-pressed={isButton}
          aria-label={`Set ${seatLabel(index)} as dealer`}
          title="Dealer button"
          onClick={() => onMakeButton(index)}
        >
          D
        </button>
        <button
          type="button"
          className={`seat-toggle ${isHero ? 'seat-toggle-on' : ''}`}
          aria-pressed={isHero}
          aria-label={`Set ${seatLabel(index)} as you`}
          onClick={() => onMakeHero(index)}
        >
          You
        </button>
      </div>

      <div className="seat-row-name min-w-0">
        <input
          type="text"
          value={seat.name}
          placeholder="Player"
          aria-label={`${seatLabel(index)} player name`}
          onChange={(event) => onChange(index, { name: event.target.value })}
          className="seat-text-input"
        />
        {read && <ProfileLine read={read} />}
      </div>

      <select
        value={seat.status}
        aria-label={`${seatLabel(index)} status`}
        onChange={(event) => onChange(index, { status: event.target.value as SeatStatus })}
        className="seat-select seat-row-status"
      >
        {statuses.map((status) => (
          <option key={status} value={status}>{seatStatusLabels[status]}</option>
        ))}
      </select>

      <label htmlFor={`${idPrefix}-stack`} className="seat-row-chip">
        <span className="seat-mobile-label">Stack</span>
        <input
          id={`${idPrefix}-stack`}
          type="number"
          min="0"
          step="1"
          inputMode="numeric"
          value={seat.stack}
          disabled={isEmpty}
          aria-label={`${seatLabel(index)} stack`}
          onChange={handleStackChange}
          className="chip-input text-right"
        />
      </label>

      <label htmlFor={`${idPrefix}-bet`} className="seat-row-chip">
        <span className="seat-mobile-label">Bet</span>
        <input
          id={`${idPrefix}-bet`}
          type="number"
          min="0"
          step="1"
          inputMode="numeric"
          value={seat.committed}
          disabled={isEmpty}
          aria-label={`${seatLabel(index)} bet`}
          onChange={handleCommittedChange}
          className="chip-input text-right"
        />
      </label>
    </div>
  );
});
