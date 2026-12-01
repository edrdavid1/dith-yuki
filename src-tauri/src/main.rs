#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]
// Legacy cocoa/objc until objc2 migration — deprecation + macro cfg noise.
#![cfg_attr(target_os = "macos", allow(deprecated, unexpected_cfgs))]

mod channel;
mod commands;
mod config;
mod delayed_requeue;
#[cfg(test)]
mod dither_profile_harness;
mod dither_profile_host;
mod dock_affinity;
mod document_session;
mod ed_progress;
mod export_job;
mod file_bookmarks;
mod file_log;
mod flex_popout_lifecycle;
mod shell_layout_persistence;
#[cfg(test)]
mod fs_ed_b1_merge_tests;
#[cfg(test)]
mod fs_ed_prof_harness;
mod gpu_resident_shadow;
mod gpu_selftest_host;
mod ipc_guard;
mod journal;
#[cfg(test)]
mod journal_baseline_harness;
#[cfg(test)]
mod journal_premerge_harness;
#[cfg(test)]
mod journal_session_harness;
mod macos_app_icon;
#[cfg(target_os = "macos")]
mod macos_dock_bounce;
#[cfg(target_os = "macos")]
mod macos_first_mouse;
#[cfg(target_os = "macos")]
mod macos_title;
mod splash;
mod memory_budget;
mod native_menu;
mod pattern_library;
mod pending_tiles;
#[allow(dead_code)]
mod platform;
mod preview_diag;
#[cfg(test)]
mod preview_latency_diag;
mod recent_files;
#[cfg(test)]
mod second_interaction_harness;
mod services;
mod state;
#[cfg(test)]
mod step0_harness;
#[cfg(test)]
mod step3b_composite_nondeterminism_harness;
#[cfg(test)]
mod step4_composite_versions_harness;
mod tile_gen_trace;
#[cfg(test)]
mod tile_gen_trace_harness;
mod tile_gen_trace_host;
mod tile_pipeline;
mod tile_protocol;
mod tile_serve;
mod undo;
mod viewport;
mod webview_debug;
mod window_background;
mod worker;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use commands::AppState;
use engine_project::layer::LayerNode;
use engine_tiles::{Priority, RecomputeTask, TileCoord, TileKey, TILE_SIZE};
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewWindowBuilder};
use tauri::{Emitter, Manager, RunEvent, WindowEvent};
use tile_protocol::{parse_tile_url, LayerTarget};

