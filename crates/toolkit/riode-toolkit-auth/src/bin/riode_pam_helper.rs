// Responsibility: The `riode-pam-helper` binary — parse argv and hand the inherited descriptor to
// one conversation.

fn main() {
    let mut fd: Option<i32> = None;
    let mut config_dir = String::new();
    let mut service = String::new();
    let mut user = String::new();
    let mut stub_script: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let Some(value) = args.next() else { break };
        match flag.as_str() {
            "--fd" => fd = value.parse().ok(),
            "--config-dir" => config_dir = value,
            "--service" => service = value,
            "--user" => user = value,
            // Named by the parent that spawned us; never an environment variable, so nothing in the
            // ambient shell can turn a conversation into a script (`roadmap/audit.md` H6).
            "--stub-script" => stub_script = Some(value),
            _ => {}
        }
    }
    let Some(fd) = fd else {
        eprintln!("riode-pam-helper: --fd is required");
        std::process::exit(2);
    };
    std::process::exit(
        riode_toolkit_auth::run_helper()
            .fd(fd)
            .config_dir(&config_dir)
            .service(&service)
            .user(&user)
            .maybe_stub_script(stub_script.as_deref())
            .call(),
    );
}
