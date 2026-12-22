#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|arg| arg == "--claude-statusline") {
        let code = ciel_lib::run_claude_statusline_mode();
        std::process::exit(code);
    }
    ciel_lib::run()
}
