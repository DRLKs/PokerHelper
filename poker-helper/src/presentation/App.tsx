import { useReducer, useState } from 'react';
import { useVision } from '../application/useVision';
import { AdvisorPage } from './pages/AdvisorPage';
import { EquityPage } from './pages/EquityPage';
import { ReplayPage } from './pages/ReplayPage';

type Tab = 'advisor' | 'equity' | 'replay';

const tabs: { value: Tab; label: string }[] = [
  { value: 'advisor', label: 'Advisor' },
  { value: 'equity', label: 'Equity calculator' },
  { value: 'replay', label: 'Replay' },
];

const App = () => {
  const { visionEnabled, toggleVision, availableWindows, selectedWindow, setSelectedWindow, error } = useVision();
  const [revision, onObserved] = useReducer((current: number) => current + 1, 0);
  const [tab, setTab] = useState<Tab>('advisor');
  const [visitedTabs, setVisitedTabs] = useState<Record<Tab, boolean>>({
    advisor: true,
    equity: false,
    replay: false,
  });

  const selectTab = (next: Tab) => {
    setTab(next);
    setVisitedTabs((current) => (current[next] ? current : { ...current, [next]: true }));
  };

  return (
    <div className="app-shell min-h-screen text-white">
      <div className="ambient-glow" aria-hidden="true" />
      <main className="relative mx-auto w-full max-w-[1360px] px-3 py-3 sm:px-5 sm:py-4">
        <header className="mb-3 flex flex-wrap items-center justify-between gap-2.5 border-b border-white/[0.06] pb-3">
          <div className="flex items-center gap-2.5">
            <div className="brand-mark" aria-hidden="true">♠</div>
            <div>
              <h1 className="text-sm font-semibold tracking-[0.16em] text-white">POKER HELPER</h1>
              <p className="hidden text-[11px] text-slate-500 sm:block">Texas Hold'em decision support</p>
            </div>
          </div>

          <nav className="tab-bar order-3 w-full justify-center sm:order-2 sm:w-auto" role="tablist" aria-label="Mode">
            {tabs.map((option) => (
              <button
                key={option.value}
                type="button"
                role="tab"
                aria-selected={tab === option.value}
                onClick={() => selectTab(option.value)}
                className={`tab-button flex-1 sm:flex-none ${tab === option.value ? 'tab-button-active' : ''}`}
              >
                {option.label}
              </button>
            ))}
          </nav>

          <div className="order-2 flex items-center gap-2 sm:order-3">
            {visionEnabled && (
              <select
                value={selectedWindow}
                onChange={(event) => setSelectedWindow(event.target.value)}
                className="control-select max-w-[170px] sm:max-w-[210px]"
                aria-label="Window to analyze"
              >
                <option value="">Select a window</option>
                {availableWindows.map((windowName) => (
                  <option key={windowName} value={windowName}>{windowName}</option>
                ))}
              </select>
            )}
            <button
              type="button"
              onClick={toggleVision}
              className={`vision-button ${visionEnabled ? 'vision-button-active' : ''}`}
              aria-pressed={visionEnabled}
            >
              <span className="status-dot" />
              {visionEnabled ? 'Vision on' : 'Vision'}
            </button>
          </div>
        </header>

        {error && <div className="error-message mb-3" role="alert">{error}</div>}

        <div role="tabpanel" hidden={tab !== 'advisor'}>
          <AdvisorPage onObserved={onObserved} />
        </div>
        {visitedTabs.equity && (
          <div role="tabpanel" hidden={tab !== 'equity'}>
            <EquityPage />
          </div>
        )}
        {visitedTabs.replay && (
          <div role="tabpanel" hidden={tab !== 'replay'}>
            <ReplayPage active={tab === 'replay'} revision={revision} />
          </div>
        )}

        <p className="mt-4 text-center text-[11px] leading-relaxed text-slate-600">
          Development build · Results are estimates, not financial advice.
        </p>
      </main>
    </div>
  );
};

export default App;
