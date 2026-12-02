use anyhow::{ensure, Context, Result};
use hydra::evolution::{sha256_file, verify_signed_manifest, SignedReleaseManifest};
use secp256k1::{ecdsa, Message, PublicKey, SecretKey};
use std::{env, fs, path::PathBuf};

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    ensure!(
        args.len() == 3,
        "expected version, executable path, output directory"
    );
    let version = args[0].to_str().context("invalid release version")?;
    let exe = PathBuf::from(&args[1]);
    let out = PathBuf::from(&args[2]);
    let expected_public_key = env::var("HYDRA_RELEASE_PUBLIC_KEY").context("missing public key")?;
    let secret_hex =
        env::var("HYDRA_RELEASE_SIGNING_KEY").context("missing protected signing key")?;
    let secret_bytes: [u8; 32] = hex::decode(secret_hex.trim())
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .context("signing key must be a 32-byte hex scalar")?;
    let secret = SecretKey::from_secret_bytes(secret_bytes).context("invalid signing scalar")?;
    let expected_public_key = expected_public_key
        .parse::<PublicKey>()
        .context("invalid pinned public key")?;
    ensure!(
        PublicKey::from_secret_key(&secret) == expected_public_key,
        "signing key does not match pinned public key"
    );
    let manifest = SignedReleaseManifest {
        schema_version: 1,
        version: version.into(),
        tag: format!("v{version}"),
        asset_name: exe
            .file_name()
            .and_then(|s| s.to_str())
            .context("invalid asset name")?
            .into(),
        asset_size: fs::metadata(&exe)?.len(),
        asset_sha256: sha256_file(&exe)?,
        published_at: chrono::Utc::now().to_rfc3339(),
    };
    let bytes = serde_json::to_vec_pretty(&manifest)?;
    let digest: [u8; 32] = hex::decode(hydra::evolution::sha256_bytes(&bytes))?
        .try_into()
        .expect("SHA-256 length");
    let sig = hex::encode(ecdsa::sign(Message::from_digest(digest), &secret).serialize_compact());
    ensure!(
        verify_signed_manifest(
            &bytes,
            &sig,
            Some(&expected_public_key.to_string()),
            version,
            &manifest.asset_name,
            manifest.asset_size,
            &manifest.asset_sha256
        )
        .is_cryptographically_verified(),
        "signed output did not pass updater verification"
    );
    fs::write(
        out.join(format!("hydra-{version}-signed-manifest.json")),
        bytes,
    )?;
    fs::write(
        out.join(format!("hydra-{version}-signed-manifest.sig")),
        sig,
    )?;
    Ok(())
}
