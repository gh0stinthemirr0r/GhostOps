use crate::*;
use std::fs;
use std::io::Read;
use std::path::Path;

use chrono::Utc;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Name of the directory inside a .ghostpak archive that holds the payload.
const DB_FILENAME: &str = "ghostops.db";
const MANIFEST_FILENAME: &str = "manifest.json";
const GHOSTPAK_EXTENSION: &str = "ghostpak";

/// Current application version baked into every manifest.
const GHOSTOPS_VERSION: &str = env!("CARGO_PKG_VERSION");

// ---------------------------------------------------------------------------
// BackupManager
// ---------------------------------------------------------------------------

pub struct BackupManager {
    backup_dir: String,
    status: std::sync::Arc<parking_lot::RwLock<BackupJobStatus>>,
    job_mutex: parking_lot::Mutex<()>,
}

impl BackupManager {
    /// Create a new `BackupManager` that stores archives under `backup_dir`.
    pub fn new(backup_dir: String) -> Self {
        Self {
            backup_dir,
            status: std::sync::Arc::new(parking_lot::RwLock::new(BackupJobStatus {
                running: false,
                progress: None,
                last_backup: None,
            })),
            job_mutex: parking_lot::Mutex::new(()),
        }
    }

    // -- status ------------------------------------------------------------

    /// Return a snapshot of the current backup job status.
    pub fn get_status(&self) -> BackupJobStatus {
        self.status.read().clone()
    }

    // -- create ------------------------------------------------------------

    /// Create a full `.ghostpak` backup of the SQLite database at `db_path`.
    ///
    /// The archive is a plain directory named `<id>.ghostpak` that contains:
    ///   - `ghostops.db`   -- a consistent online SQLite backup of the database
    ///   - `manifest.json` -- metadata about the backup
    pub fn create_backup(&self, db_path: &str) -> anyhow::Result<BackupManifest> {
        let _guard = self
            .job_mutex
            .try_lock()
            .ok_or_else(|| anyhow::anyhow!("A backup or restore job is already running"))?;

        // Mark job as running.
        {
            let mut s = self.status.write();
            s.running = true;
            s.progress = Some(0.0);
        }

        let result = self.create_backup_inner(db_path);

        // Always clear the running flag.
        {
            let mut s = self.status.write();
            s.running = false;
            match result {
                Ok(ref manifest) => {
                    s.progress = Some(100.0);
                    s.last_backup = Some(manifest.clone());
                }
                Err(_) => {
                    s.progress = None;
                }
            }
        }

        result
    }

