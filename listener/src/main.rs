#![windows_subsystem = "windows"]

use chrono::{Local, Utc};
use serde::Serialize;
use std::{
    collections::HashSet,
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    time::Duration,
};
use windows::UI::Notifications::{
    KnownNotificationBindings, NotificationKinds, UserNotification,
};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};

fn exe_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn log_line(msg: &str) {
    let log_path = exe_dir().join("listener.log");
    if let Ok(meta) = fs::metadata(&log_path) {
        if meta.len() > 512 * 1024 {
            let _ = fs::write(&log_path, "");
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(file, "[{}] {}", ts, msg);
    }
}

fn load_optional_env_file() {
    let dir = exe_dir();
    let candidates = [
        dir.join("listener.env"),
        dir.join(".env"),
        PathBuf::from("listener.env"),
        PathBuf::from(".env"),
    ];

    for path in candidates {
        if let Ok(contents) = fs::read_to_string(&path) {
            for line in contents.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    let key = k.trim();
                    let val = v.trim().trim_matches('"').trim_matches('\'');
                    if env::var_os(key).is_none() {
                        env::set_var(key, val);
                    }
                }
            }
            break;
        }
    }
}

#[derive(Serialize)]
struct OutgoingNotification {
    app_name: String,
    device_id: String,
    sender: String,
    message: String,
    notification_id: u32,
    received_at: String,
}

fn extract_notification_data(notif: &UserNotification) -> Option<(u32, String, String, String)> {
    let id = notif.Id().ok()?;

    let app_name = notif
        .AppInfo()
        .and_then(|info| info.DisplayInfo())
        .and_then(|display| display.DisplayName())
        .map(|s| s.to_string_lossy())
        .unwrap_or_else(|_| "Unknown".to_string());

    let visual = notif.Notification().ok()?.Visual().ok()?;
    let mut lines: Vec<String> = Vec::new();

    if let Ok(toast_binding_name) = KnownNotificationBindings::ToastGeneric() {
        if let Ok(binding) = visual.GetBinding(&toast_binding_name) {
            if let Ok(text_elements) = binding.GetTextElements() {
                for elem in text_elements {
                    if let Ok(text) = elem.Text() {
                        let trimmed = text.to_string_lossy().trim().to_string();
                        if !trimmed.is_empty() {
                            lines.push(trimmed);
                        }
                    }
                }
            }
        }
    }

    // Fallback: cek semua binding lain jika ToastGeneric kosong (mis. panggilan masuk)
    if lines.is_empty() {
        if let Ok(bindings) = visual.Bindings() {
            for binding in bindings {
                if let Ok(text_elements) = binding.GetTextElements() {
                    for elem in text_elements {
                        if let Ok(text) = elem.Text() {
                            let trimmed = text.to_string_lossy().trim().to_string();
                            if !trimmed.is_empty() {
                                lines.push(trimmed);
                            }
                        }
                    }
                }
            }
        }
    }

    if lines.is_empty() {
        if app_name.to_lowercase().contains("whatsapp") {
            log_line(&format!(
                "[INFO] Notif WhatsApp (id={}) tidak memiliki elemen teks yang bisa dibaca.",
                id
            ));
        }
        return None;
    }

    let sender = lines[0].clone();
    let message = if lines.len() > 1 {
        lines[1..].join("\n")
    } else {
        "(notifikasi tanpa isi teks)".to_string()
    };

    Some((id, app_name, sender, message))
}

#[tokio::main]
async fn main() {
    load_optional_env_file();
    let server_url = env::var("SERVER_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:3000/api/notifications".to_string());
    let api_key = env::var("API_KEY").unwrap_or_else(|_| "dev-secret-key".to_string());
    let filter_app = env::var("FILTER_APP").unwrap_or_else(|_| "whatsapp".to_string());
    let device_id = env::var("DEVICE_ID")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| env::var("COMPUTERNAME").ok())
        .unwrap_or_else(|| "unknown-device".to_string());
    let poll_ms: u64 = env::var("POLL_INTERVAL_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(500);

    log_line(&format!(
        "Listener dimulai | Device: {} | Server: {} | Filter: {}",
        device_id, server_url, filter_app
    ));

    let listener = match UserNotificationListener::Current() {
        Ok(l) => l,
        Err(e) => {
            log_line(&format!("ERROR: Gagal inisialisasi UserNotificationListener: {:?}", e));
            std::process::exit(1);
        }
    };

    let access_status = match listener.RequestAccessAsync().and_then(|op| op.get()) {
        Ok(status) => status,
        Err(e) => {
            log_line(&format!("ERROR: RequestAccessAsync gagal: {:?}", e));
            std::process::exit(1);
        }
    };

    if access_status != UserNotificationListenerAccessStatus::Allowed {
        log_line(&format!("ERROR: Akses notifikasi ditolak ({:?})", access_status));
        std::process::exit(1);
    }

    log_line("Izin akses notifikasi: ALLOWED. Memantau di latar belakang...");

    let client = reqwest::Client::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) {
        if let Ok(existing) = op.get() {
            for notif in existing {
                if let Some((id, app_name, sender, message)) = extract_notification_data(&notif) {
                    let key = format!("{}:{}:{}:{}", id, app_name, sender, message);
                    seen.insert(key);
                }
            }
            log_line(&format!("Melewati {} notifikasi lama.", seen.len()));
        }
    }

    loop {
        match listener
            .GetNotificationsAsync(NotificationKinds::Toast)
            .and_then(|op| op.get())
        {
            Ok(notifications) => {
                for notif in notifications {
                    let Some((id, app_name, sender, message)) = extract_notification_data(&notif)
                    else {
                        continue;
                    };

                    let key = format!("{}:{}:{}:{}", id, app_name, sender, message);
                    if seen.contains(&key) {
                        continue;
                    }
                    seen.insert(key);

                    let filter_lower = filter_app.to_lowercase();
                    if filter_lower != "*"
                        && filter_lower != "all"
                        && !app_name.to_lowercase().contains(&filter_lower)
                    {
                        continue;
                    }

                    log_line(&format!("[NOTIF] [{}] {}: {}", app_name, sender, message));

                    let payload = OutgoingNotification {
                        app_name,
                        device_id: device_id.clone(),
                        sender,
                        message,
                        notification_id: id,
                        received_at: Utc::now().to_rfc3339(),
                    };

                    match client
                        .post(&server_url)
                        .header("x-api-key", &api_key)
                        .json(&payload)
                        .send()
                        .await
                    {
                        Ok(resp) if resp.status().is_success() => {
                            log_line(&format!("  -> Terkirim ({})", resp.status()));
                        }
                        Ok(resp) => {
                            let status = resp.status();
                            let body = resp.text().await.unwrap_or_default();
                            log_line(&format!("  -> Ditolak server ({}): {}", status, body));
                        }
                        Err(err) => {
                            log_line(&format!("  -> Gagal kirim: {}", err));
                        }
                    }
                }
            }
            Err(e) => {
                log_line(&format!("ERROR baca notifikasi: {:?}", e));
            }
        }

        tokio::time::sleep(Duration::from_millis(poll_ms)).await;
    }
}
