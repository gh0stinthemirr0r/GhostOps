// tls/mod.rs — TLS certificate management and HTTPS configuration
use crate::TlsConfig;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use tracing::{info, warn};

pub struct TlsProvider {
    config: TlsConfig,
}

impl TlsProvider {
    pub fn new(config: TlsConfig) -> Self {
        Self { config }
    }

    /// Generate a self-signed certificate and private key.
    /// Writes PEM files to the data directory.
    /// Returns (cert_path, key_path)
    #[cfg(feature = "fleet")]
    pub fn generate_self_signed(
        &mut self,
        hostname: &str,
        data_dir: &str,
    ) -> Result<(String, String)> {
        use rcgen::{CertificateParams, DnType, DnValue, KeyPair, SanType};

        info!("TLS: Generating self-signed certificate for {hostname}");

        let mut san_names: Vec<String> = vec![hostname.to_string()];
        san_names.extend(self.config.san_entries.clone());

        let mut params = CertificateParams::new(san_names.clone())
            .context("Failed to create certificate params")?;

        // Add IP SANs
        if let Ok(ip) = local_ip_address::local_ip() {
            params.subject_alt_names.push(SanType::IpAddress(ip));
        }
        // Also add localhost
        params.subject_alt_names.push(
            SanType::DnsName("localhost".try_into().unwrap())
        );

        params.distinguished_name.push(
            DnType::CommonName,
            DnValue::Utf8String(format!("GhostOps-{hostname}")),
        );
        params.distinguished_name.push(
            DnType::OrganizationName,
            DnValue::Utf8String("GhostOps".into()),
        );

        // Set validity period
        let now = chrono::Utc::now();
        let expiry = now + chrono::Duration::days(self.config.validity_days as i64);
        params.not_before = rcgen::date_time_ymd(
            now.format("%Y").to_string().parse().unwrap_or(2026),
            now.format("%m").to_string().parse().unwrap_or(1),
            now.format("%d").to_string().parse().unwrap_or(1),
        );
        params.not_after = rcgen::date_time_ymd(
            expiry.format("%Y").to_string().parse().unwrap_or(2027),
            expiry.format("%m").to_string().parse().unwrap_or(1),
            expiry.format("%d").to_string().parse().unwrap_or(1),
        );

        let key_pair = KeyPair::generate().context("Failed to generate key pair")?;
        let cert = params
            .self_signed(&key_pair)
            .context("Failed to self-sign certificate")?;

        let cert_path = format!("{data_dir}/ghostops-cert.pem");
        let key_path = format!("{data_dir}/ghostops-key.pem");

        // Ensure directory exists
        std::fs::create_dir_all(data_dir)
            .context("Failed to create TLS directory")?;

        std::fs::write(&cert_path, cert.pem())
            .context("Failed to write certificate PEM")?;
        std::fs::write(&key_path, key_pair.serialize_pem())
            .context("Failed to write key PEM")?;

        // Restrict key file permissions (Unix only)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600))?;
        }

        // Update config paths
        self.config.cert_path = Some(cert_path.clone());
        self.config.key_path = Some(key_path.clone());

        info!(
            "TLS: Certificate generated — cert={cert_path}, key={key_path}, expires={}",
            expiry.format("%Y-%m-%d")
        );

