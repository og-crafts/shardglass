//! Test only: serves App::call over HTTP on 127.0.0.1 so the UI can run in a browser. Never shipped.
//! usage: bridge <port> <data dir>
use shardglass_core::{store::MemorySecrets, App};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let app = App::new(a[2].clone().into(), Arc::new(MemorySecrets::default()));
    let l = tokio::net::TcpListener::bind(("127.0.0.1", a[1].parse::<u16>().unwrap())).await.unwrap();
    let rx = Arc::new(tokio::sync::Mutex::new(app.events.subscribe()));
    println!("ready");
    loop {
        let (mut s, _) = l.accept().await.unwrap(); let (app, rx) = (app.clone(), rx.clone());
        tokio::spawn(async move {
            let (mut b, mut t) = (vec![], [0u8; 65536]);
            let end = loop { let n = s.read(&mut t).await.unwrap_or(0); if n == 0 { return } b.extend_from_slice(&t[..n]); if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") { break i } };
            let len: usize = String::from_utf8_lossy(&b[..end]).lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|x| x.trim().parse().unwrap())).unwrap_or(0);
            while b.len() < end + 4 + len { let n = s.read(&mut t).await.unwrap_or(0); if n == 0 { return } b.extend_from_slice(&t[..n]) }
            let v: serde_json::Value = serde_json::from_slice(&b[end + 4..]).unwrap_or_default();
            let out = if v["cmd"] == "__events" {
                let mut r = rx.lock().await; let mut e = vec![];
                if let Ok(Ok(x)) = tokio::time::timeout(std::time::Duration::from_secs(5), r.recv()).await { e.push(x) }
                while let Ok(x) = r.try_recv() { e.push(x) }
                serde_json::json!({ "ok": e })
            } else { match app.call(v["cmd"].as_str().unwrap_or(""), v["args"].clone()).await { Ok(x) => serde_json::json!({ "ok": x }), Err(x) => serde_json::json!({ "err": x }) } };
            let o = out.to_string();
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{o}", o.len()).as_bytes()).await;
        });
    }
}
