// Windows launcher for build tools that require a native Cargo entry point.
use std::{env, io, process::{self, Command}};

fn main() -> io::Result<()> {
    let root = env::current_exe()?.parent().unwrap().to_path_buf();
    let tools = root.join(".tools");
    let cargo_home = tools.join("cargo");
    let rust_home = tools.join("rust");
    let host = "x86_64-pc-windows-gnu";
    let toolchain = rust_home.join(format!("toolchains/stable-{host}"));
    let bin = toolchain.join("bin");
    let mut paths = vec![
        bin.clone(),
        tools.join("binutils/mingw64/bin"),
        toolchain.join(format!("lib/rustlib/{host}/bin/self-contained")),
    ];
    paths.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    let status = Command::new(bin.join("cargo.exe"))
        .current_dir(root)
        .env("CARGO_HOME", cargo_home)
        .env("RUSTUP_HOME", rust_home)
        .env("PATH", env::join_paths(paths).map_err(io::Error::other)?)
        .args(env::args_os().skip(1))
        .status()?;
    process::exit(status.code().unwrap_or(1));
}
