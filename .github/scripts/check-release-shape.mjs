// fails unless the release workflows keep the shape docs/security/release-authority.md
// records: that only release.yaml's sign-update and sign-macos jobs declare the
// `release` Environment, and that each reads only its own secrets of release.yaml
// or release-build.yaml, sign-update's sign step the two update-feed secrets and
// sign-macos's check, keychain and notarize steps the five Apple secrets they
// need; what sign-update, sign-macos, verify-macos, update-tool and
// assemble-signed may hold and run; how the jobs of release.yaml chain from plan
// through update-tool, sign-macos, sign-update and verify-macos to
// assemble-signed, attest and release; which files attest attests; and that no
// job can bypass a failed one. it also holds release-build.yaml's app-macos job
// to its rules: an unsigned build with no Environment, signing secret, cache or
// signing step, uploaded outside the unsigned set.
//
//   node .github/scripts/check-release-shape.mjs [root]
//
// `root` is the directory holding `.github/`; it defaults to the repository the
// script sits in, and the test points it at altered copies. the check reads the
// workflows with workflow-reader.mjs and the scripts as text, using only Node.
// it guards against mistakes: a pull request can edit it, so it is no control
// against a hostile one. what keeps pull requests away from the Environment is
// the maintainer's branch rule and the fact that release.yaml runs only on
// dispatch. it reads the commands a signing script runs, a trap's body
// included, but not what its commands are told to do, so these can still run
// code it does not see:
//   - the program of awk, and the operands of a `[[ ]]` test, of which
//     it reads only the command substitutions;
//   - an option or variable name built at run time, such as `find "$option"` or
//     `read -r "$name"` and `printf -v "$name"`, and an option spelled with an
//     escape inside `$'...'`, such as `find . $'\x2dexec'`;
//   - an assignment through `${PATH:=...}`, and any environment variable other
//     than PATH, BASH_ENV, ENV, SYSTEM_BIN and SYSTEM_SBIN;
//   - in assemble-signed, `eval`, a sourced file, an indirect variable name, and
//     control flow that skips the feed check run, such as an earlier `exit` or an
//     enclosing condition: it finds the run line once, after the hashing block,
//     and does not check that it executes; and a step that is an action, not a
//     script, after the script;
//   - in verify-macos, control flow that skips the call of test-signed-dmg.sh,
//     such as an earlier `exit` or an enclosing condition: it finds the call line
//     once and does not check that it executes.
// it also does not see a write to SHA256SUMS in release-build.yaml's assemble
// job other than by a redirection, tee, cp or mv, or a step condition in attest
// or release that skips a step, such as `if: false`. the userns step is the one
// sudo, in the one form the release record pins; every other step of sign-update
// is read as above, and so is every step of sign-macos, with its own tool and
// command lists. the static check of which job reads which secret is no
// separation at runtime, since both jobs run under the one Environment, which
// holds both key sets. test-sign-macos.sh and check-macos-app-jobs.mjs hold
// the Mac signing jobs' scripts and their agreement with the app job.
import { readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { asList, readWorkflow, text } from "./workflow-reader.mjs";

const root = resolve(
  process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), "..", ".."),
);
const problems = [];
const problem = (message) => problems.push(message);

const GUARD =
  "github.ref == 'refs/heads/main' && needs.plan.outputs.version != ''";
const SIGNING_ENVIRONMENT = "release";
const SIGNING_JOB = "sign-update";
const MAC_SIGNING_JOB = "sign-macos";
const MAC_VERIFY_JOB = "verify-macos";
// the two jobs that declare the Environment, and so wait for an approval of it.
const ENVIRONMENT_JOBS = [SIGNING_JOB, MAC_SIGNING_JOB];
const SIGNING_STEP = `# ${SIGNING_JOB}: sign`;
const USERNS_STEP = `# ${SIGNING_JOB}: userns`;
// the step before the sign step that lifts Ubuntu's user namespace limit, which
// `unshare --map-root-user` needs. its text is pinned exactly, as
// docs/security/workflow-permissions.md and REVIEW.md describe it: the one
// sudo of the job, called only when the limit file exists and is not 0. the
// two lines the pin's own rules name are kept apart.
const USERNS_GUARD = 'if [[ -f "$knob" && "$(<"$knob")" != 0 ]]; then';
const USERNS_SUDO =
  '"$SYSTEM_BIN/sudo" sysctl -w kernel.apparmor_restrict_unprivileged_userns=0';
const USERNS_LINES = [
  USERNS_STEP,
  "set -euo pipefail",
  ': "${SYSTEM_BIN:=/usr/bin}"',
  "knob=/proc/sys/kernel/apparmor_restrict_unprivileged_userns",
  USERNS_GUARD,
  USERNS_SUDO,
  "fi",
];
// the read of the limit file's value that the command analysis would refuse as
// a quoted word run as a command. it is let through only in the pinned step.
const KNOB_READ = '"$(<"$knob")"';
const SIGNING_SECRETS = {
  TAURI_SIGNING_PRIVATE_KEY: "UPDATE_FEED_SIGNING_KEY",
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "UPDATE_FEED_SIGNING_KEY_PASSWORD",
};
// the Apple secrets sign-macos may read, and the steps that may read each: the
// check step reads all five, to refuse when one is unset, the keychain step the
// two certificate secrets and the notarize step the three notary secrets. each is
// set in the env entry of the step that needs it, under its own name.
const MAC_SECRET_STEPS = {
  check: [
    "APPLE_APPLICATION_P12_BASE64",
    "APPLE_P12_PASSWORD",
    "APPLE_NOTARY_KEY_P8",
    "APPLE_NOTARY_TEAM_KEY_ID",
    "APPLE_NOTARY_ISSUER_ID",
  ],
  keychain: ["APPLE_APPLICATION_P12_BASE64", "APPLE_P12_PASSWORD"],
  notarize: [
    "APPLE_NOTARY_KEY_P8",
    "APPLE_NOTARY_TEAM_KEY_ID",
    "APPLE_NOTARY_ISSUER_ID",
  ],
};
const MAC_SECRETS = [...new Set(Object.values(MAC_SECRET_STEPS).flat())];
// the command line's package certificate, which no job reads.
const INSTALLER_SECRET = "APPLE_INSTALLER_P12_BASE64";
const SIGNER_CALL =
  '"$SYSTEM_BIN/unshare" --map-root-user --net "${RUNNER_TEMP}/update-tools/cargo-tauri" signer sign --app-version "$VERSION"';
// the whole line of the signer call, with the file it signs and its input closed.
const SIGNER_LINE = `${SIGNER_CALL} "signing/\${file}" </dev/null`;
// a use of the unshare tool by its system path. unshare runs whatever it is
// given, so the sign step uses it once, for the signer, and no step uses it for
// anything else.
const UNSHARE_USE = /\$\{?SYSTEM_BIN\}?\/unshare\b/g;
// what assemble-signed compares the feed checker's SHA-256 with.
const FEED_CHECK_OUTPUT = "${{ needs.update-tool.outputs.feed_check_sha256 }}";
const SIGNING_ACTIONS = [
  "actions/download-artifact",
  "actions/upload-artifact",
];
// the `with:` keys the artifact actions may take in sign-update and sign-macos. any other, such
// as `repository`, `run-id` or `github-token`, could point them elsewhere.
const ARTIFACT_INPUTS = {
  "actions/download-artifact": ["name", "path"],
  "actions/upload-artifact": [
    "name",
    "path",
    "retention-days",
    "if-no-files-found",
  ],
};
const BIN_TOOLS = ["awk", "sha256sum", "unshare"];
// the one tool the pinned userns step adds.
const USERNS_TOOLS = [...BIN_TOOLS, "sudo"];
// the macOS tools sign-macos calls by their absolute path, which its check step
// measures and the app job's signing tools step measures too.
const MAC_BIN_TOOLS = [
  "security",
  "codesign",
  "openssl",
  "plutil",
  "shasum",
  "xcrun",
  "ditto",
  "hdiutil",
  "tar",
];
const MAC_XCRUN_TOOLS = ["notarytool", "stapler"];
const PACKAGE_MANAGERS = [
  "npm",
  "npx",
  "brew",
  "pip",
  "pip3",
  "cargo",
  "mise",
  "gem",
  "yarn",
  "pnpm",
  "apt",
  "apt-get",
  "bundle",
];
const FETCHERS = ["curl", "wget"];
const INTERPRETERS = [
  "bash",
  "sh",
  "zsh",
  "dash",
  "source",
  ".",
  "eval",
  "exec",
  "node",
  "python",
  "python3",
  "ruby",
  "perl",
  "pwsh",
  "powershell",
];
const ALLOWED_COMMANDS = new Set([
  ":",
  "[[",
  "echo",
  "printf",
  "cat",
  "rm",
  "mkdir",
  "cp",
  "mv",
  "chmod",
  "mktemp",
  "find",
  "sort",
  "tr",
  "wc",
  "head",
  "tail",
  "cut",
  "true",
  "false",
  "exit",
  "return",
  "local",
  "read",
  "unset",
  "set",
  "trap",
  "shift",
  "umask",
]);
// the base utilities and shell built-ins sign-macos may call by name beyond
// ALLOWED_COMMANDS: it reads files with sed and awk, waits between hdiutil
// attempts with sleep and links the Applications alias with ln.
const MAC_ALLOWED_COMMANDS = new Set([
  ...ALLOWED_COMMANDS,
  "sed",
  "awk",
  "sleep",
  "ln",
]);
const SHELL_KEYWORDS = new Set([
  "if",
  "then",
  "else",
  "elif",
  "do",
  "while",
  "until",
  "{",
  "time",
]);
const CHAIN = {
  "update-tool": ["plan"],
  "sign-update": ["plan", "build", "update-tool", "sign-macos"],
  "sign-macos": ["plan", "build"],
  "verify-macos": ["plan", "build", "sign-macos"],
  "assemble-signed": [
    "plan",
    "build",
    "update-tool",
    "sign-update",
    "sign-macos",
    "verify-macos",
  ],
  attest: ["plan", "assemble-signed"],
  release: ["plan", "attest"],
};
const LIMITS = {
  "update-tool": 15,
  "sign-update": 15,
  "sign-macos": 60,
  "verify-macos": 20,
  "assemble-signed": 10,
};
// the jobs that run every step they have: a step condition could skip a check.
// sign-macos is not one, since its clean-up and notary log upload run after a
// failure.
const CONDITION_FREE_JOBS = [
  "update-tool",
  "sign-update",
  "verify-macos",
  "assemble-signed",
];
// GitHub reads the names of its status functions without regard to case, so
// `Always()` and `always ( )` are the function too.
const FAILURE_FUNCTION = /\b(always|failure|cancelled)\s*\(\s*\)/i;

// ---- the workflows -------------------------------------------------------

const workflowDirectory = join(root, ".github", "workflows");
const workflows = {};
// GitHub runs a workflow file with either extension.
for (const file of readdirSync(workflowDirectory)
  .filter((name) => /\.ya?ml$/.test(name))
  .sort()) {
  try {
    workflows[file] = readWorkflow(join(workflowDirectory, file));
  } catch (error) {
    problem(`${file} cannot be read: ${error.message}`);
  }
}
const release = workflows["release.yaml"];
const releaseBuild = workflows["release-build.yaml"];
if (!release) problem("release.yaml is missing or unreadable");
if (!releaseBuild) problem("release-build.yaml is missing or unreadable");

const jobsOf = (doc) => Object.entries(doc?.jobs ?? {});
const stepsOf = (job) => (Array.isArray(job?.steps) ? job.steps : []);
const scriptsOf = (job) =>
  stepsOf(job).filter((step) => typeof step.run === "string");
