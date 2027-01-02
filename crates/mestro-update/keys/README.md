# The update-signing keys

`release.pub` and `reserve.pub` are the public halves of the two
minisign **Ed25519** key pairs that sign system updates. Both are
embedded into every `mestro-update` build (from this directory, or
`$MESTRO_OTA_KEYS`) and an image installs only with a valid
signature from one of them — plus a trusted comment naming its
version and target board (`mestro <version> pi4`).

| file | key id | role |
|---|---|---|
| `release.pub` | `409EF641511C63D6` | signs every release image |
| `reserve.pub` | `36F71A6DBE0D6F36` | the rotation key: already trusted, signs releases the day the release key is retired |

The **secret** halves never live in this repository. They are
GitHub Actions secrets (`MESTRO_SIGNING_KEY`, the secret key file's
content, and `MESTRO_SIGNING_PASSWORD`); only the release workflow
on a `v*` tag can use them. Signatures are verified against the
committed public keys in the same job that signs.

Verifying a release by hand:

```sh
minisign -Vm mestro-<version>-pi4.Image -p release.pub
```

The format, rotation in practice, self-built images and how to sign
with your own key: [docs/development/image/updates.md](../docs/development/image/updates.md),
"Signed updates".
