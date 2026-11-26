/** Absolute product ceiling — matches backend `ABS_MAX_DOCUMENT_DIMENSION`. */
export const ABS_MAX_DOCUMENT_DIMENSION = 32768;

/**
 * Safe fallback until `get_document_limits` resolves (former fixed cap).
 * Matches backend `MIN_DOCUMENT_DIMENSION`.
 */
export const MAX_DOCUMENT_DIMENSION = 8192;

export const DEFAULT_DOCUMENT_WIDTH = 1920;
export const DEFAULT_DOCUMENT_HEIGHT = 1080;

export interface DocumentSizeLimits {
  maxDimension: number;
  maxPixels: number;
  source: string;
  totalSystemRam: number;
}

let resolvedMaxDimension: number | null = null;
let resolvePromise: Promise<number> | null = null;

/** Last known device max side (fallback until IPC returns). */
export function getMaxDocumentDimension(): number {
  return resolvedMaxDimension ?? MAX_DOCUMENT_DIMENSION;
}

/** Fetch device-adaptive limits from the backend (idempotent). */
export async function ensureDocumentLimits(): Promise<number> {
  if (resolvedMaxDimension != null) return resolvedMaxDimension;
  if (resolvePromise) return resolvePromise;
  resolvePromise = (async () => {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const limits = await invoke<DocumentSizeLimits>('get_document_limits');
      const side = Math.min(
        ABS_MAX_DOCUMENT_DIMENSION,
        Math.max(MAX_DOCUMENT_DIMENSION, Math.floor(limits.maxDimension) || MAX_DOCUMENT_DIMENSION)
      );
      resolvedMaxDimension = side;
      return side;
    } catch {
      resolvedMaxDimension = MAX_DOCUMENT_DIMENSION;
      return MAX_DOCUMENT_DIMENSION;
    } finally {
      resolvePromise = null;
    }
  })();
  return resolvePromise;
}

/** Test-only: reset cached limits. */
export function __resetDocumentLimitsForTests(): void {
  resolvedMaxDimension = null;
  resolvePromise = null;
}
