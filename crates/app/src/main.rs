#![windows_subsystem = "windows"]

fn main() {
    let line = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned());
    app::start(line.collect());
}
