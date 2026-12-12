import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const source = new URL("../", import.meta.url);

function tracked(...patterns) {
  const result = spawnSync("git", ["ls-files", "--", ...patterns], {
    cwd: fileURLToPath(new URL("../", source)),
    encoding: "utf8",
  });
  assert.equal(result.status, 0, result.stderr);
  return result.stdout.trim().split("\n").filter(Boolean);
}

function setup(t, checkoutName, { rustStatus = 0, envFileFails = false } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "claude-start-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const checkout = join(dir, checkoutName);
  const claude = join(checkout, ".claude");
  const bin = join(dir, "bin");
  const home = join(dir, "home");
  const agents = join(checkout, ".agents");
  mkdirSync(claude, { recursive: true });
  for (const path of [agents, bin, home]) mkdirSync(path);
  for (const name of ["hooks", "settings.example.json"]) {
    cpSync(new URL(name, source), join(claude, name), { recursive: true });
  }

  symlinkSync("/usr/bin/grep", join(bin, "grep"));
  const trace = join(dir, "provisioning.log");
  writeFileSync(join(bin, "mise"), '#!/bin/sh\necho "mise $*" >> "$TRACE"\n', {
    mode: 0o755,
  });
  writeFileSync(
    join(agents, "install-rust"),
    '#!/bin/sh\necho rust >> "$TRACE"\nexit "$RUST_STATUS"\n',
    { mode: 0o755 },
  );

  const example = JSON.parse(
    readFileSync(join(claude, "settings.example.json"), "utf8"),
  );
  const hooks = example.hooks.SessionStart.flatMap((group) => group.hooks);
  assert.equal(hooks.length, 2);
  const commandFor = (file) => {
    const hook = hooks.find(({ command }) => command?.includes(file));
    assert.equal(hook?.type, "command", file);
    return hook.command;
  };

  const envFile = envFileFails
    ? join(dir, "missing", "session.env")
    : join(dir, "session.env");
  function run(command, remote) {
    const result = spawnSync("/bin/sh", ["-c", command], {
      cwd: dir,
      encoding: "utf8",
      env: {
        HOME: home,
        PATH: bin,
        CLAUDE_ENV_FILE: envFile,
        CLAUDE_PROJECT_DIR: checkout,
        ...(remote && { CLAUDE_CODE_REMOTE: "true" }),
        TRACE: trace,
        RUST_STATUS: String(rustStatus),
      },
    });
    assert.ifError(result.error);
    return result;
  }

  return {
    reminder: (remote) => run(commandFor("session-guidance.sh"), remote),
    bootstrap: (remote) => run(commandFor("session-start.sh"), remote),
    trace,
    envFile,
    claudeEntries: () => readdirSync(claude).sort(),
  };
}

function checkReminder(result) {
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stderr, "");
  const lines = result.stdout.trimEnd().split("\n");
  assert.equal(lines.length, 1);
  for (const instruction of [
    "AGENTS.md",
    "Response Approach",
    "Before planning, delegating or editing",
    "Loop Engineering",
    "Multiagent Orchestration",
  ]) {
    assert.ok(lines[0].includes(instruction), result.stdout);
  }
}

const miseSteps = ["mise activate bash", "mise trust", "mise install"];

function checkProvisioning(fixture) {
  assert.deepEqual(readFileSync(fixture.trace, "utf8").trimEnd().split("\n"), [
    ...miseSteps,
    "rust",
  ]);
  const env = readFileSync(fixture.envFile, "utf8");
  assert.ok(env.includes('eval "$(mise activate bash)"'));
  assert.ok(env.includes('export PATH="$HOME/.cargo/bin:$PATH"'));
}

const noSettingsWritten = (fixture) =>
  assert.deepEqual(fixture.claudeEntries(), ["hooks", "settings.example.json"]);

test("the committed settings file is the example, and it registers the two startup commands", () => {
  assert.deepEqual(tracked(".claude/settings*.json"), [
    ".claude/settings.example.json",
  ]);
  const example = JSON.parse(
    readFileSync(new URL("settings.example.json", source), "utf8"),
  );
  assert.deepEqual(
    example.hooks.SessionStart.flatMap((group) => group.hooks).map(
      ({ type, command }) => [type, command],
    ),
    [
      ["command", '"$CLAUDE_PROJECT_DIR/.claude/hooks/session-guidance.sh"'],
      ["command", '"$CLAUDE_PROJECT_DIR/.claude/hooks/session-start.sh"'],
    ],
  );
});

test("every hook command in the example quotes its $CLAUDE_PROJECT_DIR path", () => {
  const example = JSON.parse(
    readFileSync(new URL("settings.example.json", source), "utf8"),
  );
  const commands = Object.values(example.hooks).flatMap((groups) =>
    groups.flatMap((group) => group.hooks.map(({ command }) => command)),
  );
  assert.equal(
    commands.length,
    4,
    "two SessionStart, one PostToolUse, one Stop",
  );
  for (const command of commands) {
    assert.match(command, /^"\$CLAUDE_PROJECT_DIR\/[^"]+"$/);
  }
});

for (const rustStatus of [0, 1]) {
  test(
    rustStatus
      ? "remote startup with a Rust installer warning"
      : "normal remote startup",
    (t) => {
      const fixture = setup(t, "runners checkout", { rustStatus });
      checkReminder(fixture.reminder(true));
      assert.ok(!existsSync(fixture.trace));
      assert.ok(!existsSync(fixture.envFile));

      const result = fixture.bootstrap(true);
      assert.equal(result.status, 0, result.stderr);
      assert.equal(result.stdout, "");
      if (rustStatus) {
        assert.match(
          result.stderr,
          /^warning: \.agents\/install-rust failed[^\n]*\n$/,
        );
      } else {
        assert.equal(result.stderr, "");
      }
      checkProvisioning(fixture);
      noSettingsWritten(fixture);
    },
  );
}

for (const name of ["runners", "runners checkout"]) {
  test(`a failing bootstrap in "${name}" keeps its status while the reminder prints`, (t) => {
    const fixture = setup(t, name, { envFileFails: true });
    const result = fixture.bootstrap(true);
    assert.equal(result.status, 1, result.stderr);
    assert.equal(result.stdout, "");
    assert.ok(result.stderr.includes(fixture.envFile), result.stderr);
    assert.deepEqual(
      readFileSync(fixture.trace, "utf8").trimEnd().split("\n"),
      miseSteps,
    );
    noSettingsWritten(fixture);
    checkReminder(fixture.reminder(true));
  });
}

test("local startup without opt-in is silent and skips provisioning", (t) => {
  const fixture = setup(t, "runners checkout");
  for (const result of [fixture.reminder(false), fixture.bootstrap(false)]) {
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout, "");
    assert.equal(result.stderr, "");
  }
  assert.ok(!existsSync(fixture.trace));
  assert.ok(!existsSync(fixture.envFile));
  noSettingsWritten(fixture);
});
