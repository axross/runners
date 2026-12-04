// the checks of the Mac app signing jobs in release.yaml that read files rather
// than run scripts, which test-sign-macos.sh runs first:
//
//   node check-macos-app-jobs.mjs <repository root>
//
//   - the two jobs name no Installer secret or certificate;
//   - verify-macos runs test-signed-dmg.sh, which test-signed-dmg-refusals.sh
//     tests;
//   - the update archive's entry rules are in one script, check-update-archive.sh,
//     which test-check-update-archive.sh tests: test-signed-dmg.sh runs it once and
//     lists no entry of its own, and merge-checks.yaml's update-feed-pack job runs it
//     once on the archive it packed and lists no entry of its own either, which is held
//     by their tar lines: the unpack in test-signed-dmg.sh and the pack in the job are
//     the only ones. that job checks the repository out for it, without keeping
//     credentials, and holds `contents: read` and no Environment or secret;
//   - the jobs' `hdiutil create` arguments equal release-build.yaml's app job's;
//   - sign-macos's two designated requirement forms, its normalizer and its clause
//     splitter equal test-signed-dmg.sh's, so that verify-macos accepts exactly the
//     requirements sign-macos accepts;
//   - the flags of sign-macos's tar command, before the archive's name, equal those of
//     the same command in merge-checks.yaml's update-feed-pack job, which packs the
//     dry run's archive on real macOS, so the archive the feed round trip proves
//     the updater reads is packed the way the release packs it;
//   - every tool the two jobs, test-signed-dmg.sh and check-update-archive.sh call,
//     through SYSTEM_BIN or SYSTEM_SBIN or by a literal /usr/bin or /usr/sbin path, is in the lists of
//     the app job's measured-tools step.
// it prints one `ok` line per check, or every problem and exit status 1.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { readWorkflow } from "../workflow-reader.mjs";

const root = process.argv[2];
if (process.argv.length !== 3) {
  console.error("Usage: check-macos-app-jobs.mjs <repository root>");
  process.exit(2);
}

const problems = [];

const releaseJobs =
  readWorkflow(join(root, ".github/workflows/release.yaml")).jobs ?? {};
const macosJobs = {};
for (const name of ["sign-macos", "verify-macos"]) {
  if (releaseJobs[name]) {
    macosJobs[name] = releaseJobs[name];
  } else {
    problems.push(`release.yaml has no ${name} job`);
  }
}
const appJob = readWorkflow(join(root, ".github/workflows/release-build.yaml"))
  .jobs?.["app-macos"];
if (!appJob) problems.push("release-build.yaml has no app-macos job");

const runScripts = (job) =>
  (job?.steps ?? []).flatMap((step) =>
    typeof step.run === "string" ? [{ name: step.name, script: step.run }] : [],
  );
const code = (script) =>
  script
    .split("\n")
    .filter((line) => !/^\s*#/.test(line))
    .join("\n");

// the Installer certificate belongs to the command line's package, which no
// Mac step builds.
if (JSON.stringify(macosJobs).includes("INSTALLER")) {
  problems.push(
    "the sign-macos and verify-macos jobs name the Installer certificate or its secret",
  );
}

if (
  !runScripts(macosJobs["verify-macos"]).some(({ script }) =>
    script.includes("test-signed-dmg.sh"),
  )
) {
  problems.push("verify-macos does not run test-signed-dmg.sh");
}

// the arguments of the `until <hdiutil> create ...; do` line of a script, or null
// when the script has none or more than one.
function hdiutilCreate(script) {
  const matches = [
    ...code(script).matchAll(
      /^\s*until\s+"?[^\s"]*hdiutil"?\s+create\s+([^;\n]*);\s*do\s*$/gm,
    ),
  ];
  return matches.length === 1 ? matches[0][1].trim() : null;
}
const signingImaging = Object.values(macosJobs)
  .flatMap(runScripts)
  .map(({ script }) => hdiutilCreate(script))
  .filter(Boolean);
const builtImaging = runScripts(appJob)
  .map(({ script }) => hdiutilCreate(script))
  .filter(Boolean);
