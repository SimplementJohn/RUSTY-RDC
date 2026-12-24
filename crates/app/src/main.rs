#![windows_subsystem = "windows"]

fn main() {
    // A program for Windows has no terminal to write to.
    #[cfg(target_os = "linux")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--version")
    {
        println!("RUSTY-RDC {}", app::version());
        return;
    }
    #[cfg(target_os = "linux")]
    // SAFETY: nothing runs yet.
    unsafe {
        win::process::prepare();
    }
    #[cfg(target_os = "linux")]
    if win::process::is_game_mode() {
        credentials::never_ask();
    }
    let line = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned());
    app::start(line.collect());
}
