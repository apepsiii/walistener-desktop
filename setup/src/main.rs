use std::{
    env, fs,
    io::{self, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

const LISTENER_BIN: &[u8] = include_bytes!("../../target/release/wa-notif-listener.exe");
const EXE_NAME: &str = "wa-notif-listener.exe";
const REG_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const REG_VALUE: &str = "WAListener";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

fn install_dir() -> PathBuf {
    let base = env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("WAListener")
}

fn exe_path() -> PathBuf {
    install_dir().join(EXE_NAME)
}

fn env_path() -> PathBuf {
    install_dir().join(".env")
}

fn log_path() -> PathBuf {
    install_dir().join("listener.log")
}

fn prompt(label: &str, default: Option<&str>) -> String {
    match default {
        Some(d) if !d.is_empty() => print!("{} [{}]: ", label, d),
        _ => print!("{}: ", label),
    }
    let _ = io::stdout().flush();
    let mut input = String::new();
    let _ = io::stdin().read_line(&mut input);
    let trimmed = input.trim().to_string();
    if trimmed.is_empty() {
        default.unwrap_or("").to_string()
    } else {
        trimmed
    }
}

fn pause() {
    print!("\nTekan Enter untuk kembali ke menu...");
    let _ = io::stdout().flush();
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
}

fn is_running() -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {}", EXE_NAME), "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .to_lowercase()
            .contains(&EXE_NAME.to_lowercase()),
        Err(_) => false,
    }
}

fn stop_service() {
    let _ = Command::new("taskkill")
        .args(["/IM", EXE_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    thread::sleep(Duration::from_millis(400));
}

fn start_service() -> Result<(), String> {
    let bin = exe_path();
    if !bin.exists() {
        return Err("Listener belum terinstall. Jalankan menu 1 (Install) terlebih dahulu.".into());
    }
    if is_running() {
        stop_service();
    }
    Command::new(&bin)
        .current_dir(install_dir())
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .map_err(|e| format!("Gagal menjalankan background service: {}", e))?;
    thread::sleep(Duration::from_millis(700));
    if is_running() {
        Ok(())
    } else {
        Err("Proses langsung berhenti. Cek menu 5 (Log Terbaru) untuk detail.".into())
    }
}

fn is_autostart_enabled() -> bool {
    let out = Command::new("reg")
        .args(["query", REG_KEY, "/v", REG_VALUE])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    matches!(out, Ok(o) if o.status.success())
}

fn enable_autostart() -> Result<(), String> {
    let val = format!("\"{}\"", exe_path().display());
    let out = Command::new("reg")
        .args(["add", REG_KEY, "/v", REG_VALUE, "/t", "REG_SZ", "/d", &val, "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Gagal menjalankan reg.exe: {}", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).to_string())
    }
}

fn disable_autostart() -> Result<(), String> {
    if !is_autostart_enabled() {
        return Ok(());
    }
    let out = Command::new("reg")
        .args(["delete", REG_KEY, "/v", REG_VALUE, "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Gagal menjalankan reg.exe: {}", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).to_string())
    }
}

fn read_current_env() -> (String, String, String, String) {
    let default_device = env::var("COMPUTERNAME").unwrap_or_else(|_| "laptop-1".to_string());
    let mut url = "https://walistener.gxa.my.id/api/notifications".to_string();
    let mut key = "dcab06eaeceef6217b8f55db0f046b73737beb845a05941a".to_string();
    let mut filter = "whatsapp".to_string();
    let mut device_id = default_device;

    if let Ok(content) = fs::read_to_string(env_path()) {
        for line in content.lines() {
            if let Some((k, v)) = line.trim().split_once('=') {
                let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                match k.trim() {
                    "SERVER_URL" if !val.is_empty() => url = val,
                    "API_KEY" if !val.is_empty() => key = val,
                    "FILTER_APP" if !val.is_empty() => filter = val,
                    "DEVICE_ID" if !val.is_empty() => device_id = val,
                    _ => {}
                }
            }
        }
    }
    (url, key, filter, device_id)
}