fn main() {
    // Capture Rust-side failures (GPU init, tile://, panics) to
    // `%APPDATA%\com.dither.app\logs\app.log` (or the macOS/Linux equivalent)
    // before any window exists.
    file_log::init();
    dither_profile_host::init();
    tile_gen_trace_host::init();
    engine_project::init_post_cache_from_env();

    // B4c: affinity enabled on all platforms — Flex popout completes via JS mouseup,
    // not global_mouseup (which was unavailable on Linux).
    let dock_affinity_enabled = true;

    // Track D: optional GPU. Force-CPU via DITHER_FORCE_CPU=1; prefer via DITHER_GPU=1
    // (runtime or compile-time). Finder-launched .app has no shell env.
    let gpu = if engine_gpu::force_cpu() {
        eprintln!("[engine-gpu] DITHER_FORCE_CPU set — skipping adapter init (T0.1 CPU-only path)");
        log::info!("engine-gpu: DITHER_FORCE_CPU set — skipping adapter init (T0.1 CPU-only path)");
        None
    } else {
        match engine_gpu::GpuContext::try_new_blocking() {
            Some(ctx) => {
                eprintln!(
                    "[engine-gpu] device ready filters={} preview={} resident={}",
                    engine_gpu::gpu_filters_enabled(),
                    engine_gpu::gpu_preview_enabled(),
                    engine_gpu::gpu_resident_enabled()
                );
                log::info!(
                    "engine-gpu: device ready (filters={}, preview={}, resident={})",
                    engine_gpu::gpu_filters_enabled(),
                    engine_gpu::gpu_preview_enabled(),
                    engine_gpu::gpu_resident_enabled()
                );
                Some(std::sync::Arc::new(ctx))
            }
            None => {
                eprintln!("[engine-gpu] no adapter — CPU-only filters");
                log::warn!("engine-gpu: no adapter — CPU-only filters");
                None
            }
        }
    };

    // Path B: resident VRAM cache is created inside empty_process when adapter exists.
    // Track C Phase 1: RAM budget is 25% of system RAM, clamped to 512 MiB … 4 GiB.
    let ram = memory_budget::resolve_ram_budget();
    eprintln!(
        "[tile-cache] ram_budget_mib={} source={:?} total_system_ram_mib={}",
        ram.bytes / (1024 * 1024),
        ram.source,
        ram.total_system_ram / (1024 * 1024)
    );
    log::info!(
        "tile-cache: ram_budget_mib={} source={:?} total_system_ram_mib={}",
        ram.bytes / (1024 * 1024),
        ram.source,
        ram.total_system_ram / (1024 * 1024)
    );
    let doc_limits = memory_budget::resolve_document_limits();
    eprintln!(
        "[document] max_dimension={} source={:?} total_system_ram_mib={}",
        doc_limits.max_dimension,
        doc_limits.source,
        doc_limits.total_system_ram / (1024 * 1024)
    );
    log::info!(
        "document: max_dimension={} source={:?} total_system_ram_mib={}",
        doc_limits.max_dimension,
        doc_limits.source,
        doc_limits.total_system_ram / (1024 * 1024)
    );
    let mut app_state = AppState::empty_process(gpu, ram.bytes, dock_affinity_enabled);
    app_state.ram_budget_source = ram.source;
    app_state.document_size_limits = doc_limits;

    // Wrap in Arc for sharing between Tauri state and worker threads
    let state = Arc::new(app_state);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(state.clone())
        .manage(splash::SplashState::new())
        .manage(Arc::new(commands::QuitGuard {
            allow_exit: AtomicBool::new(false),
        }));

    #[cfg(feature = "channel-direct")]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());

    // `dep:tauri-macos-haptics` alone does not set this cfg — Cargo.toml must
    // list the optional-dep feature name (`tauri-macos-haptics`) on the channel.
    #[cfg(any(feature = "tauri-macos-haptics", feature = "channel-direct", feature = "channel-msstore"))]
    let builder = builder.plugin(tauri_macos_haptics::init());

    let app = builder
        .on_menu_event(|app, event| {
            native_menu::emit_event(app, &event);
        })
        .on_window_event(|window, event| {
            let label = window.label().to_string();
            let is_flex_popout = label.starts_with("flex-popout-");

            match event {
                WindowEvent::Resized(_) => {
                    #[cfg(target_os = "macos")]
                    {
                        // Photoshop-style: never stay in Mission Control fullscreen.
                        // Do not maximize() here — that fought titlebar `zoom:` and
                        // made double-click only jump without a lasting size change.
                        if window.is_fullscreen().unwrap_or(false) {
                            let _ = window.set_fullscreen(false);
                        }
                        // Do NOT refresh traffic lights here — NSWindowDidResize
                        // already re-pins every frame. A delayed second layout
                        // after live resize was a major source of the jump.
                    }
                }
                WindowEvent::Moved(_) if is_flex_popout => {
                    let app_handle = window.app_handle().clone();
                    let state = app_handle.state::<Arc<AppState>>();
                    // W6: physical screen pixels (same space as dock zones).
                    if let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) {
                        let physical = dock_affinity::Rect {
                            x: pos.x as f64,
                            y: pos.y as f64,
                            width: size.width as f64,
                            height: size.height as f64,
                        };
                        commands::panels::handle_panel_moved(
                            &app_handle,
                            state.inner(),
                            physical,
                            &label,
                        );
                    }
                }
                // Attention only — never show from here (splash::reveal_main owns reveal).
                WindowEvent::Focused(true) if label == "main" => {
                    #[cfg(target_os = "macos")]
                    macos_dock_bounce::stop(window.app_handle());
                }
                // W2: OS / crash close of a flex popout → frontend docks the tab.
                WindowEvent::Destroyed if is_flex_popout => {
                    let app_handle = window.app_handle().clone();
                    eprintln!("[flex-dock] flex-popout destroyed label={label}");
                    let _ = app_handle.emit(
                        "flex-popout-destroyed",
                        serde_json::json!({ "label": label }),
                    );
                }
                // W5: main close / crash — tear down every flex-popout shell.
                // W7: emit flush-layout; FE persists and acks via layout_flushed (1s wait).
                WindowEvent::CloseRequested { .. } if label == "main" => {
                    flex_popout_lifecycle::close_all_flex_popouts(window.app_handle());
                    let app_handle = window.app_handle().clone();
                    let state = app_handle.state::<Arc<AppState>>().inner().clone();
                    state.layout_flush_ack.store(false, Ordering::SeqCst);
                    let _ = app_handle.emit("flush-layout", ());
                    std::thread::spawn(move || {
                        let deadline =
                            std::time::Instant::now() + std::time::Duration::from_millis(1000);
                        while std::time::Instant::now() < deadline {
                            if state.layout_flush_ack.load(Ordering::SeqCst) {
                                eprintln!("[flex-dock] layout-flushed ack received");
                                return;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(20));
                        }
                        eprintln!("[flex-dock] flush-layout timed out after 1000ms");
                    });
                }
                WindowEvent::Destroyed if label == "main" => {
                    flex_popout_lifecycle::close_all_flex_popouts(window.app_handle());
                }
                _ => {}
            }
        })
        .setup(move |app| {
            let shared = channel::current(app.handle());
            let can_self_update = shared.info().can_self_update;
            app.manage(shared);

            // W5: scrub leftover flex-popout-* before (re)creating main.
            flex_popout_lifecycle::close_orphan_flex_popouts_at_startup(app.handle());

            // Photoshop-style splash owns cold-start feedback (no manual Dock bounce).
            splash::start_watchdog(app.handle());
            splash::inject_app_version(app.handle());
            splash::set_stage(app.handle(), "Starting…");

            // Deliver first-click events to every WKWebView even when its
            // window is inactive. Without this, macOS swallows the activation
            // click and users must double-click to add a layer/effect once
            // Preview has floated into its own OS window and stolen focus.
            // See `macos_first_mouse.rs` for the full explanation.
            #[cfg(target_os = "macos")]
            macos_first_mouse::install_accepts_first_mouse_override();

            // Custom Dock/Finder icon before the main window appears (no flash).
            macos_app_icon::reapply_on_startup(app.handle());
            file_bookmarks::activate_stored(app.handle());

            // Main window is create:false in tauri.conf — build here so we can
            // allow FlexLayout's window.open() popouts (denied by default in Tauri).
            let main_conf = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .cloned()
                .expect("main window config missing");
            // FlexLayout popouts via window.open — create Color Lab–style windows
            // (frameless + Overlay), not default decorated OS chrome.
            // FlexLayout's screen rect (screenX + layout rect) is often wrong in
            // WKWebView/Retina; clamp like Color Lab undock so the window is visible.
            let app_for_popout = app.handle().clone();
            static FLEX_POPOUT_SEQ: AtomicU64 = AtomicU64::new(1);
            let main_window =
                webview_debug::apply(WebviewWindowBuilder::from_config(app, &main_conf)?)
                    .background_color(window_background::THEME_BG)
                    .on_page_load(|window, payload| {
                        // W5: Cmd/Ctrl+R (and any main navigation) orphans portals —
                        // close flex-popout-* before the new document mounts.
                        if payload.event() == PageLoadEvent::Started {
                            flex_popout_lifecycle::close_all_flex_popouts(window.app_handle());
                        }
                        window_background::reapply_after_load(&window, payload.event());
                    })
                    .on_new_window(move |url, features| {
                        let n = FLEX_POPOUT_SEQ.fetch_add(1, Ordering::Relaxed);
                        let label = format!("flex-popout-{n}");

                        let req_pos = features.position();
                        let req_size = features.size();

                        let builder = webview_debug::apply(
                            WebviewWindowBuilder::new(
                                &app_for_popout,
                                &label,
                                tauri::WebviewUrl::External(url),
                            )
                            .window_features(features)
                            .title("Dither")
                            .resizable(true)
                            .decorations(false)
                            .min_inner_size(280.0, 200.0)
                            .background_color(window_background::THEME_BG)
                            .on_page_load(|window, payload| {
                                window_background::reapply_after_load(&window, payload.event());
                            }),
                        );
                        #[cfg(target_os = "macos")]
                        let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay);

                        match builder.build() {
                            Ok(window) => {
                                let (monitors, primary) =
                                    commands::panels::get_monitor_rects(&app_for_popout);

                                let width = req_size
                                    .map(|s| s.width.round().max(280.0) as u32)
                                    .unwrap_or(350);
                                let height = req_size
                                    .map(|s| s.height.round().max(200.0) as u32)
                                    .unwrap_or(500);

                                // Cascade each new popout so siblings are not stacked
                                // on the exact same origin (2nd/3rd float looked stuck).
                                let cascade = (n as i32).saturating_mul(32);
                                let (x, y) = match req_pos {
                                    Some(p) => (
                                        p.x.round() as i32 + cascade,
                                        p.y.round() as i32 + cascade,
                                    ),
                                    None => {
                                        // Fall back beside the main window.
                                        if let Some(main) =
                                            app_for_popout.get_webview_window("main")
                                        {
                                            if let (Ok(pos), Ok(scale)) =
                                                (main.outer_position(), main.scale_factor())
                                            {
                                                let lx = (pos.x as f64 / scale).round() as i32
                                                    + 40
                                                    + cascade;
                                                let ly = (pos.y as f64 / scale).round() as i32
                                                    + 60
                                                    + cascade;
                                                (lx, ly)
                                            } else {
                                                (80 + cascade, 80 + cascade)
                                            }
                                        } else {
                                            (80 + cascade, 80 + cascade)
                                        }
                                    }
                                };

                                let raw = commands::panels::SavedBounds {
                                    x,
                                    y,
                                    width,
                                    height,
                                };
                                // Neutral panel id — window.open features already
                                // carry the requested size; do not clamp every
                                // popout as if it were Layers.
                                let fixed = commands::panels::resolve_undock_bounds(
                                    "flex-popout",
                                    Some(raw),
                                    &monitors,
                                    primary.as_ref(),
                                );

                                let _ =
                                    window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                                        fixed.width as f64,
                                        fixed.height as f64,
                                    )));
                                let _ = window.set_position(tauri::Position::Logical(
                                    tauri::LogicalPosition::new(fixed.x as f64, fixed.y as f64),
                                ));
                                let _ = window.set_focus();

                                #[cfg(target_os = "macos")]
                                macos_title::apply_overlay_csd(&window);
                                // Popouts stay visible at creation. The patched
                                // FloatingWindow reuses a named window and polls
                                // `.closed`; it never calls show(), so a hidden
                                // popout would stay blank.
                                window_background::apply(&window);
                                NewWindowResponse::Create { window }
                            }
                            Err(err) => {
                                eprintln!("[flex-popout] window create failed: {err}");
                                NewWindowResponse::Deny
                            }
                        }
                    })
                    // Stay hidden until splash::reveal_main (boot_finished / watchdog).
                    .visible(false)
                    .build()?;

            native_menu::install(app, can_self_update)?;
            let app_handle = app.handle().clone();
            if let Ok(mut slot) = state.app_handle.lock() {
                *slot = Some(app_handle.clone());
            }

            // W7/W10: single layout.json envelope
            if let Ok(app_data_dir) = app_handle.path().app_data_dir() {
                let shell = crate::shell_layout_persistence::ShellLayoutPersistence::new(
                    app_data_dir.clone(),
                );
                if let Ok(mut slot) = state.shell_layout.lock() {
                    *slot = shell;
                }

                // Crash-recovery journal root: {app_data}/recovery/
                // Skip when DITHER_JOURNAL=0 (A/B kill switch; do not touch journal logic here).
                if crate::journal::enabled() {
                    crate::journal::set_recovery_dir(
                        &state,
                        crate::journal::recovery_subdir(&app_data_dir),
                    );
                    crate::journal::start_heartbeat(app_handle.clone());
                    crate::journal::signals::install_signal_flush(app_handle.clone());
                } else {
                    log::info!("DITHER_JOURNAL=0 — crash-recovery journal disabled");
                }

                match crate::services::ProofService::new(&app_data_dir) {
                    Ok(svc) => {
                        if let Ok(mut slot) = state.proof.lock() {
                            *slot = Some(std::sync::Arc::new(svc));
                        }
                    }
                    Err(e) => log::warn!("soft-proof catalog init failed: {e}"),
                }

                // Workspace / AppConfig (`config.json`) — FR-2 / NFR-2.
                state.config.rebind_app_data(&app_data_dir);

                // Warm pipelines + GPU family self-test (Part B) when experimental
                // flag is on. First frames stay on CPU until Pass.
                crate::gpu_selftest_host::start_if_enabled(
                    app_handle.clone(),
                    state.clone(),
                    app_data_dir.clone(),
                );
            }

            // decorations stay true so traffic lights exist; Overlay+fullSize
            // puts them on the same row as File/Edit (not a second native strip).
            #[cfg(target_os = "macos")]
            macos_title::apply_overlay_csd(&main_window);
            window_background::apply(&main_window);

            #[cfg(not(target_os = "macos"))]
            {
                let _ = main_window.set_decorations(false);
            }

            // One-shot: drop leftover PanelManager `panel_state.json` (Flex owns layout).
            if let Ok(dir) = app_handle.path().app_data_dir() {
                let legacy = dir.join("panel_state.json");
                if legacy.exists() {
                    match std::fs::remove_file(&legacy) {
                        Ok(()) => log::info!("Removed legacy panel_state.json"),
                        Err(e) => log::warn!("Failed to remove legacy panel_state.json: {e}"),
                    }
                }
            }

            let num_workers = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4);
            for _ in 0..num_workers {
                let state_clone = state.clone();
                let handle_clone = app_handle.clone();
                std::thread::spawn(move || {
                    worker::tile_worker_loop(state_clone, handle_clone);
                });
            }
            Ok(())
        })
        .register_uri_scheme_protocol("tile", |ctx, request| {
            let state = ctx.app_handle().state::<Arc<AppState>>();
            handle_tile_request(&state, request)
        })
        .invoke_handler(tauri::generate_handler![
            // Distribution channel / license / updates
            channel::commands::channel_info,
            channel::commands::entitlement,
            channel::commands::activate_license,
            channel::commands::deactivate_license,
            channel::commands::refresh_license,
            channel::commands::check_update,
            channel::commands::install_update,
            // Boot / splash
            splash::boot_finished,
            splash::boot_stage,
            // Document commands
            stop_dock_bounce,
            zoom_window,
            commands::allow_app_exit,
            commands::confirm_app_quit,
            crate::journal::commands::scan_recovery_journals,
            crate::journal::commands::recover_journal,
            crate::journal::commands::discard_recovery_journals,
            crate::journal::commands::prepare_soft_discard,
            commands::new_document,
            commands::get_document_snapshot,
            commands::list_open_documents,
            commands::set_active_document,
            commands::close_document,
            // Layer commands
            commands::add_layer,
            commands::remove_layer,
            commands::set_layer_props,
            commands::reorder_layer,
            commands::get_layer_tree,
            // Filter commands
            commands::add_filter,
            commands::update_filter,
            commands::remove_filter,
            commands::reorder_filter,
            commands::get_algorithm_schema,
            commands::list_algorithms_for_category,
            // Image / document commands
            commands::load_image,
            commands::create_document,
            commands::import_image_layer,
            commands::export_image,
            commands::export_ascii,
            commands::ascii_clipboard_text,
            commands::copy_preview_to_clipboard,
            commands::set_ascii_preview,
            commands::get_ascii_preview,
            commands::proof_list_profiles,
            commands::proof_import_profile,
            commands::proof_remove_profile,
            commands::proof_get_config,
            commands::proof_set_config,
            commands::print_export_estimate,
            commands::print_export_gamut_report,
            commands::print_export_run,
            commands::print_export_cancel,
            commands::batch_export_run,
            commands::batch_export_cancel,
            commands::save_project,
            commands::save_project_as,
            commands::share_project_copy,
            commands::open_project,
            commands::export_pattern,
            commands::import_pattern,
            commands::list_pattern_library,
            commands::save_pattern_to_library,
            commands::apply_pattern_from_library,
            commands::delete_pattern_from_library,
            commands::rename_pattern_in_library,
            commands::import_pattern_to_library,
            commands::export_pattern_from_library,
            recent_files::get_recent_files,
            recent_files::clear_recent_files,
            file_bookmarks::remember_user_file,
            macos_app_icon::list_app_icons,
            macos_app_icon::get_app_icon,
            macos_app_icon::set_app_icon,
            commands::undo::undo,
            commands::undo::redo,
            commands::undo::is_document_dirty,
            commands::is_release_build,
            commands::get_gpu_vram_status,
            commands::get_tile_cache_status,
            commands::get_document_limits,
            crate::gpu_selftest_host::gpu_compute_capability,
            crate::gpu_selftest_host::rerun_gpu_selftest,
            // Palette commands
            commands::list_palettes,
            commands::list_builtin_palettes,
            commands::import_builtin_palette,
            commands::generate_ramp_palette,
            commands::generate_harmony_palette,
            commands::auto_interpolate_would_change,
            commands::auto_interpolate_palette,
            commands::colors_to_oklab,
            commands::get_palette_oklab,
            commands::import_palette,
            commands::import_palette_pack,
            commands::add_palette,
            commands::replace_palette,
            commands::generate_palette,
            commands::remove_palette,
            commands::rename_palette,
            commands::create_palette,
            commands::export_palette,
            commands::add_color_to_palette,
            commands::update_palette_color,
            commands::remove_palette_color,
            commands::reorder_palette_color,
            commands::delete_palette,
            // Selection commands
            commands::set_selection,
            commands::get_selection,
            // Viewport commands
            commands::viewport::set_viewport,
            // Flex float-drag / dock affinity
            commands::panels::update_dock_zone,
            commands::panels::begin_float_drag,
            commands::panels::bind_float_drag_window,
            commands::panels::cancel_float_drag,
            commands::panels::complete_float_drag,
            // Main-thread slider haptics (plugin perform is async / off-thread)
            commands::perform_slider_haptic,
            // FlexLayout commands
            // W7/W10: single layout.json envelope
            commands::flexlayout::load_shell_layout,
            commands::flexlayout::save_shell_layout,
            commands::flexlayout::layout_flushed,
            // Workspace / AppConfig
            commands::get_app_config,
            commands::get_ui_visibility,
            commands::set_workspace,
            commands::set_tiling_advanced,
            commands::resolve_workspace_prompt,
            commands::note_workspace_prompt_shown,
            commands::evaluate_workspace_hint,
            commands::resolve_workspace_hint,
            commands::note_tile_export,
            // Gamedev context / seamless chips (F1)
            commands::get_gamedev_context,
            commands::set_gamedev_context,
            commands::get_gamedev_chips,
            commands::refresh_gamedev_chips,
            commands::gamedev_chip_action,
            commands::collect_gamedev_frame_set,
            commands::apply_gamedev_frame_set,
            // DITHER_PROFILE (time-testing.md) — no-ops when env unset
            dither_profile_host::dither_profile_enabled,
            dither_profile_host::dither_profile_begin,
            dither_profile_host::dither_profile_mark,
            dither_profile_host::dither_profile_active,
            // DITHER_TRACE (lost-tiles generation trace) — no-ops when env unset
            tile_gen_trace_host::tile_gen_trace_enabled,
            tile_gen_trace_host::tile_gen_trace_fe_event,
            tile_gen_trace_host::tile_gen_trace_begin_run,
            tile_gen_trace_host::tile_gen_trace_stress_param,
            tile_gen_trace_host::tile_gen_trace_busy_snapshot,
            tile_gen_trace_host::tile_gen_trace_inject_enabled,
            tile_gen_trace_host::tile_gen_trace_inject_spin_enabled,
            tile_gen_trace_host::tile_gen_trace_spin_snapshot,
            tile_gen_trace_host::tile_gen_trace_layer_gen,
            tile_gen_trace_host::tile_gen_trace_cache_probe,
            tile_gen_trace_host::tile_gen_trace_cold_cache,
            tile_gen_trace_host::tile_gen_trace_viewport_snapshot,
            tile_gen_trace_host::tile_gen_trace_set_compute_path,
            tile_gen_trace_host::tile_gen_trace_get_compute_path,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    // Run the application with event handling for exit/cleanup.
    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = &event {
            let gate = app_handle.state::<Arc<commands::QuitGuard>>();
            if !gate.allow_exit.load(Ordering::SeqCst) {
                api.prevent_exit();
                let _ = app_handle.emit("app-quit-requested", ());
            }
        }
    });
}

