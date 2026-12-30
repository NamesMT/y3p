//! Writes the seeds of every target to the corpus.

use std::fs;
use std::path::Path;

fn main() -> std::io::Result<()> {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    for seed in y3p_import_fuzz::seeds() {
        let target = corpus.join(seed.target);
        fs::create_dir_all(&target)?;
        fs::write(target.join(seed.name), seed.data)?;
    }
    Ok(())
}
