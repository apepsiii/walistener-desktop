# WhatsApp Windows Notification Listener -> VPS Dashboard (Rust PoC)

PoC ini terdiri dari dua komponen dalam satu Cargo workspace:

1. **`server/` (`wa-notif-server`)** — Server web + API + SQLite (siap dijalankan lokal maupun di VPS Linux/Windows).
2. **`listener/` (`wa-notif-listener`)** — Aplikasi Windows desktop yang membaca toast notification via Windows `UserNotificationListener` API dan mengirimkannya ke server via HTTP POST.

## 1. Menjalankan Server (Lokal / VPS)

```powershell
cd wa-notif-poc
$env:API_KEY = "dev-secret-key"
$env:BIND_ADDR = "0.0.0.0:3000"
$env:DB_PATH = "notifications.db"
cargo run -p wa-notif-server
```

Buka dashboard web di browser:
- Lokal: `http://127.0.0.1:3000`
- VPS: `http://<IP-atau-domain-VPS>:3000` (disarankan pasang reverse proxy Nginx/Caddy + HTTPS).

### Endpoint API
- `GET /` — Dashboard web (auto-refresh setiap 3 detik).
- `GET /health` — Health check.
- `GET /api/notifications?q=kata_kunci` — Ambil 100 notifikasi terbaru.
- `POST /api/notifications` — Simpan notifikasi baru (wajib header `x-api-key`).

## 2. Menjalankan Windows Notification Listener

```powershell
cd wa-notif-poc
$env:SERVER_URL = "http://127.0.0.1:3000/api/notifications"
$env:API_KEY = "dev-secret-key"
$env:FILTER_APP = "whatsapp"   # gunakan "*" untuk menerima semua notifikasi Windows
cargo run -p wa-notif-listener
```

## Catatan Penting Windows `UserNotificationListener`
- Pastikan notifikasi WhatsApp Desktop aktif di Windows.
- Pastikan izin notifikasi aktif di **Windows Settings -> Privacy & security -> Notifications**.
- Pada beberapa konfigurasi Windows 10/11, `UserNotificationListener` dapat menolak aplikasi unpackaged (tanpa MSIX App Identity). Jika itu terjadi, listener akan menampilkan pesan status/error yang jelas saat startup.
