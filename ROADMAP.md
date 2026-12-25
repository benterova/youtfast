# Roadmap

This file tracks work that is not shipped. It is not a release commitment.
[CHANGELOG.md](CHANGELOG.md) records implemented changes; frozen release notes
describe exactly what each version includes and excludes.

## Open release gates

Published versions are the [GitHub releases](https://github.com/bcosta19/youtfast/releases);
the 0.6.1 tag/draft is preserved. Before publishing a version or promoting one to latest:

- Validate the exact candidate with the hosted Release dry run, inspect every
  package and its checksums, and review the matching Windows and macOS native
  source archives and notices. The previous release's artifacts do not qualify
  the new candidate.
- Complete the [platform review](RELEASING.md#platform-review). Interactive
  clean-machine qualification remains open on Windows
  ([#5](https://github.com/bcosta19/youtfast/issues/5)), macOS
  ([#6](https://github.com/bcosta19/youtfast/issues/6)) and Flatpak on a second
  supported Linux distribution. A documented patch-release exception does not
  close any of that work or certify playback or keyring behaviour.

## Distribution follow-ups

| Channel | Work remaining | Completion evidence |
|---|---|---|
| Arch AUR `youtfast` | Deferred while AUR new-account registrations remain closed (`HTTP 503`); Arch users install `.pkg.tar.zst` directly via `pacman -U` or `install.sh` | Re-evaluate if AUR registration opens |
| Flathub | Not pursued directly; Linux users install the standalone `.flatpak` bundle directly or via `install.sh` | Optional future decision |
| Signed pacman / Flatpak repository | Signing-key ownership, repository hosting and update policy | Verified repository install/update |
| Windows | Publisher signing (Authenticode) and acceptance of the `microsoft/winget-pkgs` pull request that the Publish workflow opens from each release's manifests (needs the `WINGET_TOKEN` secret) | Clean-machine install/update/uninstall, Winget validation, and signature verification |
| macOS | Developer ID, hardened runtime/notarization, DMG installer and Intel/universal support. The Publish workflow syncs the `bcosta19/homebrew-tap` cask per release (needs the `HOMEBREW_TAP_TOKEN` secret) | Clean-machine Gatekeeper/playback tests and `brew install --cask bcosta19/tap/youtfast` verification |
| Linux ARM64 | Native and Flatpak builds plus GPU validation | Published architecture-specific packages and tested playback |

## Product follow-ups

- Qualify the native Google Cast client on physical Chromecast and Google TV
  devices, and on native Windows/macOS. Check resume, live playback, disconnect,
  network loss and the TV's reported video identity. Flatpak qualification and
  broader DIAL TV model qualification remain separate work.
- Live chat needs its own design and resource/privacy limits.
- Cookies.txt accounts have no signed-in playback retry; any future session
  handoff to extraction tools must preserve the no-session-file boundary.
- Improve upstream extraction compatibility as YouTube changes.
- Extend native platform accessibility and interactive coverage.

Promote an item into a release only after implementation and validation; do not
copy this list into `Unreleased` as if it were finished work.