if (signingImaging.length !== 1) {
  problems.push(
    `the sign-macos and verify-macos jobs call hdiutil create ${signingImaging.length} times, not once`,
  );
} else if (builtImaging.length !== 1) {
  problems.push("the app-macos job does not call hdiutil create exactly once");
} else if (signingImaging[0] !== builtImaging[0]) {
  problems.push(
    `hdiutil create's arguments differ from the app job's:\n    ${signingImaging[0]}\n    ${builtImaging[0]}`,
  );
}

// the flags of the one `COPYFILE_DISABLE=1 tar ... "$archive"` line of a script,
// everything between tar and the archive's name, so an option that takes a separate
// value does not end them, or null when the script has none or more than one. the line
// calls tar through SYSTEM_BIN, as sign-macos's tools are, or by its literal path, as
// the pack job's are.
function tarFlags(script) {
  const matches = [
    ...code(script).matchAll(
      /^\s*COPYFILE_DISABLE=1\s+(?:"\$SYSTEM_BIN\/tar"|\/usr\/bin\/tar)\s+(.*?)\s+"\$archive"/gm,
    ),
  ];
  return matches.length === 1 ? collapsedFlags(matches[0][1]) : null;
}
const collapsedFlags = (text) => text.replace(/\s+/g, " ").trim();
const signingTar = Object.values(macosJobs)
  .flatMap(runScripts)
  .map(({ script }) => tarFlags(script))
  .filter(Boolean);
const packJob = readWorkflow(join(root, ".github/workflows/merge-checks.yaml"))
  .jobs?.["update-feed-pack"];
if (!packJob) problems.push("merge-checks.yaml has no update-feed-pack job");
const packTar = runScripts(packJob)
  .map(({ script }) => tarFlags(script))
  .filter(Boolean);
if (signingTar.length !== 1) {
  problems.push(
    `the sign-macos and verify-macos jobs run COPYFILE_DISABLE=1 tar ${signingTar.length} times, not once`,
  );
} else if (packTar.length !== 1) {
  problems.push(
    "the update-feed-pack job does not run COPYFILE_DISABLE=1 tar exactly once",
  );
} else if (signingTar[0] !== packTar[0]) {
  problems.push(
    `sign-macos's tar flags differ from the update-feed-pack job's:\n    ${signingTar[0]}\n    ${packTar[0]}`,
  );
}

// the entry rules are the script's alone. test-signed-dmg.sh runs it once, on the
// update archive, and the pack job runs it once, on the archive its tar just packed;
// neither lists the archive's entries itself, which is how two copies of the rules
// drifted apart. that is held by pinning each one's tar lines, not by the forms of a
// listing, which a rewrite (bsdtar, or old-style flags without a dash) slips past: the
// pack job's only tar line is the pack, and test-signed-dmg.sh's is the unpack. the
// pack job needs the repository to run the script, so it checks it out, and it keeps
// the isolation of the merge checks' other jobs.
const signedDmgTest = readFileSync(
  join(root, ".github/scripts/tests/test-signed-dmg.sh"),
  "utf8",
);
const entryChecker = "check-update-archive.sh";
const checkerLines = (script) =>
  code(script)
    .split("\n")
    .filter((line) => line.includes(entryChecker))
    .map((line) => line.trim());
