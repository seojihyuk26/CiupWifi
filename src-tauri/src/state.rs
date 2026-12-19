use std::path::PathBuf;

pub fn get_app_dir(app: Option<&tauri::AppHandle>) -> PathBuf {
    use tauri::Manager;

    if let Some(a) = app {
        if let Ok(dir) = a.path().app_data_dir() {
            return dir;
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("org.ciup.wifi");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join("Library/Application Support/org.ciup.wifi");
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("org.ciup.wifi");
        } else if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".config/org.ciup.wifi");
        }
    }
    PathBuf::from("org.ciup.wifi")
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct Credentials {
    pub username: String,
    pub password: String,
}

fn ensure_secure_dir(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn write_private_file(path: &std::path::Path, data: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| e.to_string())?;
        f.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        return Ok(());
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, data).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "windows")]
fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn b64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        let c = if pad2 { 0 } else { val(chunk[2])? };
        let d = if pad3 { 0 } else { val(chunk[3])? };
        let triple = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | (d as u32);
        out.push(((triple >> 16) & 0xFF) as u8);
        if !pad2 {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if !pad3 {
            out.push((triple & 0xFF) as u8);
        }
    }
    Some(out)
}

#[cfg(target_os = "windows")]
mod dpapi {
    const DPAPI_PREFIX: &str = "dpapi:v1:";
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *const std::ffi::c_void,
            p_prompt_struct: *const std::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *const std::ffi::c_void,
            p_prompt_struct: *const std::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }

    pub fn is_encrypted(s: &str) -> bool {
        s.starts_with(DPAPI_PREFIX)
    }

    pub fn protect(plain: &str) -> Result<String, String> {
        if plain.is_empty() {
            return Ok(String::new());
        }
        let mut in_bytes = plain.as_bytes().to_vec();
        let in_blob = DataBlob {
            cb_data: in_bytes.len() as u32,
            pb_data: in_bytes.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err("Failed to encrypt credentials with Windows DPAPI.".to_string());
        }
        let encrypted = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe {
            LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
        }
        Ok(format!("{}{}", DPAPI_PREFIX, super::b64_encode(&encrypted)))
    }

    pub fn unprotect(stored: &str) -> Option<String> {
        let b64 = stored.strip_prefix(DPAPI_PREFIX)?;
        let mut in_bytes = super::b64_decode(b64)?;
        let in_blob = DataBlob {
            cb_data: in_bytes.len() as u32,
            pb_data: in_bytes.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return None;
        }
        let plain = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe {
            LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
        }
        String::from_utf8(plain).ok()
    }
}

pub fn load_credentials_direct(app: Option<&tauri::AppHandle>) -> Option<Credentials> {
    let path = get_app_dir(app).join("credentials.json");
    let content = std::fs::read_to_string(path).ok()?;
    let mut creds: Credentials = serde_json::from_str(&content).ok()?;
    if creds.username.is_empty() || creds.password.is_empty() {
        return None;
    }

    #[cfg(target_os = "windows")]
    {
        if dpapi::is_encrypted(&creds.password) {
            creds.password = dpapi::unprotect(&creds.password)?;
        } else {
            let _ = save_credentials_direct(app, &creds.username, &creds.password);
        }
    }

    Some(creds)
}

pub fn save_credentials_direct(
    app: Option<&tauri::AppHandle>,
    username: &str,
    password: &str,
) -> Result<(), String> {
    let dir = get_app_dir(app);
    ensure_secure_dir(&dir)?;

    #[cfg(target_os = "windows")]
    let stored_password = dpapi::protect(password)?;
    #[cfg(not(target_os = "windows"))]
    let stored_password = password.to_string();

    let payload = serde_json::json!({
        "username": username,
        "password": stored_password,
    })
    .to_string();
    let path = dir.join("credentials.json");
    let tmp = dir.join("credentials.json.tmp");
    write_private_file(&tmp, &payload)?;
    std::fs::rename(&tmp, &path)
        .or_else(|_| write_private_file(&path, &payload))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn default_true() -> bool {
    true
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct AppState {
    #[serde(default = "default_true")]
    pub auto_enabled: bool,
    #[serde(default)]
    pub user_paused: bool,
    #[serde(default)]
    pub was_on_wificity: bool,
    #[serde(default)]
    pub last_logout_url: Option<String>,
    #[serde(default)]
    pub last_portal_url: Option<String>,
    #[serde(default)]
    pub auth_failed: bool,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub known_ciup_gateways: Vec<String>,
    #[serde(default)]
    pub daemon_version: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            auto_enabled: true,
            user_paused: false,
            was_on_wificity: false,
            last_logout_url: None,
            last_portal_url: None,
            auth_failed: false,
            last_error: None,
            known_ciup_gateways: Vec::new(),
            daemon_version: None,
        }
    }
}

impl AppState {
    pub fn record_ciup_gateway(&mut self, gw: Option<&str>) {
        if let Some(raw) = gw {
            let clean = raw.trim();
            if !clean.is_empty() && !self.known_ciup_gateways.iter().any(|g| g == clean) {
                self.known_ciup_gateways.push(clean.to_string());
                if self.known_ciup_gateways.len() > 8 {
                    self.known_ciup_gateways.remove(0);
                }
            }
        }
    }
}

pub fn load_state(app: Option<&tauri::AppHandle>) -> AppState {
    let path = get_app_dir(app).join("state.json");
    match std::fs::read_to_string(path) {
        Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
        Err(_) => AppState::default(),
    }
}

pub fn save_state(app: Option<&tauri::AppHandle>, state: &AppState) -> Result<(), String> {
    let dir = get_app_dir(app);
    ensure_secure_dir(&dir)?;
    let path = dir.join("state.json");
    let tmp = dir.join("state.json.tmp");
    let data = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    write_private_file(&tmp, &data)?;
    std::fs::rename(&tmp, &path)
        .or_else(|_| write_private_file(&path, &data))
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct NetworkStatus {
    /// "wifi_city_online" | "wifi_city_captive" | "not_on_wificity" | "disconnected" | "paused" | "permission_needed"
    pub state: String,
    pub ssid: Option<String>,
    pub is_wifi: bool,
    pub is_cellular: bool,
    pub is_wificity: bool,
    pub user_paused: bool,
    pub auto_enabled: bool,
    pub auth_failed: bool,
    pub portal_url: Option<String>,
    pub detail: Option<String>,
}

pub fn append_daemon_log(msg: &str) {
    use std::io::Write;
    let dir = get_app_dir(None);
    let _ = ensure_secure_dir(&dir);
    let log_path = dir.join("daemon.log");
    if let Ok(meta) = std::fs::metadata(&log_path) {
        if meta.len() > 32_768 {
            let _ = write_private_file(&log_path, "");
        }
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    if let Ok(mut f) = opts.open(&log_path) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{}] {}", secs, msg);
    }
}
