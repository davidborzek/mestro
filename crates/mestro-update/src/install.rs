//! Writing a new image into the prepared slot, verified before
//! anything is booted: against the expected sha256, against what
//! the store reads back behind the cache, and — when one is
//! given — against the minisign signature, whose verdict lands
//! before the trial boot is armed.

use crate::signature;
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{self, Read, Write};

use crate::{sha256_hex, BootControl, UpdateTarget};

const MIB: u64 = 1024 * 1024;

/// the update's failure modes; the messages are what the uploading
/// client and the SSH user see
#[derive(Debug)]
pub enum Error {
    /// the update would overwrite the running slot
    RunningSlot(String),
    /// this boot is an undecided trial; committing or abandoning
    /// it comes before any new install
    UndecidedTrial,
    /// the image did not hash to the expected sha256
    ShaMismatch { got: String, want: String },
    /// what the store read back is not what was written
    CorruptedWrite,
    /// the image does not fit on the boot partition: refused before
    /// anything on it was touched
    NoSpace { needed: u64, free: u64 },
    /// the boot partition ran full while the image was streamed in
    /// (the length was not known up front)
    StorageFull,
    /// the minisign signature: refused or failed to verify; the
    /// text is the verifier's own
    Signature(signature::Error),
    /// the slot store could not be read or written
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RunningSlot(slot) => {
                write!(f, "refusing to overwrite the running slot {slot}")
            }
            Self::UndecidedTrial => write!(
                f,
                "this boot is an undecided trial (commit or abandon it first)"
            ),
            Self::ShaMismatch { got, want } => {
                write!(f, "sha256 mismatch: got {got}, want {want}")
            }
            Self::CorruptedWrite => write!(f, "corrupted write on the boot partition"),
            Self::NoSpace { needed, free } => write!(
                f,
                "not enough space on the boot partition: the update needs {} MiB, {} MiB are free",
                needed.div_ceil(MIB),
                free / MIB
            ),
            Self::StorageFull => write!(f, "the boot partition ran full while writing the image"),
            Self::Signature(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Signature(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// a finished update: the slot that was written and the sha256 that
/// landed on it
#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub slot: String,
    pub sha256: String,
}

/// stream the image into the prepared slot while hashing it, then
/// arm the trial boot of it. The write must survive checks — the
/// expected sha256, the minisign signature (fed the same bytes in
/// the same loop, checked before anything is armed), and the
/// store's own read-back, which sees the medium, not a cache: a
/// write that never reached the card is caught, not booted. Every
/// failure on the way — a stream that ends in an error included —
/// discards the slot, so a half-written image never gets a trial.
/// `signature` is the image's minisign verifier; None skips the
/// check (the entry points — the CLI, the web OTA — refuse an
/// unsigned image unless the build allows one,
/// `signature::ALLOW_UNSIGNED`)
pub fn install(
    backend: &mut dyn BootControl,
    target: &mut UpdateTarget,
    image: &mut dyn Read,
    expected_sha256: Option<&str>,
    signature: Option<signature::Verifier>,
) -> Result<Installed, Error> {
    let mut verifier = signature;
    let written = match stream_hashing(&mut target.sink, image, &mut verifier) {
        Ok(written) => written,
        Err(e) => {
            backend.discard(target);
            return Err(e);
        }
    };
    if let Some(expected) = expected_sha256 {
        if written != expected {
            backend.discard(target);
            return Err(Error::ShaMismatch {
                got: written,
                want: expected.to_string(),
            });
        }
    }
    if let Some(verifier) = verifier {
        match verifier.finish() {
            Ok(verified) => {
                // the trusted comment names the board this image is
                // for; a signed image for another board installs
                // nowhere here. Owned up front: the discard below
                // takes the backend mutably
                if let Some(board) = backend.board().map(String::from) {
                    if !signature::comment_matches_board(&verified.trusted_comment, &board) {
                        backend.discard(target);
                        return Err(Error::Signature(signature::Error::WrongBoard {
                            comment: verified.trusted_comment,
                            board,
                        }));
                    }
                }
            }
            Err(e) => {
                backend.discard(target);
                return Err(Error::Signature(e));
            }
        }
    }
    let on_store = match backend.read_back(target) {
        Ok(sha) => sha,
        Err(e) => {
            backend.discard(target);
            return Err(Error::Io(e));
        }
    };
    if on_store != written {
        backend.discard(target);
        return Err(Error::CorruptedWrite);
    }
    backend.arm_trial(target)?;
    Ok(Installed {
        slot: target.slot.clone(),
        sha256: written,
    })
}

/// stream into the store while hashing: the sha256 that was
/// written, and the signature's prehash of the same bytes
fn stream_hashing(
    store: &mut dyn Write,
    image: &mut dyn Read,
    signature: &mut Option<signature::Verifier>,
) -> Result<String, Error> {
    let mut hasher = Sha256::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let n = image.read(&mut chunk)?;
        if n == 0 {
            return Ok(sha256_hex(&hasher.finalize()));
        }
        hasher.update(&chunk[..n]);
        if let Some(verifier) = signature.as_mut() {
            verifier.update(&chunk[..n]);
        }
        store.write_all(&chunk[..n]).map_err(|e| match e.kind() {
            io::ErrorKind::StorageFull => Error::StorageFull,
            _ => Error::Io(e),
        })?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// a boot chain that keeps its "card" in memory: enough of a
    /// backend to test the update flow without any board
    struct FakeBoot {
        card: Arc<Mutex<Vec<u8>>>,
        armed: Vec<String>,
        discarded: Vec<String>,
        /// read back a corrupt copy of what was written
        corrupt_read_back: bool,
        /// the card takes this many bytes, then reports it is full
        capacity: usize,
    }

    impl FakeBoot {
        fn new() -> Self {
            Self {
                card: Arc::new(Mutex::new(Vec::new())),
                armed: Vec::new(),
                discarded: Vec::new(),
                corrupt_read_back: false,
                capacity: usize::MAX,
            }
        }
    }

    /// the store end of [`FakeBoot`]
    struct CardSink {
        card: Arc<Mutex<Vec<u8>>>,
        capacity: usize,
    }

    impl Write for CardSink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let mut card = self.card.lock().unwrap();
            if card.len() + bytes.len() > self.capacity {
                return Err(io::ErrorKind::StorageFull.into());
            }
            card.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl BootControl for FakeBoot {
        fn mount(&mut self) -> Result<(), Error> {
            Ok(())
        }
        fn release(&mut self) {}
        fn active(&self) -> io::Result<String> {
            Ok("slot-a".into())
        }
        fn pending(&self) -> io::Result<Option<String>> {
            Ok(None)
        }
        fn trial_boot(&self) -> bool {
            false
        }
        fn board(&self) -> Option<&str> {
            Some("pi4")
        }
        fn begin_update(&mut self, _image_len: Option<u64>) -> Result<UpdateTarget, Error> {
            Ok(UpdateTarget {
                slot: "slot-b".into(),
                running: "slot-a".into(),
                sink: Box::new(CardSink {
                    card: self.card.clone(),
                    capacity: self.capacity,
                }),
            })
        }
        fn read_back(&mut self, _target: &UpdateTarget) -> io::Result<String> {
            let mut hasher = Sha256::new();
            if self.corrupt_read_back {
                hasher.update(b"not what was written");
            } else {
                hasher.update(&*self.card.lock().unwrap());
            }
            Ok(sha256_hex(&hasher.finalize()))
        }
        fn discard(&mut self, target: &UpdateTarget) {
            self.discarded.push(target.slot.clone());
        }
        fn arm_trial(&mut self, target: &UpdateTarget) -> io::Result<()> {
            self.armed.push(target.slot.clone());
            Ok(())
        }
        fn commit(&mut self) -> Result<crate::Commit, Error> {
            Ok(crate::Commit::NoTrial)
        }
        fn abandon(&mut self) -> io::Result<Option<String>> {
            Ok(None)
        }
        fn reboot(&mut self, _into_trial: bool) -> io::Result<()> {
            Ok(())
        }
    }

    fn sha_of(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        sha256_hex(&hasher.finalize())
    }

    fn image() -> Vec<u8> {
        (0..100_000).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn install_streams_verifies_and_arms_the_trial() {
        let mut backend = FakeBoot::new();
        let mut target = backend.begin_update(None).unwrap();
        let image = image();
        let sha = sha_of(&image);
        let installed =
            install(&mut backend, &mut target, &mut &image[..], Some(&sha), None).unwrap();
        assert_eq!(
            installed,
            Installed {
                slot: "slot-b".into(),
                sha256: sha
            }
        );
        assert_eq!(*backend.card.lock().unwrap(), image);
        assert_eq!(backend.armed, ["slot-b"]);
        assert!(backend.discarded.is_empty());
    }

    /// the signature fixtures of [`signature`]'s tests: a real
    /// minisign key and image (tests/fixtures/minisign, with the
    /// vectors' README)
    const KEY: &str = include_str!("../tests/fixtures/minisign/test.pub");
    const SIG: &str = include_str!("../tests/fixtures/minisign/image.bin.minisig");
    const OTHER_BOARD_SIG: &str =
        include_str!("../tests/fixtures/minisign/image.bin.otherboard.minisig");
    const SIGNED_IMAGE: &str = include_str!("../tests/fixtures/minisign/image.bin");

    fn verifier(sig: &str) -> signature::Verifier {
        let keyring = signature::Keyring::from_texts(&[KEY]).unwrap();
        signature::Verifier::new(&keyring, sig).unwrap()
    }

    #[test]
    fn a_signed_image_is_verified_before_the_trial_is_armed() {
        let mut backend = FakeBoot::new();
        let mut target = backend.begin_update(None).unwrap();
        let mut image = SIGNED_IMAGE.as_bytes();
        let installed = install(
            &mut backend,
            &mut target,
            &mut image,
            None,
            Some(verifier(SIG)),
        )
        .unwrap();
        assert_eq!(installed.slot, "slot-b");
        assert_eq!(backend.armed, ["slot-b"]);
        assert!(backend.discarded.is_empty(), "a verified image boots");
    }

    #[test]
    fn a_signed_image_that_was_tampered_with_discards_the_slot() {
        // the signature is over the fixture image; this is not it
        let mut backend = FakeBoot::new();
        let mut target = backend.begin_update(None).unwrap();
        let image = SIGNED_IMAGE.replace("signature tests", "SIGNATURE tests");
        let err = install(
            &mut backend,
            &mut target,
            &mut image.as_bytes(),
            None,
            Some(verifier(SIG)),
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "the image does not match its signature");
        assert_eq!(backend.discarded, ["slot-b"]);
        assert!(backend.armed.is_empty(), "no trial of a bad signature");
    }

    #[test]
    fn a_signed_image_for_another_board_discards_the_slot() {
        // the signature is valid, the trusted comment names another
        // board: the anti-cross-board guard, not the crypto, refuses
        let mut backend = FakeBoot::new();
        let mut target = backend.begin_update(None).unwrap();
        let mut image = SIGNED_IMAGE.as_bytes();
        let err = install(
            &mut backend,
            &mut target,
            &mut image,
            None,
            Some(verifier(OTHER_BOARD_SIG)),
        )
        .unwrap_err();
        assert!(err.to_string().contains("another board"), "{err}");
        assert!(err.to_string().contains("cm4"), "{err}");
        assert_eq!(backend.discarded, ["slot-b"]);
        assert!(
            backend.armed.is_empty(),
            "no trial of another board's image"
        );
    }

    #[test]
    fn a_sha_mismatch_discards_the_slot_and_arms_nothing() {
        let mut backend = FakeBoot::new();
        let mut target = backend.begin_update(None).unwrap();
        let image = image();
        let err = install(&mut backend, &mut target, &mut &image[..], Some("0"), None).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!("sha256 mismatch: got {}, want 0", sha_of(&image))
        );
        assert_eq!(backend.discarded, ["slot-b"]);
        assert!(backend.armed.is_empty(), "no trial of a bad image");
    }

    #[test]
    fn a_corrupted_read_back_discards_the_slot_and_arms_nothing() {
        let mut backend = FakeBoot {
            corrupt_read_back: true,
            ..FakeBoot::new()
        };
        let mut target = backend.begin_update(None).unwrap();
        let image = image();
        let err = install(&mut backend, &mut target, &mut &image[..], None, None).unwrap_err();
        assert_eq!(err.to_string(), "corrupted write on the boot partition");
        assert_eq!(backend.discarded, ["slot-b"]);
        assert!(backend.armed.is_empty(), "no trial of a bad write");
    }

    #[test]
    fn without_an_expected_sha_the_written_hash_is_reported() {
        let mut backend = FakeBoot::new();
        let mut target = backend.begin_update(None).unwrap();
        let image = image();
        let installed = install(&mut backend, &mut target, &mut &image[..], None, None).unwrap();
        assert_eq!(installed.sha256, sha_of(&image));
        assert_eq!(backend.armed, ["slot-b"]);
    }

    #[test]
    fn a_broken_stream_discards_the_slot_and_arms_nothing() {
        // a reader that dies mid-image (the web upload's socket
        // broke): what was written so far must not survive
        struct BrokenStream;
        impl Read for BrokenStream {
            fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "upload ended early",
                ))
            }
        }
        let mut backend = FakeBoot::new();
        let mut target = backend.begin_update(None).unwrap();
        let err = install(&mut backend, &mut target, &mut BrokenStream, None, None).unwrap_err();
        assert!(err.to_string().contains("upload ended early"));
        assert_eq!(backend.discarded, ["slot-b"]);
        assert!(backend.armed.is_empty());
    }

    #[test]
    fn a_full_card_discards_the_slot_and_arms_nothing() {
        // the card fills up mid-image (no length was known up
        // front): the partial slot must not survive
        let mut backend = FakeBoot {
            capacity: 10_000,
            ..FakeBoot::new()
        };
        let mut target = backend.begin_update(None).unwrap();
        let image = image();
        let err = install(&mut backend, &mut target, &mut &image[..], None, None).unwrap_err();
        assert!(matches!(err, Error::StorageFull), "{err}");
        assert_eq!(backend.discarded, ["slot-b"]);
        assert!(backend.armed.is_empty(), "no trial of a partial write");
    }

    #[test]
    fn the_no_space_refusal_names_both_sizes_in_mib() {
        let err = Error::NoSpace {
            needed: 80 * MIB + 1,
            free: 79 * MIB + 5,
        };
        assert_eq!(
            err.to_string(),
            "not enough space on the boot partition: the update needs 81 MiB, 79 MiB are free"
        );
    }

    #[test]
    fn the_running_slot_is_named_in_the_refusal() {
        assert_eq!(
            Error::RunningSlot("Image.a".into()).to_string(),
            "refusing to overwrite the running slot Image.a"
        );
    }
}
