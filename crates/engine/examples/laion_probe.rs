//! Independent LAION/OpenCLIP parity probe. No model weights are bundled.
#[cfg(feature = "clip")]
fn main() -> anyhow::Result<()> {
    use photo_engine::{Objective, clip::ClipObjective};
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};

    let mut args = std::env::args().skip(1);
    let checkpoint = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("checkpoint path required"))?;
    let output = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("new report path required"))?;
    let mut bytes = Vec::new();
    std::fs::File::open(checkpoint)?
        .take(605_157_885)
        .read_to_end(&mut bytes)?;
    anyhow::ensure!(
        bytes.len() == 605_157_884,
        "Unexpected LAION checkpoint size"
    );
    use std::fmt::Write as _;
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(&bytes) {
        let _ = write!(hash, "{byte:02x}");
    }
    anyhow::ensure!(
        hash == "74813fbcdc750f235c9784c367ca1394d2a5c25eb0aac92761752ac239db7cff",
        "LAION checkpoint hash mismatch"
    );
    let original: Vec<f32> = (0..32 * 32 * 3)
        .map(|i| 0.2 + (i % 255) as f32 / 500.)
        .collect();
    let model = ClipObjective::from_bytes(bytes, 32, 32)?;
    let embedding = model.normalized_embedding(&original)?;
    let (loss, gradient) = model.loss_gradient(&original)?;
    let report = serde_json::json!({
        "schema_version": 1,
        "checkpoint_sha256": hash,
        "preprocessing": "bilinear stretch to 224x224; CLIP normalization",
        "input": "deterministic synthetic RGB 32x32",
        "embedding": embedding,
        "feature_energy": model.feature_energy(&original)?,
        "loss": loss,
        "gradient": gradient,
        "ai_efficacy": "not evaluated"
    });
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    file.write_all(&serde_json::to_vec_pretty(&report)?)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(not(feature = "clip"))]
fn main() {
    eprintln!("Build with --features clip");
}
