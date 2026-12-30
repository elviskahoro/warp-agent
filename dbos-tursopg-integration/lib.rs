//! Shared harness for DBOS × embedded tursopg integration tests.

use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::thread;

use tempfile::TempDir;
use turso_core::{ConnectOpts, SessionRole};
use turso_pg_server::TursoPgServer;

/// In-process tursopg speaking the Postgres wire protocol on `127.0.0.1`.
pub struct EmbeddedTursopg {
    port: u16,
    _dir: TempDir,
}

impl EmbeddedTursopg {
    /// Start a fresh database file and wire server (same pattern as `turso_pg_server` session tests).
    pub fn start() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let db_file = dir.path().join("dbos_sys.db").to_string_lossy().to_string();
        let (_io, db) = turso_pg::open_database(
            &db_file,
            None,
            turso_pg::OpenFlags::default(),
            turso_pg::DatabaseOpts::new(),
        )
        .expect("open_database");
        let server = TursoPgServer::new(
            "127.0.0.1:0".to_string(),
            db_file,
            db,
            ConnectOpts::new(SessionRole::Superuser),
            Arc::new(AtomicUsize::new(0)),
        );
        // Own tokio runtime on a background thread so `#[tokio::test]` callers never `block_on`.
        let (port_tx, port_rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime");
            let listener = runtime
                .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
                .expect("bind");
            port_tx
                .send(listener.local_addr().expect("local_addr").port())
                .expect("port");
            let _ = runtime.block_on(server.serve(listener));
        });
        let port = port_rx.recv().expect("server thread");
        Self { port, _dir: dir }
    }

    /// `sqlx` / DBOS connection URL for this server.
    pub fn database_url(&self) -> String {
        format!(
            "postgresql://postgres@127.0.0.1:{}/main?sslmode=disable",
            self.port
        )
    }
}