import { useCallback, useRef, useState } from 'react';
import { useAppDispatch, useAppSelector } from '../app/hooks';
import {
  clearNotification,
  createDocument,
  openImage,
  openProject,
  saveImage,
  saveProject,
  saveProjectAs,
  exportPattern,
  importPattern,
  importImageLayer,
  setDocumentMeta,
  setSaving,
} from '../app/slices/documentSlice';
import { refreshLayers } from '../app/slices/layersSlice';
import { refreshFilters } from '../app/slices/filtersSlice';
import { maybeAutoExtractPalette } from '../app/autoExtract';
import { useShell } from '../app/shell/ShellContext';
import { formatIpcError, openDialog, saveDialog } from '../shared/ipc';
import { shareProjectCopy as shareProjectCopyIPC } from '../shared/ipc/project';
import { copyPreviewToClipboard } from '../shared/ipc/document';
import type { BlankBackground } from '../shared/ipc/document';
import ExportImageDialog, {
  extensionForFormat,
  type ImageExportOptions,
} from '../components/ExportImageDialog';
import ExportPrintDialog from '../components/ExportPrintDialog';
import AsciiExportDialog from '../components/AsciiExportDialog';
import BatchExportDialog from '../components/BatchExportDialog';
import ShareCopyDialog from '../components/ShareCopyDialog';
import FormatMigrateSaveDialog, {
  type FormatMigrateSaveChoice,
} from '../components/FormatMigrateSaveDialog';
import type { ShareProjectCopyOptions } from '../shared/ipc/project';
import {
  asciiClipboardText,
  exportAscii,
  type AsciiExportFormat,
} from '../shared/ipc/ascii';
import { printExportRun, type PrintExportConfig } from '../shared/ipc/printExport';
import type { BatchExportSummary } from '../shared/ipc/batchExport';
import { copyTextToClipboard } from '../shared/clipboard';
import { suggestedSaveDefaultPath } from '../shared/unsavedGuard';
import {
  EXPORT_JOB_COPY,
  getExportJobBusy,
  jobBusyMessage,
  parseJobBusyError,
} from '../shared/exportJobGate';

/**
 * Document open/save flows backed by RTK `document` slice.
 */
