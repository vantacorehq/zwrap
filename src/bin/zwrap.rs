#![forbid(unsafe_code)]

use std::env;
use std::io::{self, Read, Write};
use std::process::ExitCode;

const CAP: usize = zwrap::DEFAULT_MAX_OUTPUT;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

fn run() -> Result<(), ExitCode> {
    let mut args = env::args().skip(1);
    let cmd = args.next();
    let flag = args.next();
    if args.next().is_some() {
        return usage();
    }
    let decode = match flag.as_deref() {
        None => false,
        Some("-d") => true,
        _ => return usage(),
    };
    let input = read_stdin().map_err(|_| fail("read stdin"))?;
    let output = match (cmd.as_deref(), decode) {
        (Some("raw"), false) => zwrap::deflate(&input),
        (Some("raw"), true) => zwrap::inflate(&input).map_err(show)?,
        (Some("zlib"), false) => zwrap::zlib_compress(&input),
        (Some("zlib"), true) => zwrap::zlib_decompress(&input).map_err(show)?,
        (Some("gzip"), false) => zwrap::gzip_compress(&input),
        (Some("gzip"), true) => zwrap::gzip_decompress(&input).map_err(show)?,
        _ => return usage(),
    };
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(&output)
        .map_err(|_| fail("write stdout"))?;
    Ok(())
}

fn read_stdin() -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    let mut stdin = io::stdin().lock();
    loop {
        let n = stdin.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if out.len() + n > CAP {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "stdin exceeds 32MiB",
            ));
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

fn show(err: zwrap::Error) -> ExitCode {
    let _ = writeln!(io::stderr(), "zwrap: {err}");
    ExitCode::from(1)
}

fn fail(msg: &str) -> ExitCode {
    let _ = writeln!(io::stderr(), "zwrap: {msg}");
    ExitCode::from(1)
}

fn usage() -> Result<(), ExitCode> {
    let _ = writeln!(
        io::stderr(),
        "usage: zwrap {{raw|zlib|gzip}} [-d] < input > output"
    );
    Err(ExitCode::from(2))
}
