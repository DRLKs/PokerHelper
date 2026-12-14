import { useEffect, useState } from 'react';
import type { ReplayHistory } from '../domain/replay';
import { fetchReplayHistory } from '../infrastructure/advisorApi';

type ReplayResult =
  | { kind: 'ready'; revision: number; history: ReplayHistory }
  | { kind: 'error'; revision: number; message: string };

export const useReplay = (active: boolean, revision: number) => {
  const [result, setResult] = useState<ReplayResult | null>(null);
  const loaded = result?.kind === 'ready' && result.revision === revision;

  useEffect(() => {
    if (!active || loaded) return;
    let cancelled = false;
    fetchReplayHistory().then(
      (history) => {
        if (!cancelled) setResult({ kind: 'ready', revision, history });
      },
      (reason: unknown) => {
        if (!cancelled) setResult({ kind: 'error', revision, message: String(reason) });
      },
    );
    return () => { cancelled = true; };
  }, [active, loaded, revision]);

  return result?.revision === revision ? result : null;
};
