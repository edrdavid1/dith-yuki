//! Per-process live document registry (`DocumentId` ≠ always 1).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use engine_project::document::DocumentHandle;
use engine_project::types::DocumentId;
use engine_project::Document;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::AppState;

/// One open document: tiles are keyed by `id`, undo/dirty/path are not shared.
pub struct DocumentSession {
    pub id: DocumentId,
    /// Stable across process restarts for crash-recovery journal filenames.
    pub recovery_id: uuid::Uuid,
    pub document_handle: DocumentHandle,
    pub history: crate::state::HistoryState,
    pub project_path: Mutex<Option<PathBuf>>,
    pub source_path: Mutex<Option<PathBuf>>,
    /// Format migrate ladder ran (Phase 2 — warn + confirm before overwrite).
    pub format_migrated: AtomicBool,
    /// Opened read-only because the file needs a newer app (Phase 2).
    pub format_read_only: AtomicBool,
    /// Last time this tab was activated (T6 LRU).
    pub last_active: Mutex<Instant>,
    /// In-flight save/export assemble count — close refuses while > 0.
    io_inflight: AtomicUsize,
}

/// RAII guard: keeps the session close-blocked for the duration of save/export.
pub struct SessionIoGuard {
    session: Arc<DocumentSession>,
}

impl Drop for SessionIoGuard {
    fn drop(&mut self) {
        self.session.io_inflight.fetch_sub(1, Ordering::AcqRel);
    }
}

impl DocumentSession {
    /// Pin this session against close for the duration of a blocking I/O assemble.
    pub fn begin_io(self: &Arc<Self>) -> SessionIoGuard {
        self.io_inflight.fetch_add(1, Ordering::AcqRel);
        SessionIoGuard {
            session: Arc::clone(self),
        }
    }

