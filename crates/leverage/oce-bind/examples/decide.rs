//! Run the embedded producer directly: request, subject, equipment index.
use std::io::{Read, Write};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let mut next = |n: usize| -> Result<_, Box<dyn std::error::Error>> {
        let mut b = vec![];
        std::fs::File::open(args.next().ok_or("expected request, subject and index")?)?
            .take(n as u64 + 1)
            .read_to_end(&mut b)?;
        Ok(b)
    };
    let report = oce_bind::bind(
        &next(oce_bind::MAX_BYTES)?,
        &next(oce_api::MAX_CXF_BYTES)?,
        &next(oce_bind::MAX_BYTES)?,
    )?;
    std::io::stdout().write_all(&oce_bind::encode(&report)?)?;
    Ok(())
}
