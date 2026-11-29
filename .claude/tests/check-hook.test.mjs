import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const hook = fileURLToPath(new URL("../hooks/check.sh", import.meta.url));

function find(tool) {
  const path = ["/usr/bin", "/bin"]
    .map((dir) => join(dir, tool))
    .find((candidate) => existsSync(candidate));
  assert.ok(path, `${tool} is needed by the test`);
  return path;
}

// the hook finds every tool through the PATH built here, so a mise installed
// on the machine running the test is never visible to it.
function setup(
  t,
  { withMise = true, checkStatus = 0, setHead = true, base = "main" } = {},
) {
  const dir = mkdtempSync(join(tmpdir(), "claude-check-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const bin = join(dir, "bin");
  const home = join(dir, "home");
  const remote = join(dir, "origin.git");
  const work = join(dir, "work");
  for (const path of [bin, home]) mkdirSync(path);
  for (const tool of ["git", "mktemp", "tail", "rm"]) {
    symlinkSync(find(tool), join(bin, tool));
  }
  const trace = join(dir, "mise.log");
  if (withMise) {
    writeFileSync(
      join(bin, "mise"),
      '#!/bin/sh\necho "mise $*" >> "$TRACE"\n[ "$1" = run ] && exit "$CHECK_STATUS"\nexit 0\n',
      { mode: 0o755 },
    );
  }

  const env = {
    HOME: home,
    PATH: bin,
    GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_AUTHOR_NAME: "test",
    GIT_AUTHOR_EMAIL: "test@example.invalid",
    GIT_COMMITTER_NAME: "test",
    GIT_COMMITTER_EMAIL: "test@example.invalid",
    TRACE: trace,
    CHECK_STATUS: String(checkStatus),
  };
  function git(...args) {
    const result = spawnSync(find("git"), args, {
      cwd: work,
      encoding: "utf8",
      env: { ...env, PATH: `${bin}:/usr/bin:/bin` },
    });
    assert.equal(result.status, 0, `git ${args.join(" ")}: ${result.stderr}`);
    return result.stdout;
  }
  function commit(name) {
    writeFileSync(join(work, name), `${name}\n`);
    git("add", name);
    git("commit", "-q", "-m", name);
  }

  mkdirSync(work);
  git("init", "-q", "--bare", "-b", base, remote);
  git("init", "-q", "-b", base);
  git("remote", "add", "origin", remote);
  commit("base");
  git("push", "-q", "-u", "origin", base);
  if (setHead) git("remote", "set-head", "origin", base);

  function run() {
    const result = spawnSync(hook, [], {
      cwd: dir,
      encoding: "utf8",
      env: { ...env, CLAUDE_PROJECT_DIR: work },
    });
    assert.ifError(result.error);
    return result;
  }
  return {
    git,
    commit,
    run,
    work,
    ran: () =>
      existsSync(trace) &&
      readFileSync(trace, "utf8").split("\n").includes("mise run check"),
    dirty: () => writeFileSync(join(work, "pending"), "pending\n"),
  };
}

function pushedBranch(fixture) {
  fixture.git("switch", "-q", "-c", "topic");
  fixture.commit("change");
  fixture.git("push", "-q", "-u", "origin", "topic");
}

function assertReminder(result) {
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stderr, "");
  const { systemMessage } = JSON.parse(result.stdout);
  assert.match(
    systemMessage,
    /^Reminder: pushed commits are ahead of the default branch on this branch\./,
  );
  assert.match(systemMessage, /the change loop is incomplete/);
}

function assertSilent(result) {
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, "");
  assert.equal(result.stderr, "");
}

test("a clean branch whose pushed commits are ahead of the default branch gets the reminder", (t) => {
  const fixture = setup(t);
  pushedBranch(fixture);
  assertReminder(fixture.run());
  assert.ok(!fixture.ran(), "nothing changed, so no check runs");
});

test("a changed tree whose check passes gets the reminder", (t) => {
  const fixture = setup(t);
  pushedBranch(fixture);
  fixture.dirty();
  assertReminder(fixture.run());
  assert.ok(fixture.ran());
});

test("that branch without mise gets the reminder", (t) => {
  const fixture = setup(t, { withMise: false });
  pushedBranch(fixture);
  fixture.dirty();
  assertReminder(fixture.run());
  assert.ok(!fixture.ran());
});

test("a failing check blocks the stop without the reminder", (t) => {
  const fixture = setup(t, { checkStatus: 1 });
  pushedBranch(fixture);
  fixture.dirty();
  const result = fixture.run();
  assert.equal(result.status, 2);
  assert.equal(result.stdout, "");
  assert.match(
    result.stderr,
    /^Pre-completion checks failed \(mise run check\)\./,
  );
  assert.ok(fixture.ran());
});

test("without origin/HEAD, the reminder falls back to origin/main", (t) => {
  const fixture = setup(t, { setHead: false });
  pushedBranch(fixture);
  assertReminder(fixture.run());
});

test("without origin/HEAD, the reminder falls back to origin/master", (t) => {
  const fixture = setup(t, { setHead: false, base: "master" });
  pushedBranch(fixture);
  assertReminder(fixture.run());
});

test("with no resolvable default branch the hook is silent", (t) => {
  const fixture = setup(t, { setHead: false, base: "trunk" });
  pushedBranch(fixture);
  assertSilent(fixture.run());
});

test("with no upstream and no origin/HEAD, a clean branch with no commits beyond origin/master runs no check", (t) => {
  const fixture = setup(t, { setHead: false, base: "master" });
  fixture.git("switch", "-q", "-c", "topic");
  assertSilent(fixture.run());
  assert.ok(!fixture.ran(), "nothing changed beyond origin/master");
});

test("with no upstream and no resolvable default branch, the check runs", (t) => {
  const fixture = setup(t, { setHead: false, base: "trunk" });
  fixture.git("switch", "-q", "-c", "topic");
  assertSilent(fixture.run());
  assert.ok(fixture.ran(), "no baseline resolves, so what changed is unknown");
});

test("the default branch is silent", (t) => {
  const fixture = setup(t);
  assertSilent(fixture.run());
});

test("the default branch is silent even with pushed commits beyond origin/main", (t) => {
  const fixture = setup(t);
  fixture.commit("change");
  fixture.git("push", "-q", "origin", "main:topic");
  fixture.git("branch", "-q", "-u", "origin/topic");
  assertSilent(fixture.run());
});

test("a branch with no commits beyond the default branch is silent", (t) => {
  const fixture = setup(t);
  fixture.git("switch", "-q", "-c", "topic");
  fixture.git("push", "-q", "-u", "origin", "topic");
  assertSilent(fixture.run());
});

test("a branch with no upstream is silent", (t) => {
  const fixture = setup(t);
  fixture.git("switch", "-q", "-c", "topic");
  fixture.commit("change");
  assertSilent(fixture.run());
  assert.ok(fixture.ran(), "its commits beyond the default branch are checked");
});

test("a pushed branch with an extra unpushed commit is silent", (t) => {
  const fixture = setup(t);
  pushedBranch(fixture);
  fixture.commit("unpushed");
  assertSilent(fixture.run());
  assert.ok(fixture.ran());
});