        Ok((cert_path, key_path))
    }

    #[cfg(not(feature = "fleet"))]
    pub fn generate_self_signed(
        &mut self,
        _hostname: &str,
        _data_dir: &str,
    ) -> Result<(String, String)> {
        anyhow::bail!("TLS: Fleet feature not enabled, cannot generate certificates")
    }

    /// Load certificate and key from PEM files and build a rustls ServerConfig
    #[cfg(feature = "fleet")]
    pub fn build_server_config(&self) -> Result<rustls::ServerConfig> {
        let cert_path = self.config.cert_path.as_deref()
            .ok_or_else(|| anyhow::anyhow!("TLS cert_path not configured"))?;
        let key_path = self.config.key_path.as_deref()
            .ok_or_else(|| anyhow::anyhow!("TLS key_path not configured"))?;

        // Read cert chain
        let cert_pem = std::fs::read(cert_path)
            .context("Failed to read certificate file")?;
        let certs: Vec<_> = rustls_pemfile::certs(&mut &cert_pem[..])
            .collect::<std::result::Result<Vec<_>, _>>()
            .context("Failed to parse certificate PEM")?;

        if certs.is_empty() {
            anyhow::bail!("No certificates found in {cert_path}");
        }

        // Read private key
        let key_pem = std::fs::read(key_path)
            .context("Failed to read key file")?;
        let key = rustls_pemfile::private_key(&mut &key_pem[..])
            .context("Failed to parse private key PEM")?
            .ok_or_else(|| anyhow::anyhow!("No private key found in {key_path}"))?;

        let config = {
            let _ = rustls::crypto::ring::default_provider().install_default();
            rustls::ServerConfig::builder()
                .with_no_client_auth()
                .with_single_cert(certs, key)
                .context("Failed to build TLS server config")?
        };

        info!("TLS: Server config built successfully");
        Ok(config)
    }

    #[cfg(not(feature = "fleet"))]
    pub fn build_server_config(&self) -> Result<()> {
        anyhow::bail!("TLS: Fleet feature not enabled")
    }

    /// Build a TLS acceptor for the API server
    #[cfg(feature = "fleet")]
    pub fn build_tls_acceptor(&self) -> Result<tokio_rustls::TlsAcceptor> {
        let server_config = self.build_server_config()?;
        Ok(tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(server_config)))
    }

    #[cfg(not(feature = "fleet"))]
    pub fn build_tls_acceptor(&self) -> Result<()> {
        anyhow::bail!("TLS: Fleet feature not enabled")
    }

    /// Get certificate expiry date by parsing the PEM
    pub fn get_cert_expiry(&self) -> Result<Option<String>> {
        let cert_path = match self.config.cert_path.as_deref() {
            Some(p) if !p.is_empty() => p,
            _ => return Ok(None),
        };

        if !std::path::Path::new(cert_path).exists() {
            return Ok(None);
        }

        // For simplicity, we approximate the expiry from when we generated it
        // A full X.509 parser would be needed for exact expiry
        let metadata = std::fs::metadata(cert_path)?;
        let created = metadata.created().ok();
        if let Some(created) = created {
            let created_dt: DateTime<Utc> = created.into();
            let expiry = created_dt + chrono::Duration::days(self.config.validity_days as i64);
            Ok(Some(expiry.format("%Y-%m-%d").to_string()))
        } else {
            Ok(None)
        }
    }

    /// Check if certificate needs renewal (within 30 days of expiry)
    pub fn needs_renewal(&self) -> Result<bool> {
        if let Some(expiry_str) = self.get_cert_expiry()? {
            if let Ok(expiry) = chrono::NaiveDate::parse_from_str(&expiry_str, "%Y-%m-%d") {
                let today = Utc::now().date_naive();
                let days_until = (expiry - today).num_days();
                if days_until <= 30 {
                    warn!("TLS: Certificate expires in {days_until} days, renewal recommended");
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Get TLS status for the API
    pub fn get_status(&self) -> serde_json::Value {
        let expiry = self.get_cert_expiry().unwrap_or(None);
        let needs_renewal = self.needs_renewal().unwrap_or(false);

        serde_json::json!({
            "enabled": self.config.enabled,
            "auto_generate": self.config.auto_generate,
            "cert_path": self.config.cert_path,
            "key_path": self.config.key_path,
            "san_entries": self.config.san_entries,
            "validity_days": self.config.validity_days,
            "mtls_enabled": self.config.mtls_enabled,
            "cert_expiry": expiry,
            "needs_renewal": needs_renewal,
        })
    }

    /// Get the current config
    pub fn get_config(&self) -> &TlsConfig {
        &self.config
    }

    /// Update config
    pub fn update_config(&mut self, config: TlsConfig) {
        self.config = config;
    }
}
