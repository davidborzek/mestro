//! The update signature: minisign's prehashed Ed25519 format
//! ("ED") — what `minisign -S` writes, so anyone can check a
//! release with the stock `minisign -V` CLI. Everything here is
//! pure (parsing and crypto, no I/O): a [`Verifier`] is built from
//! the `.minisig` text up front, so a bad signature fails an
//! upload before the image streams; it is fed the image's chunks
//! while they are written, and its verdict lands before the trial
//! boot is armed.
//!
//! Two signatures are checked, exactly like `minisign -V`: the
//! image's own (over the BLAKE2b-512 of its bytes) and the trusted
//! comment's (over the image signature followed by the comment
//! text). The trusted comment carries the image's version and
//! target board (`mestro <version> <board>`), which the installer
//! checks against the board it runs on — an image signed for
//! another board is refused even though its signature is valid.
//!
//! The keys: every `*.pub` under `$MESTRO_OTA_KEYS` (build time,
//! default the crate's own `keys/` — the release key and a
//! reserve for rotation) is embedded by build.rs; their secret
//! halves live in the repository's Actions secrets, never on a
//! device.

use base64ct::{Base64, Encoding as _};
use blake2::{Blake2b512, Digest};
use ring::signature::{UnparsedPublicKey, ED25519};
use std::fmt;

/// the public key's algorithm: "Ed", an Ed25519 key
const KEY_ALGO: &[u8] = b"Ed";
/// the signature algorithm accepted: "ED", Ed25519 over the
/// BLAKE2b-512 of the image — the prehashed form `minisign -S`
/// writes today
const SIG_ALGO: &[u8] = b"ED";
/// the key id: 8 bytes, little-endian in the key and the signature
const KEY_ID_BYTES: usize = 8;
const KEY_BYTES: usize = 32;
const SIGNATURE_BYTES: usize = 64;

/// the key id as minisign shows it: uppercase hex of the
/// little-endian bytes read as a number (the last byte first)
fn key_id_hex(id: &[u8]) -> String {
    id.iter().rev().map(|byte| format!("{byte:02X}")).collect()
}

