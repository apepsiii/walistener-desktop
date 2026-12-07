# Deploy `wa-notif-server` ke VPS

## Opsi A: Compile Langsung di VPS (Linux)
```bash
unzip wa-notif-server-vps.zip -d /opt/wa-notif-server
cd /opt/wa-notif-server

# Jika belum ada Rust di VPS:
# curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# source "$HOME/.cargo/env"

cargo build --release
cp target/release/wa-notif-server .

# Jalankan langsung untuk test:
API_KEY="ganti-api-key-rahasia" BIND_ADDR="0.0.0.0:3000" ./wa-notif-server
```

Untuk berjalan di background dengan systemd:
```bash
sudo cp wa-notif-server.service /etc/systemd/system/
sudo nano /etc/systemd/system/wa-notif-server.service   # ubah API_KEY
sudo systemctl daemon-reload
sudo systemctl enable --now wa-notif-server
```

## Opsi B: Docker
```bash
unzip wa-notif-server-vps.zip -d wa-notif-server
cd wa-notif-server
docker build -t wa-notif-server .
docker run -d --name wa-notif-server --restart unless-stopped \
  -p 3000:3000 \
  -e API_KEY="ganti-api-key-rahasia" \
  -v wa_notif_data:/data \
  wa-notif-server
```

## Konfigurasi di Windows (`wa-notif-listener.exe`)
Buat file `listener.env` di folder yang sama dengan `wa-notif-listener.exe`:
```env
SERVER_URL=https://domain-vps-anda.com/api/notifications
API_KEY=ganti-api-key-rahasia
FILTER_APP=whatsapp
```
Lalu jalankan `wa-notif-listener.exe`.
