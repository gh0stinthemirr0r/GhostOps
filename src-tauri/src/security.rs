//! Real OS security posture collector for GhostOps.
//!
//! On Windows:
//! - Reads firewall profile states directly from the registry (`winreg`).
//! - Parses live TCP listening sockets from `netstat -ano` and resolves PIDs via
//!   the active process snapshot.
//! - Runs a single batched PowerShell query (with `CREATE_NO_WINDOW`) where each
//!   sub-check is wrapped in its own `try/catch` so partial permissions never
//!   abort the scan: elevation status, firewall rule counts, SecurityCenter2 AV
//!   products, Defender `Get-MpComputerStatus` (+ registry fallback), BitLocker
//!   via `Get-BitLockerVolume` (+ `Shell.Application` fallback for standard users),
//!   and local user accounts/admin group membership.
//! - Factors live GhostOps API binding, auth token, and TLS configuration directly
//!   into the score and recommendations.
//!
//! On non-Windows platforms, provides clean native fallbacks without fabricating
//! fake compliance readings.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

// ── Public Data Types ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityPosture {
    pub timestamp: DateTime<Utc>,
    pub score: u32,
    pub grade: String,
    pub platform: String,
    pub elevated: bool,
    pub firewall: FirewallPosture,
    pub antivirus: AntivirusPosture,
    pub encryption: Vec<DriveEncryptionStatus>,
    pub listening_ports: Vec<ListeningPort>,
    pub user_accounts: Vec<UserAccountPosture>,
    pub recommendations: Vec<SecurityRecommendation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirewallPosture {
    pub domain_enabled: Option<bool>,
    pub private_enabled: Option<bool>,
    pub public_enabled: Option<bool>,
    pub inbound_rules: Option<u32>,
    pub outbound_rules: Option<u32>,
    pub provider: String,
    pub status_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntivirusPosture {
    pub products: Vec<String>,
    pub primary_product: String,
    pub real_time_protection: Option<bool>,
    pub definition_version: Option<String>,
    pub last_updated: Option<String>,
    pub last_scan: Option<String>,
    pub threats_detected: Option<u32>,
    pub status_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveEncryptionStatus {
    pub drive: String,
    pub method: String,
    pub status: String,
    pub protection: String,
    pub percentage: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListeningPort {
    pub port: u16,
    pub protocol: String,
    pub process_name: String,
    pub pid: u32,
    pub bind_address: String,
    pub service: String,
    pub flagged: bool,
    pub flag_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAccountPosture {
    pub name: String,
    pub account_type: String,
    pub enabled: bool,
    pub last_logon: Option<String>,
    pub password_age_days: Option<u32>,
    pub password_required: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityRecommendation {
    pub severity: String,
    pub category: String,
    pub title: String,
    pub recommendation: String,
    pub impact: String,
}

#[derive(Debug, Clone)]
pub struct ApiSecurityInput {
    pub api_enabled: bool,
    pub api_bind_address: String,
    pub api_port: u16,
    pub api_authenticated: bool,
    pub tls_enabled: bool,
}

// ── Entry Point ──

/// Collect the live OS security posture using the current process list and API security state.
pub fn collect_security_posture(
    processes: &[crate::ProcessInfo],
    api_input: &ApiSecurityInput,
) -> SecurityPosture {
    let pid_map: HashMap<u32, String> = processes
        .iter()
        .map(|p| (p.pid, p.name.clone()))
        .collect();

    #[cfg(target_os = "windows")]
    let (elevated, firewall, antivirus, encryption, listening_ports, user_accounts) =
        collect_windows(&pid_map, api_input);

    #[cfg(not(target_os = "windows"))]
    let (elevated, firewall, antivirus, encryption, listening_ports, user_accounts) =
        collect_non_windows(&pid_map, api_input);

    let (score, grade, recommendations) = compute_score_and_recommendations(
        &firewall,
        &antivirus,
        &encryption,
        &listening_ports,
        &user_accounts,
        api_input,
    );

    SecurityPosture {
        timestamp: Utc::now(),
        score,
        grade,
        platform: std::env::consts::OS.to_string(),
        elevated,
        firewall,
        antivirus,
        encryption,
        listening_ports,
        user_accounts,
        recommendations,
    }
}

// ── Shared Classification & Netstat Parsing ──

fn is_wildcard_bind(addr: &str) -> bool {
    let trimmed = addr.trim();
    matches!(trimmed, "0.0.0.0" | "::" | "[::]" | "*")
}

fn is_localhost_bind(addr: &str) -> bool {
    let trimmed = addr.trim();
    matches!(trimmed, "127.0.0.1" | "::1" | "[::1]" | "localhost")
}

fn known_service_name(port: u16, api_port: u16) -> String {
    if port == api_port {
        return "GhostOps API".to_string();
    }
    match port {
        21 => "FTP",
        22 => "SSH",
        23 => "Telnet",
        25 => "SMTP",
        53 => "DNS",
        80 => "HTTP",
        135 => "RPC Endpoint Mapper",
        139 => "NetBIOS Session",
        443 => "HTTPS",
        445 => "SMB",
        1420 => "Vite Dev Server",
        1433 => "SQL Server",
        3306 => "MySQL",
        3389 => "RDP",
        5432 => "PostgreSQL",
        5900 => "VNC",
        5985 => "WinRM HTTP",
        5986 => "WinRM HTTPS",
        6379 => "Redis",
        8080 => "HTTP Alt",
        8443 => "HTTPS Alt",
        27017 => "MongoDB",
        _ => "Unknown",
    }
    .to_string()
}

fn evaluate_port_flag(port: u16, bind_address: &str, api_input: &ApiSecurityInput) -> Option<String> {
    if !is_wildcard_bind(bind_address) {
        return None;
    }

    if api_input.api_enabled && port == api_input.api_port && !api_input.api_authenticated {
        return Some("Unauthenticated GhostOps API exposed on all interfaces".to_string());
    }

    match port {
        21 => Some("Unencrypted FTP exposed on all interfaces".to_string()),
        23 => Some("Unencrypted Telnet exposed on all interfaces".to_string()),
        135 => Some("Windows RPC exposed on all interfaces".to_string()),
        139 => Some("NetBIOS exposed on all interfaces".to_string()),
        445 => Some("SMB file sharing exposed on all interfaces".to_string()),
        3389 => Some("RDP remote desktop exposed on all interfaces".to_string()),
        5900 => Some("VNC remote desktop exposed on all interfaces".to_string()),
        6379 => Some("Redis database exposed on all interfaces".to_string()),
        27017 => Some("MongoDB database exposed on all interfaces".to_string()),
        _ => None,
    }
}

fn split_addr_port(endpoint: &str) -> Option<(String, u16)> {
    let idx = endpoint.rfind(':')?;
    let host = endpoint[..idx].trim();
    let port_str = endpoint[idx + 1..].trim();
    let port = port_str.parse::<u16>().ok()?;
    Some((host.to_string(), port))
}

/// Parse `netstat -ano` output and extract deduplicated TCP listening sockets.
pub fn parse_netstat_listening_ports(
    output: &str,
    pid_map: &HashMap<u32, String>,
    api_input: &ApiSecurityInput,
) -> Vec<ListeningPort> {
    let mut seen: HashSet<(String, String, u16, u32)> = HashSet::new();
    let mut ports = Vec::new();

    for line in output.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 5 {
            continue;
        }
        let proto = parts[0].to_ascii_uppercase();
        if proto != "TCP" {
            continue;
        }
        if !parts[3].eq_ignore_ascii_case("LISTENING") {
            continue;
        }
        let Some((bind_address, port)) = split_addr_port(parts[1]) else {
            continue;
        };
        let Ok(pid) = parts[4].parse::<u32>() else {
            continue;
        };

        let key = (proto.clone(), bind_address.clone(), port, pid);
        if !seen.insert(key) {
            continue;
        }

        let process_name = pid_map
            .get(&pid)
            .cloned()
            .unwrap_or_else(|| match pid {
                0 => "System Idle".to_string(),
                4 => "System".to_string(),
                _ => format!("PID {pid}"),
            });

        let flag_reason = evaluate_port_flag(port, &bind_address, api_input);
        let flagged = flag_reason.is_some();

        ports.push(ListeningPort {
            port,
            protocol: proto,
            process_name,
            pid,
            bind_address,
            service: known_service_name(port, api_input.api_port),
            flagged,
            flag_reason,
        });
    }

    ports.sort_by_key(|p| (!p.flagged, p.port, p.pid));
    ports
}

// ── Dynamic Scoring & Recommendations ──

fn score_to_grade(score: u32) -> String {
    match score {
        95..=100 => "A+",
        90..=94 => "A",
        85..=89 => "A-",
        80..=84 => "B+",
        75..=79 => "B",
        70..=74 => "B-",
        65..=69 => "C+",
        60..=64 => "C",
        55..=59 => "C-",
        50..=54 => "D",
        _ => "F",
    }
    .to_string()
}

pub fn compute_score_and_recommendations(
    firewall: &FirewallPosture,
    antivirus: &AntivirusPosture,
    encryption: &[DriveEncryptionStatus],
    listening_ports: &[ListeningPort],
    user_accounts: &[UserAccountPosture],
    api_input: &ApiSecurityInput,
) -> (u32, String, Vec<SecurityRecommendation>) {
    let mut score: i32 = 100;
    let mut recs: Vec<SecurityRecommendation> = Vec::new();

    // Firewall profiles
    let profiles = [
        ("Domain", firewall.domain_enabled, "medium"),
        ("Private", firewall.private_enabled, "medium"),
        ("Public", firewall.public_enabled, "high"),
    ];
    for (name, enabled, sev) in profiles {
        if enabled == Some(false) {
            score -= 10;
            recs.push(SecurityRecommendation {
                severity: sev.to_string(),
                category: "Firewall".to_string(),
                title: format!("{name} firewall profile is disabled"),
                recommendation: format!(
                    "Enable the {name} firewall profile to restrict unsolicited inbound traffic."
                ),
                impact: "-10 pts".to_string(),
            });
        }
    }

    // Antivirus / Real-time protection
    if antivirus.real_time_protection == Some(false) {
        score -= 25;
        recs.push(SecurityRecommendation {
            severity: "high".to_string(),
            category: "Antivirus".to_string(),
            title: "Real-time malware protection is disabled".to_string(),
            recommendation:
                "Re-enable real-time protection in Windows Security or your endpoint AV product."
                    .to_string(),
            impact: "-25 pts".to_string(),
        });
    } else if antivirus.products.is_empty() && antivirus.real_time_protection.is_none() {
        score -= 15;
        recs.push(SecurityRecommendation {
            severity: "high".to_string(),
            category: "Antivirus".to_string(),
            title: "No active antivirus product reported".to_string(),
            recommendation:
                "Verify endpoint protection is installed and reporting to Security Center."
                    .to_string(),
            impact: "-15 pts".to_string(),
        });
    }

    // Disk encryption
    let mut non_os_enc_penalty = 0;
    for drive in encryption {
        if !drive.status.eq_ignore_ascii_case("Unencrypted") {
            continue;
        }
        let is_os_drive = drive.drive.starts_with("C:") || drive.drive == "/";
        if is_os_drive {
            score -= 15;
            recs.push(SecurityRecommendation {
                severity: "high".to_string(),
                category: "Encryption".to_string(),
                title: format!("OS drive {} is unencrypted", drive.drive),
                recommendation: format!(
                    "Enable BitLocker or full-disk encryption on {} to protect data at rest.",
                    drive.drive
                ),
                impact: "-15 pts".to_string(),
            });
        } else if non_os_enc_penalty < 10 {
            non_os_enc_penalty += 5;
            score -= 5;
            recs.push(SecurityRecommendation {
                severity: "medium".to_string(),
                category: "Encryption".to_string(),
                title: format!("Data drive {} is unencrypted", drive.drive),
                recommendation: format!(
                    "Consider enabling BitLocker or disk encryption on {}.",
                    drive.drive
                ),
                impact: "-5 pts".to_string(),
            });
        }
    }

    // Flagged listening ports (capped at -20)
    let mut port_penalty = 0;
    for lp in listening_ports.iter().filter(|p| p.flagged) {
        if port_penalty < 20 {
            port_penalty += 5;
            score -= 5;
        }
        let is_high = matches!(lp.port, 21 | 23 | 445 | 3389 | 5900 | 6379 | 27017)
            || (api_input.api_enabled && lp.port == api_input.api_port && !api_input.api_authenticated);
        let reason = lp
            .flag_reason
            .clone()
            .unwrap_or_else(|| "Listening on all network interfaces".to_string());
        recs.push(SecurityRecommendation {
            severity: if is_high { "high" } else { "medium" }.to_string(),
            category: "Network".to_string(),
            title: format!("Port {} ({}) bound to {}", lp.port, lp.service, lp.bind_address),
            recommendation: format!("{reason}. Bind to 127.0.0.1 or firewall off external access."),
            impact: "-5 pts".to_string(),
        });
    }

    // Local user accounts
    for acct in user_accounts {
        if !acct.enabled {
            continue;
        }
        if acct.name.eq_ignore_ascii_case("Guest") {
            score -= 10;
            recs.push(SecurityRecommendation {
                severity: "high".to_string(),
                category: "Accounts".to_string(),
                title: "Guest account is enabled".to_string(),
                recommendation: "Disable the built-in Guest account to reduce attack surface."
                    .to_string(),
                impact: "-10 pts".to_string(),
            });
        } else if acct.account_type == "Admin" && acct.password_required == Some(false) {
            score -= 15;
            recs.push(SecurityRecommendation {
                severity: "high".to_string(),
                category: "Accounts".to_string(),
                title: format!("Admin account '{}' has PasswordRequired=false", acct.name),
                recommendation: format!(
                    "Require a strong password on administrator account '{}'.",
                    acct.name
                ),
                impact: "-15 pts".to_string(),
            });
        }
    }

    // GhostOps API & TLS posture
    if api_input.api_enabled {
        let remote_bound = !is_localhost_bind(&api_input.api_bind_address);
        if remote_bound && !api_input.api_authenticated {
            score -= 15;
            recs.push(SecurityRecommendation {
                severity: "high".to_string(),
                category: "GhostOps API".to_string(),
                title: format!(
                    "GhostOps API exposed on {} without auth token",
                    api_input.api_bind_address
                ),
                recommendation:
                    "Configure an API bearer token or bind the API server to 127.0.0.1."
                        .to_string(),
                impact: "-15 pts".to_string(),
            });
        } else if !remote_bound && !api_input.api_authenticated {
            score -= 5;
            recs.push(SecurityRecommendation {
                severity: "low".to_string(),
                category: "GhostOps API".to_string(),
                title: "GhostOps API authentication token is not set".to_string(),
                recommendation:
                    "Generate a bearer token in Settings to protect local API endpoints from unauthorized processes."
                        .to_string(),
                impact: "-5 pts".to_string(),
            });
        }

        if remote_bound && !api_input.tls_enabled {
            score -= 10;
            recs.push(SecurityRecommendation {
                severity: "medium".to_string(),
                category: "GhostOps API".to_string(),
                title: "GhostOps API accepts plaintext HTTP on a non-localhost interface".to_string(),
                recommendation:
                    "Enable TLS in Settings or restrict api_bind_address to 127.0.0.1."
                        .to_string(),
                impact: "-10 pts".to_string(),
            });
        }
    }

    // Sort recommendations high -> medium -> low
    recs.sort_by_key(|r| match r.severity.as_str() {
        "high" => 0,
        "medium" => 1,
        _ => 2,
    });

    let final_score = score.clamp(0, 100) as u32;
    let grade = score_to_grade(final_score);
    (final_score, grade, recs)
}

// ── Windows Native Collector ──

#[cfg(target_os = "windows")]
fn read_fw_profile_reg(subkey: &str) -> Option<bool> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let path = format!(
        r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\{subkey}"
    );
    let key = hklm.open_subkey(&path).ok()?;
    let val: u32 = key.get_value("EnableFirewall").ok()?;
    Some(val != 0)
}

#[cfg(target_os = "windows")]
fn read_defender_reg_fallback() -> (Option<bool>, Option<String>) {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let rtp = hklm
        .open_subkey(r"SOFTWARE\Microsoft\Windows Defender\Real-Time Protection")
        .ok()
        .and_then(|k| k.get_value::<u32, _>("DisableRealtimeMonitoring").ok())
        .map(|disabled| disabled == 0);

    let sig_ver = hklm
        .open_subkey(r"SOFTWARE\Microsoft\Windows Defender\Signature Updates")
        .ok()
        .and_then(|k| k.get_value::<String, _>("AVSignatureVersion").ok())
        .filter(|s| !s.trim().is_empty());

    (rtp, sig_ver)
}

#[cfg(target_os = "windows")]
fn firewall_status_label(d: Option<bool>, p: Option<bool>, pub_: Option<bool>) -> String {
    let vals = [d, p, pub_];
    let known: Vec<bool> = vals.into_iter().flatten().collect();
    if known.is_empty() {
        "Unknown".to_string()
    } else if known.iter().all(|&v| v) && known.len() == 3 {
        "All Enabled".to_string()
    } else if known.iter().all(|&v| !v) && known.len() == 3 {
        "Disabled".to_string()
    } else {
        "Partial".to_string()
    }
}

#[cfg(target_os = "windows")]
fn collect_windows(
    pid_map: &HashMap<u32, String>,
    api_input: &ApiSecurityInput,
) -> (
    bool,
    FirewallPosture,
    AntivirusPosture,
    Vec<DriveEncryptionStatus>,
    Vec<ListeningPort>,
    Vec<UserAccountPosture>,
) {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // 1. Firewall profiles via registry (instant, works without admin)
    let domain_enabled = read_fw_profile_reg("DomainProfile");
    let private_enabled = read_fw_profile_reg("StandardProfile");
    let public_enabled = read_fw_profile_reg("PublicProfile");

    // 2. Listening TCP sockets via netstat -ano
    let listening_ports = match Command::new("netstat")
        .args(["-ano", "-p", "TCP"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            parse_netstat_listening_ports(&stdout, pid_map, api_input)
        }
        _ => Vec::new(),
    };

    // 3. Single batched PowerShell query with isolated try/catch per section
    let ps_script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$elevated = $false
try {
  $id = [Security.Principal.WindowsIdentity]::GetCurrent()
  $principal = New-Object Security.Principal.WindowsPrincipal($id)
  $elevated = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
} catch {}

$fwIn = $null; $fwOut = $null
try {
  $rules = Get-NetFirewallRule -Enabled True -ErrorAction Stop
  $fwIn = @($rules | Where-Object { $_.Direction -eq 'Inbound' }).Count
  $fwOut = @($rules | Where-Object { $_.Direction -eq 'Outbound' }).Count
} catch {}

$avProducts = @()
try {
  $avProducts = @(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct -ErrorAction Stop | ForEach-Object {
    [PSCustomObject]@{ name = [string]$_.displayName; state = $_.productState }
  })
} catch {}

$mp = $null
try {
  $s = Get-MpComputerStatus -ErrorAction Stop
  $mp = [PSCustomObject]@{
    avEnabled = [bool]$s.AntivirusEnabled
    rtp = [bool]$s.RealTimeProtectionEnabled
    sigVer = [string]$s.AntivirusSignatureVersion
    sigUpdated = if ($s.AntivirusSignatureLastUpdated) { $s.AntivirusSignatureLastUpdated.ToString('o') } else { $null }
    lastScan = if ($s.FullScanEndTime) { $s.FullScanEndTime.ToString('o') } elseif ($s.QuickScanEndTime) { $s.QuickScanEndTime.ToString('o') } else { $null }
  }
} catch {}

$bitlocker = @()
try {
  $vols = @(Get-BitLockerVolume -ErrorAction Stop)
  foreach ($v in $vols) {
    $bitlocker += [PSCustomObject]@{
      drive = [string]$v.MountPoint
      method = [string]$v.EncryptionMethod
      status = switch ([string]$v.VolumeStatus) {
        'FullyEncrypted' { 'Encrypted' }
        'EncryptionInProgress' { 'Encrypting' }
        'DecryptionInProgress' { 'Decrypting' }
        'FullyDecrypted' { 'Unencrypted' }
        default { [string]$v.VolumeStatus }
      }
      protection = [string]$v.ProtectionStatus
      pct = if ($null -ne $v.EncryptionPercentage) { [double]$v.EncryptionPercentage } else { $null }
    }
  }
} catch {}

if ($bitlocker.Count -eq 0) {
  try {
    $shell = New-Object -ComObject Shell.Application
    $drives = @(Get-PSDrive -PSProvider FileSystem | Where-Object { $_.DisplayRoot -eq $null -and $_.Name.Length -eq 1 })
    foreach ($d in $drives) {
      $mp_str = "$($d.Name):"
      $status = 'Unknown (Elevation required)'
      $method = 'Unknown'
      $prot = 'Unknown'
      try {
        $item = $shell.NameSpace(17).ParseName("$mp_str\")
        if ($item) {
          $code = $item.ExtendedProperty('System.Volume.BitLockerProtection')
          if ($null -ne $code) {
            switch ([int]$code) {
              1 { $status = 'Encrypted'; $method = 'BitLocker'; $prot = 'On' }
              2 { $status = 'Unencrypted'; $method = 'None'; $prot = 'Off' }
              0 { $status = 'Unencrypted'; $method = 'None'; $prot = 'Off' }
              3 { $status = 'Encrypting'; $method = 'BitLocker'; $prot = 'In Progress' }
              4 { $status = 'Decrypting'; $method = 'BitLocker'; $prot = 'Decrypting' }
              5 { $status = 'Suspended'; $method = 'BitLocker'; $prot = 'Suspended' }
              6 { $status = 'Locked'; $method = 'BitLocker'; $prot = 'Locked' }
            }
          }
        }
      } catch {}
      $bitlocker += [PSCustomObject]@{
        drive = $mp_str
        method = $method
        status = $status
        protection = $prot
        pct = $null
      }
    }
  } catch {}
}

$users = @()
try {
  $admins = @()
  try {
    $admins = @((Get-LocalGroupMember -SID 'S-1-5-32-544' -ErrorAction Stop).Name | ForEach-Object { ($_ -split '\\')[-1] })
  } catch {}
  foreach ($u in @(Get-LocalUser -ErrorAction Stop)) {
    $age = $null
    if ($u.PasswordLastSet) {
      $age = [int][Math]::Max(0, ((Get-Date) - $u.PasswordLastSet).TotalDays)
    }
    $users += [PSCustomObject]@{
      name = [string]$u.Name
      isAdmin = ($admins -contains $u.Name)
      enabled = [bool]$u.Enabled
      passwordRequired = [bool]$u.PasswordRequired
      lastLogon = if ($u.LastLogon) { $u.LastLogon.ToString('o') } else { $null }
      passwordAgeDays = $age
    }
  }
} catch {}

[PSCustomObject]@{
  elevated = $elevated
  fwIn = $fwIn
  fwOut = $fwOut
  avProducts = $avProducts
  mp = $mp
  bitlocker = $bitlocker
  users = $users
} | ConvertTo-Json -Depth 5 -Compress
"#;

    let ps_json: Option<serde_json::Value> = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps_script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let stdout = String::from_utf8_lossy(&o.stdout);
            serde_json::from_str(stdout.trim()).ok()
        });

    let elevated = ps_json
        .as_ref()
        .and_then(|j| j.get("elevated"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let inbound_rules = ps_json
        .as_ref()
        .and_then(|j| j.get("fwIn"))
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);
    let outbound_rules = ps_json
        .as_ref()
        .and_then(|j| j.get("fwOut"))
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);

    let firewall = FirewallPosture {
        domain_enabled,
        private_enabled,
        public_enabled,
        inbound_rules,
        outbound_rules,
        provider: "Windows Defender Firewall".to_string(),
        status_label: firewall_status_label(domain_enabled, private_enabled, public_enabled),
    };

    // Antivirus parsing with Defender registry fallback
    let (reg_rtp, reg_sig) = read_defender_reg_fallback();
    let av_products: Vec<String> = ps_json
        .as_ref()
        .and_then(|j| j.get("avProducts"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    item.get("name")
                        .and_then(|n| n.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();

    let mp = ps_json.as_ref().and_then(|j| j.get("mp"));
    let rtp = mp
        .and_then(|m| m.get("rtp"))
        .and_then(|v| v.as_bool())
        .or(reg_rtp);
    let definition_version = mp
        .and_then(|m| m.get("sigVer"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(reg_sig);
    let last_updated = mp
        .and_then(|m| m.get("sigUpdated"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let last_scan = mp
        .and_then(|m| m.get("lastScan"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let primary_product = av_products
        .first()
        .cloned()
        .unwrap_or_else(|| "Windows Defender".to_string());
    let av_status_label = match rtp {
        Some(true) => "Active",
        Some(false) => "Disabled",
        None if !av_products.is_empty() => "Installed",
        None => "Unknown",
    }
    .to_string();

    let antivirus = AntivirusPosture {
        products: av_products,
        primary_product,
        real_time_protection: rtp,
        definition_version,
        last_updated,
        last_scan,
        threats_detected: None,
        status_label: av_status_label,
    };

    // Encryption parsing
    let encryption: Vec<DriveEncryptionStatus> = ps_json
        .as_ref()
        .and_then(|j| j.get("bitlocker"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let drive = item.get("drive")?.as_str()?.to_string();
                    let method = item
                        .get("method")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Unknown")
                        .to_string();
                    let status = item
                        .get("status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Unknown")
                        .to_string();
                    let protection = item
                        .get("protection")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Unknown")
                        .to_string();
                    let percentage = item
                        .get("pct")
                        .and_then(|v| v.as_f64())
                        .map(|v| v as f32);
                    Some(DriveEncryptionStatus {
                        drive,
                        method,
                        status,
                        protection,
                        percentage,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    // Local user accounts parsing
    let user_accounts: Vec<UserAccountPosture> = ps_json
        .as_ref()
        .and_then(|j| j.get("users"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    let is_admin = item
                        .get("isAdmin")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let enabled = item
                        .get("enabled")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let password_required = item
                        .get("passwordRequired")
                        .and_then(|v| v.as_bool());
                    let last_logon = item
                        .get("lastLogon")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    let password_age_days = item
                        .get("passwordAgeDays")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as u32);
                    Some(UserAccountPosture {
                        name,
                        account_type: if is_admin { "Admin" } else { "Standard" }.to_string(),
                        enabled,
                        last_logon,
                        password_age_days,
                        password_required,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    (
        elevated,
        firewall,
        antivirus,
        encryption,
        listening_ports,
        user_accounts,
    )
}

// ── Non-Windows Native Fallback ──

#[cfg(not(target_os = "windows"))]
fn collect_non_windows(
    _pid_map: &HashMap<u32, String>,
    _api_input: &ApiSecurityInput,
) -> (
    bool,
    FirewallPosture,
    AntivirusPosture,
    Vec<DriveEncryptionStatus>,
    Vec<ListeningPort>,
    Vec<UserAccountPosture>,
) {
    use std::process::Command;

    let firewall_active = Command::new("ufw")
        .arg("status")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            s.contains("Status: active")
        });

    let firewall = FirewallPosture {
        domain_enabled: firewall_active,
        private_enabled: firewall_active,
        public_enabled: firewall_active,
        inbound_rules: None,
        outbound_rules: None,
        provider: "OS Firewall".to_string(),
        status_label: match firewall_active {
            Some(true) => "Active",
            Some(false) => "Disabled",
            None => "Unknown",
        }
        .to_string(),
    };

    let antivirus = AntivirusPosture {
        products: Vec::new(),
        primary_product: "N/A".to_string(),
        real_time_protection: None,
        definition_version: None,
        last_updated: None,
        last_scan: None,
        threats_detected: None,
        status_label: "Unknown".to_string(),
    };

    let user_accounts: Vec<UserAccountPosture> = std::fs::read_to_string("/etc/passwd")
        .map(|content| {
            content
                .lines()
                .filter_map(|line| {
                    let cols: Vec<&str> = line.split(':').collect();
                    if cols.len() < 7 {
                        return None;
                    }
                    let uid: u32 = cols[2].parse().ok()?;
                    if uid != 0 && uid < 1000 {
                        return None;
                    }
                    let shell = cols[6];
                    let enabled = !shell.ends_with("nologin") && !shell.ends_with("/false");
                    Some(UserAccountPosture {
                        name: cols[0].to_string(),
                        account_type: if uid == 0 { "Admin" } else { "Standard" }.to_string(),
                        enabled,
                        last_logon: None,
                        password_age_days: None,
                        password_required: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    (false, firewall, antivirus, Vec::new(), Vec::new(), user_accounts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_netstat_listening_ports_flags_risky_wildcards() {
        let sample = r#"
Active Connections

  Proto  Local Address          Foreign Address        State           PID
  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       892
  TCP    0.0.0.0:445            0.0.0.0:0              LISTENING       4
  TCP    127.0.0.1:7700         0.0.0.0:0              LISTENING       5555
  TCP    0.0.0.0:3389           0.0.0.0:0              LISTENING       1234
  TCP    [::]:445               [::]:0                 LISTENING       4
  TCP    127.0.0.1:5432         127.0.0.1:51234        ESTABLISHED     3000
"#;
        let mut pid_map = HashMap::new();
        pid_map.insert(892, "svchost.exe".to_string());
        pid_map.insert(5555, "ghostops.exe".to_string());
        pid_map.insert(1234, "TermService.exe".to_string());

        let api_input = ApiSecurityInput {
            api_enabled: true,
            api_bind_address: "127.0.0.1".to_string(),
            api_port: 7700,
            api_authenticated: true,
            tls_enabled: false,
        };

        let ports = parse_netstat_listening_ports(sample, &pid_map, &api_input);
        assert_eq!(ports.len(), 5);
        // Flagged ports sorted first
        assert!(ports[0].flagged);
        assert!(ports.iter().any(|p| p.port == 445 && p.process_name == "System" && p.flagged));
        assert!(ports.iter().any(|p| p.port == 3389 && p.service == "RDP" && p.flagged));
        assert!(ports.iter().any(|p| p.port == 7700 && p.service == "GhostOps API" && !p.flagged));
    }

    #[test]
    fn test_compute_score_hardened_vs_vulnerable() {
        let hardened_fw = FirewallPosture {
            domain_enabled: Some(true),
            private_enabled: Some(true),
            public_enabled: Some(true),
            inbound_rules: Some(50),
            outbound_rules: Some(40),
            provider: "Windows Defender Firewall".to_string(),
            status_label: "All Enabled".to_string(),
        };
        let hardened_av = AntivirusPosture {
            products: vec!["Windows Defender".to_string()],
            primary_product: "Windows Defender".to_string(),
            real_time_protection: Some(true),
            definition_version: Some("1.0".to_string()),
            last_updated: None,
            last_scan: None,
            threats_detected: None,
            status_label: "Active".to_string(),
        };
        let hardened_enc = vec![DriveEncryptionStatus {
            drive: "C:".to_string(),
            method: "XtsAes256".to_string(),
            status: "Encrypted".to_string(),
            protection: "On".to_string(),
            percentage: Some(100.0),
        }];
        let hardened_api = ApiSecurityInput {
            api_enabled: true,
            api_bind_address: "127.0.0.1".to_string(),
            api_port: 7700,
            api_authenticated: true,
            tls_enabled: true,
        };

        let (h_score, h_grade, h_recs) = compute_score_and_recommendations(
            &hardened_fw,
            &hardened_av,
            &hardened_enc,
            &[],
            &[],
            &hardened_api,
        );
        assert_eq!(h_score, 100);
        assert_eq!(h_grade, "A+");
        assert!(h_recs.is_empty());

        let vuln_fw = FirewallPosture {
            public_enabled: Some(false),
            ..hardened_fw
        };
        let vuln_av = AntivirusPosture {
            real_time_protection: Some(false),
            ..hardened_av
        };
        let vuln_enc = vec![DriveEncryptionStatus {
            drive: "C:".to_string(),
            method: "None".to_string(),
            status: "Unencrypted".to_string(),
            protection: "Off".to_string(),
            percentage: Some(0.0),
        }];
        let vuln_ports = vec![ListeningPort {
            port: 3389,
            protocol: "TCP".to_string(),
            process_name: "svchost.exe".to_string(),
            pid: 1234,
            bind_address: "0.0.0.0".to_string(),
            service: "RDP".to_string(),
            flagged: true,
            flag_reason: Some("RDP exposed".to_string()),
        }];
        let vuln_users = vec![UserAccountPosture {
            name: "Guest".to_string(),
            account_type: "Standard".to_string(),
            enabled: true,
            last_logon: None,
            password_age_days: None,
            password_required: Some(false),
        }];
        let vuln_api = ApiSecurityInput {
            api_enabled: true,
            api_bind_address: "0.0.0.0".to_string(),
            api_port: 7700,
            api_authenticated: false,
            tls_enabled: false,
        };

        let (v_score, v_grade, v_recs) = compute_score_and_recommendations(
            &vuln_fw,
            &vuln_av,
            &vuln_enc,
            &vuln_ports,
            &vuln_users,
            &vuln_api,
        );
        assert!(v_score < 50);
        assert_eq!(v_grade, "F");
        assert!(v_recs.len() >= 6);
    }
}
