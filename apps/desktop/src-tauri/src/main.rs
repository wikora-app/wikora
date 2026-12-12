// Sem janela de console extra no Windows em modo release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    wikora_desktop_lib::run()
}
