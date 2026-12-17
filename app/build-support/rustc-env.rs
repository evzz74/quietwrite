use std::{env, io, process::{self,Command}};
fn main()->io::Result<()> {
    let exe=env::current_exe()?;
    let tools=exe.parent().unwrap().parent().unwrap().join(".tools/binutils/mingw64/bin");
    let mut paths=vec![tools];
    paths.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    let mut args=env::args_os().skip(1);
    let status=Command::new(args.next().unwrap()).args(args).env("PATH",env::join_paths(paths).map_err(io::Error::other)?).status()?;
    process::exit(status.code().unwrap_or(1));
}
