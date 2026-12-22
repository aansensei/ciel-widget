#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let mut args = std::env::args().skip_while(|arg| arg != "--agent-done");
    if args.next().is_some() {
        let tool = args.next().unwrap_or_default();
        std::process::exit(ciel_lib::run_agent_hook_mode(&tool));
    }
    if std::env::args().any(|arg| arg == "--claude-statusline") {
        let code = ciel_lib::run_claude_statusline_mode();
        std::process::exit(code);
    }
    ciel_lib::run()
}
