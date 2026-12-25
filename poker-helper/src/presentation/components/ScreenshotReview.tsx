import { useRef, type FormEvent } from 'react';
import { useScreenshotReview } from '../../application/useScreenshotReview';
import type { Blinds } from '../../domain/advisor';
import {
  emptyTableReading,
  inferredSeatStatus,
  inferredStreet,
  type Region,
  type Screenshot,
} from '../../domain/screenshot';
import { SEAT_COUNT, type TableDraft } from '../../domain/tableDraft';
import { seatLabel, seatStatusLabels } from '../format';

const Outline = ({ region, color }: { region: Region; color: string }) =>
  <rect {...region} fill="none" stroke={color} strokeWidth="2" vectorEffect="non-scaling-stroke" />;

const Preview = ({ frame, preview }: { frame: Screenshot; preview: string }) => (
  <figure className="space-y-3 lg:sticky lg:top-20">
    <div className="relative">
      <img className="w-full" src={preview} alt="Selected poker table" />
      <svg className="pointer-events-none absolute inset-0 h-full w-full" aria-hidden="true"
        viewBox={`0 0 ${frame.width} ${frame.height}`} preserveAspectRatio="none">
        {frame.table_region && <Outline region={frame.table_region} color="#64dfae" />}
        {frame.detections.map(({ region, card }, index) =>
          <Outline key={index} region={region} color={card ? '#7dd3fc' : '#fbbf24'} />)}
      </svg>
    </div>
    <figcaption className="space-y-2 text-xs text-slate-300">
      <p>
        {frame.width} × {frame.height} px · Read in {frame.elapsed_ms} ms
        {frame.attempts ? ` · ${frame.attempts} ${frame.attempts === 1 ? 'frame' : 'frames'}` : ''}
        {frame.duplicates_skipped ? ` · ${frame.duplicates_skipped} duplicate skipped` : ''}
      </p>
      {frame.hand_reset && (
        <p className="text-amber-300">A new hand started during capture; earlier frames were discarded.</p>
      )}
      {frame.needs_review && (
        <p className="text-amber-300">Some fields stayed uncertain after retrying. Confirm them before filling the editor.</p>
      )}
      <p>Card similarity</p>
      <div className="flex flex-wrap gap-2">
        {frame.detections.map(({ card, similarity }, index) => (
          <span key={index} className={card ? 'text-sky-300' : 'text-amber-300'}>
            {card ?? 'Unknown'} {similarity.toFixed(3)}
          </span>
        ))}
        {!frame.detections.length && 'No card regions found.'}
      </div>
      {frame.raise_to && <p>Raise to {frame.raise_to} was available.</p>}
    </figcaption>
  </figure>
);

interface FieldProps {
  name: string;
  label: string;
  value?: string | null;
  optional?: boolean;
}

const Field = ({ name, label, value, optional }: FieldProps) => (
  <label className="chip-field">
    <span>{label}</span>
    <input className="seat-text-input" name={name} defaultValue={value ?? ''} required={!optional}
      placeholder={optional ? 'Blank preflop' : 'Required'} />
  </label>
);

const SeatPicker = ({ name, label, value }: { name: string; label: string; value: number | null }) => (
  <label className="chip-field">
    <span>{label}</span>
    <select className="seat-select" name={name} required defaultValue={value ?? ''}>
      <option value="">Choose</option>
      {Array.from({ length: SEAT_COUNT }, (_, index) => <option key={index} value={index}>{seatLabel(index)}</option>)}
    </select>
  </label>
);

