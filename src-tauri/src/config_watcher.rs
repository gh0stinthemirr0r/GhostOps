use notify::{Watcher, RecursiveMode, Event, EventKind};
use std::path::PathBuf;
use std::sync::Arc;
use parking_lot::RwLock;
use tokio::sync::mpsc;
use crate::GhostConfig;

pub struct ConfigWatcher {
    _watcher: notify::RecommendedWatcher,
}

impl ConfigWatcher {
    pub fn new(
        config_path: PathBuf,
        _config: Arc<RwLock<GhostConfig>>,
        change_tx: mpsc::UnboundedSender<GhostConfig>,
    ) -> anyhow::Result<Self> {
        let path_clone = config_path.clone();

        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                if matches!(event.kind, EventKind::Modify(_)) {
                    tracing::info!("Config file changed, reloading...");
                    match Self::load_config(&path_clone) {
                        Ok(new_config) => {
                            let _ = change_tx.send(new_config);
                        }
                        Err(e) => {
                            tracing::error!("Config reload failed: {e}");
                        }
                    }
                }
            }
        })?;

        watcher.watch(&config_path, RecursiveMode::NonRecursive)?;

        Ok(Self { _watcher: watcher })
    }

    fn load_config(path: &PathBuf) -> anyhow::Result<GhostConfig> {
        let content = std::fs::read_to_string(path)?;
        let config: GhostConfig = toml::from_str(&content)?;
        Ok(config)
    }
}
