#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let arguments: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match vmlh_launcher::run_from_args(arguments) {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            let message = format!("{error:#}");
            eprintln!("vmlh-run: {message}");
            vmlh_launcher::log_event(&format!("error: {message}"));
            vmlh_launcher::report_error(&message);
            std::process::exit(10);
        }
    }
}
