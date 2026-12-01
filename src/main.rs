#![windows_subsystem = "windows"]

mod app;
mod cli;
mod native;
mod renderer;
mod settings;
mod state;

fn main() {
    let args = cli::CliArgs::parse();
    if let Err(err) = app::run(args) {
        eprintln!("Focus Lock failed to start: {err}");
    }
}
