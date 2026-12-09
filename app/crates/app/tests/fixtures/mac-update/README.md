# Mac Update Fixtures

Throwaway minisign keys and signatures, in the form Tauri's `signer sign` writes, over
one small app archive. `src/updates/support.rs` includes the archive, `key.pub` and the
three `signed-` and `unrelated-` signatures, for the Mac updater tests in
`src/updates/tests.rs` and for the failure tests in `src/updates/update_failures.rs`, which run on
Windows too and also read the feed crate's `key.pub`, `release-file.bin` and
`unversioned.sig` (a signature that names no version). `tests.rs` alone reads the
`not-an-archive` files.

- `marshal-1.4.0-macos-arm64.app.tar.gz` holds a `Marshal.app` whose executable is a
  shell script that prints a line, in the layout the release run's archive has: the
  updater drops the first path component and writes the rest into the bundle.
- `key.pub` is the throwaway public key. `signed-1.4.0.sig` is its signature over the
  archive with the trusted comment `version:1.4.0`; `signed-1.3.0.sig` is its signature
  over the same archive for 1.3.0, which a 1.4.0 entry must refuse.
- `unrelated-1.4.0.sig` is a 1.4.0 signature by a key whose public half is not here, so
  `key.pub` refuses it.
- `not-an-archive.bin` is a payload that is not a gzip-compressed tar archive.
  `not-an-archive.pub` is a second throwaway public key, and `not-an-archive.sig` its
  signature over the payload for 1.4.0, so the payload passes the updater's signature
  check and its install then fails. It tests that a failed install after the signature
  leaves the bundle in place.

No release key is here, and the private keys were not kept. They were made once with
Python's `cryptography` package (Ed25519) and `hashlib`'s BLAKE2b-512, following the
minisign format, as the feed crate's fixtures were (see
`app/crates/feed/tests/fixtures/README.md`).

`.gitattributes` keeps these files byte for byte, since a checkout that changed line
endings would change the signed bytes.
