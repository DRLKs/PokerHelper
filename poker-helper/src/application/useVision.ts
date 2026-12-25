import { useCallback, useRef, useState } from 'react';
import { listWindows, startSidecar } from '../infrastructure/pokerApi';

export const useVision = () => {
  const [visionEnabled, setVisionEnabled] = useState(false);
  const [availableWindows, setAvailableWindows] = useState<string[]>([]);
  const [selectedWindow, setSelectedWindow] = useState<string>('');
  const [error, setError] = useState<string | null>(null);
  const sidecarStarted = useRef(false);

  const toggleVision = useCallback(async () => {
    if (visionEnabled) {
      setVisionEnabled(false);
      return;
    }
    try {
      if (!sidecarStarted.current) {
        await startSidecar();
        sidecarStarted.current = true;
      }
      setAvailableWindows(await listWindows());
      setVisionEnabled(true);
      setError(null);
    } catch (reason: unknown) {
      setError(`Failed to list windows: ${String(reason)}`);
    }
  }, [visionEnabled]);

  return { visionEnabled, toggleVision, availableWindows, selectedWindow, setSelectedWindow, error };
};
