# Releasing

How RustBot Creator is packaged and released (D-144–D-153, D-231–D-232, C-036, C-038).
Fedora and openSUSE get an RPM from Copr. Ubuntu and Debian get a .deb from GitHub Releases
and a signed apt repository on GitHub Pages. Arch gets `rustbot-creator-bin` in the AUR,
and every other distribution a tarball on GitHub Releases. Windows gets a per-user
installer from GitHub Releases and winget. A `vX.Y.Z` tag releases everything.

## The files

- `packaging/linux/`: the desktop file, the AppStream metainfo and the icon, all named
  after the app ID `io.github.kotoanidev.RustBotCreator` (D-147).
- `packaging/rpm/rustbot-creator.spec` and `.copr/Makefile`: the RPM, and Copr's
  "make srpm" source method (D-144).
- `packaging/deb/build-deb.sh`: the .deb, made from a release build (D-145).
- `packaging/tarball/build-tarball.sh` and `INSTALL.txt`: the tarball, made from a
  release build on Ubuntu 22.04 (D-231).
- `packaging/aur/make-pkgbuild.sh`: the AUR package's PKGBUILD, which installs the
  tarball (D-232).
- `packaging/apt/update-repo.sh`: adds .deb files to the apt repository and signs it.
- `packaging/third-party-licenses.py`: the license notices of every crate built into the
  program, shipped in every package.
- `packaging/windows/rustbot-creator.iss` and `rustbot-creator.ico`: the Windows
  installer (Inno Setup), for the current user and without an administrator (D-152).
- `packaging/windows/winget/make-manifests.sh`: the winget manifests of a release.
- `packaging/check-version.sh`: checks that a tag matches every version number.
- `packaging/release-notes.md`: the release's notes, with the install instructions.
- `.github/workflows/release.yml`: run by hand, it builds and checks every package, and
  publishes nothing. The .deb is installed on Ubuntu 24.04 and Debian 13, the RPM on
  Fedora 43 and 44 and openSUSE Tumbleweed and Leap 16.0, the tarball on Debian 12, the AUR
  package on Arch, and the installer on Windows. For a tag, it also creates the GitHub
  release, updates the apt repository and the AUR package, and makes the winget
  manifests.

## One-time setup (the owner)

1. **Copr** (needs a Fedora account):
   1. Create the project `rustbot-creator` at <https://copr.fedorainfracloud.org>, with
      the chroots `fedora-43-x86_64`, `fedora-44-x86_64`, `opensuse-tumbleweed-x86_64`
      and `opensuse-leap-16.0-x86_64`. In its settings, switch on "Enable internet
      access during builds".
   2. Add the package `rustbot-creator`:
      - source type: SCM;
      - clone URL: `https://github.com/kotoanidev/rustbot-creator.git`;
      - spec file: `packaging/rpm/rustbot-creator.spec`;
      - SRPM build method: "make srpm";
      - "Auto-rebuild": on.
   3. Under "Integrations", copy the GitHub webhook URL. In the repository's
      Settings → Webhooks, add it with content type `application/json`. Pick "Let me
      select individual events", then only "Branch or tag creation", so Copr builds tags
      and not every push. On the first tag, check that Copr starts a build.
2. **The apt signing key.** Make a key used only for this, without a passphrase, since
   GitHub keeps it secret:

   ```sh
   gpg --batch --passphrase '' --quick-gen-key "RustBot Creator apt repository" rsa4096 sign never
   gpg --armor --export-secret-keys "RustBot Creator apt repository"
   ```

   Paste the second command's output into a new repository secret `APT_GPG_KEY`
   (Settings → Secrets and variables → Actions). Keep a copy offline: without it, every
   user would have to import a new key.
3. **GitHub Pages**, after the first release has made the `gh-pages` branch: in
   Settings → Pages, deploy from the branch `gh-pages`, folder `/`.
4. **AUR** (needs an account at <https://aur.archlinux.org>). Make an SSH key used only
   for this, without a passphrase:

   ```sh
   ssh-keygen -t ed25519 -N '' -C "rustbot-creator AUR" -f aur_key
   ```

   Add `aur_key.pub` to the AUR account (My Account → SSH Public Key), and paste
   `aur_key` into a new repository secret `AUR_SSH_KEY`. The first tag's push creates the
   package `rustbot-creator-bin`.
5. **winget**, at the first Windows release: the package
   `kotoanidev.RustBotCreator` is added to `microsoft/winget-pkgs` by a pull request.
   Its maintainers review it, and later versions are pull requests too (see below).

## Releasing a version

1. Release only once the owner has tested the app live and agrees (D-150).
2. Set the new version in four places:
   - `Cargo.toml` (`[workspace.package]`);
   - the spec's `Version`, with `Release: 1` and a new `%changelog` entry;
   - the metainfo's `<release>`, with today's date;
   - the date and notes in `packaging/release-notes.md`, if they changed.
   Then `packaging/check-version.sh vX.Y.Z` must print the version.
3. Run the Release workflow by hand on `main` (Actions → Release → Run workflow). Every
   package must build, install and start.
4. Tag and push:

   ```sh
   git tag -a vX.Y.Z -m "RustBot Creator X.Y.Z"
   git push origin vX.Y.Z
   ```

5. Watch the workflow publish the .deb, the tarball, the installer, the release, the
   apt repository and the AUR package, and Copr build the RPMs. If a step of "Publish"
   fails, e.g. because AUR is down, fix the cause and choose "Re-run failed jobs": the
   steps that worked change nothing the second time.
6. Download the workflow's `winget-manifests` artifact and open a pull request with it
   to `microsoft/winget-pkgs`, e.g. with `wingetcreate submit <its folder>`.
7. Install from Copr (Fedora and openSUSE), apt, the AUR, the tarball and the Windows
   installer on clean systems (e.g. in a VM), and start the app. At the first release,
   check that the openSUSE `.repo` links in the notes match the Copr project's page.
8. For the first release only, add the install instructions of
   `packaging/release-notes.md` to the README.