const ReviewFields = ({ frame, blinds }: { frame: Screenshot; blinds: Blinds }) => {
  const table = frame.table ?? emptyTableReading();
  const zeroAmount = frame.displayed_pot?.startsWith('$') ? '$0' : '0';
  return (
    <>
      {!frame.table && (
        <p className="text-amber-300">
          No supported six-seat layout was detected automatically. Fill in the table fields from the preview or capture another window.
        </p>
      )}
      {frame.displayed_pot?.endsWith('bb') && (
        <p className="text-amber-300">Big-blind amounts may be rounded. Replace every bb amount with exact chips or use another screenshot.</p>
      )}
      <p>Check each field against the image. Separate cards with spaces, like Js 9d.</p>
      <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
        <label className="chip-field">
          <span>Street</span>
          <select className="seat-select" name="street" defaultValue={inferredStreet(frame.board_candidate)} required>
            <option value="">Confirm</option>
            {['Preflop', 'Flop', 'Turn', 'River'].map(street => <option key={street}>{street}</option>)}
          </select>
        </label>
        <Field name="hero" label="Your cards" value={frame.hero_candidate?.join(' ')} />
        <Field name="board" label="Board" value={frame.board_candidate?.join(' ')} optional />
        <SeatPicker name="heroSeat" label="You" value={table.hero_seat} />
        <SeatPicker name="dealer" label="Dealer" value={table.button_seat} />
        <Field name="call" label="To call" value={frame.call ?? zeroAmount} />
        <Field name="pot" label="Total incl. bets" value={frame.displayed_pot} />
        {table.collected_pot !== null && <Field name="collected" label="Collected pot" value={table.collected_pot} />}
      </div>
      <p>Keep dollar signs on cash amounts. Enter blinds and ante in whole chips or cents. Enter 0 for no ante.</p>
      <div className="grid grid-cols-3 gap-2">
        <Field name="small" label="Small blind" value={String(blinds.small)} />
        <Field name="big" label="Big blind" value={String(blinds.big)} />
        <Field name="ante" label="Ante" value={String(blinds.ante)} />
      </div>
      <p>Seats run clockwise from the top. Confirm each status.</p>
      {table.seats.map(({ stack, bet, evidence }, index) => (
        <fieldset key={index} className="grid min-w-0 grid-cols-3 items-end gap-2">
          <legend className="sr-only">{seatLabel(index)}</legend>
          <label className="chip-field">
            <span>{seatLabel(index)} · {evidence.replace('_', ' ')}</span>
            <select
              className="seat-select"
              name={`status-${index}`}
              defaultValue={inferredSeatStatus(evidence, stack)}
              required
            >
              <option value="">Status</option>
              {Object.entries(seatStatusLabels).map(([status, label]) =>
                <option key={status} value={status}>{label}</option>)}
            </select>
          </label>
          <Field name={`stack-${index}`} label="Stack" value={stack} optional />
          <Field
            name={`bet-${index}`}
            label="Bet"
            value={bet ?? (evidence === 'empty' ? '' : zeroAmount)}
            optional
          />
        </fieldset>
      ))}
    </>
  );
};

interface Props {
  disabled: boolean;
  blinds: Blinds;
  onApply: (draft: TableDraft) => void;
}