/// a failure of the signature check; the text is what the
/// uploading client and the SSH user see
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// not a minisign key or signature: what is wrong, in short
    Malformed(&'static str),
    /// a legacy, non-prehashed "Ed" signature: refused
    Legacy,
    /// the key that signed is not one of the trusted keys
    UnknownKey { id: String },
    /// the image does not hash to what was signed
    BadSignature,
    /// the trusted comment was changed after signing
    BadComment,
    /// the signature verifies, but the trusted comment names
    /// another board: an image for a different device
    WrongBoard { comment: String, board: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(what) => write!(f, "not a minisign signature: {what}"),
            Self::Legacy => write!(
                f,
                "legacy (non-prehashed) signature refused: only ED signatures are accepted"
            ),
            Self::UnknownKey { id } => write!(f, "signed by an untrusted key ({id})"),
            Self::BadSignature => write!(f, "the image does not match its signature"),
            Self::BadComment => write!(
                f,
                "the trusted comment does not verify: it was changed after signing"
            ),
            Self::WrongBoard { comment, board } => write!(
                f,
                "the update is for another board (its trusted comment says \
                 \"{comment}\", this is {board})"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// one trusted minisign public key: its id and its Ed25519 key
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKey {
    key_id: [u8; KEY_ID_BYTES],
    key: [u8; KEY_BYTES],
}

impl PublicKey {
    /// parse the public key from its file (an untrusted comment
    /// line, then the base64 key) or from the bare base64 line
    pub fn parse(text: &str) -> Result<Self, Error> {
        let encoded = text
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .ok_or(Error::Malformed("the key is empty"))?;
        let decoded = Base64::decode_vec(encoded.trim())
            .map_err(|_| Error::Malformed("the key is not valid base64"))?;
        if decoded.len() != 2 + KEY_ID_BYTES + KEY_BYTES {
            return Err(Error::Malformed(
                "the key is not 42 bytes (algorithm, key id, key)",
            ));
        }
        if !decoded.starts_with(KEY_ALGO) {
            return Err(Error::Malformed(
                "the key's algorithm is not Ed (an Ed25519 key)",
            ));
        }
        Ok(Self {
            key_id: decoded
                .get(2..2 + KEY_ID_BYTES)
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or(Error::Malformed("the key id is short"))?,
            key: decoded
                .get(2 + KEY_ID_BYTES..)
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or(Error::Malformed("the key is short"))?,
        })
    }

    /// the key id, the uppercase hex minisign shows
    pub fn key_id(&self) -> String {
        key_id_hex(&self.key_id)
    }
}

/// the trusted keys. The signature's key id picks the key that
/// signed, so a rotation keeps both keys accepted until the old
/// one is dropped
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keyring {
    keys: Vec<PublicKey>,
}

impl Keyring {
    /// parse every public key text (whole `.pub` files); a keyring
    /// needs at least one key
    pub fn from_texts(texts: &[&str]) -> Result<Self, Error> {
        if texts.is_empty() {
            return Err(Error::Malformed("no public keys"));
        }
        Ok(Self {
            keys: texts
                .iter()
                .map(|text| PublicKey::parse(text))
                .collect::<Result<_, _>>()?,
        })
    }

    /// the key with this id, if the keyring trusts it
    fn find(&self, key_id: &[u8; KEY_ID_BYTES]) -> Option<&PublicKey> {
        self.keys.iter().find(|key| &key.key_id == key_id)
    }
}

// the keyring this build embeds: generated by build.rs from the
// `*.pub` files under $MESTRO_OTA_KEYS (default: the crate's keys/)
include!(concat!(env!("OUT_DIR"), "/ota-keys.rs"));

/// the keys this build trusts: every `*.pub` under
/// `$MESTRO_OTA_KEYS` (build time, default the repository's
/// `crates/mestro-update/keys/` — the release key and its reserve)
pub fn embedded_keyring() -> Result<Keyring, Error> {
    Keyring::from_texts(OTA_PUBLIC_KEYS)
}

/// a signature that verified: the key that signed (its id) and
/// the trusted comment it carries
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// the signing key's id, uppercase hex
    pub key_id: String,
    /// the trusted comment (`mestro <version> <board>`)
    pub trusted_comment: String,
}

/// verifies one image while it streams into the slot: built from
/// the `.minisig` text (a bad signature fails here, before
/// anything is written), fed the image's chunks, then [`finish`]
/// (Self::finish) gives the verdict
pub struct Verifier {
    hasher: Blake2b512,
    key: PublicKey,
    signature: [u8; SIGNATURE_BYTES],
    trusted_comment: String,
    comment_signature: [u8; SIGNATURE_BYTES],
}

// the hasher state is not worth printing; the key id and the
// trusted comment say which signature this is
impl std::fmt::Debug for Verifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Verifier")
            .field("trusted_comment", &self.trusted_comment)
            .finish_non_exhaustive()
    }
}

impl Verifier {
    /// parse the `.minisig` and pick its key from the keyring:
    /// everything that can be checked without the image is
    /// checked here
    pub fn new(keyring: &Keyring, signature_text: &str) -> Result<Self, Error> {
        let parsed = parse_minisig(signature_text)?;
        let key = keyring
            .find(&parsed.key_id)
            .ok_or_else(|| Error::UnknownKey {
                id: key_id_hex(&parsed.key_id),
            })?
            .clone();
        Ok(Self {
            hasher: Blake2b512::new(),
            key,
            signature: parsed.signature,
            trusted_comment: parsed.trusted_comment,
            comment_signature: parsed.comment_signature,
        })
    }

    /// feed the next chunk of the image
    pub fn update(&mut self, chunk: &[u8]) {
        self.hasher.update(chunk);
    }

