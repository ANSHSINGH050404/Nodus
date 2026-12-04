#![cfg_attr(windows, windows_subsystem = "windows")]

use nodus::app;

fn main() {
    nodus::diagnostics::initialize();
    app::run();
}
