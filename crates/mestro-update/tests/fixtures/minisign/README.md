# minisign test vectors

Real `minisign` output, produced with a throwaway Ed25519 key
(`minisign -G -E -W`) whose secret half was discarded right after
signing — nothing here is a secret, and none of these keys is
trusted by a build (the embedded keyring comes from `crates/mestro-update/keys/` at the
repository root).

| file | what |
|---|---|
| `image.bin` | the small image the signature vectors cover |
| `image.bin.minisig` | a prehashed (`ED`) signature of it, trusted comment `mestro 1.2.3-alpha.4 pi4` |
| `image.bin.otherboard.minisig` | same image, trusted comment naming another board (`mestro 1.2.3 cm4`) |
| `image.bin.legacy.minisig` | a legacy non-prehashed (`Ed`) signature — refused by the updater |
| `ota-upload.bin` → only its `.minisig` | the exact 5 MiB body the OTA endpoint tests upload (`image(5 * MIB)` in `ota.rs`); the body is regenerated in the test, only the signatures are checked in |
| `ota-upload.minisig` | `test.pub`'s signature of that upload, trusted comment `mestro 1.2.3-alpha.4 pi4` |
| `ota-upload.other.minisig` | the same upload signed by `other.pub` — an untrusted key |
| `test.pub` | the throwaway key that signed the vectors |
| `other.pub` | a second throwaway key, signed nothing that `test.pub`'s keyring should accept |

To regenerate after changing a covered byte pattern (then update
the tests' expectations): generate two `-E -W` keys, sign the files
again and replace the vectors — the key ids in the tests come from
`test.pub`, so they follow along.
