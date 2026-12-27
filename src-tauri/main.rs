// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![open_minecraft])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[tauri::command]
fn open_minecraft() -> Result<(), String> {
    // Попытка открыть Minecraft через стандартный способ
    match std::process::Command::new("minecraft")
        .output() {
            Ok(_) => Ok(()),
            Err(e) => Err(format!("Failed to open Minecraft: {}", e)),
        }
}