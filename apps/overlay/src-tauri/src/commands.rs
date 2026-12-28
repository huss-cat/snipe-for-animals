use super::{Area, SharedPage, place};
use huss_bot::controller::{Menu, Shared, Size, Snapshot};
use std::process::Command;
use std::sync::{Arc, PoisonError};
use tauri::{State, WebviewWindow};

const DISCORD: &str = "https://discord.gg/was5BQcfN9";

#[tauri::command]
pub fn snapshot(shared: State<'_, Arc<Shared>>) -> Option<Snapshot> {
    shared.latest()
}

#[tauri::command]
pub fn bind(shared: State<'_, Arc<Shared>>, id: &str) {
    shared.bind(id);
}

#[tauri::command]
pub fn aim(shared: State<'_, Arc<Shared>>, id: &str, target: usize) {
    shared.aim(id, target);
}

#[tauri::command]
pub fn choose(shared: State<'_, Arc<Shared>>, id: &str, choice: usize) {
    shared.choose(id, choice);
}

#[tauri::command]
pub fn choose_equip(shared: State<'_, Arc<Shared>>, choice: usize) {
    shared.choose_equip(choice);
}

#[tauri::command]
pub fn choose_rejoin(shared: State<'_, Arc<Shared>>, choice: usize) {
    shared.choose_rejoin(choice);
}

#[tauri::command]
pub fn go_for_rare_spawns(shared: State<'_, Arc<Shared>>, on: bool) {
    shared.go_for_rare_spawns(on);
}

#[tauri::command]
pub fn use_lucky_snipe(shared: State<'_, Arc<Shared>>, rarity: String, on: bool) {
    shared.use_lucky_snipe(&rarity, on);
}

#[tauri::command]
pub fn show(shared: State<'_, Arc<Shared>>, menu: Option<Menu>) {
    shared.show(menu);
}

#[tauri::command]
pub fn resize(shared: State<'_, Arc<Shared>>, size: Size) {
    shared.resize(size);
}

#[tauri::command]
pub fn install_update(shared: State<'_, Arc<Shared>>) {
    shared.install_update();
}

#[tauri::command]
pub fn clickable(page: State<'_, Arc<SharedPage>>, areas: Vec<Area>) {
    page.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clickable = areas;
}

#[tauri::command]
pub fn fit(
    overlay: WebviewWindow,
    page: State<'_, Arc<SharedPage>>,
    scale: f64,
) -> tauri::Result<()> {
    page.lock().unwrap_or_else(PoisonError::into_inner).scale = scale;
    place(&overlay, scale)
}

#[tauri::command]
pub fn open_discord() {
    let _ = Command::new("explorer").arg(DISCORD).spawn();
}