    pub fn io_inflight(&self) -> usize {
        self.io_inflight.load(Ordering::Acquire)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenDocumentTabDto {
    pub id: u32,
    pub title: String,
    pub dirty: bool,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenDocumentsPayload {
    pub tabs: Vec<OpenDocumentTabDto>,
    pub active_id: Option<u32>,
}

impl AppState {
    pub fn empty_process(
        gpu: Option<std::sync::Arc<engine_gpu::GpuContext>>,
        cache_bytes: usize,
        dock_affinity_enabled: bool,
    ) -> Self {
        let gpu_resident = gpu.as_ref().map(|ctx| {
            // Diag may request a tighter budget, but scratch (2×cap) must still fit and
            // leave room for a full origin viewport (~40 L0 tiles). Undersized budgets
            // used to yield 0 resident slots → silent frame failure → bogus ~0.01 ms p95.
            let cfg = if std::env::var("DITHER_GPU_RESIDENT_DIAG").is_ok() {
                engine_gpu::resident::VramBudgetConfig {
                    vram_budget_bytes: 256 * 1024 * 1024,
                    frame_batch_cap: 64,
                    ..engine_gpu::resident::default_vram_config()
                }
            } else {
                let mut cfg = engine_gpu::resident::default_vram_config();
                cfg.vram_budget_bytes = ctx.vram_budget_bytes;
                cfg
            };
            std::sync::Arc::new(engine_gpu::GpuTileCache::new(&ctx.device, cfg))
        });
        let gpu_executor = gpu_resident.as_ref().and_then(|cache| {
            gpu.as_ref().and_then(|ctx| {
                engine_gpu::GpuExecutor::spawn(
                    std::sync::Arc::clone(ctx),
                    std::sync::Arc::clone(cache),
                )
                .ok()
                .map(std::sync::Mutex::new)
            })
        });

        Self {
            sessions: Mutex::new(HashMap::new()),
            next_doc_id: AtomicU32::new(1),
            active_id: Mutex::new(None),
            tiles: crate::state::TileState::new(cache_bytes),
            worker_wake: crate::worker::WorkerWake::new(),
            delayed_requeue: std::sync::Arc::new(crate::delayed_requeue::DelayedRequeue::new()),
            gpu,
            gpu_resident,
            gpu_executor,
            app_handle: Mutex::new(None),
            ui: crate::state::UiState::new(),
            dock_affinity: Mutex::new(crate::dock_affinity::DockAffinityController::new(
                dock_affinity_enabled,
            )),
            preview_pass_inflight: AtomicUsize::new(0),
            pending_preview_refresh: Mutex::new(None),
            preview_refresh_timer: Mutex::new(None),
            ascii_preview: std::sync::atomic::AtomicBool::new(true),
            full_document_busy: AtomicUsize::new(0),
            proof: Mutex::new(
                crate::services::ProofService::new(&std::env::temp_dir().join("dither-proof"))
                    .ok()
                    .map(std::sync::Arc::new),
            ),
            print_export_cancel: Mutex::new(None),
            batch_export_cancel: Mutex::new(None),
            shell_layout: Mutex::new(
                crate::shell_layout_persistence::ShellLayoutPersistence::new(std::env::temp_dir()),
            ),
            layout_flush_ack: std::sync::atomic::AtomicBool::new(false),
            ram_budget_source: crate::memory_budget::RamBudgetSource::TestOverride,
            document_size_limits: crate::memory_budget::DocumentSizeLimits::for_tests(),
            journal: Mutex::new(crate::journal::JournalRuntime::disabled()),
            config: crate::config::ConfigStore::load(
                &std::env::temp_dir().join("dither-yuki-test-config"),
            ),
            gamedev_chip_caches: Mutex::new(HashMap::new()),
            memory_warn_latched: AtomicBool::new(false),
        }
    }

    pub fn alloc_doc_id(&self) -> u32 {
        self.next_doc_id.fetch_add(1, Ordering::Relaxed)
    }

    fn bump_next_past(&self, id: u32) {
        let mut cur = self.next_doc_id.load(Ordering::Relaxed);
        while id >= cur {
            match self.next_doc_id.compare_exchange(
                cur,
                id + 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => cur = actual,
            }
        }
    }

    pub fn spawn_session(&self, doc: Document) -> Arc<DocumentSession> {
        self.spawn_session_with_recovery(doc, uuid::Uuid::new_v4())
    }

    /// Same as [`Self::spawn_session`], but with a fixed crash-journal UUID
    /// (kill-loop harness / tests that share an on-disk recovery id across processes).
    pub fn spawn_session_with_recovery(
        &self,
        doc: Document,
        recovery_id: uuid::Uuid,
    ) -> Arc<DocumentSession> {
        let id = doc.id;
        self.bump_next_past(id.0);
        let session = Arc::new(DocumentSession {
            id,
            recovery_id,
            document_handle: DocumentHandle::new(doc),
            history: crate::state::HistoryState::new(),
            project_path: Mutex::new(None),
            source_path: Mutex::new(None),
            format_migrated: AtomicBool::new(false),
            format_read_only: AtomicBool::new(false),
            last_active: Mutex::new(Instant::now()),
            io_inflight: AtomicUsize::new(0),
        });
        if let Ok(mut map) = self.sessions.lock() {
            map.insert(id.0, session.clone());
        }
        if let Ok(mut active) = self.active_id.lock() {
            *active = Some(id.0);
        }
        self.sync_gpu_evict_policy_from_viewport();
        session
    }

    pub fn session(&self, doc: u32) -> Result<Arc<DocumentSession>, String> {
        let map = self.sessions.lock().map_err(|e| e.to_string())?;
        map.get(&doc)
            .cloned()
            .ok_or_else(|| format!("No document session {doc}"))
    }

    /// Resolve a session by explicit runtime id (Photoshop/Figma/VS Code style).
    /// Prefer this over [`Self::active_session`] for any mutating IPC.
    pub fn require_session(&self, doc_id: u32) -> Result<Arc<DocumentSession>, String> {
        self.session(doc_id)
            .map_err(|_| format!("Document was closed; cannot apply change (id {doc_id})"))
    }

    pub fn active_id(&self) -> Option<u32> {
        self.active_id.lock().ok().and_then(|g| *g)
    }

    /// Active-tab helper for viewport / chrome reads. **Do not use for mutations** —
    /// pass explicit `doc_id` and [`Self::require_session`] instead (cross-tab race).
    ///
    /// Mutating IPC in `commands/` must not call this (see `lint:no-active-session`).
    pub fn active_session(&self) -> Result<Arc<DocumentSession>, String> {
        let id = self
            .active_id()
            .ok_or_else(|| "No document open".to_string())?;
        self.session(id)
    }

    #[allow(dead_code)] // test / diagnostic helper
    pub fn must_active(&self) -> Arc<DocumentSession> {
        self.active_session()
            .expect("AppState has no active document")
    }

    /// Tab strip order (monotonic id ascending — matches current UI sort).
    pub fn tab_ids_in_order(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.open_doc_ids().into_iter().collect();
        ids.sort_unstable();
        ids
    }

    /// Chrome/VS Code neighbor: prefer tab to the right of `closed`, else left.
    pub fn neighbor_after_close(order: &[u32], closed: u32) -> Option<u32> {
        let Some(idx) = order.iter().position(|&id| id == closed) else {
            return order.last().copied();
        };
        if idx + 1 < order.len() {
            Some(order[idx + 1])
        } else if idx > 0 {
            Some(order[idx - 1])
        } else {
            None
        }
    }

    /// Runtime document ids currently in the session map (for Raw pin set).
    pub fn open_doc_ids(&self) -> HashSet<u32> {
        self.sessions
            .lock()
            .map(|m| m.keys().copied().collect())
            .unwrap_or_default()
    }

    fn visible_viewport_coords(&self) -> HashSet<engine_tiles::TileCoord> {
        self.ui
            .viewport
            .lock()
            .map(|v| v.visible_tiles.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Push the same `EvictContext` the CPU RAM tier uses onto the GPU atlas.
    pub(crate) fn sync_gpu_evict_policy(&self, viewport_coords: &HashSet<engine_tiles::TileCoord>) {
        let Some(gpu) = self.gpu_resident.as_ref() else {
            return;
        };
        let open_docs = self.open_doc_ids();
        let protect = self.protect_derived_docs();
        let lru = self.lru_unprotected_inactive();
        let ctx = self.build_evict_context(&open_docs, viewport_coords, &protect, &lru);
        gpu.set_evict_policy(&ctx);
        gpu.evict_for_pressure(&ctx);
    }

    fn sync_gpu_evict_policy_from_viewport(&self) {
        let vp = self.visible_viewport_coords();
        self.sync_gpu_evict_policy(&vp);
    }

    pub fn activate(&self, doc: u32) -> Result<Arc<DocumentSession>, String> {
        let session = self.session(doc)?;
        if let Ok(mut ts) = session.last_active.lock() {
            *ts = Instant::now();
        }
        if let Ok(mut active) = self.active_id.lock() {
            *active = Some(doc);
        }
        // Do NOT soft-trim Processed/Composite of the previous tab: that blanks
        // return-to-tab preview. Under pressure, drop inactive non-Raw only.
        self.evict_inactive_for_pressure_if_needed();
        Ok(session)
    }

    /// T6: N most-recently-activated tabs (incl. active) keep derived tiles warm.
    pub fn protect_derived_docs(&self) -> HashSet<u32> {
        let mut ranked = self.sessions_by_recency();
        ranked.truncate(engine_tiles::PROTECT_RECENT_TABS);
        ranked.into_iter().collect()
    }

    /// Inactive docs not in the protect set, oldest-first (T6 whole-tab wipe order).
    pub fn lru_unprotected_inactive(&self) -> Vec<u32> {
        let protect = self.protect_derived_docs();
        let active = self.active_id();
        let mut oldest_first = self.sessions_by_recency();
        oldest_first.reverse();
        oldest_first
            .into_iter()
            .filter(|id| Some(*id) != active && !protect.contains(id))
            .collect()
    }

    fn sessions_by_recency(&self) -> Vec<u32> {
        let map = match self.sessions.lock() {
            Ok(g) => g,
            Err(_) => return vec![],
        };
        let mut rows: Vec<(Instant, u32)> = map
            .values()
            .map(|s| {
                let ts = s
                    .last_active
                    .lock()
                    .map(|g| *g)
                    .unwrap_or_else(|_| Instant::now());
                (ts, s.id.0)
            })
            .collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0));
        rows.into_iter().map(|(_, id)| id).collect()
    }

    fn build_evict_context<'a>(
        &'a self,
        open_docs: &'a HashSet<u32>,
        viewport_coords: &'a HashSet<engine_tiles::TileCoord>,
        protect_derived: &'a HashSet<u32>,
        lru_unprotected: &'a [u32],
    ) -> engine_tiles::EvictContext<'a> {
        engine_tiles::EvictContext {
            active_doc: self.active_id(),
            open_docs,
            viewport_coords,
            protect_derived_docs: protect_derived,
            lru_unprotected_inactive: lru_unprotected,
        }
    }

    /// Pressure with empty viewport protect set (inactive-only when active is set).
    /// Open-session Raw is always pinned via `open_docs`.
    pub fn evict_inactive_for_pressure_if_needed(&self) {
        let empty = HashSet::new();
        let open_docs = self.open_doc_ids();
        let protect = self.protect_derived_docs();
        let lru = self.lru_unprotected_inactive();
        let ctx = self.build_evict_context(&open_docs, &empty, &protect, &lru);
        if self.tiles.tile_cache.used_bytes_count() > self.tiles.tile_cache.budget_bytes_count() {
            log_cpu_pressure("inactive", self);
            self.tiles.tile_cache.evict_for_pressure(&ctx);
        }
        if let Some(gpu) = self.gpu_resident.as_ref() {
            gpu.set_evict_policy(&ctx);
            gpu.evict_for_pressure(&ctx);
        }
    }

    /// Build `EvictContext` from active tab + viewport + open sessions.
    pub fn evict_for_pressure_if_needed(&self) {
        let viewport_coords = self.visible_viewport_coords();
        let open_docs = self.open_doc_ids();
        let protect = self.protect_derived_docs();
        let lru = self.lru_unprotected_inactive();
        let ctx = self.build_evict_context(&open_docs, &viewport_coords, &protect, &lru);
        if self.tiles.tile_cache.used_bytes_count() > self.tiles.tile_cache.budget_bytes_count() {
            log_cpu_pressure("viewport", self);
            let stats = self.tiles.tile_cache.evict_for_pressure(&ctx);
            if crate::preview_diag::level() > 0 {
                if let Ok(session) = self.active_session() {
                    let snap = session.document_handle.snapshot();
                    let gen = snap.generations.document_gen.load(Ordering::Acquire);
                    crate::preview_diag::record_evict(snap.id.0, gen, stats.passes, stats.removed);
                }
            }
            if crate::tile_gen_trace::enabled() {
                let live = self.active_session().ok().map(|s| {
                    s.document_handle
                        .snapshot()
                        .generations
                        .document_gen
                        .load(Ordering::Acquire)
                });
                crate::tile_gen_trace::note_cache_evict(stats.removed, "memory_pressure", live);
            }
        }
        if let Some(gpu) = self.gpu_resident.as_ref() {
            gpu.set_evict_policy(&ctx);
            gpu.evict_for_pressure(&ctx);
        }
        let app = self.app_handle.lock().ok().and_then(|g| g.clone());
        maybe_emit_memory_warning(app.as_ref(), self, self.active_id());
    }

    pub fn close_session(&self, doc: u32) -> Result<(), String> {
        // Capture strip order before remove (Chrome/VS Code neighbor activation).
        let order_before = self.tab_ids_in_order();
        {
            let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
            let session = map
                .get(&doc)
                .ok_or_else(|| format!("No document session {doc}"))?;
            if session.io_inflight() > 0 {
                return Err("Cannot close document while save or export is in progress".to_string());
            }
            map.remove(&doc)
                .ok_or_else(|| format!("No document session {doc}"))?;
        }
        if let Ok(mut caches) = self.gamedev_chip_caches.lock() {
            caches.remove(&doc);
        }
        self.tiles.tile_cache.evict_document(doc);
        if let Some(gpu_cache) = &self.gpu_resident {
            gpu_cache.evict_document(doc);
        }
        self.sync_gpu_evict_policy_from_viewport();
        self.tiles.error_residuals.evict_document(doc);
        self.tiles.block_representatives.evict_document(doc);
        self.tiles.ed_frontier.evict_document(doc);
        self.tiles.evict_strip_gates_document(doc);
        self.tiles.palette_cache.evict_document(doc);
        self.tiles.palette_lut_cache.evict_document(doc);
        self.tiles.full_document.evict_document(doc);
        self.delayed_requeue.cancel_doc(doc);
        crate::tile_gen_trace::clear_spin_for_doc(doc);
        crate::pending_tiles::clear_doc(doc);

        let mut active = self.active_id.lock().map_err(|e| e.to_string())?;
        if *active == Some(doc) {
            *active = Self::neighbor_after_close(&order_before, doc);
        }
        Ok(())
    }

    pub fn tab_list(&self) -> OpenDocumentsPayload {
        let active_id = self.active_id();
        let map = match self.sessions.lock() {
            Ok(g) => g,
            Err(_) => {
                return OpenDocumentsPayload {
                    tabs: vec![],
                    active_id: None,
                };
            }
        };
        let mut tabs: Vec<OpenDocumentTabDto> =
            map.values()
                .map(|s| {
                    // Try project_path first, then source_path for loaded images
                    let path =
                        s.project_path
                            .lock()
                            .ok()
                            .and_then(|p| p.as_ref().map(|p| p.to_string_lossy().into_owned()))
                            .or_else(|| {
                                s.source_path.lock().ok().and_then(|p| {
                                    p.as_ref().map(|p| p.to_string_lossy().into_owned())
                                })
                            });
                    let title = path
                        .as_deref()
                        .and_then(|p| std::path::Path::new(p).file_name())
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("Untitled {}", s.id.0));
                    let live = s.document_handle.snapshot();
                    let dirty = match s.history.saved_snapshot.lock() {
                        Ok(guard) => match guard.as_ref() {
                            Some(saved) => !Arc::ptr_eq(saved, &live),
                            None => !live.root.is_empty(),
                        },
                        Err(_) => true,
                    };
                    OpenDocumentTabDto {
                        id: s.id.0,
                        title,
                        dirty,
                        path,
                    }
                })
                .collect();
        tabs.sort_by_key(|t| t.id);
        OpenDocumentsPayload { tabs, active_id }
    }
}