export function useDocument() {
  const dispatch = useAppDispatch();
  const state = useAppSelector((s) => s.document);
  const selectedLayerId = useAppSelector((s) => s.selection.layerId);
  const { autoExtractPalettes } = useShell();
  const [imageExportOpen, setImageExportOpen] = useState(false);
  const imageExportResolver = useRef<((opts: ImageExportOptions | null) => void) | null>(null);
  const [printExportOpen, setPrintExportOpen] = useState(false);
  const printExportResolver = useRef<((cfg: PrintExportConfig | null) => void) | null>(null);
  const [shareCopyOpen, setShareCopyOpen] = useState(false);
  const [formatMigrateSaveOpen, setFormatMigrateSaveOpen] = useState(false);
  const formatMigrateResolver = useRef<((choice: FormatMigrateSaveChoice) => void) | null>(
    null
  );
  const [asciiExportOpen, setAsciiExportOpen] = useState(false);
  const asciiResolver = useRef<((format: AsciiExportFormat | null) => void) | null>(null);
  const [batchExportOpen, setBatchExportOpen] = useState(false);

  const askFormatMigrateSave = useCallback(async (): Promise<FormatMigrateSaveChoice> => {
    return new Promise((resolve) => {
      formatMigrateResolver.current = resolve;
      setFormatMigrateSaveOpen(true);
    });
  }, []);

  const openImageAtFn = useCallback(
    async (filePath: string) => {
      const result = await dispatch(openImage(filePath));
      if (openImage.fulfilled.match(result)) {
        await dispatch(refreshLayers(result.payload.docId));
        await dispatch(refreshFilters());
        const layerId = result.payload.layerId ?? 1;
        void maybeAutoExtractPalette(dispatch, layerId, autoExtractPalettes);
      }
    },
    [autoExtractPalettes, dispatch]
  );

  const openImageFn = useCallback(async () => {
    try {
      const filePath = await openDialog({
        multiple: false,
        filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp'] }],
      });

      if (!filePath) return;

      await openImageAtFn(filePath as string);
    } catch {
      // Dialog cancel / IPC errors handled in thunk
    }
  }, [openImageAtFn]);

  const saveImageFn = useCallback(async () => {
    if (!state.docId) return;

    try {
      const options = await new Promise<ImageExportOptions | null>((resolve) => {
        imageExportResolver.current = resolve;
        setImageExportOpen(true);
      });
      setImageExportOpen(false);
      imageExportResolver.current = null;
      if (!options) return;

      const ext = extensionForFormat(options.format);
      const defaultPath = suggestedSaveDefaultPath({
        projectPath: state.projectPath,
        sourcePath: state.sourcePath,
        extension: ext,
      });
      const filePath = await saveDialog({
        filters: [{ name: options.format, extensions: [ext] }],
        ...(defaultPath ? { defaultPath } : {}),
      });

      if (!filePath) return;

      const lower = filePath.toLowerCase();
      const hasExt =
        lower.endsWith('.png') ||
        lower.endsWith('.jpg') ||
        lower.endsWith('.jpeg') ||
        lower.endsWith('.webp') ||
        lower.endsWith('.bmp') ||
        lower.endsWith('.tif') ||
        lower.endsWith('.tiff') ||
        lower.endsWith('.svg');
      // Windows save dialog often omits the extension even when a filter is selected.
      const withExt = hasExt ? filePath : `${filePath}.${ext}`;

      const filename = withExt.split(/[/\\]/).pop() ?? withExt;
      await dispatch(
        saveImage({
          doc_id: state.docId,
          path: withExt,
          format: options.format,
          quality: options.quality,
          filename,
          svg_algorithm: options.svg_algorithm,
          sprite_cell_w: options.sprite_cell_w,
          sprite_cell_h: options.sprite_cell_h,
          layer_id: selectedLayerId ?? undefined,
        })
      );
    } catch {
      // Dialog cancel / IPC errors handled in thunk
    }
  }, [dispatch, selectedLayerId, state.docId, state.projectPath, state.sourcePath]);

  const exportPrintFn = useCallback(async () => {
    if (!state.docId) return;
    if (getExportJobBusy()) {
      dispatch(setDocumentMeta({ error: EXPORT_JOB_COPY.busyTooltip }));
      return;
    }
    try {
      const config = await new Promise<PrintExportConfig | null>((resolve) => {
        printExportResolver.current = resolve;
        setPrintExportOpen(true);
      });
      setPrintExportOpen(false);
      printExportResolver.current = null;
      if (!config) return;

      const defaultPath = suggestedSaveDefaultPath({
        projectPath: state.projectPath,
        sourcePath: state.sourcePath,
        extension: 'tif',
      });
      const filePath = await saveDialog({
        filters: [{ name: 'CMYK TIFF', extensions: ['tif', 'tiff'] }],
        ...(defaultPath ? { defaultPath } : {}),
      });
      if (!filePath) return;
      const lower = filePath.toLowerCase();
      const hasExt = lower.endsWith('.tif') || lower.endsWith('.tiff');
      const withExt = hasExt ? filePath : `${filePath}.tif`;
      const filename = withExt.split(/[/\\]/).pop() ?? withExt;

      dispatch(setSaving(true));
      try {
        await printExportRun(state.docId, config, withExt);
        dispatch(setDocumentMeta({ notification: `Print export: ${filename}` }));
      } catch (err) {
        const busy = parseJobBusyError(err);
        dispatch(
          setDocumentMeta({
            error: busy ? jobBusyMessage(busy) : formatIpcError(err),
          })
        );
      } finally {
        dispatch(setSaving(false));
      }
    } catch {
      // Dialog cancel
    }
  }, [dispatch, state.docId, state.projectPath, state.sourcePath]);

  const exportBatchFn = useCallback(() => {
    if (!state.docId) return;
    if (getExportJobBusy()) {
      dispatch(setDocumentMeta({ error: EXPORT_JOB_COPY.busyTooltip }));
      return;
    }
    setBatchExportOpen(true);
  }, [dispatch, state.docId]);

  const handleBatchDone = useCallback(
    (summary: BatchExportSummary) => {
      setBatchExportOpen(false);
      if (summary.cancelled) {
        dispatch(
          setDocumentMeta({
            notification: `Batch export cancelled (${summary.succeeded} ok, ${summary.failed} failed)`,
          })
        );
        return;
      }
      const msg =
        summary.failed === 0
          ? `Batch export: ${summary.succeeded} file(s) written`
          : `Batch export: ${summary.succeeded} ok, ${summary.failed} failed`;
      dispatch(
        setDocumentMeta({
          notification: msg,
          ...(summary.failed > 0
            ? {
                error: summary.results
                  .filter((r) => r.error)
                  .slice(0, 3)
                  .map((r) => `${r.input.split(/[/\\]/).pop()}: ${r.error}`)
                  .join('; '),
              }
            : {}),
        })
      );
    },
    [dispatch]
  );

  const exportAsciiFn = useCallback(async () => {
    if (!state.docId) return;
    try {
      const format = await new Promise<AsciiExportFormat | null>((resolve) => {
        asciiResolver.current = resolve;
        setAsciiExportOpen(true);
      });
      setAsciiExportOpen(false);
      asciiResolver.current = null;
      if (!format) return;

      const ext =
        format === 'ansi' ? 'ans' : format === 'txt' ? 'txt' : format;
      const defaultPath = suggestedSaveDefaultPath({
        projectPath: state.projectPath,
        sourcePath: state.sourcePath,
        extension: ext,
      });
      const filePath = await saveDialog({
        filters: [{ name: format.toUpperCase(), extensions: [ext] }],
        ...(defaultPath ? { defaultPath } : {}),
      });
      if (!filePath) return;
      const lower = filePath.toLowerCase();
      const withExt = lower.endsWith(`.${ext}`) ? filePath : `${filePath}.${ext}`;
      await exportAscii({
        doc_id: state.docId,
        path: withExt,
        format,
        layer_id: selectedLayerId,
      });
    } catch (err) {
      dispatch(
        setDocumentMeta({
          notification: err instanceof Error ? err.message : String(err),
        })
      );
    }
  }, [dispatch, selectedLayerId, state.docId, state.projectPath, state.sourcePath]);

  const copyAsciiTextFn = useCallback(
    async (format: 'txt' | 'ansi') => {
      if (!state.docId) return;
      try {
        const text = await asciiClipboardText({
          doc_id: state.docId,
          format,
          layer_id: selectedLayerId,
        });
        await copyTextToClipboard(text);
      } catch (err) {
        dispatch(
          setDocumentMeta({
            notification: err instanceof Error ? err.message : String(err),
          })
        );
      }
    },
    [dispatch, selectedLayerId, state.docId]
  );

  const copyPreviewImageFn = useCallback(async () => {
    if (!state.docId) return;
    try {
      await copyPreviewToClipboard(state.docId);
      dispatch(setDocumentMeta({ notification: 'Copied to clipboard' }));
    } catch (err) {
      dispatch(
        setDocumentMeta({
          notification: err instanceof Error ? err.message : String(err),
        })
      );
    }
  }, [dispatch, state.docId]);

  const openProjectAtFn = useCallback(
    async (filePath: string) => {
      const result = await dispatch(openProject(filePath));
      if (openProject.fulfilled.match(result)) {
        await dispatch(refreshLayers(result.payload.docId));
        await dispatch(refreshFilters());
      }
    },
    [dispatch]
  );

  const openProjectFn = useCallback(async () => {
    try {
      const filePath = await openDialog({
        multiple: false,
        filters: [{ name: 'Dither Project', extensions: ['dyproj'] }],
      });
      if (!filePath) return;

      await openProjectAtFn(filePath as string);
    } catch {
      // Dialog cancel / IPC errors handled in thunk
    }
  }, [openProjectAtFn]);

  const saveProjectFn = useCallback(async (): Promise<boolean> => {
    if (!state.hasDocument || state.docId == null) return false;
    if (state.formatReadOnly) {
      dispatch(
        setDocumentMeta({
          notification:
            state.formatReadOnlyReason ??
            'This project is open read-only. Export PNG is still available.',
        })
      );
      return false;
    }
    const docId = state.docId;
    try {
      if (state.projectPath && state.formatMigrated) {
        const choice = await askFormatMigrateSave();
        if (choice === 'cancel') return false;
        if (choice === 'saveAs') {
          const defaultPath = suggestedSaveDefaultPath({
            projectPath: state.projectPath,
            sourcePath: state.sourcePath,
            extension: 'dyproj',
          });
          const filePath = await saveDialog({
            filters: [{ name: 'Dither Project', extensions: ['dyproj'] }],
            ...(defaultPath ? { defaultPath } : {}),
          });
          if (!filePath) return false;
          const path = filePath.toLowerCase().endsWith('.dyproj')
            ? filePath
            : `${filePath}.dyproj`;
          const result = await dispatch(saveProjectAs({ docId, path }));
          return saveProjectAs.fulfilled.match(result);
        }
        // overwrite
        const result = await dispatch(saveProject({ docId, path: null }));
        return saveProject.fulfilled.match(result);
      }
      if (state.projectPath) {
        const result = await dispatch(saveProject({ docId, path: null }));
        return saveProject.fulfilled.match(result);
      }
      const defaultPath = suggestedSaveDefaultPath({
        projectPath: state.projectPath,
        sourcePath: state.sourcePath,
        extension: 'dyproj',
      });
      const filePath = await saveDialog({
        filters: [{ name: 'Dither Project', extensions: ['dyproj'] }],
        ...(defaultPath ? { defaultPath } : {}),
      });
      if (!filePath) return false;
      const path = filePath.toLowerCase().endsWith('.dyproj')
        ? filePath
        : `${filePath}.dyproj`;
      const result = await dispatch(saveProjectAs({ docId, path }));
      return saveProjectAs.fulfilled.match(result);
    } catch {
      return false;
    }
  }, [
    askFormatMigrateSave,
    dispatch,
    state.docId,
    state.formatMigrated,
    state.formatReadOnly,
    state.formatReadOnlyReason,
    state.hasDocument,
    state.projectPath,
    state.sourcePath,
  ]);

  const saveProjectAsFn = useCallback(async () => {
    if (!state.hasDocument || state.docId == null) return;
    if (state.formatReadOnly) {
      dispatch(
        setDocumentMeta({
          notification:
            state.formatReadOnlyReason ??
            'This project is open read-only. Export PNG is still available.',
        })
      );
      return;
    }
    const docId = state.docId;
    try {
      const defaultPath = suggestedSaveDefaultPath({
        projectPath: state.projectPath,
        sourcePath: state.sourcePath,
        extension: 'dyproj',
      });
      const filePath = await saveDialog({
        filters: [{ name: 'Dither Project', extensions: ['dyproj'] }],
        ...(defaultPath ? { defaultPath } : {}),
      });
      if (!filePath) return;
      const path = filePath.toLowerCase().endsWith('.dyproj')
        ? filePath
        : `${filePath}.dyproj`;
      await dispatch(saveProjectAs({ docId, path }));
    } catch {
      // Dialog cancel / IPC errors handled in thunk
    }
  }, [
    dispatch,
    state.docId,
    state.formatReadOnly,
    state.formatReadOnlyReason,
    state.hasDocument,
    state.projectPath,
    state.sourcePath,
  ]);

  const shareProjectCopyFn = useCallback(async () => {
    if (!state.hasDocument || state.docId == null) return;
    setShareCopyOpen(true);
  }, [state.docId, state.hasDocument]);

  const runShareCopyExport = useCallback(
    async (opts: ShareProjectCopyOptions) => {
      setShareCopyOpen(false);
      if (!state.hasDocument || state.docId == null) return;
      const docId = state.docId;
      try {
        const defaultPath = suggestedSaveDefaultPath({
          projectPath: state.projectPath,
          sourcePath: state.sourcePath,
          extension: 'dyproj',
        });
        const filePath = await saveDialog({
          filters: [{ name: 'Dither Project (Share Copy)', extensions: ['dyproj'] }],
          ...(defaultPath ? { defaultPath } : {}),
        });
        if (!filePath) return;
        const path = filePath.toLowerCase().endsWith('.dyproj')
          ? filePath
          : `${filePath}.dyproj`;
        dispatch(setSaving(true));
        try {
          const result = await shareProjectCopyIPC(docId, path, opts);
          if (result.size_warning) {
            dispatch(
              setDocumentMeta({
                notification:
                  'Share Copy saved. Large uncompressed raster size — recipients may need more memory.',
              })
            );
          } else {
            dispatch(setDocumentMeta({ notification: `Share Copy saved to ${result.path}` }));
          }
        } finally {
          dispatch(setSaving(false));
        }
      } catch (err) {
        dispatch(setSaving(false));
        dispatch(
          setDocumentMeta({
            error: err instanceof Error ? err.message : String(err),
          })
        );
      }
    },
    [dispatch, state.docId, state.hasDocument, state.projectPath, state.sourcePath]
  );

  const exportPatternFn = useCallback(
    async (layerId?: number | null): Promise<string | null> => {
      const target = layerId ?? selectedLayerId;
      if (target == null || state.docId == null) {
        dispatch(setDocumentMeta({ error: 'Select a layer to export a pattern' }));
        return null;
      }
      const docId = state.docId;
      try {
        const filePath = await saveDialog({
          filters: [{ name: 'Dither Pattern', extensions: ['dyuki'] }],
        });
        if (!filePath) return null;
        const path = filePath.toLowerCase().endsWith('.dyuki')
          ? filePath
          : `${filePath}.dyuki`;
        const result = await dispatch(exportPattern({ docId, layerId: target, path }));
        if (exportPattern.fulfilled.match(result)) return path;
        return null;
      } catch {
        // Dialog cancel / IPC errors handled in thunk
        return null;
      }
    },
    [dispatch, selectedLayerId, state.docId]
  );

  const importPatternFn = useCallback(
    async (layerId?: number | null) => {
      const target = layerId ?? selectedLayerId;
      if (target == null || state.docId == null) {
        dispatch(setDocumentMeta({ error: 'Select a layer to import a pattern' }));
        return;
      }
      const docId = state.docId;
      try {
        const filePath = await openDialog({
          multiple: false,
          filters: [{ name: 'Dither Pattern', extensions: ['dyuki'] }],
        });
        if (!filePath) return;
        const result = await dispatch(
          importPattern({ docId, path: filePath as string, targetLayerId: target })
        );
        if (importPattern.fulfilled.match(result)) {
          await dispatch(refreshLayers(docId));
          await dispatch(refreshFilters());
        }
      } catch {
        // Dialog cancel / IPC errors handled in thunk
      }
    },
    [dispatch, selectedLayerId, state.docId]
  );

  const createDocumentFn = useCallback(
    async (args: { width: number; height: number; background: BlankBackground }) => {
      const result = await dispatch(createDocument(args));
      if (createDocument.fulfilled.match(result)) {
        await dispatch(refreshLayers(result.payload.docId));
        await dispatch(refreshFilters());
        return true;
      }
      return false;
    },
    [dispatch]
  );

  const importImageLayerFn = useCallback(async () => {
    if (!state.hasDocument || state.docId == null) return;
    const docId = state.docId;
    try {
      const filePath = await openDialog({
        multiple: false,
        filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp'] }],
      });
      if (!filePath) return;
      const result = await dispatch(importImageLayer({ docId, path: filePath as string }));
      if (importImageLayer.fulfilled.match(result)) {
        await dispatch(refreshLayers(docId));
        await dispatch(refreshFilters());
        void maybeAutoExtractPalette(dispatch, result.payload.layerId, autoExtractPalettes);
      }
    } catch {
      // Dialog cancel / IPC errors handled in thunk
    }
  }, [autoExtractPalettes, dispatch, state.docId, state.hasDocument]);

  const clearNotificationFn = useCallback(() => {
    dispatch(clearNotification());
  }, [dispatch]);

  return {
    docId: state.docId,
    width: state.width,
    height: state.height,
    layerId: state.layerId,
    loading: state.loading,
    saving: state.saving,
    error: state.error,
    notification: state.notification,
    notificationEpoch: state.notificationEpoch,
    hasDocument: state.hasDocument,
    projectPath: state.projectPath,
    sourcePath: state.sourcePath,
    dirty: state.dirty,
    openImage: openImageFn,
    openImageAt: openImageAtFn,
    saveImage: saveImageFn,
    openProject: openProjectFn,
    openProjectAt: openProjectAtFn,
    saveProject: saveProjectFn,
    saveProjectAs: saveProjectAsFn,
    shareProjectCopy: shareProjectCopyFn,
    createDocument: createDocumentFn,
    importImageLayer: importImageLayerFn,
    exportPattern: exportPatternFn,
    importPattern: importPatternFn,
    exportAscii: exportAsciiFn,
    exportPrint: exportPrintFn,
    exportBatch: exportBatchFn,
    copyAsciiText: copyAsciiTextFn,
    copyPreviewImage: copyPreviewImageFn,
    clearNotification: clearNotificationFn,
    svgDialog: (
      <>
        <ExportImageDialog
          isOpen={imageExportOpen}
          onExport={(opts) => imageExportResolver.current?.(opts)}
          onClose={() => imageExportResolver.current?.(null)}
        />
        <ExportPrintDialog
          isOpen={printExportOpen}
          docId={state.docId}
          docWidth={state.width ?? 0}
          docHeight={state.height ?? 0}
          onExport={(cfg) => printExportResolver.current?.(cfg)}
          onClose={() => printExportResolver.current?.(null)}
        />
        <AsciiExportDialog
          isOpen={asciiExportOpen}
          onExport={(format) => asciiResolver.current?.(format)}
          onClose={() => asciiResolver.current?.(null)}
        />
        <ShareCopyDialog
          isOpen={shareCopyOpen}
          onExport={(opts) => void runShareCopyExport(opts)}
          onCancel={() => setShareCopyOpen(false)}
        />
        <FormatMigrateSaveDialog
          isOpen={formatMigrateSaveOpen}
          basename={
            state.projectPath?.split(/[/\\]/).pop() ?? 'project.dyproj'
          }
          onChoice={(choice) => {
            setFormatMigrateSaveOpen(false);
            formatMigrateResolver.current?.(choice);
            formatMigrateResolver.current = null;
          }}
        />
        <BatchExportDialog
          isOpen={batchExportOpen}
          docId={state.docId}
          layerId={selectedLayerId}
          onClose={() => setBatchExportOpen(false)}
          onDone={handleBatchDone}
        />
      </>
    ),
  };
}