    /// the verdict over everything [`update`](Self::update) was
    /// fed: the image's signature over its BLAKE2b-512 prehash,
    /// then the trusted comment's own signature over the image
    /// signature followed by the comment text — the same two
    /// checks `minisign -V` makes
    pub fn finish(self) -> Result<Verified, Error> {
        let digest = self.hasher.finalize();
        let key = UnparsedPublicKey::new(&ED25519, &self.key.key);
        key.verify(&digest, &self.signature)
            .map_err(|_| Error::BadSignature)?;
        let mut signed_comment = Vec::with_capacity(SIGNATURE_BYTES + self.trusted_comment.len());
        signed_comment.extend_from_slice(&self.signature);
        signed_comment.extend_from_slice(self.trusted_comment.as_bytes());
        key.verify(&signed_comment, &self.comment_signature)
            .map_err(|_| Error::BadComment)?;
        Ok(Verified {
            key_id: self.key.key_id(),
            trusted_comment: self.trusted_comment,
        })
    }
}

/// the parsed `.minisig`
struct ParsedSignature {
    key_id: [u8; KEY_ID_BYTES],
    signature: [u8; SIGNATURE_BYTES],
    trusted_comment: String,
    comment_signature: [u8; SIGNATURE_BYTES],
}

/// the `.minisig` layout: an untrusted comment line, the base64
/// signature, the trusted comment, the base64 signature of that
/// comment. Only prehashed "ED" signatures are accepted; the
/// legacy "Ed" ones are refused with their own error
fn parse_minisig(text: &str) -> Result<ParsedSignature, Error> {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let [untrusted, encoded, comment, comment_sig] = lines.as_slice() else {
        return Err(Error::Malformed(
            "want four lines: untrusted comment, signature, trusted comment, comment signature",
        ));
    };
    if !untrusted.starts_with("untrusted comment:") {
        return Err(Error::Malformed(
            "the first line is not an untrusted comment",
        ));
    }
    let decoded = Base64::decode_vec(encoded.trim())
        .map_err(|_| Error::Malformed("the signature line is not valid base64"))?;
    // the signature blob: 2-byte algorithm, 8-byte key id, 64-byte signature
    if decoded.len() != 2 + KEY_ID_BYTES + SIGNATURE_BYTES {
        return Err(Error::Malformed(
            "the signature is not 74 bytes (algorithm, key id, signature)",
        ));
    }
    if decoded.starts_with(b"Ed") {
        return Err(Error::Legacy);
    }
    if !decoded.starts_with(SIG_ALGO) {
        return Err(Error::Malformed("unknown signature algorithm"));
    }
    let trusted_comment = comment
        .strip_prefix("trusted comment: ")
        .ok_or(Error::Malformed("the third line is not a trusted comment"))?
        .to_string();
    let comment_signature: [u8; SIGNATURE_BYTES] = Base64::decode_vec(comment_sig.trim())
        .map_err(|_| Error::Malformed("the comment signature is not valid base64"))?
        .try_into()
        .map_err(|_| Error::Malformed("the comment signature is not 64 bytes"))?;
    Ok(ParsedSignature {
        key_id: decoded
            .get(2..2 + KEY_ID_BYTES)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(Error::Malformed("the signature's key id is short"))?,
        signature: decoded
            .get(2 + KEY_ID_BYTES..)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(Error::Malformed("the signature is short"))?,
        trusted_comment,
        comment_signature,
    })
}

