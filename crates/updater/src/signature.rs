use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use semver::Version;

use crate::Error;

/// What the release workflow signs. Naming the version and architecture stops an old or foreign signed build from
/// being offered as a newer one. Keep in step with `.github/workflows/build.yml`.
fn message(version: &Version, arch: &str, program: &[u8]) -> String {
    let hash: String = digest(&SHA256, program)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("rusty-rdc update v{version} {arch} sha256:{hash}\n")
}

pub(crate) fn verify(key: &str, version: &Version, arch: &str, program: &[u8], signature: &str) -> Result<(), Error> {
    let key = STANDARD.decode(key).map_err(|_| Error::NoKey)?;
    let signature = STANDARD.decode(signature.trim()).map_err(|_| Error::Signature)?;
    UnparsedPublicKey::new(&ED25519, key)
        .verify(message(version, arch, program).as_bytes(), &signature)
        .map_err(|_| Error::Signature)
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};

    use super::*;

    #[test]
    fn the_key_in_the_program_is_a_key() {
        assert_eq!(STANDARD.decode(crate::PUBLIC_KEY).unwrap().len(), 32);
    }

    #[test]
    fn only_the_signed_bytes_version_and_architecture_pass() {
        let pair = Ed25519KeyPair::generate().unwrap();
        let key = STANDARD.encode(pair.public_key().as_ref());
        let version = Version::new(1, 2, 3);
        let signature = STANDARD.encode(pair.sign(message(&version, "x64", b"program").as_bytes()).as_ref());

        assert!(verify(&key, &version, "x64", b"program", &signature).is_ok());
        assert!(verify(&key, &version, "x64", b"tampered", &signature).is_err());
        assert!(verify(&key, &Version::new(1, 2, 4), "x64", b"program", &signature).is_err());
        assert!(verify(&key, &version, "arm64", b"program", &signature).is_err());
        assert!(verify(&key, &version, "x64", b"program", "").is_err());
        let other = Ed25519KeyPair::generate().unwrap();
        let other = STANDARD.encode(other.public_key().as_ref());
        assert!(verify(&other, &version, "x64", b"program", &signature).is_err());
    }

    /// The exact text, because the workflow writes it with `printf`.
    #[test]
    fn the_message_is_what_the_workflow_signs() {
        assert_eq!(
            message(&Version::new(0, 2, 0), "x64", b""),
            "rusty-rdc update v0.2.0 x64 sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\n"
        );
    }
}