const sameMap = (value, expected) => {
  const keys =
    value && typeof value === "object" ? Object.keys(value).sort() : [];
  const wanted = Object.keys(expected).sort();
  return (
    keys.length === wanted.length &&
    keys.every(
      (key, index) => key === wanted[index] && value[key] === expected[key],
    )
  );
};
const triggersOf = (doc) => {
  const on = doc?.on;
  if (typeof on === "string") return [on];
  if (Array.isArray(on)) return on;
  return Object.keys(on ?? {});
};
const isSigningStep = (step) =>
  typeof step.run === "string" && step.run.split("\n")[0] === SIGNING_STEP;
const isUsernsStep = (step) =>
  typeof step.run === "string" && step.run.split("\n")[0] === USERNS_STEP;
// a script's lines as the pin reads them: trimmed, without the empty line the
// block scalar ends with.
const pinnedLines = (script) =>
  script
    .split("\n")
    .map((line) => line.trim())
    .filter((line, index, all) => line !== "" || index < all.length - 1);
const usernsPinned = (step) => {
  const lines = pinnedLines(step.run);
  return (
    lines.length === USERNS_LINES.length &&
    lines.every((line, index) => line === USERNS_LINES[index])
  );
};

// ---- the Environment -----------------------------------------------------

function declaresEnvironment(doc) {
  return jobsOf(doc).some(
    ([, job]) =>
      "environment" in job ||
      stepsOf(job).some((step) => "environment" in step),
  );
}

for (const [file, doc] of Object.entries(workflows)) {
  for (const [id, job] of jobsOf(doc)) {
    const allowed =
      file === "release.yaml" &&
      ENVIRONMENT_JOBS.includes(id) &&
      job.environment === SIGNING_ENVIRONMENT;
    if ("environment" in job && !allowed) {
      problem(
        `${file}: job ${id} declares an environment; only release.yaml's ${ENVIRONMENT_JOBS.join(" and ")} may, and only \`${SIGNING_ENVIRONMENT}\``,
      );
    }
    for (const step of stepsOf(job)) {
      if ("environment" in step)
        problem(`${file}: a step of job ${id} declares an environment`);
    }
  }
}

if (release) {
  const triggers = triggersOf(release);
  if (triggers.length !== 1 || triggers[0] !== "workflow_dispatch") {
    problem(
      `release.yaml is triggered by ${triggers.join(", ") || "nothing"}, not by workflow_dispatch alone`,
    );
  }
}

