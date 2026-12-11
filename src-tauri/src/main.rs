// Empêche l'ouverture d'une console Windows en mode release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Permet `diktation --toggle` (idéal pour les raccourcis Hyprland / Sway / Wayland)
    // sans lancer une seconde instance.
    if std::env::args().any(|a| a == "--toggle" || a == "--dictate")
        && diktation_desktop_lib::send_ipc_command("toggle")
    {
        return;
    }
    diktation_desktop_lib::run()
}
