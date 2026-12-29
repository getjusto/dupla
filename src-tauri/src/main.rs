// Without a terminal of its own.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    dupla::run();
}
