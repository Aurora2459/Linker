use std::sync::Arc;

fn main() {
    // 1) SQLite bundled (needs cc -> gcc) + foreign keys + WAL
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("t.sqlite");
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    conn.execute_batch(
        "CREATE TABLE asset(id TEXT PRIMARY KEY, path TEXT NOT NULL);
         CREATE TABLE ver(id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE);",
    )
    .unwrap();
    conn.execute("INSERT INTO asset VALUES('a1','x/a.png')", []).unwrap();
    conn.execute("INSERT INTO ver VALUES('v1','a1')", []).unwrap();
    let bad = conn.execute("INSERT INTO ver VALUES('v2','nope')", []);
    println!("POC sqlite=ok foreign_key_enforced={}", bad.is_err());
    println!("POC sqlite_version={}", rusqlite::version());

    // 2) BLAKE3 content hashing
    let h = blake3::hash(b"hello linker");
    println!("POC blake3={}", &h.to_hex()[..16]);

    // 3) file-id on this platform
    let f = dir.path().join("probe.bin");
    std::fs::write(&f, b"x").unwrap();
    let meta = std::fs::metadata(&f).unwrap();
    match file_id::get_file_id(&f) {
        Ok(id) => {
            use std::fmt::Write;
            let mut s = String::new();
            let _ = write!(s, "{:?}", id);
            println!("POC file_id=ok {}", &s[..s.len().min(60)]);
        }
        Err(e) => println!("POC file_id=ERR {e}"),
    }
    println!("POC file_meta len={} ro={}", meta.len(), meta.permissions().readonly());

    // 4) notify debouncer can watch a dir
    let (tx, rx) = std::sync::mpsc::channel();
    let mut deb = notify_debouncer_full::new_debouncer(
        std::time::Duration::from_millis(200),
        None,
        move |res: notify_debouncer_full::DebounceEventResult| {
            let _ = tx.send(res);
        },
    )
    .unwrap();
    use notify_debouncer_full::notify::Watcher;
    deb.watcher().watch(dir.path(), notify::RecursiveMode::Recursive).unwrap();
    std::fs::write(dir.path().join("watched.txt"), b"hi").unwrap();
    match rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(evs)) => println!("POC notify=ok events={}", evs.len()),
        Ok(Err(e)) => println!("POC notify=err {:?}", e),
        Err(e) => println!("POC notify=timeout {e}"),
    }

    // 5) trash availability probe (no deletion performed)
    println!("POC mime={} infer={:?}", mime_guess::from_path("a.png").first_or_octet_stream(), infer::get(b"\x89PNG\r\n\x1a\n"));

    // 6) axum server bound to loopback with ephemeral port
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let app = axum::Router::new().route("/health", axum::routing::get(|| async { "ok" }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        println!("POC axum_bound={addr}");
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        let body = reqwest_free_get(addr).await;
        println!("POC axum_health={body}");
    });

    // 7) image decode
    let img = image::RgbaImage::new(4, 4);
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .unwrap();
    let decoded = image::load_from_memory(buf.get_ref()).unwrap();
    println!("POC image={}x{}", decoded.width(), decoded.height());

    let _ = Arc::new(0);
    println!("POC ALL_OK");
}

async fn reqwest_free_get(addr: std::net::SocketAddr) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    out.rsplit("\r\n\r\n").next().unwrap_or("").trim().to_string()
}
