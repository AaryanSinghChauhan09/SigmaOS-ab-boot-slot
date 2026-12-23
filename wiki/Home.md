# SigmaOS-ab-boot-slot

ab boot slot component

## Overview

`SigmaOS-ab-boot-slot` — A/B boot slot management. It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## Debian-Track Readiness (Debian/Mint-style stability)

`sigmaos-ab-boot-slot` manages A/B boot slots used by Debian-track installed systems:

- [ ] Signed `.deb` publish into `trixie-sigmaos` via `SigmaOS-pkgs-deb/scripts/publish-deb.sh` (maintainer GPG key `SIGMAOS_DEB_SIGN_KEY` from CI secrets).
- [ ] Repo served over HTTPS at `SIGMAOS_DEB_REPO_URL`; referenced when building the Debian live image.
- [ ] Installed-system verification on clean trixie: `apt install sigmaos-ab-boot-slot`; `piuparts` install/upgrade and `autopkgtest` smoke green in CI.
- [ ] ab-boot-slot works with Debian's signed shim/grub/kernel Secure Boot chain (no custom kernel re-signing).

## Maintenance & R&D (Debian-like stability)

- Track Debian `grub`/`shim`/`systemd-boot` stable releases and backport safe A/B slot semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every ab-boot-slot command vs. Debian boot-loader reference behavior, with exit-code fidelity notes.
- Regression watch: run ab-boot-slot tests on every Debian point release in CI; record results in `wiki/Regression-matrix.md`.
- Research: reproducible boot-slot metadata for deterministic A/B deployments.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