    fn create_backup_inner(&self, db_path: &str) -> anyhow::Result<BackupManifest> {
        let src_path = Path::new(db_path);
        if !src_path.exists() {
            anyhow::bail!("Source database does not exist: {}", db_path);
        }

        // Ensure the backup directory exists.
        let backup_root = Path::new(&self.backup_dir);
        fs::create_dir_all(backup_root)?;

        let backup_id = Uuid::new_v4().to_string();

        // 1. Use SQLite's online backup API so WAL frames are captured consistently.
        let temp_dir = backup_root.join(format!(".tmp-{backup_id}"));
        fs::create_dir_all(&temp_dir)?;
        let temp_db = temp_dir.join(DB_FILENAME);
        {
            let src_conn = rusqlite::Connection::open_with_flags(
                src_path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?;
            let _ = src_conn.busy_timeout(std::time::Duration::from_secs(5));
            let mut dst_conn = rusqlite::Connection::open(&temp_db)?;
            let backup = rusqlite::backup::Backup::new(&src_conn, &mut dst_conn)?;
            backup.run_to_completion(100, std::time::Duration::from_millis(10), None)?;
        }

        self.update_progress(20.0);

        // 2. Compute SHA-256 of the copied database.
        let checksum = sha256_file(&temp_db)?;

        self.update_progress(40.0);

        // 3. Derive size + record counts by querying the copy.
        let db_size_bytes = fs::metadata(&temp_db)?.len();
        let (snapshot_count, named_snapshot_count, sensor_reading_count, alert_count, benchmark_count, config_included, corrections_included) =
            query_db_counts(&temp_db)?;

        self.update_progress(60.0);

        // 4. Build the manifest.
        let host = hostname::get()
            .map(|h| h.to_string_lossy().to_string())
            .unwrap_or_else(|_| "unknown".into());

        let archive_name = format!("{backup_id}.{GHOSTPAK_EXTENSION}");
        let archive_path = backup_root.join(&archive_name);

        let manifest = BackupManifest {
            id: backup_id.clone(),
            created_at: Utc::now(),
            ghostops_version: GHOSTOPS_VERSION.to_string(),
            hostname: host,
            db_size_bytes,
            snapshot_count,
            named_snapshot_count,
            sensor_reading_count,
            alert_count,
            benchmark_count,
            config_included,
            corrections_included,
            archive_path: archive_path.to_string_lossy().to_string(),
            checksum_sha256: checksum,
        };

        self.update_progress(80.0);

        // 5. Create the .ghostpak directory with db + manifest.
        fs::create_dir_all(&archive_path)?;

        // Move the temp db into the archive directory.
        let final_db = archive_path.join(DB_FILENAME);
        fs::rename(&temp_db, &final_db)?;

        // Write manifest JSON.
        let manifest_json = serde_json::to_string_pretty(&manifest)?;
        fs::write(archive_path.join(MANIFEST_FILENAME), manifest_json)?;

        // Clean up temp dir.
        let _ = fs::remove_dir_all(&temp_dir);

        self.update_progress(100.0);

        tracing::info!(
            "Backup created: {} ({} bytes, {} snapshots)",
            archive_name,
            db_size_bytes,
            snapshot_count
        );

        Ok(manifest)
    }

    // -- list --------------------------------------------------------------

    /// Scan `backup_dir` for `.ghostpak` archives and return their manifests,
    /// sorted by creation date (newest first).
    pub fn list_backups(&self) -> anyhow::Result<Vec<BackupManifest>> {
        let backup_root = Path::new(&self.backup_dir);
        if !backup_root.exists() {
            return Ok(Vec::new());
        }

        let mut manifests: Vec<BackupManifest> = Vec::new();

        for entry in fs::read_dir(backup_root)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = match path.file_name().and_then(|n| n.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };
            if !name.ends_with(&format!(".{GHOSTPAK_EXTENSION}")) {
                continue;
            }

            let manifest_path = path.join(MANIFEST_FILENAME);
            if !manifest_path.exists() {
                tracing::warn!("Skipping archive without manifest: {}", name);
                continue;
            }

            match fs::read_to_string(&manifest_path) {
                Ok(json) => match serde_json::from_str::<BackupManifest>(&json) {
                    Ok(m) => manifests.push(m),
                    Err(e) => {
                        tracing::warn!("Failed to parse manifest in {}: {}", name, e);
                    }
                },
                Err(e) => {
                    tracing::warn!("Failed to read manifest in {}: {}", name, e);
                }
            }
        }

        // Newest first.
        manifests.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        Ok(manifests)
    }

    // -- delete ------------------------------------------------------------

    /// Validate that `filename` is a single safe `<name>.ghostpak` entry inside `self.backup_dir`.
    fn resolve_backup_filename(&self, filename: &str) -> anyhow::Result<std::path::PathBuf> {
        use std::path::Component;

        let rel = Path::new(filename);
        let mut components = rel.components();
        let Some(Component::Normal(name)) = components.next() else {
            anyhow::bail!("Invalid backup filename: '{}'", filename);
        };
        if components.next().is_some() {
            anyhow::bail!("Path traversal is not permitted in backup filename: '{}'", filename);
        }
        let name_str = name
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Invalid UTF-8 backup filename"))?;
        if !name_str.ends_with(&format!(".{GHOSTPAK_EXTENSION}")) {
            anyhow::bail!("Refusing to access '{}': not a .ghostpak archive", filename);
        }

        let backup_root = fs::canonicalize(&self.backup_dir)
            .map_err(|_| anyhow::anyhow!("Backup directory does not exist"))?;
        let candidate = backup_root.join(name);
        let canonical = fs::canonicalize(&candidate)
            .map_err(|_| anyhow::anyhow!("Backup archive not found: {}", filename))?;
        if !canonical.starts_with(&backup_root) {
            anyhow::bail!("Backup path escapes backup directory: '{}'", filename);
        }
        Ok(canonical)
    }

    /// Resolve a restore source (either `<id>.ghostpak` filename or a path strictly inside `self.backup_dir`).
    fn resolve_restore_source(&self, source_path: &str) -> anyhow::Result<std::path::PathBuf> {
        let candidate = Path::new(source_path);
        if candidate.components().count() == 1 {
            return self.resolve_backup_filename(source_path);
        }
        let backup_root = fs::canonicalize(&self.backup_dir)
            .map_err(|_| anyhow::anyhow!("Backup directory does not exist"))?;
        let canonical = fs::canonicalize(candidate)
            .map_err(|_| anyhow::anyhow!("Backup archive not found: {}", source_path))?;
        if !canonical.starts_with(&backup_root) {
            anyhow::bail!(
                "Refusing to restore from outside backup directory: {}",
                source_path
            );
        }
        let name = canonical
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if !name.ends_with(&format!(".{GHOSTPAK_EXTENSION}")) {
            anyhow::bail!("Invalid backup archive (expected .ghostpak): {}", source_path);
        }
        Ok(canonical)
    }