fn write_env_file(url: &str, key: &str, filter: &str, device_id: &str) -> io::Result<()> {
    let content = format!(
        "DEVICE_ID={}\nSERVER_URL={}\nAPI_KEY={}\nFILTER_APP={}\n",
        device_id.trim(),
        url.trim(),
        key.trim(),
        filter.trim()
    );
    fs::write(env_path(), content)
}

fn wizard_install() {
    println!("\n--- Install / Setup Wizard ---");
    let (cur_url, cur_key, cur_filter, cur_device) = read_current_env();

    let device_id = prompt("1. Device ID (nama identitas laptop ini)", Some(&cur_device));
    let url = prompt("2. URL API Server VPS", Some(&cur_url));
    let key_default = if cur_key.is_empty() {
        None
    } else {
        Some(cur_key.as_str())
    };
    let mut key = prompt("3. API Key Server VPS", key_default);
    while key.trim().is_empty() {
        println!("   API Key tidak boleh kosong.");
        key = prompt("3. API Key Server VPS", None);
    }
    let filter = prompt("4. Filter Aplikasi (default: whatsapp, atau * untuk semua)", Some(&cur_filter));

    let dir = install_dir();
    if is_running() {
        println!("Menghentikan service lama...");
        stop_service();
    }

    if let Err(e) = fs::create_dir_all(&dir) {
        println!("ERROR membuat folder {}: {}", dir.display(), e);
        pause();
        return;
    }

    if let Err(e) = fs::write(exe_path(), LISTENER_BIN) {
        println!("ERROR menulis {}: {}", exe_path().display(), e);
        pause();
        return;
    }

    if let Err(e) = write_env_file(&url, &key, &filter, &device_id) {
        println!("ERROR menulis .env: {}", e);
        pause();
        return;
    }

    match enable_autostart() {
        Ok(_) => println!("[OK] Auto-Start Windows diaktifkan."),
        Err(e) => println!("[WARN] Gagal mengaktifkan Auto-Start: {}", e),
    }

    match start_service() {
        Ok(_) => println!("[OK] Listener berjalan di latar belakang (tanpa terminal)."),
        Err(e) => println!("[WARN] {}", e),
    }

    println!("\nInstalasi selesai di: {}", dir.display());
    pause();
}

fn modify_config() {
    if !exe_path().exists() {
        println!("\nListener belum terinstall. Jalankan menu 1 terlebih dahulu.");
        pause();
        return;
    }
    println!("\n--- Ubah Konfigurasi (.env) ---");
    let (cur_url, cur_key, cur_filter, cur_device) = read_current_env();
    let device_id = prompt("Device ID", Some(&cur_device));
    let url = prompt("URL API Server VPS", Some(&cur_url));
    let key = prompt("API Key Server VPS", Some(&cur_key));
    let filter = prompt("Filter Aplikasi", Some(&cur_filter));

    if let Err(e) = write_env_file(&url, &key, &filter, &device_id) {
        println!("ERROR menyimpan .env: {}", e);
        pause();
        return;
    }
    println!("[OK] Konfigurasi disimpan. Merestart service...");
    match start_service() {
        Ok(_) => println!("[OK] Service berhasil direstart di latar belakang."),
        Err(e) => println!("[WARN] {}", e),
    }
    pause();
}

fn toggle_service() {
    if !exe_path().exists() {
        println!("\nListener belum terinstall.");
        pause();
        return;
    }
    if is_running() {
        let ans = prompt("\nService sedang AKTIF. Ketik [s] untuk Stop atau [r] untuk Restart", Some("r"));
        if ans.eq_ignore_ascii_case("s") {
            stop_service();
            println!("[OK] Service dihentikan.");
        } else {
            match start_service() {
                Ok(_) => println!("[OK] Service direstart."),
                Err(e) => println!("[WARN] {}", e),
            }
        }
    } else {
        println!("\nService sedang MATI. Menjalankan di latar belakang...");
        match start_service() {
            Ok(_) => println!("[OK] Service berjalan."),
            Err(e) => println!("[WARN] {}", e),
        }
    }
    pause();
}

