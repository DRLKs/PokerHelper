import { useCallback, useEffect, useState } from 'react';
import { Population } from '../domain/advisor';
import { fetchOpponentPopulation, resetOpponents, saveOpponentPopulation } from '../infrastructure/advisorApi';

export const useOpponentSettings = () => {
  const [revision, setRevision] = useState(0);
  const [saving, setSaving] = useState(false);
  const [population, setPopulation] = useState<Population | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    fetchOpponentPopulation()
      .then(setPopulation)
      .catch((reason: unknown) => setError(String(reason)));
  }, []);

  const save = useCallback(async (next: Population | 'reset') => {
    setSaving(true);
    setRevision((current) => current + 1);
    setError(null);
    try {
      if (next === 'reset') {
        await resetOpponents();
      } else {
        await saveOpponentPopulation(next);
        setPopulation(next);
      }
    } catch (reason: unknown) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  }, []);

  const changePopulation = useCallback((next: Population) => {
    if (next !== population || error !== null) return save(next);
  }, [population, error, save]);
  const forgetOpponents = useCallback(() => save('reset'), [save]);

  return { population, changePopulation, forgetOpponents, revision, saving, error };
};
