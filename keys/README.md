# Release signing keys

The release workflow signs `sha256sums` with an SSH key held in the
repository's `RELEASE_SIGN_KEY` secret, and publishes the signature as
`sha256sums.sig` next to the checksums. Users verify the checksums file
against this directory's `allowed_signers` before trusting the tarballs.
The signing step itself lives in
[release.yml](../.github/workflows/release.yml) (`Sign sha256sums`); the
release reference is [Releasing](../docs/docs/development.md) in
`docs/docs/development.md`.

## One-time setup (maintainer)

1. Generate a dedicated ed25519 key, using `dropterm-release` as the
   comment - the comment becomes the signature's principal, and the
   verify command below matches on it:

       ssh-keygen -t ed25519 -N "" -C dropterm-release -f dropterm-release-key

   `-N ""` is required: the signing step runs non-interactively and
   has no passphrase to give, so a protected key fails the release
   (2026-12-05 dry run: "Enter passphrase: … incorrect passphrase
   supplied to decrypt private key"). Re-store the secret if the key
   was generated with one.

2. Commit the public half here as `release.pub`, and the
   allowed-signers file users verify against as `allowed_signers` - one
   line, the principal, then the public key's type and body copied from
   `dropterm-release-key.pub` (the comment is not part of the key):

       dropterm-release ssh-ed25519 AAAA...

3. Store the *private* key file's contents as the repository secret
   `RELEASE_SIGN_KEY` (Settings → Secrets and variables → Actions). The
   private key never touches git: nothing in the workflow echoes it, and
   the signing step keeps it in a `mktemp -d` directory that is deleted
   on exit.

A tag push without the secret fails the signing step rather than
publishing an unsigned release; a dry-run (`workflow_dispatch`) without
it assembles the set unsigned, with a notice. The step then verifies the
signature against `allowed_signers` at the checked-out commit, the file
the installer fetches from the release tag: a secret that is not that
key's mate fails the same step, before anything is published.

## Verify a release (users)

From a release page, after downloading `sha256sums` and `sha256sums.sig`:

    curl -LO https://raw.githubusercontent.com/l1br3-io/dropterm/main/keys/allowed_signers
    ssh-keygen -Y verify -f allowed_signers -I dropterm-release \
      -s sha256sums.sig -n file < sha256sums

`Good "sha256sums" signature with ...` means the checksums are the ones
the signing key produced. Then verify the tarballs against those
checksums with `sha256sum -c --ignore-missing sha256sums`.
