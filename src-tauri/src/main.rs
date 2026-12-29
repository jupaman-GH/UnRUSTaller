// Evita abrir la consola en la version release de Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    uninrustable_lib::run()
}
