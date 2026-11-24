#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use serde_json::Value;
use shardglass_core::{store::Keychain, App};
use std::sync::Arc;
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn call(handle: tauri::AppHandle, app: tauri::State<'_, Arc<App>>, cmd: String, args: Value) -> Result<Value, String> {
    if cmd == "file.save" {
        let (name, body) = (args["name"].as_str().unwrap_or("file").to_string(), args["body"].as_str().unwrap_or("").to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        handle.dialog().file().set_file_name(name).save_file(move |p| { let _ = tx.send(p); });
        let Some(p) = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten()).await.map_err(|e| e.to_string())? else { return Ok(Value::Bool(false)) };
        std::fs::write(p.into_path().map_err(|e| e.to_string())?, body).map_err(|e| format!("The file couldn’t be saved: {e}"))?;
        return Ok(Value::Bool(true));
    }
    app.inner().call(&cmd, args).await
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|a, _, _| { if let Some(w) = a.get_webview_window("main") { let _ = w.unminimize(); let _ = w.set_focus(); } }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|a| {
            let app = App::new(a.path().app_data_dir()?, Arc::new(Keychain::default()));
            let (mut rx, h) = (app.events.subscribe(), a.handle().clone());
            tauri::async_runtime::spawn(async move { loop { match rx.recv().await { Ok(e) => { let _ = h.emit("app", e); } Err(e) if e.to_string().contains("lagged") => {} Err(_) => break } } });
            a.manage(app);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("Shardglass couldn’t start");
}
