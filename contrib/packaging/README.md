# Packaging templates

**The version is `blood/VERSION`**, and `scripts/stamp-version.sh` writes it into every recipe in
the release commit, before the tag. Only checksums follow the tag: the sum of a tarball GitHub
does not serve until the tag exists cannot be had any earlier. `scripts/check-packaging.sh`
holds every recipe to the version, the pinned toolchain, the license expression, and what
`scripts/install.sh` installs.

**After the tag, `.github/workflows/publish.yml` does the rest with no hand step.** It runs
when `Release` succeeds: the Homebrew formula committed to the tap; the nix hashes computed and
built with on a hosted runner; the checksum stamp committed to `main`
(`scripts/stamp-release.sh`); and the COPR build submitted from the tag and waited on. Every
job is idempotent, so a failure is retried by re-running it, or by running the workflow from
Actions with the tag.

## Building without a network

COPR, nix and Arch's clean chroots build with no network, and none of them has Blood. So the
source recipes (`PKGBUILD-carrel`, `carrel.spec`, `carrel-package.nix`) have three sources:

1. the tag's tarball of Carrel;
2. **Blood itself**, its prebuilt archive for the builder's processor, from Blood's releases.
   `scripts/install-toolchain.sh DIR ARCHIVE` checks it against `blood/toolchain.sha256`;
3. **`carrel-blood-packages.tar.xz`**, a release asset of ours, with the packages
   `blood/package.lock` names. `scripts/fetch-packages.sh` makes it, and `CARREL_PACKAGES=FILE`
   has `build.sh` and `test.sh` use it. Blood checks each package against the lock.

Building Blood from source is not an option in a recipe: it is written in Blood.

nix wants two things more: `BLOOD_CC` set to its wrapped clang, as Blood prefers a `clang-23` on
PATH to a `clang`, and there that is the unwrapped one, which finds no C library; and
`autoPatchelfHook` for the prebuilt `blood`.

The desktop reader is not in the packages that ship. `rpmbuild --with desktop` makes
`carrel-gtk`, `withDesktop = true` adds it in nix, and `scripts/install.sh --desktop` installs it
from a build.

AUR publishing still waits on an AUR account for carrel.

## `release.yml` is hand-edited, and dist must be told so

`dist-workspace.toml` carries **`allow-dirty = ["ci"]`**. Without it `dist host
--steps=create` exits 255 with "release.yml is out of date" and a diff that would revert
every edit listed at the top of that file: the `gate` job, which runs the gate against the
*tagged* commit, every third-party action pinned to a commit SHA rather than a mutable tag,
the containers, and the steps that install Blood. This failed the first v2026.9.1 tag: the
gate passed, then dist refused to plan.

**`dist init` is not the fix.** It "resolves" the complaint by unpinning those actions and
deleting the gate job, which is the opposite of what is wanted.

The obligation this creates lands on whoever next **bumps `cargo-dist-version`**: dist will
no longer report that file stale, so diff it by hand and port the changes, keeping the gate
job and the SHA pins. You can check the whole thing locally without burning a tag —
`dist plan` in the repo reproduces the CI failure exactly, using the pinned dist:

```bash
curl -sL -o dist.tar.xz https://github.com/axodotdev/cargo-dist/releases/download/v<PINNED>/cargo-dist-x86_64-unknown-linux-gnu.tar.xz
tar xf dist.tar.xz && ./cargo-dist-x86_64-unknown-linux-gnu/dist plan
```

If a tag does fail at `plan`, no GitHub Release is created, so the tag can simply be moved:
`git tag -d vX && git push origin :refs/tags/vX`, re-tag, re-push.

## Checksums

`updpkgsums` is the usual tool but it only runs on Arch. Anywhere else:

```bash
curl -sL -o src.tar.gz https://github.com/VaHughes/carrel/archive/v<VERSION>.tar.gz
sha256sum src.tar.gz
```

For `carrel-bin`, the per-artifact sums are published as `.sha256` files on the release.

## COPR — the command that actually works

**Live since 2026-08-16:** <https://copr.fedorainfracloud.org/coprs/vahughes/carrel/> —
Fedora 43 and 44, x86_64 and aarch64. Users install with:

```bash
sudo dnf copr enable vahughes/carrel
sudo dnf install carrel
```

