use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    env,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
struct AppState {
    db: Arc<Mutex<Connection>>,
    api_key: String,
}

#[derive(Deserialize)]
struct IncomingNotification {
    app_name: String,
    #[serde(default = "default_device_id")]
    device_id: String,
    sender: String,
    message: String,
    notification_id: Option<u32>,
    received_at: Option<String>,
}

fn default_device_id() -> String {
    "unknown".to_string()
}

#[derive(Serialize)]
struct NotificationRecord {
    id: i64,
    app_name: String,
    device_id: String,
    sender: String,
    message: String,
    notification_id: Option<u32>,
    received_at: String,
}

#[derive(Deserialize)]
struct ListQuery {
    q: Option<String>,
    device: Option<String>,
}

fn init_db(db_path: &str) -> rusqlite::Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS notifications (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            app_name TEXT NOT NULL,
            device_id TEXT NOT NULL DEFAULT 'unknown',
            sender TEXT NOT NULL,
            message TEXT NOT NULL,
            notification_id INTEGER,
            received_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_notifications_received_at
            ON notifications(received_at DESC);
        ",
    )?;
    // Migrasi aman jika database lama belum punya kolom device_id
    let _ = conn.execute(
        "ALTER TABLE notifications ADD COLUMN device_id TEXT NOT NULL DEFAULT 'unknown'",
        [],
    );
    Ok(conn)
}

async fn index() -> Html<&'static str> {
    Html(include_str!("../static/index.html"))
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn create_notification(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<IncomingNotification>,
) -> impl IntoResponse {
    let provided_key = headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if provided_key != state.api_key {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Invalid API key" })),
        )
            .into_response();
    }

    let received_at = payload
        .received_at
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Utc::now().to_rfc3339());

    let device_id = if payload.device_id.trim().is_empty() {
        "unknown".to_string()
    } else {
        payload.device_id.trim().to_string()
    };

    let db = state.db.lock().expect("db mutex poisoned");
    let res = db.execute(
        "INSERT INTO notifications (app_name, device_id, sender, message, notification_id, received_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            payload.app_name,
            device_id,
            payload.sender,
            payload.message,
            payload.notification_id,
            received_at
        ],
    );

    match res {
        Ok(_) => {
            let id = db.last_insert_rowid();
            let record = NotificationRecord {
                id,
                app_name: payload.app_name,
                device_id,
                sender: payload.sender,
                message: payload.message,
                notification_id: payload.notification_id,
                received_at,
            };
            (StatusCode::CREATED, Json(record)).into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": err.to_string() })),
        )
            .into_response(),
    }
}

async fn list_notifications(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let search = query.q.unwrap_or_default().trim().to_string();
    let device_filter = query.device.unwrap_or_default().trim().to_string();

    let mut stmt = db
        .prepare(
            "SELECT id, app_name, device_id, sender, message, notification_id, received_at
             FROM notifications
             WHERE (?1 = '' OR sender LIKE ?1 OR message LIKE ?1 OR app_name LIKE ?1 OR device_id LIKE ?1)
               AND (?2 = '' OR device_id = ?2)
             ORDER BY id DESC
             LIMIT 100",
        )
        .expect("valid query");

    let pattern = if search.is_empty() {
        String::new()
    } else {
        format!("%{}%", search)
    };

    let rows = stmt.query_map(params![pattern, device_filter], |row| {
        Ok(NotificationRecord {
            id: row.get(0)?,
            app_name: row.get(1)?,
            device_id: row.get(2)?,
            sender: row.get(3)?,
            message: row.get(4)?,
            notification_id: row.get(5)?,
            received_at: row.get(6)?,
        })
    });

    match rows {
        Ok(mapped) => {
            let records: Vec<NotificationRecord> = mapped.filter_map(|r| r.ok()).collect();
            Json(records).into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": err.to_string() })),
        )
            .into_response(),
    }
}

#[tokio::main]
async fn main() {
    let bind_addr: SocketAddr = env::var("BIND_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:3000".to_string())
        .parse()
        .expect("Invalid BIND_ADDR");
    let api_key = env::var("API_KEY").unwrap_or_else(|_| "dev-secret-key".to_string());
    let db_path = env::var("DB_PATH").unwrap_or_else(|_| "notifications.db".to_string());

    let conn = init_db(&db_path).expect("Failed to initialize SQLite database");
    let state = AppState {
        db: Arc::new(Mutex::new(conn)),
        api_key,
    };

    let app = Router::new()
        .route("/", get(index))
        .route("/health", get(health))
        .route("/api/notifications", get(list_notifications))
        .route("/api/notifications", post(create_notification))
        .with_state(state);

    println!("Server berjalan di http://{}", bind_addr);
    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .expect("Failed to bind address");
    axum::serve(listener, app).await.expect("Server error");
}
