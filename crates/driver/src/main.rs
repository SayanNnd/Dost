fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !dost_driver::main(&args) {
        eprintln!("Use: dost-driver --driver <pid of the app>   (Windows, Linux on X11)   or   dost-driver --practice-driver");
        std::process::exit(2);
    }
}