    /// Remove a `.ghostpak` archive by its filename (e.g. `<uuid>.ghostpak`).
    pub fn delete_backup(&self, filename: &str) -> anyhow::Result<()> {
        let archive_path = self.resolve_backup_filename(filename)?;
        fs::remove_dir_all(&archive_path)?;
        tracing::info!("Deleted backup: {}", filename);
        Ok(())
    }

    // -- restore -----------------------------------------------------------

    /// Restore a database from a `.ghostpak` archive located inside `backup_dir`.
    pub fn restore_backup(
        &self,
        options: &RestoreOptions,
        target_db_path: &str,
    ) -> anyhow::Result<()> {
        let _guard = self
            .job_mutex
            .try_lock()
            .ok_or_else(|| anyhow::anyhow!("A backup or restore job is already running"))?;

        let source = self.resolve_restore_source(&options.source_path)?;

        // Read and validate the manifest.
        let manifest_path = source.join(MANIFEST_FILENAME);
        if !manifest_path.exists() {
            anyhow::bail!(
                "Invalid archive (missing manifest): {}",
                options.source_path
            );
        }
        let manifest_json = fs::read_to_string(&manifest_path)?;
        let manifest: BackupManifest = serde_json::from_str(&manifest_json)?;

        // Locate the database inside the archive.
        let archived_db = source.join(DB_FILENAME);
        if !archived_db.exists() {
            anyhow::bail!(
                "Invalid archive (missing database): {}",
                options.source_path
            );
        }

        // Verify checksum.
        let checksum = sha256_file(&archived_db)?;
        if checksum != manifest.checksum_sha256 {
            anyhow::bail!(
                "Checksum mismatch: expected {} but got {}. The archive may be corrupted.",
                manifest.checksum_sha256,
                checksum
            );
        }

        match options.merge_mode {
            MergeMode::Replace => {
                if let Some(parent) = Path::new(target_db_path).parent() {
                    fs::create_dir_all(parent)?;
                }

                // Use SQLite's online backup API to replace the live database safely
                // without leaving orphaned -wal/-shm frames out of sync.
                let src_conn = rusqlite::Connection::open_with_flags(
                    &archived_db,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )?;
                let mut dst_conn = rusqlite::Connection::open(target_db_path)?;
                let _ = dst_conn.busy_timeout(std::time::Duration::from_secs(5));
                let backup = rusqlite::backup::Backup::new(&src_conn, &mut dst_conn)?;
                backup.run_to_completion(100, std::time::Duration::from_millis(10), None)?;

                tracing::info!(
                    "Restored database from backup {} (Replace mode) -> {}",
                    manifest.id,
                    target_db_path
                );
            }
            MergeMode::Merge => {
                // Merge mode is not yet implemented. Return an informative error.
                anyhow::bail!(
                    "MergeMode::Merge is not yet implemented. Use MergeMode::Replace."
                );
            }
        }

        Ok(())
    }

    // -- helpers -----------------------------------------------------------

    fn update_progress(&self, progress: f32) {
        let mut s = self.status.write();
        s.progress = Some(progress);
    }
}

// ---------------------------------------------------------------------------
// Free helper functions
// ---------------------------------------------------------------------------

/// Compute the SHA-256 hex digest of a file.
fn sha256_file(path: &Path) -> anyhow::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    let hash = hasher.finalize();
    Ok(hex::encode(hash))
}

/// Open the copied SQLite database and pull basic record counts.
///
/// Returns `(snapshot_count, named_snapshot_count, sensor_reading_count,
///           alert_count, benchmark_count, config_included, corrections_included)`.
fn query_db_counts(
    db_path: &Path,
) -> anyhow::Result<(u64, u32, u64, u32, u32, bool, bool)> {
    let conn = rusqlite::Connection::open(db_path)?;

    let snapshot_count = count_table(&conn, "snapshots").unwrap_or(0);
    let named_snapshot_count = count_table(&conn, "named_snapshots").unwrap_or(0) as u32;
    let sensor_reading_count = count_table(&conn, "sensor_log").unwrap_or(0);
    let alert_count = count_table(&conn, "alerts").unwrap_or(0) as u32;
    let benchmark_count = count_table(&conn, "benchmark_results").unwrap_or(0) as u32;

    let config_included = table_has_rows(&conn, "config");
    let corrections_included = table_has_rows(&conn, "sensor_corrections");

    Ok((
        snapshot_count,
        named_snapshot_count,
        sensor_reading_count,
        alert_count,
        benchmark_count,
        config_included,
        corrections_included,
    ))
}

