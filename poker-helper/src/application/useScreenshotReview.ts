import { useRef, useState } from 'react';
import { correctedReading, reviewedDraft, type Screenshot } from '../domain/screenshot';
import type { TableDraft } from '../domain/tableDraft';
import { readScreenshot, reviewScreenshot } from '../infrastructure/screenshotApi';

type ReviewState =
  | { kind: 'ready' }
  | { kind: 'reading' }
  | { kind: 'failed'; error: string }
  | { kind: 'review'; preview: string; frame: Screenshot; saving: boolean; error?: string };

const errorMessage = (reason: unknown) => reason instanceof Error ? reason.message : String(reason);

const dataUrl = (file: File) => new Promise<string>((resolve, reject) => {
  const reader = new FileReader();
  reader.onload = () => resolve(String(reader.result));
  reader.onerror = () => reject(new Error('Could not open this screenshot.'));
  reader.readAsDataURL(file);
});

export const useScreenshotReview = (apply: (draft: TableDraft) => void) => {
  const [state, setState] = useState<ReviewState>({ kind: 'ready' });
  const generation = useRef(0);

  const cancel = () => {
    generation.current++;
    setState({ kind: 'ready' });
  };

  const read = async (file: File) => {
    const request = ++generation.current;
    setState({ kind: 'reading' });
    try {
      if (!file.size || file.size > 5_000_000) throw new Error('Choose a nonempty screenshot up to 5 MB.');
      const preview = await dataUrl(file);
      if (request !== generation.current) return;
      const frame = await readScreenshot(preview.slice(preview.indexOf(',') + 1));
      if (!frame.table) throw new Error('No supported six-seat table found. Choose another screenshot or enter the hand manually.');
      if (request === generation.current) setState({ kind: 'review', preview, frame, saving: false });
    } catch (reason) {
      if (request === generation.current) setState({ kind: 'failed', error: errorMessage(reason) });
    }
  };

  const submit = async (fields: Record<string, string>) => {
    if (state.kind !== 'review' || !state.frame.table || state.saving) return;
    const request = ++generation.current;
    setState({ ...state, saving: true, error: undefined });
    try {
      const reading = correctedReading(state.frame.table, fields);
      const snapshot = await reviewScreenshot(reading);
      if (request !== generation.current) return;
      apply(reviewedDraft(snapshot));
      cancel();
    } catch (reason) {
      if (request === generation.current) setState({ ...state, error: errorMessage(reason) });
    }
  };

  return { state, read, submit, cancel };
};
