// iroh and iroh-relay also request a standalone cdylib, which needs Apple's linker.
// Only its Rust library is consumed by the iPhone static archive.
use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, Write},
    process::{self, Command},
};

fn strip_cdylib(args: &mut Vec<OsString>) -> bool {
    let target = args
        .windows(2)
        .any(|a| a[0] == "--crate-name" && (a[1] == "iroh_relay" || a[1] == "iroh"));
    if target
        && let Some(i) = args
            .windows(2)
            .position(|a| a[0] == "--crate-type" && a[1] == "cdylib")
    {
        args.drain(i..i + 2);
        return true;
    }
    false
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let mut rustc = Command::new(args.next().expect("missing rustc path"));
    let mut args: Vec<_> = args.collect();
    // Long Windows worktree paths make Cargo pass a response file. Keep it
    // in that form so that the adjusted command still fits the OS limit.
    let mut scratch = None;
    if let [arg] = args.as_slice()
        && let Some(path) = arg.to_str().and_then(|s| s.strip_prefix('@'))
    {
        let content = fs::read_to_string(path)?;
        let mut flags: Vec<_> = content.lines().map(OsString::from).collect();
        if strip_cdylib(&mut flags) {
            let path = env::current_exe()?.with_file_name(format!("ios-{}.args", process::id()));
            let mut out = fs::File::create_new(&path)?;
            for flag in flags {
                writeln!(out, "{}", flag.to_string_lossy())?;
            }
            let mut name = OsString::from("@");
            name.push(&path);
            args = vec![name];
            scratch = Some(path);
        }
    } else {
        strip_cdylib(&mut args);
    }
    let status = rustc.args(args).status();
    if let Some(path) = scratch {
        fs::remove_file(path)?;
    }
    process::exit(status?.code().unwrap_or(1));
}