// a line that names tar or bsdtar as a command: the word after a space, a path
// separator, a quote or a shell operator, and before one, so the `.tar.gz` of an
// archive's name is not one.
const TAR_COMMAND = /(?:^|[\s/"'(=;&|])(?:bsd)?tar(?=[\s"'$;&|)]|$)/;
const tarLines = (script) =>
  code(script)
    .split("\n")
    .filter((line) => TAR_COMMAND.test(line))
    .map((line) => line.trim());
const signedDmgUnpack =
  '"$SYSTEM_BIN/tar" -xzf "$update_archive" -C "${work}/update" || fail "tar cannot unpack the update archive"';
const signedDmgCall = `SYSTEM_BIN="$SYSTEM_BIN" bash "\${scripts}/${entryChecker}" "$update_archive" || exit 1`;
const packCall = `bash "$GITHUB_WORKSPACE/.github/scripts/${entryChecker}" "$archive"`;
const exactlyOne = (lines, call) => lines.length === 1 && lines[0] === call;
if (!exactlyOne(checkerLines(signedDmgTest), signedDmgCall)) {
  problems.push(
    `test-signed-dmg.sh does not run ${entryChecker} exactly once, as: ${signedDmgCall}`,
  );
}
if (!exactlyOne(tarLines(signedDmgTest), signedDmgUnpack)) {
  problems.push(
    `test-signed-dmg.sh runs tar other than once, to unpack the update archive, as: ${signedDmgUnpack}; it may not list the archive's entries itself, which ${entryChecker} does`,
  );
}
const packScripts = runScripts(packJob).map(({ script }) => script);
if (!exactlyOne(packScripts.flatMap(checkerLines), packCall)) {
  problems.push(
    `the update-feed-pack job does not run ${entryChecker} exactly once, as: ${packCall}`,
  );
}
const packTarLines = packScripts.flatMap(tarLines);
if (packTarLines.length !== 1 || tarFlags(packTarLines[0]) === null) {
  problems.push(
    `the update-feed-pack job runs tar other than in its one pack line; it may not list the update archive's entries itself, which ${entryChecker} does`,
  );
}
const packCheckouts = (packJob?.steps ?? []).filter((step) =>
  String(step.uses ?? "").startsWith("actions/checkout@"),
);
if (
  packCheckouts.length === 0 ||
  packCheckouts.some((step) => step.with?.["persist-credentials"] !== "false")
) {
  problems.push(
    "the update-feed-pack job does not check the repository out with persist-credentials: false",
  );
}
if (
  JSON.stringify(packJob?.permissions) !== '{"contents":"read"}' ||
  "environment" in (packJob ?? {}) ||
  JSON.stringify(packJob).includes("secrets.")
) {
  problems.push(
    "the update-feed-pack job does not hold exactly contents: read, or declares an Environment or reads a secret",
  );
}

// the two jobs run no common file, so the sign-macos step carries its own copy of
// what test-signed-dmg.sh, which verify-macos runs, uses to accept a designated
// requirement. the copies must not drift: a requirement one accepts and the other
// refuses would fail a release after signing. the names differ, and the team ID
// is a variable of the sign-macos step: they map as
//   form_a, form_b           the same names in both;
//   ${APPLE_TEAM_ID}         ${team};
//   normalized()             normalized_requirement();
//   clauses()                requirement_clauses();
// and each function's body, with its whitespace collapsed, must be the same text,
// which holds its sed expressions, its awk program and its sort.
const signingScripts = Object.values(macosJobs)
  .flatMap(runScripts)
  .map(({ script }) => code(script));
const collapsed = (text) => text.replace(/\s+/g, " ").trim();

// the one `name="..."` assignment in the scripts, or null unless there is exactly
// one.
function assignment(name, texts) {
  const found = texts.flatMap((text) => [
    ...text.matchAll(new RegExp(`^\\s*${name}="(.*)"\\s*$`, "gm")),
  ]);
  return found.length === 1 ? found[0][1] : null;
}

// the body of the one shell function `name() { ... }` in the scripts, whitespace
// collapsed, or null unless there is exactly one. a function body here has no line
// that holds only a brace.
function functionBody(name, texts) {
  const found = texts.flatMap((text) => [
    ...text.matchAll(
      new RegExp(`^\\s*${name}\\(\\)\\s*\\{\\n([\\s\\S]*?)^\\s*\\}\\s*$`, "gm"),
    ),
  ]);
  return found.length === 1 ? collapsed(found[0][1]) : null;
}

const testCode = [code(signedDmgTest)];
for (const form of ["form_a", "form_b"]) {
  const signed = assignment(form, signingScripts);
  const tested = assignment(form, testCode);
  if (signed === null || tested === null) {
    problems.push(
      `${form} is not assigned exactly once in the sign-macos scripts and in test-signed-dmg.sh`,
    );
  } else if (signed.replaceAll("${APPLE_TEAM_ID}", "${team}") !== tested) {
    problems.push(
      `${form} differs between the sign-macos step and test-signed-dmg.sh:\n    ${signed}\n    ${tested}`,
    );
  }
}
for (const [signing, tested] of [
  ["normalized", "normalized_requirement"],
  ["clauses", "requirement_clauses"],
]) {
  const signingBody = functionBody(signing, signingScripts);
  const testedBody = functionBody(tested, testCode);
  if (signingBody === null || testedBody === null) {
    problems.push(
      `${signing}() and ${tested}() are not each defined exactly once in the sign-macos scripts and test-signed-dmg.sh`,
    );
  } else if (signingBody !== testedBody) {
    problems.push(
      `${signing}() differs from ${tested}() in test-signed-dmg.sh:\n    ${signingBody}\n    ${testedBody}`,
    );
  }
}

// the tools the app job measures: its two lists and the xcrun tools it looks up.
const measuring = runScripts(appJob).find(
  ({ name }) => name === "Check The Signing Tools",
);
const measured = new Set();
if (!measuring) {
  problems.push("the app-macos job has no Check The Signing Tools step");
} else {
  for (const list of ["bin_tools", "sbin_tools"]) {
    const found = measuring.script.match(
      new RegExp(`^\\s*${list}="([^"]*)"`, "m"),
    );
    if (!found) problems.push(`the measuring step has no ${list} list`);
    for (const tool of (found?.[1] ?? "").split(/\s+/).filter(Boolean)) {
      measured.add(
        `${list === "bin_tools" ? "/usr/bin" : "/usr/sbin"}/${tool}`,
      );
    }
  }
  const xcrun = measuring.script.match(/^\s*for tool in ([a-z ]+); do\s*$/m);
  for (const tool of (xcrun?.[1] ?? "").split(/\s+/).filter(Boolean)) {
    measured.add(`xcrun ${tool}`);
  }
}

// every tool a script calls through its prefix variables or by a literal path, and
// the xcrun tools.
const scripts = [
  ...Object.values(macosJobs)
    .flatMap(runScripts)
    .map(({ script }) => script),
  signedDmgTest,
  readFileSync(join(root, `.github/scripts/${entryChecker}`), "utf8"),
];
const called = new Set();
for (const script of scripts) {
  for (const [, prefix, tool] of code(script).matchAll(
    /"\$SYSTEM_(S?BIN)\/([a-z]+)"/g,
  )) {
    called.add(`${prefix === "BIN" ? "/usr/bin" : "/usr/sbin"}/${tool}`);
  }
  // a tool called by its literal path, which skips the stand-ins but must still be measured.
  for (const [, directory, tool] of code(script).matchAll(
    /(?<![\w/$])\/usr\/(s?bin)\/([a-z]+)\b/g,
  )) {
    called.add(`/usr/${directory}/${tool}`);
  }
  for (const [, tool] of code(script).matchAll(
    /(?:"\$SYSTEM_BIN\/xcrun"|(?<![\w/$])\/usr\/bin\/xcrun) (notarytool|stapler)\b/g,
  )) {
    called.add(`xcrun ${tool}`);
  }
}
if (called.size === 0)
  problems.push("the sign-macos and verify-macos scripts call no tool");
for (const tool of [...called].sort()) {
  if (!measured.has(tool)) {
    problems.push(
      `the sign-macos and verify-macos scripts call ${tool}, which the app job does not measure`,
    );
  }
}

if (problems.length > 0) {
  for (const message of problems) console.error(`error: ${message}`);
  process.exit(1);
}
console.log(
  "ok   the sign-macos and verify-macos jobs name no Installer secret",
);
console.log("ok   verify-macos runs test-signed-dmg.sh");
console.log(
  `ok   test-signed-dmg.sh and the update-feed-pack job run ${entryChecker} and list no entry themselves`,
);
console.log(
  "ok   the update-feed-pack job checks the repository out without credentials and holds contents: read",
);
console.log("ok   the hdiutil create arguments equal the app job's");
console.log("ok   sign-macos's tar flags equal the update-feed-pack job's");
console.log(
  "ok   the requirement forms, normalizer and clause splitter equal test-signed-dmg.sh's",
);
console.log(
  `ok   the app job measures all ${called.size} tools the sign-macos and verify-macos scripts call`,
);
