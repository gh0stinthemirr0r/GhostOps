use tauri::{
    AppHandle, Manager,
    menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem},
    tray::TrayIconBuilder,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use crate::{GhostEngine, GhostEvent};

pub fn setup_tray(app: &AppHandle, engine: Arc<GhostEngine>) -> tauri::Result<()> {
    let show = MenuItemBuilder::with_id("show", "Open Dashboard").build(app)?;
    let pause = MenuItemBuilder::with_id("toggle_collection", "Pause Collection").build(app)?;
    let separator1 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit GhostOps").build(app)?;

    let cpu_stat = MenuItemBuilder::with_id("stat_cpu", "CPU: ---%").enabled(false).build(app)?;
    let mem_stat = MenuItemBuilder::with_id("stat_mem", "MEM: ---%").enabled(false).build(app)?;
    let gpu_stat = MenuItemBuilder::with_id("stat_gpu", "GPU: ---%").enabled(false).build(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[&cpu_stat, &mem_stat, &gpu_stat])
        .item(&separator1)
        .items(&[&show, &pause])
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&quit)
        .build()?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("GhostOps — Monitoring Active")
        .show_menu_on_left_click(false);

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let engine_for_menu = engine.clone();
    let pause_item_for_menu = pause.clone();

    let tray = builder
        .on_menu_event(move |app, event| {
            match event.id().as_ref() {
                "show" => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.unminimize();
                        let _ = window.set_focus();
                    }
                }
                "toggle_collection" => {
                    let was_paused = engine_for_menu.paused.fetch_xor(true, Ordering::Relaxed);
                    let now_paused = !was_paused;
                    let label = if now_paused { "Resume Collection" } else { "Pause Collection" };
                    let _ = pause_item_for_menu.set_text(label);
                    tracing::info!("Collection paused={now_paused} via tray");
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            use tauri::tray::TrayIconEvent;
            if let TrayIconEvent::Click { button, .. } = &event {
                if matches!(button, tauri::tray::MouseButton::Left) {
                    let app = tray.app_handle();
                    if let Some(window) = app.get_webview_window("main") {
                        if window.is_visible().unwrap_or(false) {
                            let _ = window.hide();
                        } else {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                }
            }
        })
        .build(app)?;

    // Live tray stats updater (throttled to every 2 seconds)
    let mut rx = engine.event_tx.subscribe();
    let config = engine.config.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_update = std::time::Instant::now() - std::time::Duration::from_secs(5);
        loop {
            match rx.recv().await {
                Ok(GhostEvent::SnapshotReady(snap)) => {
                    if !config.read().tray_show_stats || last_update.elapsed().as_secs() < 2 {
                        continue;
                    }
                    last_update = std::time::Instant::now();
                    let cpu = snap.cpu_metrics.global_usage_percent;
                    let mem = snap.memory.usage_percent;
                    let _ = cpu_stat.set_text(format!("CPU: {cpu:.1}%"));
                    let _ = mem_stat.set_text(format!("MEM: {mem:.1}%"));
                    if let Some(gpu) = snap.gpu_metrics.first() {
                        let _ = gpu_stat.set_text(format!("GPU: {:.1}%", gpu.gpu_usage_percent));
                        let _ = tray.set_tooltip(Some(format!(
                            "GhostOps — CPU {cpu:.0}% | MEM {mem:.0}% | GPU {:.0}%",
                            gpu.gpu_usage_percent
                        )));
                    } else {
                        let _ = gpu_stat.set_text("GPU: N/A");
                        let _ = tray.set_tooltip(Some(format!(
                            "GhostOps — CPU {cpu:.0}% | MEM {mem:.0}%"
                        )));
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    Ok(())
}
