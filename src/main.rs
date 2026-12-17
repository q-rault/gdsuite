mod app;
mod baseline;
mod bundled;
mod cli;
mod config;
mod config_command;
mod editor_addon;
mod godot_upgrade;
mod health;
mod hook;
mod impact;
mod lsp;
mod output;
mod plan;
mod process;
mod renaming;
mod scene;
mod script_map;
mod self_update;
mod signals;
mod tool_pins;
mod tooling;
mod typing;
mod unused;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    if let Some(code) = bundled::dispatch(&args) {
        return code;
    }

    match app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if let Some(command_error) = error.downcast_ref::<app::CommandError>() {
                eprintln!("error: {}", command_error.message);
                return ExitCode::from(command_error.code);
            }

            eprintln!("error: {error:?}");
            ExitCode::from(app::EXIT_INTERNAL_ERROR)
        }
    }
}
