//! Pass only a complete, canonical registry from stdin to the nightly canary.

use oce_registry::{Index, MAX_INDEX_BYTES};
use std::io::{self, Read, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    io::stdin()
        .take(MAX_INDEX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Index::read(&bytes)?;
    io::stdout().write_all(&bytes)?;
    Ok(())
}
