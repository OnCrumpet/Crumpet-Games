// On Windows, don't open a console window next to the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

/// A picture let go of is given back to the system at once. (The C library otherwise
/// learns, from the first large ones, to keep such memory for itself: tens of megabytes
/// of it after a scroll through a large library.)
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn give_back_what_is_large() {
    // SAFETY: a plain call, made before there is a second thread.
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024) };
}

fn main() -> std::process::ExitCode {
    if std::env::args().skip(1).any(|a| a == "--version" || a == "-V") {
        println!("crumpet-games {}", env!("CARGO_PKG_VERSION"));
        return std::process::ExitCode::SUCCESS;
    }
    let options = match crumpet_games::Options::from_args(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return std::process::ExitCode::from(2);
        }
    };
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    give_back_what_is_large();
    match crumpet_games::run(options) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
