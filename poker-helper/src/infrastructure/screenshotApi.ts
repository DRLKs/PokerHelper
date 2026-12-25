import { invoke } from '@tauri-apps/api/tauri';
import type { TableSnapshot } from '../domain/advisor';
import type {
  CapturedScreenshot,
  CaptureWindow,
  Screenshot,
  ScreenshotReview,
} from '../domain/screenshot';

export const readScreenshot = (image: string): Promise<Screenshot> =>
  invoke('read_screenshot', { image });

export const reviewScreenshot = ({ observation, review }: ScreenshotReview): Promise<TableSnapshot> =>
  invoke('review_screenshot', { observation, review });

export const listCaptureWindows = (): Promise<CaptureWindow[]> =>
  invoke('list_capture_windows');

export const captureWindow = (windowId: string): Promise<CapturedScreenshot> =>
  invoke('capture_window', { windowId });