/// Return the row count for `table_name`, or 0 if the table does not exist.
fn count_table(conn: &rusqlite::Connection, table_name: &str) -> anyhow::Result<u64> {
    // Validate the table name to prevent SQL injection (only allow alphanumeric + underscores).
    if !table_name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        anyhow::bail!("Invalid table name: {}", table_name);
    }
    let query = format!("SELECT COUNT(*) FROM {table_name}");
    let count: u64 = conn
        .query_row(&query, [], |row| row.get(0))
        .unwrap_or(0);
    Ok(count)
}

/// Return `true` if `table_name` exists **and** has at least one row.
fn table_has_rows(conn: &rusqlite::Connection, table_name: &str) -> bool {
    if !table_name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return false;
    }
    let query = format!(
        "SELECT EXISTS(SELECT 1 FROM {table_name} LIMIT 1)"
    );
    conn.query_row(&query, [], |row| row.get::<_, bool>(0))
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Helper: create a minimal SQLite database for testing.
    fn create_test_db(path: &Path) {
        let conn = rusqlite::Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS snapshots (id INTEGER PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS named_snapshots (id INTEGER PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS sensor_readings (id INTEGER PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS alerts (id INTEGER PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS benchmarks (id INTEGER PRIMARY KEY);
             INSERT INTO snapshots (id) VALUES (1);
             INSERT INTO snapshots (id) VALUES (2);",
        )
        .unwrap();
    }

    #[test]
    fn test_create_and_list_backup() {
        let tmp = std::env::temp_dir().join("ghostops_backup_test_create");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let db_path = tmp.join("test.db");
        create_test_db(&db_path);

        let backup_dir = tmp.join("backups");
        let manager = BackupManager::new(backup_dir.to_string_lossy().to_string());

        // Create a backup.
        let manifest = manager
            .create_backup(db_path.to_str().unwrap())
            .expect("create_backup should succeed");

        assert_eq!(manifest.snapshot_count, 2);
        assert!(!manifest.checksum_sha256.is_empty());
        assert!(Path::new(&manifest.archive_path).exists());

        // List backups.
        let list = manager.list_backups().expect("list_backups should succeed");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, manifest.id);

        // Status should reflect last backup.
        let status = manager.get_status();
        assert!(!status.running);
        assert!(status.last_backup.is_some());

        // Clean up.
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_delete_backup() {
        let tmp = std::env::temp_dir().join("ghostops_backup_test_delete");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let db_path = tmp.join("test.db");
        create_test_db(&db_path);

        let backup_dir = tmp.join("backups");
        let manager = BackupManager::new(backup_dir.to_string_lossy().to_string());

        let manifest = manager
            .create_backup(db_path.to_str().unwrap())
            .unwrap();

        let filename = format!("{}.{}", manifest.id, GHOSTPAK_EXTENSION);
        manager.delete_backup(&filename).expect("delete should succeed");

        let list = manager.list_backups().unwrap();
        assert!(list.is_empty());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_restore_backup_replace() {
        let tmp = std::env::temp_dir().join("ghostops_backup_test_restore");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let db_path = tmp.join("test.db");
        create_test_db(&db_path);

        let backup_dir = tmp.join("backups");
        let manager = BackupManager::new(backup_dir.to_string_lossy().to_string());

        let manifest = manager
            .create_backup(db_path.to_str().unwrap())
            .unwrap();

        // Wipe the original database.
        let restore_target = tmp.join("restored.db");

        let options = RestoreOptions {
            source_path: manifest.archive_path.clone(),
            merge_mode: MergeMode::Replace,
            restore_config: true,
            restore_corrections: true,
            restore_alert_rules: true,
        };

        manager
            .restore_backup(&options, restore_target.to_str().unwrap())
            .expect("restore should succeed");

        assert!(restore_target.exists());

        // Verify the restored DB has the same data.
        let conn = rusqlite::Connection::open(&restore_target).unwrap();
        let count: u64 = conn
            .query_row("SELECT COUNT(*) FROM snapshots", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_path_traversal_rejected() {
        let tmp = std::env::temp_dir().join("ghostops_backup_test_traversal");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let backup_dir = tmp.join("backups");
        fs::create_dir_all(&backup_dir).unwrap();

        let manager = BackupManager::new(backup_dir.to_string_lossy().to_string());
        assert!(manager.resolve_backup_filename("../escape.ghostpak").is_err());
        assert!(manager.resolve_backup_filename("sub/escape.ghostpak").is_err());
        assert!(manager.resolve_backup_filename("not_a_pak.txt").is_err());
        assert!(manager.resolve_restore_source("../escape.ghostpak").is_err());

        let outside = tmp.join("outside.ghostpak");
        fs::write(&outside, b"bad").unwrap();
        assert!(manager
            .resolve_restore_source(outside.to_str().unwrap())
            .is_err());

        let _ = fs::remove_dir_all(&tmp);
    }
}