fn log_cpu_pressure(kind: &str, state: &AppState) {
    let used = state.tiles.tile_cache.used_bytes_count();
    let budget = state.tiles.tile_cache.budget_bytes_count();
    let pct = if budget == 0 {
        0
    } else {
        (used as u128 * 100 / budget as u128) as u64
    };
    log::info!(
        "tile-cache pressure ({kind}): used_mib={} budget_mib={} pct={} source={:?}",
        used / (1024 * 1024),
        budget / (1024 * 1024),
        pct,
        state.ram_budget_source
    );
}

pub fn emit_tabs_changed(app: Option<&AppHandle>, state: &AppState) {
    let Some(app) = app else {
        return;
    };
    let _ = app.emit("tabs-changed", state.tab_list());
    if let Ok(data) = app.path().app_data_dir() {
        crate::journal::roster::persist_from_state(state, &data);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MemoryWarningPayload {
    pub pinned_bytes: u64,
    pub budget_bytes: u64,
    pub doc_id: Option<u32>,
}

/// Emit `memory-warning` once when non-evictable tiles exceed the RAM budget.
/// Re-arms after pinned drops below 90% of budget (T3 hysteresis).
pub fn maybe_emit_memory_warning(app: Option<&AppHandle>, state: &AppState, doc_id: Option<u32>) {
    let open_docs = state.open_doc_ids();
    let protect = state.protect_derived_docs();
    let pinned = state.tiles.tile_cache.pinned_bytes(&open_docs, &protect);
    let budget = state.tiles.tile_cache.budget_bytes_count();
    if budget == 0 {
        return;
    }
    let clear_at = budget.saturating_mul(90) / 100;
    if pinned > budget {
        if !state.memory_warn_latched.swap(true, Ordering::AcqRel) {
            if let Some(app) = app {
                let _ = app.emit(
                    "memory-warning",
                    MemoryWarningPayload {
                        pinned_bytes: pinned as u64,
                        budget_bytes: budget as u64,
                        doc_id,
                    },
                );
            }
        }
    } else if pinned < clear_at {
        state.memory_warn_latched.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod pressure_tests {
    use super::*;
    use engine_project::types::DocumentId;
    use engine_project::Document;
    use engine_tiles::{CacheStage, PixelTile, TileCoord, TileKey, TILE_BYTES};
    use std::sync::Arc;

    fn fill_stage(cache: &engine_tiles::TileCache, doc: u32, stage: CacheStage, n: usize) {
        for i in 0..n {
            let key = TileKey {
                doc,
                layer: 1,
                coord: TileCoord {
                    level: 0,
                    x: i as u32,
                    y: 0,
                },
                stage,
            };
            cache.get_or_insert(key, Arc::new(PixelTile::new()));
        }
    }

    #[test]
    fn two_session_pressure_pins_open_raw_drops_inactive_composite() {
        let state = AppState::empty_process(None, TILE_BYTES, true);
        state.spawn_session(Document::new(DocumentId::new(1), 64, 64));
        state.spawn_session(Document::new(DocumentId::new(2), 64, 64));
        fill_stage(&state.tiles.tile_cache, 1, CacheStage::Raw, 1);
        fill_stage(&state.tiles.tile_cache, 1, CacheStage::Composite, 1);
        fill_stage(&state.tiles.tile_cache, 2, CacheStage::Raw, 1);
        assert!(
            state.tiles.tile_cache.used_bytes_count() > state.tiles.tile_cache.budget_bytes_count()
        );

        {
            let mut vp = state.ui.viewport.lock().unwrap();
            vp.visible_tiles = vec![TileCoord {
                level: 0,
                x: 0,
                y: 0,
            }];
        }
        state.activate(2).unwrap();
        state.evict_for_pressure_if_needed();

        assert!(
            !state.tiles.tile_cache.entries.contains_key(&TileKey {
                doc: 1,
                layer: 1,
                coord: TileCoord {
                    level: 0,
                    x: 0,
                    y: 0
                },
                stage: CacheStage::Composite,
            }),
            "inactive Composite should be dropped"
        );
        assert!(
            state.tiles.tile_cache.entries.contains_key(&TileKey {
                doc: 1,
                layer: 1,
                coord: TileCoord {
                    level: 0,
                    x: 0,
                    y: 0
                },
                stage: CacheStage::Raw,
            }),
            "open-session Raw must stay pinned"
        );
        assert!(state.tiles.tile_cache.entries.contains_key(&TileKey {
            doc: 2,
            layer: 1,
            coord: TileCoord {
                level: 0,
                x: 0,
                y: 0
            },
            stage: CacheStage::Raw,
        }));
    }

    #[test]
    fn activate_preserves_background_composite_when_under_budget() {
        let state = AppState::empty_process(None, 10_000_000, true);
        state.spawn_session(Document::new(DocumentId::new(1), 64, 64));
        state.spawn_session(Document::new(DocumentId::new(2), 64, 64));
        let coord = TileCoord {
            level: 0,
            x: 0,
            y: 0,
        };
        for stage in [
            CacheStage::Raw,
            CacheStage::Processed,
            CacheStage::Composite,
        ] {
            state.tiles.tile_cache.get_or_insert(
                TileKey {
                    doc: 1,
                    layer: 1,
                    coord,
                    stage,
                },
                Arc::new(PixelTile::new()),
            );
        }
        state.activate(1).unwrap();
        state.activate(2).unwrap();

        assert!(state.tiles.tile_cache.entries.contains_key(&TileKey {
            doc: 1,
            layer: 1,
            coord,
            stage: CacheStage::Composite,
        }));
    }

    #[test]
    fn single_doc_pressure_pins_open_raw_drops_off_viewport_composite() {
        let state = AppState::empty_process(None, TILE_BYTES, true);
        state.spawn_session(Document::new(DocumentId::new(1), 1024, 1024));
        fill_stage(&state.tiles.tile_cache, 1, CacheStage::Raw, 1);
        fill_stage(&state.tiles.tile_cache, 1, CacheStage::Composite, 3);
        {
            let mut vp = state.ui.viewport.lock().unwrap();
            vp.visible_tiles = vec![TileCoord {
                level: 0,
                x: 0,
                y: 0,
            }];
        }
        state.evict_for_pressure_if_needed();
        assert!(state.tiles.tile_cache.entries.contains_key(&TileKey {
            doc: 1,
            layer: 1,
            coord: TileCoord {
                level: 0,
                x: 0,
                y: 0
            },
            stage: CacheStage::Raw,
        }));
        assert!(state.tiles.tile_cache.entries.contains_key(&TileKey {
            doc: 1,
            layer: 1,
            coord: TileCoord {
                level: 0,
                x: 0,
                y: 0
            },
            stage: CacheStage::Composite,
        }));
        assert!(!state.tiles.tile_cache.entries.contains_key(&TileKey {
            doc: 1,
            layer: 1,
            coord: TileCoord {
                level: 0,
                x: 1,
                y: 0
            },
            stage: CacheStage::Composite,
        }));
    }

    #[test]
    fn memory_warning_hysteresis_fires_once_until_below_90() {
        let state = AppState::empty_process(None, TILE_BYTES, true);
        state.spawn_session(Document::new(DocumentId::new(1), 64, 64));
        // Two Raw tiles → pinned 2×TILE_BYTES > budget TILE_BYTES.
        fill_stage(&state.tiles.tile_cache, 1, CacheStage::Raw, 2);
        assert!(!state.memory_warn_latched.load(Ordering::Acquire));
        maybe_emit_memory_warning(None, &state, Some(1));
        assert!(state.memory_warn_latched.load(Ordering::Acquire));
        // Still over budget — no re-arm.
        maybe_emit_memory_warning(None, &state, Some(1));
        assert!(state.memory_warn_latched.load(Ordering::Acquire));
        // Drop to one Raw → pinned == budget, not < 90%; latch stays.
        state.tiles.tile_cache.evict_document(1);
        fill_stage(&state.tiles.tile_cache, 1, CacheStage::Raw, 1);
        maybe_emit_memory_warning(None, &state, Some(1));
        assert!(state.memory_warn_latched.load(Ordering::Acquire));
        // Empty → below 90%, re-arm.
        state.tiles.tile_cache.evict_document(1);
        maybe_emit_memory_warning(None, &state, None);
        assert!(!state.memory_warn_latched.load(Ordering::Acquire));
        fill_stage(&state.tiles.tile_cache, 1, CacheStage::Raw, 2);
        maybe_emit_memory_warning(None, &state, Some(1));
        assert!(state.memory_warn_latched.load(Ordering::Acquire));
    }

    #[test]
    fn close_rejected_while_io_inflight() {
        let state = AppState::empty_process(None, 10_000_000, true);
        let session = state.spawn_session(Document::new(DocumentId::new(1), 64, 64));
        let _guard = session.begin_io();
        let err = state.close_session(1).unwrap_err();
        assert!(err.contains("save or export"), "{err}");
        drop(_guard);
        assert!(state.close_session(1).is_ok());
    }

    #[test]
    fn require_session_targets_explicit_doc_after_activate_other() {
        let state = AppState::empty_process(None, 10_000_000, true);
        state.spawn_session(Document::new(DocumentId::new(1), 64, 64));
        state.spawn_session(Document::new(DocumentId::new(2), 64, 64));
        state.activate(2).unwrap();
        assert_eq!(state.active_id(), Some(2));

        // Mutate A via require_session while B is active (T4 race acceptance).
        state
            .require_session(1)
            .unwrap()
            .document_handle
            .mutate(|doc| {
                doc.width = 128;
            });

        let a = state.require_session(1).unwrap().document_handle.snapshot();
        let b = state.require_session(2).unwrap().document_handle.snapshot();
        assert_eq!(a.width, 128, "explicit doc_id must change A");
        assert_eq!(b.width, 64, "active B must stay untouched");
    }

    #[test]
    fn require_session_closed_doc_errors_without_touching_others() {
        let state = AppState::empty_process(None, 10_000_000, true);
        state.spawn_session(Document::new(DocumentId::new(1), 64, 64));
        state.spawn_session(Document::new(DocumentId::new(2), 80, 80));
        state.close_session(1).unwrap();
        let err = match state.require_session(1) {
            Err(e) => e,
            Ok(_) => panic!("expected SessionGone for closed doc 1"),
        };
        assert!(err.contains("closed"), "{err}");
        let b = state.require_session(2).unwrap().document_handle.snapshot();
        assert_eq!(b.width, 80);
    }

    #[test]
    fn neighbor_after_close_prefers_right_then_left() {
        assert_eq!(
            AppState::neighbor_after_close(&[1, 2, 3], 2),
            Some(3),
            "middle → right"
        );
        assert_eq!(
            AppState::neighbor_after_close(&[1, 2, 3], 3),
            Some(2),
            "last → left"
        );
        assert_eq!(
            AppState::neighbor_after_close(&[1, 2, 3], 1),
            Some(2),
            "first → right"
        );
        assert_eq!(AppState::neighbor_after_close(&[7], 7), None);
    }

    #[test]
    fn close_active_activates_neighbor_not_max_id() {
        let state = AppState::empty_process(None, 10_000_000, true);
        state.spawn_session(Document::new(DocumentId::new(1), 64, 64));
        state.spawn_session(Document::new(DocumentId::new(2), 64, 64));
        state.spawn_session(Document::new(DocumentId::new(3), 64, 64));
        state.activate(2).unwrap();
        state.close_session(2).unwrap();
        assert_eq!(
            state.active_id(),
            Some(3),
            "closing middle active should select right neighbor, not max-only coincidence"
        );
        state.activate(3).unwrap();
        state.close_session(3).unwrap();
        assert_eq!(state.active_id(), Some(1));
    }
}