#[tauri::command]
fn stop_dock_bounce(app: tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    macos_dock_bounce::stop(&app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// macOS titlebar double-click / green-button equivalent: AppKit `zoom:` (fit/restore).
#[tauri::command]
fn zoom_window(window: tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    macos_title::perform_zoom(&window);
    #[cfg(not(target_os = "macos"))]
    {
        // Windows/Linux: toggle maximize.
        if window.is_maximized().unwrap_or(false) {
            let _ = window.unmaximize();
        } else {
            let _ = window.maximize();
        }
    }
}

/// Build an HTTP response with CORS headers allowing any origin.
/// Required because in dev mode the webview origin is http://localhost:5173
/// and the browser enforces CORS on custom protocol fetches.
/// `tile_gen` is additive `doc_gen.layer_gen.content_gen` for FE max-gen.
fn tile_response(
    status: u16,
    content_type: &str,
    body: Vec<u8>,
    generation: Option<u64>,
    tile_gen: Option<&str>,
    extra: &[(&str, &str)],
) -> http::Response<Vec<u8>> {
    let mut builder = http::Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, content_type)
        .header(http::header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(
            http::header::CACHE_CONTROL,
            "no-store, no-cache, must-revalidate",
        )
        .header(http::header::PRAGMA, "no-cache");
    if let Some(gen) = generation {
        builder = builder.header("X-Tile-Generation", gen.to_string());
    }
    if let Some(tg) = tile_gen {
        builder = builder.header("X-Tile-Gen", tg);
    }
    for (name, value) in extra {
        builder = builder.header(*name, *value);
    }
    builder.body(body).unwrap()
}

/// Handle a tile:// protocol request.
///
/// Returns:
/// - 200 + RGBA8 if cached and clean, dirty-stale, or pyramid fallback
/// - 202 + empty body if nothing to show (schedules Immediate)
/// - 400 if URL is malformed
/// - 404 if doc/layer/coord is invalid
fn handle_tile_request(
    state: &AppState,
    request: http::Request<Vec<u8>>,
) -> http::Response<Vec<u8>> {
    // 1. Parse the URL
    let uri = request.uri().to_string();
    let parsed = match parse_tile_url(&uri) {
        Ok(p) => p,
        Err(e) => {
            log::warn!("tile:// parse error for {uri}: {e}");
            let msg = format!("400 Bad Request: {}", e);
            return tile_response(400, "text/plain", msg.into_bytes(), None, None, &[]);
        }
    };

    // 2. Validate document session (never substitute the active tab)
    let session = match state.session(parsed.doc_id) {
        Ok(s) => s,
        Err(_) => {
            log::warn!("tile:// document {} not found (uri={uri})", parsed.doc_id);
            let msg = format!("404 Not Found: document {} not found", parsed.doc_id);
            return tile_response(404, "text/plain", msg.into_bytes(), None, None, &[]);
        }
    };
    let snapshot = session.document_handle.snapshot();

    // 3. Validate layer
    let layer_id = match parsed.layer {
        LayerTarget::Id(id) => {
            if !layer_exists(&snapshot.root, id) {
                let msg = format!("404 Not Found: layer {} not found", id);
                return tile_response(404, "text/plain", msg.into_bytes(), None, None, &[]);
            }
            id
        }
        LayerTarget::Composite => {
            // Composite uses layer 0 as a sentinel; always valid if doc exists
            0
        }
    };

    // 4. Validate coordinate bounds
    let doc_width = snapshot.width;
    let doc_height = snapshot.height;
    let scale = 1u32.checked_shl(parsed.level as u32).unwrap_or(u32::MAX);
    let tile_size_at_level = TILE_SIZE.saturating_mul(scale);
    let grid_cols = doc_width.div_ceil(tile_size_at_level);
    let grid_rows = doc_height.div_ceil(tile_size_at_level);

    if parsed.x >= grid_cols || parsed.y >= grid_rows {
        let msg = format!(
            "404 Not Found: tile coordinate ({}, {}) out of bounds for grid {}x{} at level {}",
            parsed.x, parsed.y, grid_cols, grid_rows, parsed.level
        );
        return tile_response(404, "text/plain", msg.into_bytes(), None, None, &[]);
    }

    // 5. Build TileKey and check cache. Ready = !dirty && generation >= content_gen.
    let key = TileKey {
        doc: parsed.doc_id,
        layer: layer_id,
        coord: TileCoord {
            level: parsed.level,
            x: parsed.x,
            y: parsed.y,
        },
        stage: parsed.stage,
    };

    let doc_gen = snapshot.generations.document_gen.load(Ordering::Acquire);
    let content_gen = snapshot.generations.current_content_gen();
    let (serve_vp_hash, serve_level) = {
        let vp = state.ui.viewport.lock().unwrap();
        let (h, _, _, _, _) = tile_gen_trace::vp_hash_from_coords(vp.level, &vp.visible_tiles);
        (h, vp.level)
    };
    if tile_gen_trace::enabled() {
        tile_gen_trace::emit(
            "tile_serve_request",
            Some(layer_id),
            Some(doc_gen),
            Some(snapshot.generations.get_layer_gen(layer_id)),
            Some(tile_gen_trace::tile(parsed.level, parsed.x, parsed.y)),
            None,
            serde_json::json!({
                "stage": format!("{:?}", parsed.stage),
                // Requested generation is not in the URL today.
                "requested_gen": "not_in_url",
                "requested_level": parsed.level,
                "viewport_level": serve_level,
                "vp_hash": serve_vp_hash,
            }),
        );
    }
    let proof_cfg_hash = tile_serve::preview_config_hash(&snapshot.soft_proof);
    let proof_xform = if snapshot.soft_proof.enabled {
        state
            .proof
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .and_then(|svc| svc.transform_for(&snapshot.soft_proof).ok().flatten())
    } else {
        None
    };
    let served = tile_serve::resolve_preview_tile_proofed(
        &state.tiles.tile_cache,
        key,
        content_gen,
        proof_xform.as_ref(),
        proof_cfg_hash,
    );
    let ready = matches!(served, tile_serve::PreviewServe::Fresh { .. });
    if !ready {
        let layer_gen = snapshot.generations.get_layer_gen(layer_id);
        let task = RecomputeTask {
            key,
            generation: doc_gen,
            layer_generation: layer_gen,
            priority: Priority::Immediate,
        };
        state.tiles.scheduler.enqueue_dedup(task);
        state.worker_wake.notify_one();
    }

    let pending_info = matches!(served, tile_serve::PreviewServe::Pending)
        .then(|| pending_tiles::classify_pending(state, key));

    let (status, served_gen, kind) = match &served {
        tile_serve::PreviewServe::Fresh { generation, .. } => (200u16, Some(*generation), "fresh"),
        tile_serve::PreviewServe::Stale { generation, .. } => (200, Some(*generation), "stale"),
        tile_serve::PreviewServe::PyramidFallback { .. } => (200, None, "pyramid"),
        tile_serve::PreviewServe::Pending => (202, None, "pending"),
    };
    if tile_gen_trace::enabled() {
        let mut details = serde_json::json!({
            "status": status,
            "kind": kind,
            "live_gen": doc_gen,
            "served_gen": served_gen,
            "requested_level": parsed.level,
            "viewport_level": serve_level,
            "vp_hash": serve_vp_hash,
            "source_id": ed_progress::source_id_cpu_ed(),
        });
        if let Some(ref info) = pending_info {
            details["pending_reason"] = serde_json::json!(info.pending_reason);
            if let Some(ref dep) = info.missing_dep {
                details["missing_dep"] = serde_json::json!({
                    "stage": dep.stage,
                    "level": dep.level,
                    "x": dep.x,
                    "y": dep.y,
                    "layer": dep.layer,
                });
            }
        }
        tile_gen_trace::emit(
            "tile_serve_response",
            Some(layer_id),
            Some(doc_gen),
            Some(snapshot.generations.get_layer_gen(layer_id)),
            Some(tile_gen_trace::tile(parsed.level, parsed.x, parsed.y)),
            served_gen,
            details,
        );
    }

    let layer_gen = snapshot.generations.get_layer_gen(layer_id);
    // Additive: doc_gen.layer_gen.content_gen (third part is FE maxKnown / safety).
    let gen_hdr_owned = |stamp: u64| format!("{doc_gen}.{layer_gen}.{stamp}");
    match served {
        tile_serve::PreviewServe::Fresh { rgba8, generation } => {
            let tg = gen_hdr_owned(generation);
            tile_response(
                200,
                "application/octet-stream",
                rgba8,
                Some(generation),
                Some(tg.as_str()),
                &[
                    ("X-Tile-Quality", "fresh"),
                    ("X-Tile-Source", ed_progress::source_id_cpu_ed()),
                ],
            )
        }
        tile_serve::PreviewServe::Stale { rgba8, generation } => {
            // Stamp the *body* generation (not live content_gen). Forging the
            // live epoch made FE treat early dirty Composite as caught-up —
            // worst on x=0 while the ED strip owner is still computing.
            let tg = gen_hdr_owned(generation);
            tile_response(
                200,
                "application/octet-stream",
                rgba8,
                Some(generation),
                Some(tg.as_str()),
                &[
                    ("X-Dither-Tile-Stale", "1"),
                    ("X-Tile-Quality", "stale"),
                    ("X-Tile-Source", ed_progress::source_id_cpu_ed()),
                ],
            )
        }
        tile_serve::PreviewServe::PyramidFallback { rgba8 } => {
            let tg = gen_hdr_owned(doc_gen);
            tile_response(
                200,
                "application/octet-stream",
                rgba8,
                Some(doc_gen),
                Some(tg.as_str()),
                &[
                    ("X-Dither-Tile-Fallback", "pyramid"),
                    ("X-Tile-Quality", "upsample"),
                    ("X-Tile-Source", ed_progress::source_id_cpu_ed()),
                ],
            )
        }
        tile_serve::PreviewServe::Pending => {
            pending_tiles::register(parsed.doc_id, parsed.level, parsed.x, parsed.y, content_gen);
            let info = pending_info.unwrap_or(pending_tiles::PendingReasonInfo {
                pending_reason: "queued",
                missing_dep: None,
            });
            let reason = info.pending_reason;
            let dep_hdr = info
                .missing_dep
                .as_ref()
                .map(|dep| format!("{}/{}/{}/{}", dep.stage, dep.level, dep.x, dep.y));
            let tg = gen_hdr_owned(content_gen);
            let mut pairs: Vec<(&str, &str)> = vec![
                ("X-Tile-Pending-Reason", reason),
                ("X-Tile-Source", ed_progress::source_id_cpu_ed()),
                // Expected target quality once ready is fresh; FE uses content_gen to wait.
                ("X-Tile-Quality", "fresh"),
            ];
            if let Some(ref d) = dep_hdr {
                pairs.push(("X-Tile-Missing-Dep", d.as_str()));
            }
            tile_response(
                202,
                "application/octet-stream",
                Vec::new(),
                Some(content_gen),
                Some(tg.as_str()),
                &pairs,
            )
        }
    }
}

/// Check if a layer with the given ID exists in the document tree.
fn layer_exists(nodes: &[LayerNode], layer_id: u32) -> bool {
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) => {
                if layer.id.0 == layer_id {
                    return true;
                }
            }
            LayerNode::Group(group) => {
                if group.id.0 == layer_id {
                    return true;
                }
                if layer_exists(&group.children, layer_id) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn stub_compiles() {
        assert!(true);
    }
}
