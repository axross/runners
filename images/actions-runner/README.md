# actions-runner image

The runner image that the CLI, [`marshal`](../../docs/marshal-cli/index.md), starts,
one throwaway container per job. The host configuration it runs under is described
in [`hosts/windows-docker-desktop/`](../../hosts/windows-docker-desktop/README.md). It is GitHub's own
`ghcr.io/actions/actions-runner` image plus the build dependencies jobs commonly
assume are already installed. It is built on the runner host and never pushed to
a registry.

## What it adds

- `build-essential`, `ccache`, `libyaml-0-2`, and `libgmp10`, installed without
  recommended packages. The package index is removed in the same layer, so a
  package a job needs at run time must be added here, not installed by the job.
- `/opt/hostedtoolcache`, set as `RUNNER_TOOL_CACHE`, and the `~/.cargo`,
  `~/.rustup`, and `~/.npm` directories, all owned by `runner`. They are the
  mount points the host configuration's cache volumes usually target, and being
  pre-created keeps a fresh volume writable.
- The [Docker client](#docker-client), `docker-ce-cli` at an exact version, on
  every architecture.
- The [GitHub CLI](#the-github-cli), the `gh` package at an exact release, on
  every architecture.
- On Linux x64, Android NDK `27.0.12077973` (r27) and `27.1.12297006` (r27b)
  under `/home/runner/.android/sdk/ndk`, owned by `runner`. Both
  `ANDROID_HOME` and `ANDROID_SDK_ROOT` select that SDK root. Other base-image
  platforms keep an empty SDK, not an incompatible x64 toolchain.
- On Linux x64, the [Java, SDK, and Gradle inputs](#java-sdk-and-gradle-inputs)
  below. These inputs are owned by `runner` and
  writable inside each disposable container.
- Writable `~/.android/cache` for SDK download metadata.

It ends as `USER runner` and sets no entrypoint. The host supplies the command
(`/home/runner/run.sh`) and the registration.

## Opt-in diagnostics

The host's default command and automatic removal are unchanged. For an opted-in
entry, `/usr/local/bin/runner-diagnostics` supervises `run.sh`, forwards stop
signals, and reaps a separate observer. It never wraps a build tool or changes
JVM flags. The binary is compiled with the existing `build-essential` toolchain;
no additional package or version is installed. A missing binary falls back to
the normal runner with a diagnostic-gap warning.

The observer writes container-local `/tmp/runner-diagnostics/metrics.txt` every
ten seconds, for at most 24 hours and 8 MiB. It records cgroup v1/v2 memory,
peak, limit, OOM and swap counters, CPU quota and throttling, the process's
allowed CPUs, and at most 128 recognized JVM/compiler/linker/native-build
PID/PPID/RSS records. Unavailable fields are explicit. Counters carry separate
absolute and baseline-delta fields; a missing initial counter has no delta.
Start and end samples are labelled separately and do not attach to JVMs.
The launcher waits at most 500 ms for a saved start snapshot before starting
the runner. A startup timeout stops the late observer, reports a gap, and
starts the ordinary runner without manufacturing post-start deltas. Shutdown
signals are masked across the runner fork and handler reset, then forwarded
through a nonblocking wait loop so the check-to-wait window cannot swallow them.
These counters do not identify which child died. Attach uses only the baked
JDK's `jcmd VM.flags`, for up to four JVMs per sample and 500 ms each, retaining
only numeric heap/metaspace/processor flags and boolean `UseContainerSupport`.
No arguments, environment, arbitrary process names, or unfiltered tool output
are retained. Missing tools, attach failure and unsupported cgroup layouts are
gaps, not build failures. Each directory scan considers at most 1,024 entries.

The second, raw-record opt-in retains only regular, non-symlink reports from:

- `/home/runner/.gradle/daemon/<version>/daemon-<pid>.out.log`.
- `/home/runner/_work/<repository>/<repository>/hs_err_pid<pid>.log`.
- `/home/runner/hs_err_pid<pid>.log` and `/tmp/hs_err_pid<pid>.log`.

Collection has a three-second scan/copy deadline, a combined 32 MiB budget,
and at most 128 generated `raw-<index>.log` files. It omits oversized or changed
records rather than retaining a truncated report. Symlink ancestors, unrelated
workspace contents, heap dumps, and core dumps are excluded. Nonstandard Gradle
homes, deeper build directories and configured fatal-report destinations are
not searched. Gaps identify omitted records without echoing names or contents.
Raw data are private, potentially sensitive and never uploaded or printed.
Nested access and directory-enumeration failures report fixed gaps. An absent
matching checkout inside an unrelated workspace directory is not an access
failure.

Private host retention, quotas, incomplete export and operator interpretation
are owned by [Windows Runner Host](../../docs/runner-hosts/index.md#windows-with-docker-desktop).
Diagnostics supply evidence, not a resource remedy or tool-reuse correction.

## Docker client

The base image ships a static Docker client with no version this repository
chooses. The Dockerfile replaces `/usr/bin/docker` with the `docker-ce-cli` package
from Docker's apt repository at one exact version, `5:29.9.3-1~ubuntu.24.04~noble`,
on both architectures. It downloads the repository's key, checks that the key file
holds exactly one primary key and that its fingerprint is the recorded one, and fails
the build on a mismatch. The repository's source and key are removed after the
install, and the package index with them; `gpg`, which reads the key, stays, because
the base image may already have it. The base's other Docker binaries, such as
`dockerd`, and its `docker-buildx` plugin stay as the base ships them; the image
needs no daemon and starts none.

The key, the version and the `docker` group id are also the golden VM's, in
`cli/src/golden/pins.rs`, and a unit test in the CLI fails when this Dockerfile and
those pins differ. To change the client, change both in one pull request, raise the
golden VM version, and check the version against Docker's repository for both
architectures.

The Docker runtime on axpc mounts no Docker socket, so the client has no engine
there. The axmc host's job VMs mount their own VM's socket,
`/var/run/docker.sock`, into the runner container. The socket's group is the VM's
`docker` group, which has the id of the base's `docker` group that `runner` belongs to,
so `runner` can use it;
[Security](../../docs/security/vm-isolation.md#the-vm-local-docker-socket) says why that
needs no `--group-add`. The Dockerfile fails the build if the base's group has another
id. The image contract version is 3; this client and group came with
contract 2, and [CLI](../../docs/marshal-cli/runner-images.md#the-image-contract) says
what the contract means for a built image and what contract 3 adds.

## The GitHub CLI

[`install-gh.sh`](./install-gh.sh) installs the `gh` package at one exact release on
both architectures, so a job finds `gh` at `/usr/bin/gh`. The script holds the version
and the SHA-256 of each architecture's package, and nothing else does: the smoke test
reads the version from it. It downloads the package from the release's assets on
`github.com`, which redirects to `release-assets.githubusercontent.com`, not from
GitHub's apt repository, because that repository indexes only the newest release, so
a version pinned there would stop installing at GitHub CLI's next release. The
transfer stays on HTTPS through every redirect, is capped at 64 MiB, and gets 600 s
per attempt and 3 retries.

The install stops before downloading when the architecture is neither amd64 nor arm64
or the `git` package, which `gh` depends on, is missing. It verifies the SHA-256 before
anything is installed, installs the file with `dpkg -i`, and fails unless the installed
package set differs by exactly `gh`. It then removes the download and itself, and fails
unless `/usr/bin/gh` reports the pinned version and belongs to the `gh` package. It
configures no authentication: a job supplies its own token.

`/usr/bin/gh` is a regular file, and it and `/`, `/usr` and `/usr/bin` are owned by
root and writable by neither group nor others. `runner` keeps the base image's
passwordless `sudo`, which can change them, and a job step that puts its own directory
ahead of `/usr/bin` on `PATH` can shadow `gh`. The Dockerfile adds no sudo rule and
changes no group. The smoke test also checks that `git` and `namei` are present, that
`runner` is in the `sudo` group and that `sudo -n true` succeeds, because contract 3
makes them part of what a job may rely on; a base image bump that drops one fails
there.

To refresh the pin, change the version and both hashes together, under the maintainer's
review:

1. Read the newest version from the `Package: gh` entry of the apt repository's
   `Packages` index for amd64 and for arm64,
   `https://cli.github.com/packages/dists/stable/main/binary-<arch>/Packages`. The
   GitHub API may be unreachable, and the index is read for the signature in step 3.
2. Download both `.deb` assets,
   `https://github.com/cli/cli/releases/download/v<version>/gh_<version>_linux_<arch>.deb`,
   and compute their SHA-256.
3. Check each value against the release's checksum file and against the `SHA256` of the
   same package in the `Packages` index. The index counts only after
   `https://cli.github.com/packages/dists/stable/InRelease` verifies, with a temporary
   keyring built from `https://cli.github.com/packages/githubcli-archive-keyring.gpg`,
   as signed by the key `7F38BBB59D064DBCB3D84D725612B36462313325`, and the `Packages`
   file matches the hash that `InRelease` lists for it. A signature by any other key,
   including an expired one that the keyring still holds, stops the refresh for the
   maintainer's decision.
4. Edit `gh_version`, `gh_amd64_sha256` and `gh_arm64_sha256` in `install-gh.sh`,
   keep the build-cost figure under Build in step with the new package sizes, and run
   the checks below.

## Android NDK contract

[`install-ndks.sh`](./install-ndks.sh) pins each numeric version, Google's
letter release, and the Linux archive's SHA-256. It verifies the archive before
extraction and checks its `source.properties` revision before adding matching
side-by-side `package.xml` registration. Archives and staging files stay out of
the final image. The SDK is writable inside each disposable container so setup
actions can add command-line tools, licenses, and packages. The Cache Volumes
section of [Windows Runner Host](../../docs/runner-hosts/windows-pools.md#cache-volumes)
owns the Android storage exclusions.

An Android setup action MUST retain the incoming `ANDROID_SDK_ROOT` and export
both SDK variables to it; setting only `ANDROID_HOME` does not guarantee reuse.
There is no global
`ANDROID_NDK_HOME`: consumers select their own exact required release and use
ordinary SDK-manager installation, just as on a standard Linux x64 runner:

```bash
sdkmanager --sdk_root="$ANDROID_SDK_ROOT" --install "ndk;$required_version"
```

SDK-manager recognizes the image's registered packages without downloading
their NDK archives again, and acquires a missing version normally until the
image catches up. The image owns archive verification, package registration,
SDK environment, ownership, and compiler health tests. Consumers need no image
flag, directory/revision/Clang branch, fixed SDK path, or SDK-manager wrapper.
This still invokes SDK-manager and may fetch repository metadata; it does not
eliminate all SDK/network work. Do not restore an NDK cache over a preinstalled
directory or replace an application's dependency-selected version with another
installed release.

To add or replace a release, obtain its official Linux archive from
[Google's NDK downloads](https://developer.android.com/ndk/downloads), check
Google's published archive checksum, compute SHA-256, and update the installer
row, both test versions, the version list under What it adds, and the archive
size figures under Build together. Run the checks below and repeat a real
SDK-manager inventory/install request for each release: a successful Clang
compile alone does not prove package discovery. Confirm consumers' exact
requirements before removing an older release; two installed versions are not
a request to unify consumer dependencies.

## Java, SDK, and Gradle inputs

The additional pinned inputs are:

| Input                          | Version                  |
| ------------------------------ | ------------------------ |
| Temurin HotSpot JDK            | `17.0.20.1+1`            |
| Android command-line tools     | `20.0`, build `14742923` |
| Android platform               | API 36, revision 2       |
| Android build-tools            | `35.0.0` and `36.0.0`    |
| Android platform-tools         | `37.0.1`                 |
| CMake with bundled Ninja       | `3.22.1`                 |
| Gradle binary distribution ZIP | `9.3.1`                  |

The [`Dockerfile`](./Dockerfile) pins each additional archive's exact URL and
SHA-256, verifies the bytes before extraction, and checks the installed JDK
and SDK revisions. Only selected installed directories cross into the final
image; acquisition staging files do not. Command-line tools and CMake receive
`package.xml` registration; the platform, build-tools, and platform-tools
retain their official `source.properties` for SDK-manager's legacy discovery.
License acceptance remains the setup action's responsibility.

The JDK occupies
`/opt/hostedtoolcache/Java_Temurin-Hotspot_jdk/17.0.20-101/x64`, with the sibling
`x64.complete` marker that `actions/setup-java` uses. Its cache label represents
`17.0.20+101`; its binary release is `17.0.20.1+1`. The image does not select a
global `JAVA_HOME` or change consumer setup-action inputs. A populated external
tool-cache mount can hide baked Java; the image does not synchronize that mount.

SDK packages occupy the standard versioned directories under the existing SDK
root. Matching setup actions and SDK-manager requests are intended to reuse
these installed inputs; a request for a missing or newer version retains normal
download behavior. Repository-metadata access, licenses, and other missing
packages can still require networking. This provisioning is not an offline guarantee for
an entire Android job.

The Gradle ZIP occupies
`~/.gradle/wrapper/dists/gradle-9.3.1-bin/23ovyewtku6u96viwx3xl3oks/gradle-9.3.1-bin.zip`,
the ordinary wrapper location for
`https://services.gradle.org/distributions/gradle-9.3.1-bin.zip` with the default
Gradle user home. The wrapper extracts the ZIP itself; the image manufactures no
`.ok` marker. A different distribution URL or Gradle user home selects a
different location. The image pins the ZIP's checksum, but does not add a
wrapper checksum to consumers that omit one. Application dependencies and
generated build caches stay out of the image. The Cache Volumes section of
[Windows Runner Host](../../docs/runner-hosts/windows-pools.md#cache-volumes)
owns shared-volume policy and Android storage exclusions.

To refresh an input:

1. Confirm the production consumer's exact version.
2. Obtain the official archive and validate its published checksum. For Google
   SDK archives, verify SHA-1 first, then compute and pin SHA-256 from those same
   bytes. Adoptium and Gradle publish SHA-256.
3. Update the Dockerfile and smoke expectations. Keep the version list and
   build-cost figures in this README in sync.
4. Verify setup-action cache selection and ordinary SDK-manager requests.
5. Run a real matching wrapper invocation with networking disabled before
   claiming wrapper reuse. The smoke test's offline distribution execution is
   not itself a wrapper or setup-action integration test.

## Image labels

The final stage declares three labels, which the CLI reads from the built image
and embeds from this Dockerfile:

| Label                                       | Value                                          |
| ------------------------------------------- | ---------------------------------------------- |
| `com.github.axross.runners.contract`        | The image contract version, a positive integer |
| `com.github.axross.runners.runner-version`  | The runner version the `FROM` line pins        |
| `com.github.axross.runners.runner-released` | That runner release's date as `YYYY-MM-DD`     |

The library's build adds two more on the `docker build` command line, because they describe the
build rather than the definition:

- `com.github.axross.runners.image=actions-runner`, which the prune after a build
  filters by;
- `com.github.axross.runners.built=<Unix seconds>`, the build time.

So an image built by CI or by hand carries the
three declared labels, passes the CLI's contract check, and shows an unknown
build age. The [CLI document](../../docs/marshal-cli/runner-images.md#the-image-contract)
says what the CLI does with each label, and when the contract version changes.

## The base pin

The `FROM` line names the runner version and the digest of that version's
multi-architecture index, so a rebuild cannot silently change the base. To
refresh the digest by hand, request the index for the tag from the registry and
take the `docker-content-digest` header:

```bash
token=$(curl -sS "https://ghcr.io/token?scope=repository:actions/actions-runner:pull" | jq -r .token)
curl -sSI -H "Authorization: Bearer $token" \
  -H "Accept: application/vnd.oci.image.index.v1+json" \
  https://ghcr.io/v2/actions/actions-runner/manifests/<version> | grep -i docker-content-digest
```

Dependabot's `docker` entry proposes the same change as a pull request. Merge it
promptly; [Windows Runner Host](../../docs/runner-hosts/windows-image.md#updating-the-runner)
explains why. A runner bump is red until the
`runner-version` and `runner-released` labels name the new release, its date from
the `actions/runner` release page is added to the CLI's release table, and the
CLI's build test definition names the same `FROM`;
[Development Workflow](../../docs/releases/runner-update.md#bumping-the-runner)
lists the steps.

## Build

From the repository root:

```bash
bash images/actions-runner/tests/diagnostics-test.sh
bash images/actions-runner/tests/check-download.sh
bash images/actions-runner/tests/check-gh-install.sh
pwsh -NoProfile -File images/actions-runner/tests/test-cpu-smoke-removal.ps1
docker build --tag actions-runner:test images/actions-runner
bash images/actions-runner/tests/smoke-test.sh actions-runner:test
```

The standalone diagnostic test needs Linux `g++` (C++17), `timeout`, and an
unprivileged user for permission fixtures, but no Docker daemon.
It uses asymmetric cgroup fixtures, synthetic private markers,
raw-file boundaries, bounded attach subprocesses, and real launcher children.
Run tests and builds alone and sequentially in an orb. The smoke command also
runs these fixtures inside the actual image, followed by isolated diagnostic
container lifecycle checks without production registration or networking. That
command needs PowerShell 7 (`pwsh`) on the Linux test host for the real private
export path; the existing hosted image job supplies it.

The removal check test needs `pwsh` and `bash` on Linux or macOS, but no Docker
daemon or image. It checks the CPU smoke test's wait for an ordinary container's
removal against a stand-in `docker`. CI runs it once, in the Check job through
`mise run check`, not in the image jobs.

CI runs these checks on every pull request without pushing the result, once on
linux/amd64 and once on linux/arm64. The smoke test uses no network or mounts and
checks, on both architectures:

- The Docker client: its package version, that `/usr/bin/docker` belongs to that
  package and is a binary of the image's own architecture, that the repository
  source and key are gone, that no Docker socket is present, and that `runner`
  belongs to the `docker` group with the id the golden VM gives its own.
- The GitHub CLI: that `gh` resolves to `/usr/bin/gh`, reports the version
  `install-gh.sh` pins, and belongs to the `gh` package at that version; that it and
  `/`, `/usr` and `/usr/bin` are owned by root and writable by neither group nor others;
  that no `gh` configuration, installer, package download or apt package index remains;
  and, for contract 3, that `git` and `namei` are present, that `runner` is in the
  `sudo` group, and that `sudo -n true` succeeds.
- Absence of image-declared volumes and entrypoints.
- Actual host launch-contract CPU affinity for ordinary, diagnostic, and raw
  modes, compared with a quota-only control. It verifies requested Docker settings,
  parent/child process sets, effective cgroup cpuset and quota, distributed slots,
  capacity rejection, and refused startup on mismatch or Docker rejection.
  Processor API counts (`nproc`, `getconf`) are separate observations, not
  guaranteed compiler worker counts. A daemon exposing fewer than two or at least
  64 CPUs cannot cover this smoke's subset/capacity controls and fails as
  incomplete evidence; unsupported cgroup readback does too.

On amd64 it also checks:

- JDK compilation and execution.
- Offline SDK inventory and SDK executables.
- The Gradle ZIP's checksum and integrity, with offline execution of its extracted distribution.
- Arm64 C++ compile/link and ELF properties for both NDKs.
- Absence of generated Gradle user-home state.
- Isolation of SDK, JDK, and ZIP mutations between fresh containers.

On arm64 it checks instead that the image has no Android toolchain: an empty SDK
`ndk` directory, tool cache and Gradle home.

The download test rejects corrupt
NDK input before extraction and checks that non-x64 NDK installation is skipped.
The GitHub CLI install check runs the shipped `install-gh.sh` against stand-in `curl`,
`dpkg` and `dpkg-query` tools. It shows the install stopping before anything is
installed for a corrupt download, a failed download, an unsupported architecture, named
in the message, and a missing `git`, and failing when the install adds a package other
than `gh`. It also checks that `curl` is asked only for the pinned `github.com` package
of the build's architecture, with HTTPS-only transfers and the size, time and retry
bounds. CI runs it before the amd64 image build, with no Docker daemon needed. The
version and ownership checks after the install, and the install itself, run only in the
image build and the smoke test.
The new tool provisioning also skips non-x64 architectures before download or
execution, and the arm64 smoke checks that nothing of it is installed there.

Windows Docker Desktop verification remains the maintainer's post-merge
responsibility. The [historical Linux SDK interoperability evidence](https://github.com/axross/runners/issues/13#issuecomment-5963049851)
includes ordinary requests for both installed packages with networking disabled;
it is not a Windows or full-application result. Repeat the build/smoke commands
above on the intended desktop and record the source revision and image identity
before validating a consumer. Use a separate candidate tag, not the host's
production tag, and do not mount a shared SDK/home or runner socket. Image
rollout remains a separate operator decision.

Each image build also downloads the GitHub CLI package: 15.18 MB on amd64 and
13.80 MB on arm64, so at most 16 MB more than before it was added.

Each uncached rebuild of the image downloads both archives again: together
1,327,934,693 bytes (about 1.33 GB), containing 4,107,528,665 bytes of extracted
file content before filesystem/layer overhead. This is a download/content
cost, not a measured final image delta. The additional Java, SDK, CMake, and
Gradle archives total 726,017,049 bytes, including the retained wrapper ZIP.
Record the candidate image identity, uncached build duration, and final image
size delta against the unchanged base image when verifying an update. These
download figures are not measured job-time or CPU savings.
The operator rebuild and image rollback
procedure is in the Building the Runner Image section of
[Windows Runner Host](../../docs/runner-hosts/windows-image.md#building-the-runner-image).

The [initial image size/build-cost evidence](https://github.com/axross/runners/issues/13#issuecomment-5963050240)
records the exact source/image identities, raw layer bytes, uncached timings,
and environment limits. Those historical measurements are not a size promise
for a later base/version update or a runner-host speed prediction. Build caches
can retain the installation stage independently of the host's dangling-image
prune.
