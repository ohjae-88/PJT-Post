// 배포 빌드는 검은 콘솔 창 없이 화면만 띄운다. 명령줄로 부르면 부른 창의 콘솔에 붙어서 글을 낸다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod epost;
mod excel;
mod gui;
mod shortcut;
mod store;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        gui::run();
    } else {
        cli::attach_console();
        let code = cli::run(args);
        std::process::exit(code);
    }
}
