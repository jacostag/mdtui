## Summary

<!-- Describe what changed and why. -->

## Verification

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --all-targets --locked -- -D warnings`
- [ ] `cargo test --locked`
- [ ] `cargo test --no-default-features --locked`
- [ ] Workflows/scripts linted if touched (`actionlint`, `shellcheck`, `./scripts/check-versions.sh`)

## Config / Version Sync (if applicable)

- [ ] Updated `config.example.toml` for any new `Config` fields
- [ ] Kept versions aligned across `Cargo.toml`, `Cargo.lock`, `flake.nix`, `packaging/arch/PKGBUILD`, `README.md`, and `CHANGELOG.md`