// a workflow that a pull request triggers must not call a job that declares an
// Environment, directly or through another called workflow.
function reachesEnvironment(file, seen = new Set()) {
  if (seen.has(file)) return false;
  seen.add(file);
  const doc = workflows[file];
  if (!doc) return false;
  if (declaresEnvironment(doc)) return true;
  return jobsOf(doc).some(([, job]) => {
    const target = text(job.uses).replace(/^\.\/\.github\/workflows\//, "");
    return (
      text(job.uses).startsWith("./.github/workflows/") &&
      reachesEnvironment(target, seen)
    );
  });
}
for (const [file, doc] of Object.entries(workflows)) {
  const triggers = triggersOf(doc);
  if (
    !triggers.some(
      (name) => name === "pull_request" || name === "pull_request_target",
    )
  )
    continue;
  for (const [id, job] of jobsOf(doc)) {
    const uses = text(job.uses);
    if (uses === "") continue;
    if (!uses.startsWith("./.github/workflows/")) {
      problem(
        `${file}: job ${id} calls ${uses}, which this check cannot follow; a pull request's workflow may call only local workflows`,
      );
    } else if (reachesEnvironment(uses.replace("./.github/workflows/", ""))) {
      problem(
        `${file}: a pull request triggers job ${id}, which calls ${uses}, a workflow that declares an environment`,
      );
    }
  }
}

// the secrets, in rules that each name their own cause. every workflow file is
// read, and this reads the parsed documents, not the scripts' text.
//   - in every workflow, a read of the whole context, of an indirect name, or
//     `secrets: inherit`, fails;
//   - in every workflow, a read of an APPLE_ secret by name fails, except in
//     release.yaml's sign-macos, which may read the five of MAC_SECRETS, each only
//     in the env entry of the step that needs it, under its own name, and never
//     APPLE_INSTALLER_P12_BASE64 or an UPDATE_FEED_ secret;
//   - in every workflow, a read of an UPDATE_FEED_ secret by name fails, except
//     release.yaml's sign step reading its two variables of SIGNING_SECRETS, and
//     sign-update never reads an APPLE_ secret;
//   - in release.yaml and release-build.yaml, any read of the `secrets` context,
//     by any name, outside sign-update and sign-macos fails;
//   - in sign-update, a read outside the sign step fails;
//   - in the sign step, a read anywhere but its two `env:` entries fails;
//   - in sign-macos, a read anywhere but the `env:` entries MAC_SECRET_STEPS
//     names fails.
// in every other workflow file, only the first three rules apply.
const ANY_SECRET = /\bsecrets\s*[.[]|\(\s*secrets\s*\)/i;
const SIGNING_SECRET =
  /\bsecrets\s*(?:\.\s*(?:APPLE_|UPDATE_FEED_)|\[)|\(\s*secrets\s*\)/i;
const RELEASE_FILES = ["release.yaml", "release-build.yaml"];
function secretReads(value, pattern, path = "") {
  if (typeof value === "string") {
    return pattern.test(value)
      ? [{ path, value, use: `${path} reads ${value.trim()}` }]
      : [];
  }
  if (Array.isArray(value)) {
    return value.flatMap((item, index) =>
      secretReads(item, pattern, `${path}[${index}]`),
    );
  }
  if (value && typeof value === "object") {
    return Object.entries(value).flatMap(([key, item]) => {
      const here = path === "" ? key : `${path}.${key}`;
      return key === "secrets" && item === "inherit"
        ? [{ path: here, value: null, use: `${here} passes every secret on` }]
        : secretReads(item, pattern, here);
    });
  }
  return [];
}
// the secrets a value reads by name, in upper case, as GitHub reads names without
// regard to case, and whether it reads the context any other way.
const secretNames = (value) =>
  [...(value ?? "").matchAll(/\bsecrets\s*\.\s*(\w+)/gi)].map((match) =>
    match[1].toUpperCase(),
  );
const readsIndirectly = (value) =>
  value === null || /\bsecrets\s*\[|\(\s*secrets\s*\)/i.test(value);
// the job of release.yaml that a path in the document is in.
const jobOfPath = (path) => /^jobs\.([^.[]+)/.exec(path)?.[1];
// the name a script step is marked with, `# <job>: <name>`.
const markerOf = (step, job) =>
  typeof step?.run === "string"
    ? new RegExp(`^# ${job}: ([a-z]+(?:-[a-z]+)*)$`).exec(
        step.run.split("\n")[0],
      )?.[1]
    : undefined;
// where in release.yaml the sign step and its two signing variables are.
const signingPath = `jobs.${SIGNING_JOB}`;
const signStepPaths = stepsOf(release?.jobs?.[SIGNING_JOB]).flatMap(
  (step, index) =>
    isSigningStep(step) ? [`${signingPath}.steps[${index}]`] : [],
);
const signingVariablePaths = signStepPaths.flatMap((prefix) =>
  Object.keys(SIGNING_SECRETS).map((name) => `${prefix}.env.${name}`),
);
// and where sign-macos's steps hold the env entries for the Apple secrets.
const macSecretPaths = stepsOf(release?.jobs?.[MAC_SIGNING_JOB]).flatMap(
  (step, index) =>
    (MAC_SECRET_STEPS[markerOf(step, MAC_SIGNING_JOB)] ?? []).map((secret) => ({
      secret,
      path: `jobs.${MAC_SIGNING_JOB}.steps[${index}].env.${secret}`,
    })),
);
const MAC_STEPS_OF = (secret) =>
  Object.keys(MAC_SECRET_STEPS).filter((step) =>
    MAC_SECRET_STEPS[step].includes(secret),
  );
const SIGNING_SECRET_RULE = `; a signing secret may be read only by name, in release.yaml's ${SIGNING_JOB} sign step and ${MAC_SIGNING_JOB} steps`;
const APPLE_SECRET_RULE = `; only release.yaml's ${MAC_SIGNING_JOB} may read an APPLE_ secret`;
const UPDATE_FEED_SECRET_RULE = `; only release.yaml's ${SIGNING_JOB} sign step may read an UPDATE_FEED_ secret`;
for (const [file, doc] of Object.entries(workflows)) {
  const releaseYaml = file === "release.yaml";
  for (const read of secretReads(doc, SIGNING_SECRET)) {
    const { path, use } = read;
    const job = releaseYaml ? jobOfPath(path) : undefined;
    if (readsIndirectly(read.value)) {
      problem(`${file}: ${use}${SIGNING_SECRET_RULE}`);
      continue;
    }
    for (const name of secretNames(read.value)) {
      if (name.startsWith("UPDATE_FEED_")) {
        if (releaseYaml && signingVariablePaths.includes(path)) continue;
        problem(
          job === MAC_SIGNING_JOB
            ? `${file}: ${use}; ${MAC_SIGNING_JOB} may not read an UPDATE_FEED_ secret`
            : `${file}: ${use}${UPDATE_FEED_SECRET_RULE}`,
        );
      } else if (name.startsWith("APPLE_")) {
        if (
          releaseYaml &&
          macSecretPaths.some(
            (entry) => entry.path === path && entry.secret === name,
          )
        ) {
          continue;
        }
        if (job !== MAC_SIGNING_JOB) {
          problem(`${file}: ${use}${APPLE_SECRET_RULE}`);
        } else if (name === INSTALLER_SECRET) {
          problem(
            `${file}: ${use}; ${MAC_SIGNING_JOB} may not read ${INSTALLER_SECRET}, the command line package's certificate, which no job reads`,
          );
        } else if (!MAC_SECRETS.includes(name)) {
          problem(
            `${file}: ${use}; ${MAC_SIGNING_JOB} may read only ${MAC_SECRETS.join(", ")}`,
          );
        } else {
          problem(
            `${file}: ${use}; ${MAC_SIGNING_JOB} may read ${name} only in the env entry named ${name} of its ${MAC_STEPS_OF(name).join(" and ")} steps`,
          );
        }
      }
    }
  }
  if (!RELEASE_FILES.includes(file)) continue;
  for (const { path, use } of secretReads(doc, ANY_SECRET)) {
    if (
      releaseYaml &&
      (signingVariablePaths.includes(path) ||
        macSecretPaths.some((entry) => entry.path === path))
    ) {
      continue;
    }
    const job = releaseYaml ? jobOfPath(path) : undefined;
    if (
      releaseYaml &&
      signStepPaths.some((prefix) => path.startsWith(`${prefix}.`))
    ) {
      problem(
        `${file}: ${use}; the sign step may read a secret only in its two env entries`,
      );
    } else if (job === SIGNING_JOB) {
      problem(
        `${file}: ${use}; ${SIGNING_JOB} may read a secret only in its sign step`,
      );
    } else if (job === MAC_SIGNING_JOB) {
      problem(
        `${file}: ${use}; ${MAC_SIGNING_JOB} may read a secret only in the env entry of its check, keychain or notarize step that names it, and only one of its five Apple secrets`,
      );
    } else {
      problem(
        `${file}: ${use}; no job of the release workflows but ${ENVIRONMENT_JOBS.join(" and ")} may read a secret`,
      );
    }
  }
}

const jobs = release ? (release.jobs ?? {}) : {};
const signing = jobs[SIGNING_JOB];
const macSigning = jobs[MAC_SIGNING_JOB];
// a script's lines without comments or line continuations.
function codeLines(script) {
  return script
    .replace(/\\\n/g, " ")
    .split("\n")
    .filter((line) => !line.trimStart().startsWith("#"));
}

// the commands that assign to a variable given by name, and `for`, which does the
// same, when they start a command: `read PATH`, `export PATH`, `local ENV`. the
// plain `NAME=` forms are matched separately.
const COMMAND_START =
  "(?:^|[;&|({]|\\b(?:then|do|else)\\b)[ \\t]*(?:[A-Za-z_]\\w*=\\S*[ \\t]+)*(?:(?:command|builtin)[ \\t]+)?";
const PROTECTED_NAME =
  "(?<![A-Za-z0-9_$\\{])[\"']?(PATH|BASH_ENV|ENV)[\"']?(?![A-Za-z0-9_])";
const NAMING_COMMAND = new RegExp(
  `${COMMAND_START}(read|mapfile|readarray|getopts|declare|typeset|local|export|readonly|for|select)\\b[^;&|\\n]*?${PROTECTED_NAME}`,
  "gm",
);
const PRINTF_TO_VARIABLE = new RegExp(
  `${COMMAND_START}printf\\b[^;&|\\n]*?[ \\t]-v[ \\t]*${PROTECTED_NAME}`,
  "gm",
);

const TOOL_PATH = /^\$\{?SYSTEM_S?BIN\}?\/[A-Za-z0-9_]+$/;
// the character that stands for one character of a blanked string. no command
// or option is spelled with it.
const BLANK = "\u0001";
// a quoted string that starts with `-` could be an option, so it is kept.
const OPTION_LIKE = /^-[^\s"'`()\\]*$/;

// the script with the text of every quoted string blanked, so that a `;` or a
// tool's name inside a message is not read as a command. a `$(...)` inside a
// string is kept, and so is a string that is only a tool's path or that could
// be an option, which find's arguments are checked for.
function skeleton(script) {
  const source = script.replace(/\\\n/g, " ");
  /**
   * masks shell data for command detection, not shell evaluation.
   * @returns {[string, number]} masked span and the next unread source offset.
   * @throws {Error} when quoting or expansion cannot be analysed safely.
   */
  function scan(start, closer) {
    let out = "";
    let i = start;
    while (i < source.length) {
      const char = source[i];
      if (closer && char === ")") return [out, i + 1];
      if (char === "`") {
        throw new Error("a backtick command substitution");
      } else if (char === "\\") {
        // `\-exec` is the option -exec, so an escaped `-` stays one character.
        out += source[i + 1] === "-" ? "-" : BLANK + BLANK;
        i += 2;
      } else if (char === "'") {
        const end = source.indexOf("'", i + 1);
        if (end === -1) throw new Error("an unterminated single quote");
        const raw = source.slice(i + 1, end);
        out += `'${OPTION_LIKE.test(raw) ? raw : BLANK.repeat(end - i - 1)}'`;
        i = end + 1;
      } else if (char === "$" && source[i + 1] === "'") {
        let j = i + 2;
        while (j < source.length && source[j] !== "'")
          j += source[j] === "\\" ? 2 : 1;
        const raw = source.slice(i + 2, j);
        out += `$'${OPTION_LIKE.test(raw) ? raw : BLANK.repeat(j - i - 2)}'`;
        i = j + 1;
      } else if (char === '"') {
        let j = i + 1;
        let inner = "";
        while (j < source.length && source[j] !== '"') {
          if (source[j] === "`") {
            throw new Error("a backtick command substitution");
          } else if (source[j] === "\\") {
            inner += BLANK + BLANK;
            j += 2;
          } else if (
            source[j] === "$" &&
            source[j + 1] === "(" &&
            source[j + 2] !== "("
          ) {
            const [sub, next] = scan(j + 2, ")");
            inner += `$(${sub})`;
            j = next;
          } else {
            inner += BLANK;
            j += 1;
          }
        }
        if (j >= source.length) throw new Error("an unterminated double quote");
        const raw = source.slice(i + 1, j);
        out += `"${TOOL_PATH.test(raw) || OPTION_LIKE.test(raw) ? raw : inner}"`;
        i = j + 1;
      } else if (source.startsWith("$((", i)) {
        const end = source.indexOf("))", i);
        if (end === -1) throw new Error("an unterminated arithmetic expansion");
        // the expansion is replaced by `0` below, which would hide a command.
        if (/\$\(|`/.test(source.slice(i + 3, end))) {
          throw new Error("an arithmetic expansion that contains a command");
        }
        out += "0";
        i = end + 2;
      } else if (char === "$" && source[i + 1] === "(") {
        const [sub, next] = scan(i + 2, ")");
        out += `$(${sub})`;
        i = next;
      } else if (char === "#" && (i === 0 || /\s/.test(source[i - 1]))) {
        while (i < source.length && source[i] !== "\n") i += 1;
      } else {
        out += char;
        i += 1;
      }
    }
    return [out, i];
  }
  return scan(0, null)[0];
}

// the options of find that the job may use. -exec, -execdir, -ok and -okdir
// run a command, and an option name that is quoted (`'-exec'`, `"-exec"`,
// `$'-exec'`, `$"-exec"`) or has its `-` escaped (`\-exec`) is read as the
// option it spells.
const FIND_OPTIONS = new Set([
  "-mindepth",
  "-maxdepth",
  "-type",
  "-name",
  "-print",
  "-print0",
]);
const TRAP_OPERANDS = new Set(["-", "-p", "-l"]);
const quotedWholly = /^(["'])[^"']*\1$/;
const openingRemnant = new RegExp(`^["']${BLANK}*$`);
const closingRemnant = new RegExp(`^${BLANK}*["']$`);

// the bodies of the `trap '...' SIGNAL` commands of a script, as commands to
// read, and the operands of a trap that are neither a quoted body nor `-`.
function trapOperands(script) {
  const code = script
    .replace(/\\\n/g, " ")
    .split("\n")
    .filter((line) => !line.trimStart().startsWith("#"))
    .join("\n");
  const pattern =
    /(?:^|[;&|({]|\b(?:then|do|else)\b)[ \t]*trap[ \t]+(?:--[ \t]+)?(?:'([^']*)'|"((?:[^"\\]|\\.)*)"|([^\s;&|()'"]+))/gm;
  const bodies = [];
  const bare = [];
  for (const match of code.matchAll(pattern)) {
    if (match[3] !== undefined) bare.push(match[3]);
    else bodies.push(match[1] ?? match[2]);
  }
  return { bodies, bare };
}

// the outermost `$(...)` of a text, each to its closing parenthesis, or to the
// end of the text when it has none.
function substitutionsOf(span) {
  const found = [];
  for (let start = span.indexOf("$("); start !== -1;) {
    let depth = 0;
    let end = start + 1;
    for (; end < span.length; end += 1) {
      if (span[end] === "(") depth += 1;
      else if (span[end] === ")" && --depth === 0) break;
    }
    found.push(span.slice(start, end + 1));
    start = span.indexOf("$(", end + 1);
  }
  return found;
}

// every word a script uses as a command, the functions it defines, and the
// commands it uses in a way this check will not read (`refused`). `pinned` is
// true only for the userns step in its pinned text, and lets through the one
// read of the limit file's value, KNOB_READ, as a quoted word with no command.
function commandWords(script, pinned = false) {
  if (pinned) script = script.replaceAll(KNOB_READ, '"0"');
  let flat = skeleton(script);
  const functions = new Set();
  const refused = [];
  // a `[[ ]]` test is not read as commands, but the shell runs the command
  // substitutions it holds, so they stay, as arguments of the test.
  flat = flat.replace(
    /\[\[ .*? \]\]/g,
    (span) => `[[ ]] ${substitutionsOf(span).join(" ")} `,
  );
  flat = flat.replace(/^[ \t]*([A-Za-z_]\w*)\(\)[ \t]*\{/gm, (_, name) => {
    functions.add(name);
    return "";
  });
  flat = flat
    .replace(/[0-9]*[<>]+&[0-9-]+/g, " ")
    .replace(/[0-9]*(?:<<<|<<|>>|>|<)/g, " ");
  const words = [];
  const parts = flat.split(/(\$\(|[;&|()\n])/);
  for (let part = 0; part < parts.length; part += 2) {
    const terminator = parts[part + 1];
    const tokens = parts[part].trim().split(/\s+/).filter(Boolean);
    let index = 0;
    for (;;) {
      const token = tokens[index];
      if (token === undefined) break;
      if (
        token === "!" ||
        SHELL_KEYWORDS.has(token) ||
        /^[A-Za-z_]\w*\+?=/.test(token)
      ) {
        index += 1;
      } else {
        break;
      }
    }
    const word = tokens[index];
    // a substitution that stands where a command word would, after the start of
    // a line, `;`, `&`, `|`, `(`, `{`, a keyword or the assignments before a
    // command, runs whatever it prints. one attached to a word, as in `x=$(...)`,
    // or to the end of a substitution, as in `$(...)$(...)`, does not.
    if (
      word === undefined &&
      terminator === "$(" &&
      !/\S$/.test(parts[part]) &&
      !(parts[part] === "" && parts[part - 1] === ")")
    ) {
      refused.push("runs a command substitution as a command");
    }
    if (word === undefined || word === "for" || word === "}") continue;
    if (["fi", "done", "esac", "in"].includes(word)) continue;
    if (quotedWholly.test(word)) {
      // a quoted word is a command only as a tool's path.
      if (TOOL_PATH.test(word.slice(1, -1))) words.push(word);
      else refused.push("runs a quoted or expanded word as a command");
      continue;
    }
    if (openingRemnant.test(word) || closingRemnant.test(word)) {
      // the rest of a string around a `$(...)`. at the start of a command, one
      // that opens a string is a quoted substitution used as the command.
      if (terminator === "$(" && openingRemnant.test(word)) {
        refused.push("runs a quoted command substitution as a command");
      }
      continue;
    }
    words.push(word);
    if (word === "find") {
      for (const token of tokens.slice(index + 1)) {
        const option = token.replace(/\$(?=["'])/g, "").replace(/["']/g, "");
        if (option.startsWith("-") && !FIND_OPTIONS.has(option)) {
          refused.push(
            `runs find with ${option}; only ${[...FIND_OPTIONS].join(", ")} are allowed`,
          );
        }
      }
    }
  }
  // a trap's body runs as commands later.
  const { bodies, bare } = trapOperands(script);
  for (const body of bodies) {
    const inner = commandWords(body);
    words.push(...inner.words);
    refused.push(...inner.refused);
    for (const name of inner.functions) functions.add(name);
  }
  for (const operand of bare) {
    if (!TRAP_OPERANDS.has(operand) && !functions.has(operand)) {
      refused.push(
        `sets a trap to ${operand}, which is neither a quoted command nor a function of the script`,
      );
    }
  }
  return { words, functions, refused };
}

/**
 * collects candidate tool names for an allowlist, not proof of execution.
 * @throws {SyntaxError} when variable cannot form a regular expression.
 */
function usedTools(script, variable) {
  const found = new Set();
  const pattern = new RegExp(`\\$\\{?${variable}\\}?/([A-Za-z0-9_]+)`, "g");
  for (const line of codeLines(script)) {
    for (const match of line.matchAll(pattern)) found.add(match[1]);
  }
  return found;
}
/**
 * records a userns step that is missing or repeated, that is not directly before
 * the sign step, that calls sudo outside its guard or any other command through
 * it, or whose text is not the pinned one. each cause has its own message, so a
 * change that trips one rule cannot be taken for another.
 */
function checkUsernsStep(where, signSteps) {
  const steps = stepsOf(signing);
  const userns = steps.filter(isUsernsStep);
  if (userns.length === 0) {
    problem(`${where} has no "${USERNS_STEP}" step`);
    return;
  }
  if (userns.length > 1) {
    problem(`${where} has more than one "${USERNS_STEP}" step`);
  }
  if (
    userns.length === 1 &&
    signSteps.length === 1 &&
    steps.indexOf(userns[0]) + 1 !== steps.indexOf(signSteps[0])
  ) {
    problem(
      `${where}: the userns step must come immediately before the sign step`,
    );
  }
  for (const step of userns) {
    const code = codeLines(step.run).map((line) => line.trim());
    const sudoAt = code.findIndex((line) => /\bsudo\b/.test(line));
    if (
      sudoAt !== -1 &&
      (code[sudoAt - 1] !== USERNS_GUARD || code[sudoAt + 1] !== "fi")
    ) {
      problem(
        `${where}: the userns step must call sudo only inside \`${USERNS_GUARD}\``,
      );
    }
    const sudoLines = code.filter((line) => /\bsudo\b/.test(line));
    if (sudoLines.length !== 1 || sudoLines[0] !== USERNS_SUDO) {
      problem(
        `${where}: the userns step must run exactly \`${USERNS_SUDO}\` through sudo and nothing else`,
      );
    }
    if (!usernsPinned(step)) {
      problem(
        `${where}: the userns step is not the text the release record pins`,
      );
    }
  }
}

/**
 * records the job-level violations of a job that declares the Environment: its
 * permissions, the Environment, the runner and a shell set for the workflow or the
 * job. `defaults.run.shell` could make a job's scripts read a file first or run
 * its own program, and they are read as bash.
 */
function checkEnvironmentJob(where, id, job, runner) {
  if (!sameMap(job.permissions, { contents: "read" })) {
    problem(`${where} must hold exactly \`contents: read\``);
  }
  if (job.environment !== SIGNING_ENVIRONMENT) {
    problem(`${where} must declare \`environment: ${SIGNING_ENVIRONMENT}\``);
  }
  if (job["runs-on"] !== runner) problem(`${where} must run on ${runner}`);
  for (const [scope, defaults] of [
    ["the workflow", release.defaults],
    [id, job.defaults],
  ]) {
    if (defaults?.run && "shell" in defaults.run) {
      problem(`${where}: ${scope} sets defaults.run.shell`);
    }
  }
}

/**
 * records what the steps and scripts of a job that declares the Environment may
 * use, and returns its scripts: the artifact actions only, on a major tag and
 * with no input that could point them elsewhere, no `shell:` and no `${{ }}`
 * inside `run:`; a marker line, `# <job>: <name>`, to start each script; tools
 * only by their system path, through a prefix variable that defaults to the
 * literal /usr/bin; no reference to the repository's files; no assignment to the
 * variables that decide what the shell runs; and only the commands `rules` names.
 * `rules.tools(step)` is the tools the step may call through $SYSTEM_BIN,
 * `rules.listed` the same for the message about SYSTEM_SBIN, `rules.named` the
 * tools that are refused when called by name, `rules.commands` the base
 * utilities, and `rules.githubFiles` what a script may do with GITHUB_PATH,
 * GITHUB_ENV and GITHUB_OUTPUT.
 */
function checkJobScripts(where, id, job, rules) {
  const scripts = [];
  for (const step of stepsOf(job)) {
    const label = text(step.name) || text(step.uses) || "a step";
    if (typeof step.uses === "string") {
      const action = step.uses.split("@")[0];
      if (action === "actions/checkout") {
        problem(`${where}: step "${label}" checks out the repository`);
      } else if (!SIGNING_ACTIONS.includes(action)) {
        problem(
          `${where}: step "${label}" uses ${step.uses}; only ${SIGNING_ACTIONS.join(" and ")} are allowed`,
        );
      } else {
        if (!/@v\d+$/.test(step.uses)) {
          problem(
            `${where}: step "${label}" uses ${step.uses}, not a major tag`,
          );
        }
        for (const key of Object.keys(step.with ?? {})) {
          if (!ARTIFACT_INPUTS[action].includes(key)) {
            problem(
              `${where}: step "${label}" gives ${action} the input ${key}; only ${ARTIFACT_INPUTS[action].join(", ")} are allowed`,
            );
          }
        }
      }
    }
    if ("shell" in step) problem(`${where}: step "${label}" sets shell`);
    if (typeof step.run === "string") {
      if (step.run.includes("${{"))
        problem(`${where}: step "${label}" expands \${{ }} inside run`);
      scripts.push({ label, script: step.run, step });
    }
  }

  for (const { label, script, step } of scripts) {
    const first = script.split("\n")[0];
    if (!new RegExp(`^# ${id}: [a-z]+(?:-[a-z]+)*$`).test(first)) {
      problem(
        `${where}: the script of step "${label}" does not start with a "# ${id}: <name>" marker line`,
      );
    }
    // sudo is a tool of the userns step in its pinned text, and of no other.
    const pinned = isUsernsStep(step) && usernsPinned(step);
    const tools = rules.tools(step);
    for (const tool of usedTools(script, "SYSTEM_BIN")) {
      if (!tools.includes(tool)) {
        problem(
          `${where} calls $SYSTEM_BIN/${tool}, which is not one of ${tools.join(", ")}`,
        );
      }
    }
    if (/\$\{?SYSTEM_SBIN\b/.test(script)) {
      problem(
        `${where}: the script of step "${label}" uses SYSTEM_SBIN; ${id} calls only $SYSTEM_BIN/${rules.listed.join(", ")}`,
      );
    }

    const lines = codeLines(script).map((line) => line.trim());
    if (
      /\$\{?SYSTEM_BIN\b/.test(script) &&
      !lines.includes(': "${SYSTEM_BIN:=/usr/bin}"')
    ) {
      problem(
        `${where}: the script of step "${label}" uses SYSTEM_BIN without the line : "\${SYSTEM_BIN:=/usr/bin}"`,
      );
    }
    for (const match of script.matchAll(/\$\{SYSTEM_BIN[:=?+-]+([^}]*)\}/g)) {
      if (match[0] !== "${SYSTEM_BIN:=/usr/bin}") {
        problem(
          `${where}: the script of step "${label}" gives SYSTEM_BIN a default other than /usr/bin: ${match[0]}`,
        );
      }
    }
    if (
      /\bSYSTEM_BIN\s*=/.test(script) ||
      /\bexport\s+SYSTEM_BIN\b/.test(script)
    ) {
      problem(`${where}: the script of step "${label}" assigns SYSTEM_BIN`);
    }
    if (
      /\.github\/|GITHUB_WORKSPACE|github\.workspace/.test(
        codeLines(script).join("\n"),
      )
    ) {
      problem(
        `${where}: the script of step "${label}" refers to the repository's files`,
      );
    }

    const code = codeLines(script).join("\n");
    rules.githubFiles(where, label, code);
    for (const match of code.matchAll(
      /(?<![A-Za-z0-9_])(PATH|BASH_ENV|ENV)\+?=/g,
    )) {
      problem(`${where}: the script of step "${label}" assigns ${match[1]}`);
    }
    for (const match of code.matchAll(NAMING_COMMAND)) {
      problem(
        `${where}: the script of step "${label}" names ${match[2]} to ${match[1]}, which could assign it`,
      );
    }
    for (const match of code.matchAll(PRINTF_TO_VARIABLE)) {
      problem(
        `${where}: the script of step "${label}" names ${match[1]} to printf -v, which assigns it`,
      );
    }

    let analysis;
    try {
      analysis = commandWords(script, pinned);
    } catch (error) {
      problem(
        `${where}: the script of step "${label}" cannot be analysed: ${error.message}`,
      );
      continue;
    }
    for (const message of analysis.refused) {
      problem(`${where}: step "${label}" ${message}`);
    }
    for (const word of analysis.words) {
      const bare = word.replaceAll('"', "");
      if (TOOL_PATH.test(bare) && (word === bare || word === `"${bare}"`))
        continue;
      if (analysis.functions.has(bare) || rules.commands.has(bare)) continue;
      if (PACKAGE_MANAGERS.includes(bare)) {
        problem(`${where}: step "${label}" runs the package manager ${bare}`);
      } else if (FETCHERS.includes(bare)) {
        problem(
          `${where}: step "${label}" runs ${bare}; the job downloads nothing but its artifacts`,
        );
      } else if (rules.named.includes(bare)) {
        problem(
          `${where}: step "${label}" calls ${bare} by name, not by its system path`,
        );
      } else if (
        INTERPRETERS.includes(bare) ||
        bare.startsWith("./") ||
        bare.startsWith("../") ||
        bare.includes(".github")
      ) {
        problem(
          `${where}: step "${label}" runs ${bare}, which could run a file from the repository`,
        );
      } else {
        problem(
          `${where}: step "${label}" runs ${bare}, which is neither a shell built-in, a base utility nor a tool at its system path`,
        );
      }
    }
  }
  return scripts;
}

/** records signing-boundary violations without executing artifact-supplied code. */
function checkSigningJob() {
  if (!signing) {
    problem(
      `${SIGNING_JOB} is missing from release.yaml, so its signing rules cannot be checked`,
    );
    return;
  }
  const where = `release.yaml ${SIGNING_JOB}`;
  checkEnvironmentJob(where, SIGNING_JOB, signing, "ubuntu-latest");
  const scripts = checkJobScripts(where, SIGNING_JOB, signing, {
    tools: (step) =>
      isUsernsStep(step) && usernsPinned(step) ? USERNS_TOOLS : BIN_TOOLS,
    listed: BIN_TOOLS,
    named: USERNS_TOOLS,
    commands: ALLOWED_COMMANDS,
    githubFiles(where, label, code) {
      for (const match of code.matchAll(/\bGITHUB_(PATH|ENV|OUTPUT)\b/g)) {
        problem(
          `${where}: the script of step "${label}" refers to GITHUB_${match[1]}, which could change what a later step runs`,
        );
      }
    },
  });

  const signSteps = stepsOf(signing).filter(isSigningStep);
  checkUsernsStep(where, signSteps);
  if (signSteps.length !== 1) {
    problem(`${where} must have exactly one "${SIGNING_STEP}" step`);
    return;
  }
  const [sign] = signSteps;
  for (const [name, secret] of Object.entries(SIGNING_SECRETS)) {
    if (text(sign.env?.[name]).trim() !== `\${{ secrets.${secret} }}`) {
      problem(
        `${where}: the sign step must set ${name} to \${{ secrets.${secret} }}`,
      );
    }
  }
  if (!sign.run.includes(SIGNER_CALL)) {
    problem(
      `${where}: the sign step does not run the signer as ${SIGNER_CALL}`,
    );
  }
  for (const { label, step } of scripts) {
    if (
      step !== sign &&
      /update-tools\/cargo-tauri"?\s+signer/.test(step.run)
    ) {
      problem(
        `${where}: step "${label}" runs the signer outside the sign step`,
      );
    }
  }
  for (const { label, script, step } of scripts) {
    const code = codeLines(script).map((line) => line.trim());
    const uses = code.flatMap((line) => line.match(UNSHARE_USE) ?? []);
    if (step !== sign) {
      if (uses.length > 0) {
        problem(
          `${where}: step "${label}" calls $SYSTEM_BIN/unshare; only the sign step may, to run the signer`,
        );
      }
    } else if (uses.length !== 1) {
      problem(
        `${where}: the sign step must call $SYSTEM_BIN/unshare exactly once, to run the signer, not ${uses.length} times`,
      );
    } else if (code.find((line) => line.match(UNSHARE_USE)) !== SIGNER_LINE) {
      problem(
        `${where}: the sign step's call of $SYSTEM_BIN/unshare is not the line ${SIGNER_LINE}`,
      );
    }
  }
}

// the steps of sign-macos that run after a failure, and no others may: the
// clean-up, which deletes the keychain and the key files, and the upload of the
// notary log.
const MAC_CLEANUP_MARKER = `# ${MAC_SIGNING_JOB}: cleanup`;
const MAC_LOG_ARTIFACT = "notary-log-macos";
const isMacCleanupStep = (step) =>
  typeof step.run === "string" &&
  step.run.split("\n")[0] === MAC_CLEANUP_MARKER;
const isMacLogUpload = (step) =>
  text(step.uses).startsWith("actions/upload-artifact@") &&
  step.with?.name === MAC_LOG_ARTIFACT;
// the identity step hands the name the later steps need on through GITHUB_ENV, in
// one block of `echo "NAME=${variable}"` lines.
const MAC_EXPORTED = ["APPLICATION_IDENTITY"];
const MAC_EXPORT_BLOCK = new RegExp(
  `\\{\\n(?:[ \\t]*echo "(?:${MAC_EXPORTED.join("|")})=\\$\\{[a-z_]+\\}"\\n)+[ \\t]*\\} >>"\\$GITHUB_ENV"`,
);

// the arguments of the `until <hdiutil> create ...; do` line of a script, or null
// when the script has none or more than one.
function hdiutilCreate(script) {
  const matches = [
    ...codeLines(script)
      .join("\n")
      .matchAll(
        /^\s*until\s+"?[^\s"]*hdiutil"?\s+create\s+([^;\n]*);\s*do\s*$/gm,
      ),
  ];
  return matches.length === 1 ? matches[0][1].trim() : null;
}

/**
 * records what sign-macos must hold beyond checkJobScripts's: the Environment on
 * macos-latest, each Apple secret set under its own name in the step that needs
 * it and the check, keychain and notarize steps once each, a condition only on the
 * clean-up and the notary log upload and `always()` on both, a check step that
 * names every tool the job calls, GITHUB_PATH and GITHUB_ENV left alone but for
 * the one export, and `hdiutil create` arguments that equal the app job's.
 */
function checkMacSigningJob() {
  if (!macSigning) {
    problem(
      `${MAC_SIGNING_JOB} is missing from release.yaml, so its signing rules cannot be checked`,
    );
    return;
  }
  const where = `release.yaml ${MAC_SIGNING_JOB}`;
  checkEnvironmentJob(where, MAC_SIGNING_JOB, macSigning, "macos-latest");
  const scripts = checkJobScripts(where, MAC_SIGNING_JOB, macSigning, {
    tools: () => MAC_BIN_TOOLS,
    listed: MAC_BIN_TOOLS,
    named: MAC_BIN_TOOLS,
    commands: MAC_ALLOWED_COMMANDS,
    githubFiles(where, label, code) {
      if (/\bGITHUB_PATH\b/.test(code)) {
        problem(
          `${where}: the script of step "${label}" refers to GITHUB_PATH, which could change where the tools are found`,
        );
      }
      if (MAC_EXPORT_BLOCK.test(code)) {
        if (code.replace(MAC_EXPORT_BLOCK, "").includes("GITHUB_ENV"))
          problem(
            `${where}: the script of step "${label}" writes GITHUB_ENV outside its block of ${MAC_EXPORTED.join(" and ")}`,
          );
      } else if (/\bGITHUB_ENV\b/.test(code)) {
        problem(
          `${where}: the script of step "${label}" refers to GITHUB_ENV other than to set ${MAC_EXPORTED.join(" and ")}`,
        );
      }
    },
  });

  // the only steps that carry a condition. any other could skip a signing step
  // (`if: false`) or let one run after a failure, and these two must run after
  // one, or a failed signing run keeps its keychain and loses its log.
  for (const step of stepsOf(macSigning)) {
    if ("if" in step && !isMacCleanupStep(step) && !isMacLogUpload(step)) {
      problem(
        `${where}: the condition \`${text(step.if)}\` of step "${text(step.name)}" is allowed only on the clean-up and notary-log upload steps`,
      );
    }
  }
  const cleanup = stepsOf(macSigning).filter(isMacCleanupStep);
  const logUpload = stepsOf(macSigning).filter(isMacLogUpload);
  if (cleanup.length !== 1 || cleanup[0].if !== "always()") {
    problem(
      `${where} must have exactly one clean-up step, with \`if: always()\``,
    );
  }
  if (logUpload.length !== 1 || logUpload[0].if !== "always()") {
    problem(
      `${where} must upload ${MAC_LOG_ARTIFACT} once, with \`if: always()\``,
    );
  }

  // each step that reads secrets sets them under their own names.
  for (const [marker, names] of Object.entries(MAC_SECRET_STEPS)) {
    const found = scripts.filter(
      ({ step }) => markerOf(step, MAC_SIGNING_JOB) === marker,
    );
    if (found.length !== 1) {
      problem(
        `${where} must have exactly one "# ${MAC_SIGNING_JOB}: ${marker}" step`,
      );
      continue;
    }
    for (const name of names) {
      if (
        text(found[0].step.env?.[name]).trim() !== `\${{ secrets.${name} }}`
      ) {
        problem(
          `${where}: the ${marker} step must set ${name} to \${{ secrets.${name} }}`,
        );
      }
    }
  }

  // the check step names every tool the job calls.
  const check = scripts.find(
    ({ step }) => markerOf(step, MAC_SIGNING_JOB) === "check",
  );
  if (check) {
    const checked = new Set(
      (check.script.match(/^\s*bin_tools="([^"]*)"/m)?.[1] ?? "")
        .split(/\s+/)
        .filter(Boolean),
    );
    const called = new Set(
      scripts.flatMap(({ script }) => [...usedTools(script, "SYSTEM_BIN")]),
    );
    for (const tool of called) {
      if (!checked.has(tool))
        problem(
          `${where}: the check script does not check that ${tool} exists`,
        );
    }
    if (!check.script.includes(`for tool in ${MAC_XCRUN_TOOLS.join(" ")}`)) {
      problem(
        `${where}: the check script does not look for ${MAC_XCRUN_TOOLS.join(" and ")} with xcrun --find`,
      );
    }
  }

  const imaging = scripts
    .map(({ script }) => hdiutilCreate(script))
    .filter(Boolean);
  const appJob = jobsOf(releaseBuild).find(([id]) => id === MAC_APP_JOB)?.[1];
  const built = scriptsOf(appJob)
    .map((step) => hdiutilCreate(step.run))
    .filter(Boolean);
  if (imaging.length !== 1) {
    problem(
      `${where} must call hdiutil create exactly once, not ${imaging.length} times`,
    );
  } else if (built.length !== 1) {
    problem(
      `release-build.yaml's ${MAC_APP_JOB} job must call hdiutil create exactly once, not ${built.length} times, for ${MAC_SIGNING_JOB}'s arguments to equal its`,
    );
  } else if (imaging[0] !== built[0]) {
    problem(
      `${where}: hdiutil create's arguments differ from the app job's:\n    ${imaging[0]}\n    ${built[0]}`,
    );
  }
}

/**
 * records a verify-macos that does not run on macos-latest, does not hold exactly
 * `contents: read`, declares an Environment, uses a cache or has a checkout that
 * keeps credentials. checkPlainJob does not hold it, since it holds its jobs to
 * ubuntu-latest.
 */
function checkVerifyMacos() {
  const job = jobs[MAC_VERIFY_JOB];
  if (!job) return;
  const where = `release.yaml ${MAC_VERIFY_JOB}`;
  if (job["runs-on"] !== "macos-latest")
    problem(`${where} must run on macos-latest`);
  if (!sameMap(job.permissions, { contents: "read" }))
    problem(`${where} must hold exactly \`contents: read\``);
  if ("environment" in job) problem(`${where} must declare no environment`);
  const checkouts = stepsOf(job).filter((step) =>
    text(step.uses).startsWith("actions/checkout@"),
  );
  if (checkouts.length === 0) problem(`${where} has no checkout`);
  for (const step of checkouts) {
    if (step.with?.["persist-credentials"] !== "false") {
      problem(`${where}: a checkout does not set persist-credentials: false`);
    }
  }
  if (
    stepsOf(job).some((step) => text(step.uses).startsWith("actions/cache"))
  ) {
    problem(`${where} uses a cache`);
  }
}

/**
 * records isolation violations for a secret-free release job; the chain check
 * handles absent jobs.
 */
function checkPlainJob(id, script) {
  const job = jobs[id];
  if (!job) return;
  const where = `release.yaml ${id}`;
  if (job["runs-on"] !== "ubuntu-latest")
    problem(`${where} must run on ubuntu-latest`);
  if (!sameMap(job.permissions, { contents: "read" }))
    problem(`${where} must hold exactly \`contents: read\``);
  for (const step of stepsOf(job)) {
    if (
      text(step.uses).startsWith("actions/checkout@") &&
      step.with?.["persist-credentials"] !== "false"
    ) {
      problem(`${where}: a checkout does not set persist-credentials: false`);
    }
    if (
      text(step.uses).startsWith("jdx/mise-action@") &&
      step.with?.cache !== "false"
    ) {
      problem(`${where}: mise-action must set cache: false`);
    }
    if (text(step.uses).startsWith("actions/cache")) {
      problem(`${where} uses a cache`);
    }
  }
  if (!scriptsOf(job).some((step) => step.run.includes(script))) {
    problem(`${where} does not run ${script}`);
  }
}

/**
 * records what update-tool must have beyond checkPlainJob's: the one mise action,
 * and no `shell:` on a step or in the job's defaults, so that the scripts run in
 * the default shell.
 */
function checkUpdateTool() {
  const job = jobs["update-tool"];
  if (!job) return;
  const where = "release.yaml update-tool";
  if (
    !stepsOf(job).some((step) => text(step.uses).startsWith("jdx/mise-action@"))
  ) {
    problem(`${where} does not use jdx/mise-action`);
  }
  if (job.defaults?.run && "shell" in job.defaults.run) {
    problem(`${where} sets defaults.run.shell`);
  }
  for (const step of stepsOf(job)) {
    if ("shell" in step) {
      problem(`${where}: step "${text(step.name)}" sets shell`);
    }
  }
}

// the lines that check, hash and compare the feed checker, as the release record
// writes them. assemble-signed holds them once, together and in this order.
const FEED_CHECK_BLOCK = [
  'check="${RUNNER_TEMP}/update-tools/marshal-feed-check"',
  'line="$(sha256sum "$check")"',
  'if [[ "${line%% *}" != "$FEED_CHECK_SHA256" ]]; then',
  'echo "error: marshal-feed-check has SHA-256 ${line%% *}, not the ${FEED_CHECK_SHA256} update-tool built" >&2',
  "exit 1",
  "fi",
  'chmod 0755 "$check"',
];
const FEED_CHECK_RUN = /^"\$check" dist\/latest\.json ([^|;&]+) \|\| exit 1$/;
// the two lines that end the script, after the feed check run: the hash of the
// feed that was checked, and the call that writes SHA256SUMS over the files.
// nothing may come between the check and the call, so the feed that was
// checked is the feed that is hashed and published.
const FEED_HASH_LINE = 'line="$(sha256sum dist/latest.json)"';
const ASSEMBLE_SIGNED_CALL =
  'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256" "$windows_msi_sha256" "$MACOS_DMG_SHA256" "$MACOS_UPDATE_SHA256" "${line%% *}"';
// what assemble-signed hands assemble-release.sh as the disk image's hash, and as
// the update archive's, which the feed check also takes through --recorded.
const MACOS_DMG_OUTPUT = "${{ needs.sign-macos.outputs.macos_dmg_sha256 }}";
const MACOS_UPDATE_OUTPUT =
  "${{ needs.sign-macos.outputs.macos_update_sha256 }}";
// the option that hands the feed check the archive's hash, which the build's
// SHA256SUMS cannot list, and the one value it takes.
const RECORDED_OPTION = "--recorded";
// a word as the shell reads it when one pair of matching quotes surrounds all of it.
const unquoted = (word) => word.replace(/^(["'])(.*)\1$/, "$2");
const RECORDED_VALUE = '"${macos_archive}=${MACOS_UPDATE_SHA256}"';
// the update archive's artifact, where assemble-signed downloads it, the one line
// that names the file and the one line that copies it into dist. like the disk
// image's, these are pinned to match each other.
const MAC_UPDATE_ARTIFACT = "marshal-macos-update";
const MAC_UPDATE_PATH = "update-macos";
const MAC_UPDATE_NAME =
  'macos_archive="marshal-${VERSION}-macos-arm64.app.tar.gz"';
// the archive's literal name, which no line but MAC_UPDATE_NAME may spell out.
const MAC_UPDATE_FILE_SUFFIX = "-macos-arm64.app.tar.gz";
// the one line, continuations joined, that writes the feed with both signed files.
const FEED_WRITE_LINE =
  'bash .github/scripts/write-update-feed.sh "$VERSION" dist/latest.json "windows-x86_64=dist/${windows_msi}=signature/${windows_msi}.sig" "darwin-aarch64=dist/${macos_archive}=signature/${macos_archive}.sig"';
// what sign-macos hands the later jobs: the output that carries the archive's hash and
// the step output it comes from, the line that writes it, the line that names the
// archive in the folder the job uploads, and that folder, which verify-macos downloads
// the artifact into and reads the archive from.
const MAC_UPDATE_HASH_OUTPUT = "${{ steps.update.outputs.update_sha256 }}";
const MAC_UPDATE_OUTPUT_LINE =
  'echo "update_sha256=${hash}" >>"$GITHUB_OUTPUT"';
const MAC_UPDATE_ARCHIVE_LINE =
  'archive="update/marshal-${VERSION}-macos-arm64.app.tar.gz"';
const MAC_UPDATE_UPLOAD_PATH = "update";
const MAC_UPDATE_TEST_ARGUMENT =
  '"update/marshal-${VERSION}-macos-arm64.app.tar.gz"';
const MAC_TEST_SCRIPT = "test-signed-dmg.sh";
// the disk image's artifact, where assemble-signed downloads it, and the one line
// that copies it into dist. no test runs the job's script, so these three are
// pinned to match each other.
const MAC_DMG_ARTIFACT = "marshal-macos-arm64-signed";
const MAC_DMG_PATH = "signed-macos";
const MAC_DMG_FILE = "marshal-${VERSION}-macos-arm64.dmg";
const FEED_WRITE = "write-update-feed.sh";
// no other script line of assemble-signed holds any of these, in a command, a
// quoted message or a comment: `check` and FEED_CHECK_SHA256 as whole words,
// the other two as text anywhere in the line.
const FEED_CHECK_WORDS = {
  check: /\bcheck\b/,
  FEED_CHECK_SHA256: /\bFEED_CHECK_SHA256\b/,
  "update-tools": /update-tools/,
  "marshal-feed-check": /marshal-feed-check/,
};

/**
 * records an assemble-signed that does not hold the hashing block exactly once,
 * does not have the feed check run line once, after it, with
 * unsigned/SHA256SUMS among its arguments, or holds on any other line the whole
 * word check, the whole word FEED_CHECK_SHA256, or the text update-tools or
 * marshal-feed-check anywhere in the line, and a run line that does not hold the
 * option RECORDED_OPTION exactly once, counted also when one pair of quotes
 * surrounds the whole word, followed by RECORDED_VALUE. it also records any line
 * before the run that names latest.json but does not write it with
 * write-update-feed.sh, and any lines after the run other than FEED_HASH_LINE and
 * then ASSEMBLE_SIGNED_CALL. it compares text, so harmless text that holds one of
 * those is refused too, and it does not see whether the run line executes.
 */
function checkFeedCheckBlock(scripts, where) {
  const lines = scripts.split("\n").map((line) => line.trim());
  const blocks = lines.flatMap((_, index) =>
    FEED_CHECK_BLOCK.every((text, offset) => lines[index + offset] === text)
      ? [index]
      : [],
  );
  const runs = lines.flatMap((line, index) =>
    FEED_CHECK_RUN.test(line) ? [index] : [],
  );
  if (blocks.length !== 1) {
    problem(
      `${where}: the hashing block is not exactly as the release record writes it`,
    );
  } else {
    for (const run of runs) {
      if (run < blocks[0])
        problem(`${where} runs the feed check before the hashing block`);
    }
    const others = lines.filter(
      (_, index) =>
        (index < blocks[0] || index >= blocks[0] + FEED_CHECK_BLOCK.length) &&
        !runs.includes(index),
    );
    for (const [word, pattern] of Object.entries(FEED_CHECK_WORDS)) {
      if (others.some((line) => pattern.test(line)))
        problem(
          `${where} has the word ${word} outside the hashing block and the feed check run`,
        );
    }
  }
  if (runs.length === 0) {
    problem(
      `${where} does not run the feed check on dist/latest.json with || exit 1`,
    );
    return;
  }
  if (runs.length > 1)
    problem(`${where} runs the feed check on dist/latest.json more than once`);
  const lastRun = runs[runs.length - 1];
  // read as the shell does: a continuation joins its lines, and a comment runs nothing.
  const before = lines
    .slice(0, lastRun)
    .join("\n")
    .replace(/\\\n/g, " ")
    .split("\n")
    .filter((line) => !line.startsWith("#"));
  for (const line of before) {
    if (line.includes("latest.json") && !line.includes(FEED_WRITE)) {
      problem(
        `${where} has a line before the feed check run that names latest.json without writing it with ${FEED_WRITE}: ${line}`,
      );
    }
  }
  const tail = lines.slice(lastRun + 1);
  while (tail.length > 0 && tail[tail.length - 1] === "") tail.pop();
  if (
    tail.length !== 2 ||
    tail[0] !== FEED_HASH_LINE ||
    tail[1] !== ASSEMBLE_SIGNED_CALL
  ) {
    problem(
      `${where}: the lines after the feed check run must be exactly ${FEED_HASH_LINE} and ${ASSEMBLE_SIGNED_CALL}, so that nothing changes the feed after it is checked`,
    );
  }
  const argumentsOfRun = lines[runs[0]].match(FEED_CHECK_RUN)[1];
  const given = argumentsOfRun.split(/\s+/);
  // the shell takes `"--recorded"` as the option too, so the option is counted with
  // its quotes taken off; its value must still be written exactly.
  const recorded = given.flatMap((argument, index) =>
    unquoted(argument) === RECORDED_OPTION ? [index] : [],
  );
  if (recorded.length !== 1 || given[recorded[0] + 1] !== RECORDED_VALUE) {
    problem(
      `${where} must run the feed check with ${RECORDED_OPTION} ${RECORDED_VALUE} exactly once, and no other recorded hash`,
    );
  }
  if (
    !argumentsOfRun
      .split(/\s+/)
      .some(
        (argument) => argument.replaceAll('"', "") === "unsigned/SHA256SUMS",
      )
  )
    problem(
      `${where} does not run the feed check with unsigned/SHA256SUMS among its arguments`,
    );
}

/**
 * records an assemble-signed that does not download the disk image's artifact
 * exactly once, into MAC_DMG_PATH, or that has a line other than the one cp that
 * names the disk image, copying it from the path the download step uses into
 * dist.
 */
function checkDiskImageCopy(assemble, scripts, where) {
  const downloads = stepsOf(assemble).filter(
    (step) =>
      text(step.uses).startsWith("actions/download-artifact@") &&
      step.with?.name === MAC_DMG_ARTIFACT,
  );
  if (downloads.length !== 1) {
    problem(
      `${where} must download ${MAC_DMG_ARTIFACT}, the disk image ${MAC_SIGNING_JOB} uploads, exactly once`,
    );
  } else if (downloads[0].with?.path !== MAC_DMG_PATH) {
    problem(
      `${where}: the download of ${MAC_DMG_ARTIFACT} must be into ${MAC_DMG_PATH}, not ${text(downloads[0].with?.path)}`,
    );
  }
  const from =
    downloads.length === 1 ? text(downloads[0].with?.path) : MAC_DMG_PATH;
  const wanted = `cp "${from}/${MAC_DMG_FILE}" dist`;
  const copies = codeLines(scripts)
    .map((line) => line.trim())
    .filter((line) => line.includes("-macos-arm64.dmg"));
  if (copies.length !== 1 || copies[0] !== wanted) {
    problem(
      `${where}: the disk image must be copied into dist with exactly ${wanted}, from the path its download step uses, and no other line may name it`,
    );
  }
}

/**
 * records an assemble-signed that does not download the update archive's artifact
 * exactly once, into MAC_UPDATE_PATH, that does not name the archive with exactly
 * MAC_UPDATE_NAME once, or that has a line other than that one, the one cp, the
 * one feed write and the feed check's run that names it, by its variable or by its
 * literal file name.
 */
function checkUpdateArchiveCopy(assemble, scripts, where) {
  const downloads = stepsOf(assemble).filter(
    (step) =>
      text(step.uses).startsWith("actions/download-artifact@") &&
      step.with?.name === MAC_UPDATE_ARTIFACT,
  );
  if (downloads.length !== 1) {
    problem(
      `${where} must download ${MAC_UPDATE_ARTIFACT}, the update archive ${MAC_SIGNING_JOB} uploads, exactly once`,
    );
  } else if (downloads[0].with?.path !== MAC_UPDATE_PATH) {
    problem(
      `${where}: the download of ${MAC_UPDATE_ARTIFACT} must be into ${MAC_UPDATE_PATH}, not ${text(downloads[0].with?.path)}`,
    );
  }
  const from =
    downloads.length === 1 ? text(downloads[0].with?.path) : MAC_UPDATE_PATH;
  const wanted = `cp "${from}/\${macos_archive}" dist`;
  const named = codeLines(scripts)
    .map((line) => line.trim().replace(/\s+/g, " "))
    .filter(
      (line) =>
        line.includes("macos_archive") || line.includes(MAC_UPDATE_FILE_SUFFIX),
    );
  const names = named.filter((line) => line.startsWith("macos_archive="));
  if (names.length !== 1 || names[0] !== MAC_UPDATE_NAME) {
    problem(
      `${where} must name the update archive exactly once, with ${MAC_UPDATE_NAME}`,
    );
  }
  const copies = named.filter((line) => line.startsWith("cp "));
  if (copies.length !== 1 || copies[0] !== wanted) {
    problem(
      `${where}: the update archive must be copied into dist with exactly ${wanted}, from the path its download step uses`,
    );
  }
  const others = named.filter(
    (line) =>
      !line.startsWith("macos_archive=") &&
      line !== wanted &&
      line !== FEED_WRITE_LINE &&
      !FEED_CHECK_RUN.test(line),
  );
  if (others.length > 0) {
    problem(
      `${where} has a line that names the update archive besides its name, its copy, its feed entry and the feed check: ${others[0]}`,
    );
  }
}

/**
 * records a sign-macos or verify-macos that breaks the update archive's hand-over,
 * which the consumer side checks in checkUpdateArchiveCopy cannot see. sign-macos
 * must output macos_update_sha256 as exactly MAC_UPDATE_HASH_OUTPUT, have exactly one
 * `# sign-macos: update-archive` step with `id: update` that names the archive with
 * MAC_UPDATE_ARCHIVE_LINE and writes MAC_UPDATE_OUTPUT_LINE, and upload
 * MAC_UPDATE_UPLOAD_PATH as MAC_UPDATE_ARTIFACT exactly once. verify-macos must
 * download MAC_UPDATE_ARTIFACT into MAC_UPDATE_UPLOAD_PATH exactly once, and call
 * MAC_TEST_SCRIPT exactly once with seven arguments, the seventh being
 * MAC_UPDATE_TEST_ARGUMENT. it finds the call line and does not check that it
 * executes.
 */
function checkUpdateArchiveHandOver() {
  if (macSigning) {
    const where = `release.yaml ${MAC_SIGNING_JOB}`;
    const output = text(macSigning.outputs?.macos_update_sha256).trim();
    if (output !== MAC_UPDATE_HASH_OUTPUT) {
      problem(
        `${where}: the output macos_update_sha256 is not \`${MAC_UPDATE_HASH_OUTPUT}\`, the update archive's hash`,
      );
    }
    const packs = stepsOf(macSigning).filter(
      (step) => markerOf(step, MAC_SIGNING_JOB) === "update-archive",
    );
    if (packs.length !== 1 || packs[0].id !== "update") {
      problem(
        `${where} must have exactly one "# ${MAC_SIGNING_JOB}: update-archive" step, with \`id: update\``,
      );
    } else {
      const lines = codeLines(packs[0].run).map((line) => line.trim());
      for (const wanted of [MAC_UPDATE_ARCHIVE_LINE, MAC_UPDATE_OUTPUT_LINE]) {
        if (lines.filter((line) => line === wanted).length !== 1) {
          problem(
            `${where}: the update-archive step must hold the line ${wanted} exactly once`,
          );
        }
      }
    }
    const uploads = stepsOf(macSigning).filter(
      (step) =>
        text(step.uses).startsWith("actions/upload-artifact@") &&
        step.with?.name === MAC_UPDATE_ARTIFACT,
    );
    if (
      uploads.length !== 1 ||
      uploads[0].with?.path !== MAC_UPDATE_UPLOAD_PATH
    ) {
      problem(
        `${where} must upload ${MAC_UPDATE_UPLOAD_PATH} as ${MAC_UPDATE_ARTIFACT} exactly once`,
      );
    }
  }
  const verify = jobs[MAC_VERIFY_JOB];
  if (verify) {
    const where = `release.yaml ${MAC_VERIFY_JOB}`;
    const downloads = stepsOf(verify).filter(
      (step) =>
        text(step.uses).startsWith("actions/download-artifact@") &&
        step.with?.name === MAC_UPDATE_ARTIFACT,
    );
    if (
      downloads.length !== 1 ||
      downloads[0].with?.path !== MAC_UPDATE_UPLOAD_PATH
    ) {
      problem(
        `${where} must download ${MAC_UPDATE_ARTIFACT} into ${MAC_UPDATE_UPLOAD_PATH} exactly once`,
      );
    }
    const calls = scriptsOf(verify).flatMap((step) =>
      codeLines(step.run)
        .map((line) => line.trim().split(/\s+/))
        .filter((words) =>
          words.some((word) => word.endsWith(MAC_TEST_SCRIPT)),
        ),
    );
    const scriptAt = (words) =>
      words.findIndex((word) => word.endsWith(MAC_TEST_SCRIPT));
    if (
      calls.length !== 1 ||
      calls[0].length - scriptAt(calls[0]) - 1 !== 7 ||
      calls[0][calls[0].length - 1] !== MAC_UPDATE_TEST_ARGUMENT
    ) {
      problem(
        `${where} must call ${MAC_TEST_SCRIPT} exactly once, with seven arguments and ${MAC_UPDATE_TEST_ARGUMENT}, the archive it downloaded, as the seventh`,
      );
    }
  }
}

/**
 * records publication paths that could skip the committed-trust feed check;
 * artifact verification belongs to the release run, not this static check.
 */
function checkFeed() {
  const assemble = jobs["assemble-signed"];
  if (!assemble) return;
  const where = "release.yaml assemble-signed";
  const scripts = scriptsOf(assemble)
    .map((step) => step.run)
    .join("\n");
  if (!scripts.includes(".github/scripts/write-update-feed.sh"))
    problem(`${where} does not write the feed with write-update-feed.sh`);
  checkFeedCheckBlock(scripts, where);
  // the value must be written exactly, on the step that holds the comparison.
  const hashStep = scriptsOf(assemble).find((step) =>
    step.run.includes('"$FEED_CHECK_SHA256"'),
  );
  if (
    hashStep &&
    text(hashStep.env?.FEED_CHECK_SHA256).trim() !== FEED_CHECK_OUTPUT
  )
    problem(
      `${where}: FEED_CHECK_SHA256 is not \`${FEED_CHECK_OUTPUT}\`, update-tool's output`,
    );
  // the disk image's hash comes from sign-macos's output, written exactly, on
  // the step that holds the call.
  const dmgStep = scriptsOf(assemble).find((step) =>
    step.run.includes('"$MACOS_DMG_SHA256"'),
  );
  if (
    dmgStep &&
    text(dmgStep.env?.MACOS_DMG_SHA256).trim() !== MACOS_DMG_OUTPUT
  )
    problem(
      `${where}: MACOS_DMG_SHA256 is not \`${MACOS_DMG_OUTPUT}\`, ${MAC_SIGNING_JOB}'s output`,
    );
  checkDiskImageCopy(assemble, scripts, where);
  // the update archive's hash comes from sign-macos's output too, on the step that
  // holds the call and the feed check run.
  const updateStep = scriptsOf(assemble).find((step) =>
    step.run.includes('"$MACOS_UPDATE_SHA256"'),
  );
  if (
    !updateStep ||
    text(updateStep.env?.MACOS_UPDATE_SHA256).trim() !== MACOS_UPDATE_OUTPUT
  )
    problem(
      `${where}: MACOS_UPDATE_SHA256 is not \`${MACOS_UPDATE_OUTPUT}\`, ${MAC_SIGNING_JOB}'s output`,
    );
  checkUpdateArchiveCopy(assemble, scripts, where);
  if (!scripts.includes(".github/scripts/assemble-release.sh signed"))
    problem(`${where} does not run assemble-release.sh in signed mode`);
  if (JSON.stringify(release).includes("--public-key"))
    problem(
      "release.yaml passes --public-key; the release checks the feed against the committed key",
    );
}

// what attest attests: the app executable, the MSI, the disk image, the update archive and latest.json,
// as its own file check names them, and not SHA256SUMS, which lists them.
const ATTEST_SUBJECTS = [
  "release-files/${{ steps.files.outputs.windows }}",
  "release-files/${{ steps.files.outputs.windows_msi }}",
  "release-files/${{ steps.files.outputs.macos_dmg }}",
  "release-files/${{ steps.files.outputs.macos_update }}",
  "release-files/latest.json",
];

/** records an attest job whose subject-path is not exactly the five non-sum files. */
function checkAttestSubjects() {
  if (!jobs.attest) return;
  const steps = stepsOf(jobs.attest).filter((step) =>
    text(step.uses).startsWith("actions/attest@"),
  );
  if (steps.length !== 1) {
    problem("release.yaml attest must have exactly one actions/attest step");
    return;
  }
  const listed = text(steps[0].with?.["subject-path"])
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "");
  if (
    listed.length !== ATTEST_SUBJECTS.length ||
    !ATTEST_SUBJECTS.every((subject) => listed.includes(subject))
  ) {
    problem(
      `release.yaml attest's subject-path must list exactly ${ATTEST_SUBJECTS.join(", ")}`,
    );
  }
}

function checkChain() {
  // every job but plan needs plan directly and carries the guard.
  for (const [id, job] of Object.entries(jobs)) {
    if (id === "plan") continue;
    if (!asList(job.needs).includes("plan"))
      problem(`release.yaml ${id} must need plan directly`);
    if (text(job.if).trim() !== GUARD)
      problem(`release.yaml ${id} must carry \`if: ${GUARD}\``);
  }
  for (const [id, wanted] of Object.entries(CHAIN)) {
    if (!jobs[id]) {
      problem(`release.yaml has no ${id} job`);
      continue;
    }
    const have = asList(jobs[id].needs);
    // plan is the rule above's, so one message names each missing need.
    for (const name of wanted.filter((name) => name !== "plan")) {
      if (!have.includes(name))
        problem(`release.yaml ${id} must need ${name} directly`);
    }
  }
  for (const [id, limit] of Object.entries(LIMITS)) {
    const minutes = Number(jobs[id]?.["timeout-minutes"]);
    if (jobs[id] && !(minutes > 0 && minutes <= limit))
      problem(
        `release.yaml ${id} must set timeout-minutes to at most ${limit}`,
      );
  }

  if (
    jobs.attest &&
    !sameMap(jobs.attest.permissions, {
      "id-token": "write",
      attestations: "write",
    })
  ) {
    problem(
      "release.yaml attest must hold exactly `id-token: write` and `attestations: write`",
    );
  }
  checkAttestSubjects();
  for (const id of ["attest", "release"]) {
    const downloads = stepsOf(jobs[id]).filter((step) =>
      text(step.uses).startsWith("actions/download-artifact@"),
    );
    if (
      downloads.length !== 1 ||
      downloads[0].with?.name !== "marshal-release-signed"
    ) {
      problem(
        `release.yaml ${id} must download exactly marshal-release-signed`,
      );
    }
  }
  if (
    jobs.release &&
    stepsOf(jobs.release).some((step) =>
      JSON.stringify(step).includes("needs.build"),
    )
  ) {
    problem("release.yaml release must not read the build's artifact");
  }

  // no way past a failed job.
  for (const [id, job] of Object.entries(jobs)) {
    if ("continue-on-error" in job)
      problem(`release.yaml ${id} sets continue-on-error`);
    if (FAILURE_FUNCTION.test(text(job.if))) {
      problem(
        `release.yaml ${id} has a job-level condition that can run it after a failure: ${job.if}`,
      );
    }
    for (const step of stepsOf(job)) {
      if ("continue-on-error" in step)
        problem(
          `release.yaml ${id}: step "${text(step.name)}" sets continue-on-error`,
        );
      // sign-macos's clean-up and notary log upload run after a failure, and its
      // own check holds them to exactly `always()`.
      const runsAfterFailure =
        id === MAC_SIGNING_JOB &&
        (isMacCleanupStep(step) || isMacLogUpload(step));
      if (FAILURE_FUNCTION.test(text(step.if)) && !runsAfterFailure) {
        problem(
          `release.yaml ${id}: step "${text(step.name)}" can run after a failure`,
        );
      } else if (CONDITION_FREE_JOBS.includes(id) && "if" in step) {
        problem(
          `release.yaml ${id}: step "${text(step.name)}" has a condition, which could skip it; ${CONDITION_FREE_JOBS.join(", ")} run every step`,
        );
      }
    }
  }
}

// ---- release-build.yaml's Mac app job --------------------------------------

const MAC_APP_JOB = "app-macos";
const MAC_APP_ARTIFACT = "marshal-macos-app";
const MAC_APP_ACTIONS = ["actions/checkout", "actions/upload-artifact"];
// the tools the Mac signing jobs call that the signing tools step must measure,
// whatever else it lists; test-sign-macos.sh compares the rest.
const MAC_APP_MEASURED = ["ditto", "hdiutil", "tar"];
// the xcrun tools the measuring step looks up with xcrun --find.
const MAC_APP_XCRUN_TOOLS = ["notarytool", "stapler"];
const MAC_APP_MEASURING_STEP = "Check The Signing Tools";
const MAC_APP_HOST = "aarch64-apple-darwin";

/**
 * records a Mac app job that holds a secret, uses an action other than checkout
 * and artifact upload, signs, does not hand over its archive's hash, does not
 * write the release version before it compiles or writes a fixed one, does not
 * check that it builds for arm64, mixes its files into the unsigned set, or leaves
 * a measured tool out of its signing tools step in problems, without running its
 * scripts.
 */
function checkMacAppJob() {
  const file = "release-build.yaml";
  const job = jobsOf(releaseBuild).find(([id]) => id === MAC_APP_JOB)?.[1];
  if (!job) {
    problem(`${file} has no ${MAC_APP_JOB} job`);
    return;
  }
  if (job["runs-on"] !== "macos-latest")
    problem(`${file}'s ${MAC_APP_JOB} job must run on macos-latest`);
  if (text(job["timeout-minutes"]) !== "45")
    problem(`${file}'s ${MAC_APP_JOB} job must be bounded at 45 minutes`);
  if (text(job.outputs?.app_sha256) !== "${{ steps.hash.outputs.app_sha256 }}")
    problem(
      `${file}'s ${MAC_APP_JOB} job must output app_sha256 from its hash step`,
    );
  if (
    text(releaseBuild?.on?.workflow_call?.outputs?.app_sha256?.value) !==
    `\${{ jobs.${MAC_APP_JOB}.outputs.app_sha256 }}`
  )
    problem(`${file} must hand over the ${MAC_APP_JOB} job's app_sha256`);
  for (const step of stepsOf(job)) {
    const action = text(step.uses).split("@")[0];
    if (action && !MAC_APP_ACTIONS.includes(action))
      problem(
        `${file}'s ${MAC_APP_JOB} job uses ${action}; it may use only ${MAC_APP_ACTIONS.join(" and ")}`,
      );
  }
  const uploads = stepsOf(job).filter((step) =>
    text(step.uses).startsWith("actions/upload-artifact@"),
  );
  if (uploads.length !== 1 || uploads[0].with?.name !== MAC_APP_ARTIFACT)
    problem(
      `${file}'s ${MAC_APP_JOB} job must upload ${MAC_APP_ARTIFACT} once and no other artifact`,
    );
  const build = scriptsOf(job).find((step) =>
    /\bcargo tauri build\b/.test(step.run),
  );
  if (!build || !/--no-sign\b/.test(build.run) || !/--locked\b/.test(build.run))
    problem(
      `${file}'s ${MAC_APP_JOB} job must build with \`cargo tauri build ... --no-sign\` after a --locked install`,
    );
  const scripts = scriptsOf(job);
  const code = (step) => codeLines(step.run).join("\n");
  const stamp = scripts.findIndex((step) =>
    /\bset-release-version\.sh\b/.test(code(step)),
  );
  const firstCargo = scripts.findIndex((step) => /\bcargo\b/.test(code(step)));
  if (stamp === -1 || "if" in scripts[stamp])
    problem(
      `${file}'s ${MAC_APP_JOB} job must write the release version with set-release-version.sh in a step with no condition`,
    );
  if (stamp !== -1) {
    if (firstCargo !== -1 && stamp >= firstCargo)
      problem(
        `${file}'s ${MAC_APP_JOB} job must write the release version before any step that runs cargo`,
      );
    if (
      !/^\s*bash\s+\S*set-release-version\.sh\s+"\$VERSION"\s*$/m.test(
        code(scripts[stamp]),
      ) ||
      text(scripts[stamp].env?.VERSION) !== "${{ inputs.version }}"
    )
      problem(
        `${file}'s ${MAC_APP_JOB} job must pass set-release-version.sh "$VERSION", set from inputs.version, and no fixed version`,
      );
  }
  const hostCheck = scripts.findIndex(
    (step) =>
      /\brustc\s+-vV\b/.test(code(step)) &&
      new RegExp(String.raw`!=\s*"?${MAC_APP_HOST}"?\s*\]\]`).test(
        code(step),
      ) &&
      /\bexit 1\b/.test(code(step)),
  );
  if (hostCheck === -1 || "if" in scripts[hostCheck])
    problem(
      `${file}'s ${MAC_APP_JOB} job must fail unless rustc's host target is ${MAC_APP_HOST}, in a step with no condition`,
    );
  else if (firstCargo !== -1 && hostCheck >= firstCargo)
    problem(
      `${file}'s ${MAC_APP_JOB} job must check rustc's host target before any step that runs cargo`,
    );
  // only the measuring step, found by its name, looks notarytool and stapler up
  // with `xcrun --find`; any other mention of them, and an operation of either in
  // the measuring step, is a finding.
  const measuringStep = scripts.find(
    (step) => text(step.name) === MAC_APP_MEASURING_STEP,
  );
  for (const step of scripts) {
    const found = [
      /\bcodesign\b[^\n]*\s(?:--sign\b|-[A-Za-z]*s[A-Za-z]*\b)/,
      /\bsecurity\s+import\b/,
      step === measuringStep
        ? /\bxcrun"?\s+(?:notarytool|stapler)\b/
        : /\b(?:notarytool|stapler)\b/,
    ].find((pattern) => pattern?.test(code(step)));
    if (found)
      problem(
        `${file}'s ${MAC_APP_JOB} job step "${text(step.name)}" signs, imports a certificate, notarizes or staples; the job builds unsigned`,
      );
  }
  const assemble = jobsOf(releaseBuild).find(([id]) => id === "assemble")?.[1];
  if (asList(assemble?.needs).includes(MAC_APP_JOB))
    problem(
      `${file} assemble needs ${MAC_APP_JOB}; the Mac files stay out of the unsigned set`,
    );

  const step = measuringStep;
  if (!step) {
    problem(
      `${file}'s ${MAC_APP_JOB} job has no step named ${MAC_APP_MEASURING_STEP}`,
    );
    return;
  }
  if (!code(step).includes("MEASURED: signing tools")) {
    problem(
      `${file}'s ${MAC_APP_JOB} job has no step that prints the MEASURED: signing tools line`,
    );
    return;
  }
  if ("if" in step)
    problem(
      `${file}'s signing tools step has a condition, which could skip it`,
    );
  if (!/exit 1/.test(step.run))
    problem(
      `${file}'s signing tools step does not fail when a tool is missing`,
    );
  if (
    "env" in step &&
    Object.keys(step.env ?? {}).some((key) => /SECRET|APPLE_/.test(key))
  )
    problem(`${file}'s signing tools step receives a signing value`);
  const measured = new Set(
    (step.run.match(/^\s*bin_tools="([^"]*)"/m)?.[1] ?? "")
      .split(/\s+/)
      .filter(Boolean),
  );
  for (const tool of MAC_APP_MEASURED)
    if (!measured.has(tool))
      problem(`${file}'s signing tools step does not measure /usr/bin/${tool}`);
  if (!code(step).includes("/usr/bin/openssl enc -base64 -d -A"))
    problem(
      `${file}'s signing tools step does not run /usr/bin/openssl enc -base64 -d -A, the decode the Mac signing jobs rely on`,
    );
  if (!step.run.includes(`for tool in ${MAC_APP_XCRUN_TOOLS.join(" ")}`))
    problem(
      `${file}'s signing tools step does not look for ${MAC_APP_XCRUN_TOOLS.join(" and ")} with xcrun --find`,
    );
}

// ---- release-build.yaml's assemble ----------------------------------------

// a command that writes a file named SHA256SUMS: a redirection to it, tee, or cp
// or mv with it as the destination, the last argument. reading it (`cat`,
// `sha256sum -c`) is not a write.
const SUMS_FILE = String.raw`["']?[^\s;&|"']*SHA256SUMS["']?(?![\w.-])`;
const SUMS_WRITES = [
  new RegExp(String.raw`>>?[ \t]*${SUMS_FILE}`),
  new RegExp(String.raw`\btee\b[^;&|\n]*[ \t]${SUMS_FILE}`),
  new RegExp(
    String.raw`\b(?:cp|mv)\b[^;&|\n]*[ \t]${SUMS_FILE}[ \t]*(?:$|[;&|)])`,
    "m",
  ),
];

function checkBuildAssemble() {
  const assemble = jobsOf(releaseBuild).find(([id]) => id === "assemble")?.[1];
  if (!assemble) {
    problem("release-build.yaml has no assemble job");
    return;
  }
  for (const step of stepsOf(assemble)) {
    if (
      text(step.uses).startsWith("actions/checkout@") &&
      step.with?.["persist-credentials"] !== "false"
    ) {
      problem(
        "release-build.yaml assemble: a checkout does not set persist-credentials: false",
      );
    }
  }
  const scripts = scriptsOf(assemble).map((step) => step.run);
  if (
    !scripts.some((script) =>
      script.includes(".github/scripts/assemble-release.sh"),
    )
  ) {
    problem("release-build.yaml assemble does not call assemble-release.sh");
  }
  if (
    !scripts.some((script) =>
      script.includes(".github/scripts/assemble-release.sh unsigned"),
    )
  ) {
    problem(
      "release-build.yaml assemble does not run assemble-release.sh in unsigned mode",
    );
  }
  if (
    scripts.some((script) =>
      SUMS_WRITES.some((write) => write.test(codeLines(script).join("\n"))),
    )
  ) {
    problem(
      "release-build.yaml assemble writes SHA256SUMS itself; assemble-release.sh is the only writer",
    );
  }
}

// no environment of release.yaml may set where commands are found or a file the
// shell runs first.
function keyPaths(value, pattern, path = "") {
  if (Array.isArray(value)) {
    return value.flatMap((item, index) =>
      keyPaths(item, pattern, `${path}[${index}]`),
    );
  }
  if (value && typeof value === "object") {
    return Object.entries(value).flatMap(([key, item]) =>
      pattern.test(key)
        ? [`${path}.${key}`]
        : keyPaths(item, pattern, `${path}.${key}`),
    );
  }
  return [];
}
if (release) {
  for (const path of keyPaths(
    release,
    /^(PATH|BASH_ENV|ENV|SYSTEM_BIN|SYSTEM_SBIN)$/,
  )) {
    // the message names the key, so that each of the five has its own cause.
    problem(
      `release.yaml: ${path} sets ${path.slice(path.lastIndexOf(".") + 1)}; nothing may change what a release job's shell runs`,
    );
  }
}

if (release && releaseBuild) {
  checkSigningJob();
  checkMacSigningJob();
  checkVerifyMacos();
  checkUpdateArchiveHandOver();
  checkPlainJob("update-tool", ".github/scripts/build-update-tools.sh");
  checkUpdateTool();
  checkPlainJob("assemble-signed", ".github/scripts/assemble-release.sh");
  checkFeed();
  checkChain();
  checkBuildAssemble();
  checkMacAppJob();
}

if (problems.length > 0) {
  for (const message of problems) console.error(`FAIL: ${message}`);
  console.error(
    `${problems.length} problem(s) in the release workflows' shape.`,
  );
  process.exit(1);
}
console.log(
  "The release workflows have the shape the release record describes.",
);
