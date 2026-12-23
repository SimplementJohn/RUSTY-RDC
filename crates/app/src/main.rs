#![windows_subsystem = "windows"]

fn main() {
    let arguments = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned());
    app::run(app::Arguments::parse(arguments), rdpfile::Store::for_user().ok());
}
