import { invoke } from '@tauri-apps/api/tauri';
import { Chips, Population, TableSnapshot, TableUpdate, WagerResponse } from '../domain/advisor';
import type { ReplayHistory } from '../domain/replay';

export const fetchReplayHistory = (): Promise<ReplayHistory> => invoke('replay_history');

export const observeTable = (snapshot: TableSnapshot): Promise<TableUpdate> =>
  invoke('observe_table', { snapshot });

export const responseToWager = (opponentTotal: Chips): Promise<WagerResponse> =>
  invoke('response_to_wager', { opponentTotal });

export const fetchOpponentPopulation = (): Promise<Population> => invoke('opponent_population');

export const saveOpponentPopulation = (population: Population): Promise<void> =>
  invoke('set_opponent_population', { population });

export const resetOpponents = (): Promise<void> => invoke('reset_opponents');