/// the trusted comment names the image's version and the board it
/// targets — `mestro <version> <board>`. The board is the updater's
/// anti-cross-board guard; the version is only checked to be
/// semver-shaped (it starts with a digit), not compared — the
/// updater installs what the user picks
pub fn comment_matches_board(comment: &str, board: &str) -> bool {
    let mut words = comment.split_whitespace();
    words.next() == Some("mestro")
        && words
            .next()
            .is_some_and(|version| version.chars().next().is_some_and(|c| c.is_ascii_digit()))
        && words.next() == Some(board)
        && words.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the throwaway key the vectors are signed with (see the
    /// fixtures' README)
    const TEST_PUB: &str = include_str!("../tests/fixtures/minisign/test.pub");
    const OTHER_PUB: &str = include_str!("../tests/fixtures/minisign/other.pub");
    const IMAGE: &str = include_str!("../tests/fixtures/minisign/image.bin");
    const SIG: &str = include_str!("../tests/fixtures/minisign/image.bin.minisig");
    const OTHERBOARD_SIG: &str =
        include_str!("../tests/fixtures/minisign/image.bin.otherboard.minisig");
    const LEGACY_SIG: &str = include_str!("../tests/fixtures/minisign/image.bin.legacy.minisig");

    fn keyring() -> Keyring {
        Keyring::from_texts(&[TEST_PUB]).unwrap()
    }

    /// a verifier over the fixture image, fed in chunks of `size`
    fn verified(size: usize) -> Result<Verified, Error> {
        let mut verifier = Verifier::new(&keyring(), SIG).unwrap();
        let mut image = IMAGE.as_bytes();
        while !image.is_empty() {
            let split = image.len().min(size);
            verifier.update(&image[..split]);
            image = &image[split..];
        }
        verifier.finish()
    }

    #[test]
    fn a_real_minisign_signature_verifies() {
        let verified = verified(IMAGE.len()).unwrap();
        assert_eq!(verified.trusted_comment, "mestro 1.2.3-alpha.4 pi4");
        assert_eq!(
            verified.key_id,
            PublicKey::parse(TEST_PUB).unwrap().key_id()
        );
    }

    #[test]
    fn chunked_feeding_matches_one_shot() {
        // the prehash is fed exactly the bytes that were written,
        // in whatever chunks the upload arrives in
        let one_shot = verified(usize::MAX).unwrap();
        for size in [1, 2, 7, 13, 57] {
            assert_eq!(verified(size).unwrap(), one_shot, "chunks of {size}");
        }
    }

    #[test]
    fn a_tampered_image_fails() {
        let mut verifier = Verifier::new(&keyring(), SIG).unwrap();
        verifier.update(b"mestro test vector: a small file for the SIGNATURE tests.\n");
        assert_eq!(verifier.finish().unwrap_err(), Error::BadSignature);
    }

    #[test]
    fn a_tampered_trusted_comment_fails() {
        // the comment itself was rewritten after signing: the
        // image's signature still verifies, the comment's does not
        let tampered = SIG.replace("mestro 1.2.3-alpha.4 pi4", "mestro 9.9.9 pi4");
        let mut verifier = Verifier::new(&keyring(), &tampered).unwrap();
        verifier.update(IMAGE.as_bytes());
        assert_eq!(verifier.finish().unwrap_err(), Error::BadComment);
    }

    #[test]
    fn a_wrong_key_is_not_trusted() {
        let keyring = Keyring::from_texts(&[OTHER_PUB]).unwrap();
        let err = Verifier::new(&keyring, SIG).unwrap_err();
        assert_eq!(
            err,
            Error::UnknownKey {
                id: PublicKey::parse(TEST_PUB).unwrap().key_id()
            }
        );
        assert!(err.to_string().contains("untrusted key"), "{err}");
    }

    #[test]
    fn a_legacy_signature_is_refused() {
        // minisign's old format signs the file directly instead of
        // its BLAKE2b-512 prehash: refused with its own error, not
        // a confusing failed verification
        let err = Verifier::new(&keyring(), LEGACY_SIG).unwrap_err();
        assert_eq!(err, Error::Legacy);
        assert!(err.to_string().contains("legacy"), "{err}");
    }

    #[test]
    fn garbage_and_truncated_minisigs_are_refused() {
        let garbage = [
            "",
            "\n\n\n\n",
            "one line only\n",
            "untrusted comment: x\nnot base64 !!!\ntrusted comment: y\nmore\n",
            // a signature blob that is too short
            "untrusted comment: x\nRUT0\ntrusted comment: mestro 1.2.3 pi4\nAAAA\n",
        ]
        .map(String::from)
        .into_iter()
        .chain([
            // a fifth line is trailing garbage
            format!("{SIG}\ntrailing line"),
            // and one whose third line is not a comment at all
            SIG.replace("trusted comment: mestro", "comment: mestro"),
        ]);
        for text in garbage {
            let err = Verifier::new(&keyring(), &text).unwrap_err();
            assert!(matches!(err, Error::Malformed(_)), "{text}: {err}");
        }
    }

    #[test]
    fn the_signature_lines_are_checked_for_what_they_are() {
        // line 1 must be the untrusted comment, even when the rest
        // of the file is a valid signature
        let swapped = SIG.replace("untrusted comment:", "trusted comment:");
        let err = Verifier::new(&keyring(), &swapped).unwrap_err();
        assert!(matches!(err, Error::Malformed(_)), "{err}");
    }

    #[test]
    fn the_comment_names_the_board_it_targets() {
        for (comment, board, expected) in [
            ("mestro 1.2.3-alpha.4 pi4", "pi4", true),
            ("mestro 0.1.0 pi4", "pi4", true),
            ("mestro 1.2.3 cm4", "pi4", false),
            // a board whose id merely ends in the expected one
            ("mestro 1.2.3 xpi4", "pi4", false),
            ("mestro 1.2.3 pi4 extra", "pi4", false),
            ("mestro pi4", "pi4", false),
            ("update 1.2.3 pi4", "pi4", false),
            // the version must look like semver, not a tag
            ("mestro v1.2.3 pi4", "pi4", false),
        ] {
            assert_eq!(
                comment_matches_board(comment, board),
                expected,
                "{comment:?} on {board}"
            );
        }
        // the otherboard vector is a valid signature for another
        // board: the check, not the crypto, refuses it
        let verified = Verifier::new(&keyring(), OTHERBOARD_SIG)
            .and_then(|mut verifier| {
                verifier.update(IMAGE.as_bytes());
                verifier.finish()
            })
            .unwrap();
        assert_eq!(verified.trusted_comment, "mestro 1.2.3 cm4");
        assert!(!comment_matches_board(&verified.trusted_comment, "pi4"));
    }

    #[test]
    fn key_ids_read_like_minisign_prints_them() {
        // `minisign -G` printed "409EF641511C63D6" for the release key
        let keyring = embedded_keyring().unwrap();
        let ids: Vec<String> = keyring
            .keys
            .iter()
            .map(|key| key_id_hex(&key.key_id))
            .collect();
        assert!(ids.iter().any(|id| id == "409EF641511C63D6"), "{ids:?}");
        assert!(ids.iter().any(|id| id == "36F71A6DBE0D6F36"), "{ids:?}");
    }

    #[test]
    fn the_embedded_keyring_parses() {
        // the committed keys (release + reserve) must parse: a
        // broken key file would otherwise surface as a refused
        // update on the device
        let keyring = embedded_keyring().unwrap();
        assert!(keyring.keys.len() >= 2, "release key and reserve");
    }

    #[test]
    fn the_public_key_parses_from_the_file_and_the_bare_line() {
        let from_file = PublicKey::parse(TEST_PUB).unwrap();
        let bare = TEST_PUB.lines().last().unwrap();
        assert_eq!(PublicKey::parse(bare).unwrap(), from_file);
        for broken in [
            "",
            "not a key",
            "RWTWYxxRQfaeQMtXOTmZL1/EV4D6l67KatI8KuzFfRJqeMmjlop",
        ] {
            assert!(
                matches!(PublicKey::parse(broken), Err(Error::Malformed(_))),
                "{broken}"
            );
        }
    }
}