`publish.yml` submits each release's build from the tag and waits for it. By hand, from a
machine with no Fedora tooling at all:

```bash
uvx --from copr-cli copr-cli whoami        # token lives in ~/.config/copr, chmod 600.
                                           # No uvx or pipx? A venv needs no root:
                                           #   python3 -m venv /tmp/copr
                                           #   /tmp/copr/bin/pip install copr-cli
uvx --from copr-cli copr-cli buildscm carrel \
  --clone-url https://github.com/VaHughes/carrel \
  --commit v<VERSION> \
  --spec contrib/packaging/carrel.spec \
  --type git --method rpkg \
  --enable-net off
```

Three things to know:

1. **`copr-cli build <project> <spec>` does not work** — `build` wants an `.src.rpm`, which
   needs `rpmbuild` locally. **`buildscm` is the one to use**: COPR clones the repo and builds
   the SRPM itself, so no Fedora tooling is needed on the dev machine.
2. **No network is needed** (`--enable-net off`): the sources above are all there is. COPR
   fetches them by URL when it makes the SRPM, which is always done with a network.
3. **Never pass `--repo` to `copr-cli create` meaning "homepage".** `--repo` adds an extra DNF
   *package* repository to every build root — pointing it at the GitHub URL made all four
   chroots fail trying to fetch repo metadata from GitHub before compiling anything. Clear it
   with `copr-cli modify carrel --repo ""`.

**`--commit` must name a revision whose spec has the right `Version:`**, which the tag does.

