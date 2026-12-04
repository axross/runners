# Feed Fixtures

Throwaway minisign keys and signatures in the form Tauri's `signer sign` writes: each
`.pub` and `.sig` file is the base64 of the minisign text, and each signature is the
prehashed `ED` form over `release-file.bin` (but `recorded-archive-1.4.0.sig`, below),
with a trusted comment that names the version as `version:<v>` (`unversioned.sig` names none). `other-key.pub` is a second key
that signed nothing. `rotation-key.pub` is the key a release-trust rotation moves to,
and `rotation-1.4.0.sig` is its signature for 1.4.0, which `key.pub` must refuse and
the rotated trust must accept. `unrelated-1.4.0.sig` is a 1.4.0 signature from a key
whose public half is not here, so every key here refuses it. No release key is here;
the private keys were not kept.

`recorded-key.pub` is a further key, for `recorded.rs` alone: `recorded-msi-1.4.0.sig` is
its signature for 1.4.0 over `release-file.bin`, and `recorded-archive-1.4.0.sig` its
signature for 1.4.0 over `recorded-archive.bin`, bytes that differ from the installer's,
so that a hash used for the wrong file is refused.

They were made once with Python's `cryptography` package (Ed25519) and `hashlib`'s
BLAKE2b-512, following the minisign format.

`.gitattributes` keeps these files byte for byte, since a checkout that changed line
endings would change the signed bytes.