fn toggle_autostart() {
    if !exe_path().exists() {
        println!("\nListener belum terinstall.");
        pause();
        return;
    }
    if is_autostart_enabled() {
        match disable_autostart() {
            Ok(_) => println!("\n[OK] Auto-Start Windows DINONAKTIFKAN."),
            Err(e) => println!("\n[ERROR] {}", e),
        }
    } else {
        match enable_autostart() {
            Ok(_) => println!("\n[OK] Auto-Start Windows DIAKTIFKAN."),
            Err(e) => println!("\n[ERROR] {}", e),
        }
    }
    pause();
}

fn show_status_and_logs() {
    println!("\n--- Status & Log Terbaru ---");
    println!("Terinstall     : {}", if exe_path().exists() { "YA" } else { "BELUM" });
    println!("Status Service : {}", if is_running() { "AKTIF (berjalan di background)" } else { "MATI" });
    println!("Auto-Start     : {}", if is_autostart_enabled() { "ENABLED" } else { "DISABLED" });
    if env_path().exists() {
        let (url, key, filter, device_id) = read_current_env();
        let masked = if key.len() > 4 {
            format!("{}****", &key[..4])
        } else {
            "****".to_string()
        };
        println!("DEVICE_ID      : {}", device_id);
        println!("SERVER_URL     : {}", url);
        println!("API_KEY        : {}", masked);
        println!("FILTER_APP     : {}", filter);
    }

    println!("\n--- 15 Baris Log Terakhir ({}) ---", log_path().display());
    match fs::read_to_string(log_path()) {
        Ok(content) => {
            let lines: Vec<&str> = content.lines().collect();
            let start = lines.len().saturating_sub(15);
            if lines.is_empty() {
                println!("(log masih kosong)");
            } else {
                for line in &lines[start..] {
                    println!("{}", line);
                }
            }
        }
        Err(_) => println!("(belum ada file log)"),
    }
    pause();
}

fn uninstall_all() {
    let confirm = prompt("\nYakin ingin menghentikan service dan menghapus semua file? (y/N)", Some("n"));
    if !confirm.eq_ignore_ascii_case("y") {
        println!("Dibatalkan.");
        pause();
        return;
    }

    stop_service();
    let _ = disable_autostart();

    let dir = install_dir();
    if Path::new(&dir).exists() {
        if let Err(e) = fs::remove_dir_all(&dir) {
            println!("[WARN] Gagal menghapus folder {}: {}", dir.display(), e);
        } else {
            println!("[OK] Folder {} dihapus.", dir.display());
        }
    }
    println!("[OK] Uninstall selesai.");
    pause();
}

fn clear_screen() {
    print!("\x1B[2J\x1B[1;1H");
    let _ = io::stdout().flush();
}

fn main() {
    loop {
        clear_screen();
        let running = if is_running() { "AKTIF" } else { "MATI" };
        let autostart = if is_autostart_enabled() { "ENABLED" } else { "DISABLED" };

        println!("==========================================");
        println!("   WA Notification Listener - TUI Setup   ");
        println!("==========================================");
        println!(" Status Service : {}", running);
        println!(" Auto-Start     : {}", autostart);
        println!(" Folder Install : {}", install_dir().display());
        println!("------------------------------------------");
        println!(" 1. Install / Setup Wizard (Auto-Start + Start)");
        println!(" 2. Ubah Konfigurasi (.env) & Restart");
        println!(" 3. Start / Stop / Restart Service");
        println!(" 4. Aktifkan / Nonaktifkan Auto-Start");
        println!(" 5. Lihat Status & Log Terbaru");
        println!(" 6. Uninstall (Hapus Total)");
        println!(" 0. Keluar");
        println!("==========================================");

        let choice = prompt("Pilih menu [0-6]", None);
        match choice.as_str() {
            "1" => wizard_install(),
            "2" => modify_config(),
            "3" => toggle_service(),
            "4" => toggle_autostart(),
            "5" => show_status_and_logs(),
            "6" => uninstall_all(),
            "0" | "q" | "exit" => break,
            _ => {
                println!("Pilihan tidak valid.");
                thread::sleep(Duration::from_millis(700));
            }
        }
    }
}