export const ScreenshotReview = ({ disabled, blinds, onApply }: Props) => {
  const picker = useRef<HTMLInputElement>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const { state, read, refreshWindows, capture, submit, cancel } = useScreenshotReview(draft => {
    onApply(draft);
    dialog.current?.close();
  });

  const handleReview = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const fields: Record<string, string> = {};
    new FormData(event.currentTarget).forEach((value, name) => { fields[name] = String(value); });
    void submit(fields);
  };

  const handleCaptureSelect = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const windowId = String(new FormData(event.currentTarget).get('windowId') ?? '');
    if (!windowId) return;
    void capture(windowId);
  };

  return (
    <>
      <button type="button" className="secondary-button" disabled={disabled}
        onClick={() => picker.current?.click()}>Import screenshot</button>
      <button type="button" className="secondary-button" disabled={disabled}
        onClick={() => {
          dialog.current?.showModal();
          void refreshWindows();
        }}>Capture window</button>
      <input type="file" hidden ref={picker} accept="image/png,image/jpeg,image/webp" onChange={event => {
        const file = event.target.files?.[0];
        event.target.value = '';
        if (!file) return;
        dialog.current?.showModal();
        void read(file);
      }} />
      <dialog ref={dialog} aria-labelledby="review-title" onCancel={cancel}
        className="m-auto max-h-[92vh] w-[min(96vw,1140px)] overflow-y-auto rounded-2xl border border-white/10 bg-[#14191b] px-5 text-slate-100 backdrop:bg-black/75">
        <header className="sticky top-0 z-10 flex items-center justify-between gap-3 bg-[#14191b] py-4">
          <h2 id="review-title" className="text-lg font-semibold">
            {state.kind === 'select-window' ? 'Capture window' : 'Review screenshot'}
          </h2>
          {state.kind === 'review' && state.error && (
            <p role="alert" className="text-sm text-rose-300">{state.error}</p>
          )}
          <div className="flex items-center gap-2">
            {state.kind === 'review' && state.windowId && (
              <>
                <button type="button" className="secondary-button" disabled={state.saving}
                  onClick={() => void capture(state.windowId!)}>Capture again</button>
                <button type="button" className="secondary-button" disabled={state.saving}
                  onClick={() => void refreshWindows()}>Choose another window</button>
              </>
            )}
            <button type="button" className="secondary-button" onClick={() => { cancel(); dialog.current?.close(); }}>Cancel</button>
          </div>
        </header>
        {state.kind === 'select-window' && (
          <form className="space-y-4 pb-5 text-xs leading-relaxed text-slate-300" onSubmit={handleCaptureSelect}>
            <p>Select one open PokerStars window to capture a single frame in memory for review.</p>
            {state.error && <p className="error-message" role="alert">{state.error}</p>}
            <label className="chip-field">
              <span>Window</span>
              <select className="seat-select" name="windowId" required disabled={state.loading || !state.windows.length} defaultValue="">
                <option value="">{state.loading ? 'Loading windows…' : 'Choose a window'}</option>
                {state.windows.map(window => (
                  <option key={window.id} value={window.id}>
                    {window.title} ({window.width} × {window.height})
                  </option>
                ))}
              </select>
            </label>
            <div className="flex flex-wrap gap-2">
              <button type="submit" className="calculate-button" disabled={state.loading || !state.windows.length}>
                Capture frame
              </button>
              <button type="button" className="secondary-button" disabled={state.loading}
                onClick={() => void refreshWindows()}>
                {state.loading ? 'Refreshing…' : 'Refresh list'}
              </button>
            </div>
          </form>
        )}
        {state.kind === 'reading' && <p className="pb-5" role="status">{state.label}</p>}
        {state.kind === 'failed' && (
          <div className="space-y-3 pb-5">
            <p className="error-message" role="alert">{state.error}</p>
            {state.windowId && (
              <div className="flex flex-wrap gap-2">
                <button type="button" className="secondary-button"
                  onClick={() => void capture(state.windowId!)}>Retry capture</button>
                <button type="button" className="secondary-button"
                  onClick={() => void refreshWindows()}>Choose another window</button>
              </div>
            )}
          </div>
        )}
        {state.kind === 'review' && (
          <div className="grid items-start gap-5 pb-5 lg:grid-cols-2">
            <Preview preview={state.preview} frame={state.frame} />
            <form
              key={state.preview}
              autoComplete="off"
              className="space-y-4 text-xs leading-relaxed text-slate-300"
              onSubmit={handleReview}
            >
              <fieldset disabled={state.saving} className="min-w-0 space-y-3">
                <ReviewFields frame={state.frame} blinds={blinds} />
              </fieldset>
              <p>This replaces the editor fields and clears player names. Get advice records the hand.</p>
              <button type="submit" className="calculate-button" disabled={state.saving}>
                {state.saving ? 'Checking…' : 'Fill editor'}
              </button>
            </form>
          </div>
        )}
      </dialog>
    </>
  );
};