**The source is tag-frozen**, so a fix pushed to `main` after
tagging never reaches the build. If it must ship, carry it as a `Patch0` file next to the
spec (rpkg packs local sources from the spec's directory), bump `Release:`, and drop the
patch at the next release — keeping its hunks to files unchanged since the tag, dry-run
verified against the extracted tag tarball.

Verify a build without any RPM tooling by reading the repo metadata — in **all four**
chroots, because a build reported as `succeeded` can still have shipped the wrong version:

```bash
REPO=https://download.copr.fedorainfracloud.org/results/vahughes/carrel/fedora-43-x86_64
curl -sL "$REPO/repodata/repomd.xml"   # find the primary.xml.gz href, then zcat it
```

Two traps here. **`-L` is not optional**: that results path 302s to S3, and a plain `curl`
silently returns an HTML error page, so the gzip parse dies with `BadGzipFile … (b'<!')`
naming nothing about a redirect. And **the repo lists every build it has ever kept** — at
2026.9.1 that was eighteen `carrel` entries per chroot, oldest first. Take the newest, or
grep for the version you are expecting; reading the first `<package>` block reports a
release from three weeks ago and looks exactly like a failure.

## `.SRCINFO`

`SRCINFO-carrel` is a mechanical flattening of `PKGBUILD-carrel`. If you edit the PKGBUILD,
regenerate it (`check-packaging.sh` compares the two):

```bash
mkdir -p /tmp/srcinfo && cp contrib/packaging/PKGBUILD-carrel /tmp/srcinfo/PKGBUILD
(cd /tmp/srcinfo && makepkg --printsrcinfo) > contrib/packaging/SRCINFO-carrel
```

It must be named `PKGBUILD` in that directory or makepkg will not read it.

- **`PKGBUILD-carrel`** — AUR source package. Publish: create the AUR package via
  `ssh aur@aur.archlinux.org`, clone `ssh://aur@aur.archlinux.org/carrel.git`, copy this file
  in as `PKGBUILD`, `makepkg --printsrcinfo > .SRCINFO`, commit, push. The sum is already
  stamped by the release flow, so `updpkgsums` is only for re-deriving it.
- **`PKGBUILD-carrel-bin`** — AUR prebuilt package, same flow into `carrel-bin.git`; sums come
  from the release's `.sha256` files.
- **`carrel.spec`** — Fedora COPR. The project already exists (F43 and F44, x86_64 and
  aarch64); each release is the `buildscm` command above (run by `publish.yml`), **not**
  `copr-cli build` — see point 1. The same spec seeds an openSUSE OBS home project later.
- **`.deb`** (Debian, Ubuntu) — built and attached by CI, no manual step; see below.

The full launch order lives in RELEASING.md in the private notes repo.

## `.deb` — Debian and Ubuntu

Every release gets `carrel_<VERSION>-1_amd64.deb` and `carrel_<VERSION>-1_arm64.deb`,
each with a `.sha256` beside it. Users install with `sudo apt install ./carrel_*.deb`.
There is no apt repository, so there are no automatic updates.

**What it is:** a repack of the static **musl** release archive, the same model as
`carrel-bin`. The binary inside is the archive's binary, byte for byte, which is why the
package has no `Depends` at all and one file installs on every supported Debian and Ubuntu.
The gnu archives would need a `libc6 (>= 2.28)` floor and would gain nothing for it.

- **Recipe:** `scripts/build-deb.sh ARCHIVE [OUTDIR]`, which unpacks the archive, lays the
  files out and runs `dpkg-deb`. It builds nothing.
- **Paths:** `/usr/bin/carrel`, `/usr/share/man/man1/carrel.1.gz` (`gzip -9n`),
  `/usr/share/bash-completion/completions/carrel`,
  `/usr/share/zsh/vendor-completions/_carrel` (Debian's zsh path, not `site-functions`),
  `/usr/share/fish/vendor_completions.d/carrel.fish`,
  `/usr/share/applications/carrel.desktop`, the icon, the license texts, `THIRD-PARTY-NOTICES` and a DEP-5
  `copyright` under `/usr/share/doc/carrel/`.
- **Version:** `<blood/VERSION>-1`. CalVer sorts correctly under dpkg
  (`2026.10.8-1` > `2026.9.23-1`, `2027.1.1-1` > `2026.12.31-1`), so there is no epoch.
  Neither Debian nor Ubuntu has a package named `carrel` (checked 2026-10-19), so nothing
  is declared to conflict with. If a distro package ever appears, theirs will likely be
  `<version>-1` too: decide then, and never add an epoch, which can never be removed.
- **Q21:** no maintainer scripts at all. The desktop entry's `MimeType=` makes carrel
  *available* for markdown, and desktop-file-utils' own dpkg trigger refreshes the cache;
  nothing makes it the default. `check-packaging.sh` fails a package that has a
  maintainer script or writes under `/etc`.
- **Reproducible:** the same archive gives the same `.deb`, byte for byte.
  `SOURCE_DATE_EPOCH` defaults to the binary's mtime in the archive.

**Why its own workflow, `deb.yml`, and not a dist custom publish job.** release.yml is
hand-edited (see above), so a dist hook would be one more edit to port at every dist
upgrade. Worse, the stanza dist 0.32 generates for a custom publish job sets the job's
permissions to `id-token` and `packages` only, which leaves the called workflow without
`contents: write`, so its `gh release upload` would fail. `deb.yml` triggers on
`workflow_run` of `Release`. **`release: published` would never fire**, because
release.yml creates the release with `GITHUB_TOKEN` and GitHub starts no workflow for
events caused by that token.

`deb.yml` checks out the **tag**, downloads both musl archives, checks them against their
`.sha256`, builds, runs `check-packaging.sh` on each `.deb`, then uploads with `--clobber`.
To re-run it, or to package a release that already exists: Actions → deb → Run workflow
with the tag. That only works for a tag whose tree has `scripts/build-deb.sh`. For an
older release, build the packages locally with the script and upload them by hand.

Check a built package without dpkg (`ar` is enough) or with it:

```bash
./scripts/build-deb.sh carrel-x86_64-unknown-linux-musl.tar.xz /tmp/debs
./scripts/check-packaging.sh /tmp/debs/carrel_*_amd64.deb
```


## Where releases are built

`release.yml` runs the x86-64 Linux builds on `ghost-ci-public`, the ARM and Mac ones on GitHub's
hosted runners. GNU programs are built in AlmaLinux 8 (glibc 2.28), musl ones in Ubuntu 24.04,
each image pinned by digest. Both Mac programs come from Apple silicon, since Blood has no
toolchain for an Intel Mac. Keep all six targets, the gate dependency and action SHA pins when
porting a new dist's workflow. The plan/global/host jobs also use Ghostmachine for owner events;
external-fork PRs retain hosted checks. See `docs/DEVELOPMENT.md` for the required fork approval
policy before enabling any public self-hosted runner.
