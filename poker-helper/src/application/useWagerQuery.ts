import { useState } from 'react';
import { Recommendation, WagerBounds, WagerResponse } from '../domain/advisor';
import { matchesWager, parseWager } from '../domain/wager';
import { responseToWager } from '../infrastructure/advisorApi';

type Query =
  | { kind: 'idle' }
  | { kind: 'pending' }
  | { kind: 'error'; message: string }
  | { kind: 'ready'; reply: WagerResponse };

export const useWagerQuery = (bounds: WagerBounds, action: Recommendation) => {
  const [input, setInput] = useState('');
  const [query, setQuery] = useState<Query>({ kind: 'idle' });
  const total = parseWager(input, bounds);

  const edit = (value: string) => {
    setInput(value);
    setQuery({ kind: 'idle' });
  };

  const submit = async () => {
    if (total === null || query.kind === 'pending') return;
    const pending: Query = { kind: 'pending' };
    setQuery(pending);
    const finish = (result: Query) => setQuery((current) => current === pending ? result : current);
    try {
      const reply = await responseToWager(total);
      if (!matchesWager(reply, action, total)) {
        finish({ kind: 'error', message: 'The advice changed. Press Get advice again.' });
        return;
      }
      finish({ kind: 'ready', reply });
    } catch (reason: unknown) {
      finish({ kind: 'error', message: String(reason) });
    }
  };

  return { input, edit, query, submit, valid: total !== null };
};
