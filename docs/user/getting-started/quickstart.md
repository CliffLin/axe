---
title: "Quickstart"
description: "Every command from install to your agent driving axe and a first bot, in about five minutes on one machine."
---

One machine, a loopback server, the built-in defaults, about five minutes.
At the end your coding agent has the axe skill and queues, runs and follows
tasks itself ([Level 0](../levels/level-0-skill.md)), and a first bot turns
a message into a finished task. Each step names the command;
`axe <command> --help` has every flag.

## 1. Install axe

```sh
curl -fsSL https://axe-os.io/install.sh | sh   # axe to ~/.local/bin, plus its agent skill
axe --version
```

Linux x86_64 and macOS arm64; other platforms build from source with
`cargo`, see [Install](install.md). If the installer says `~/.local/bin` is
not on your `PATH`, add it as it shows.

Prefer to hand it over? Ask your coding agent to "Set up axe.": the skill's
first-run section does steps 2 to 4 for you.

## 2. Write a config

`axe mono` runs without one (built-in defaults), but the starter config adds
a `stub` agent for the first task below:

```sh
axe init      # writes ~/.config/axe/config.toml with a `stub` agent (no model)
axe config    # validates it and prints the resolved config, built-in `claude` agent included
```

The starter config has the node check for new tasks every 5 seconds
(`poll_seconds`; 60 without it).

## 3. Start axe

In its own terminal, and leave it running. `axe mono` runs the server and
the node together and stops both on Ctrl-C:

```sh
axe mono      # portal at http://127.0.0.1:8790, database in ~/.local/share/axe/axe.db
```

Once its node is online it prints the setup checklist: what is done and
what each next step (a runtime, a bot, Telegram) unlocks. `axe setup`
prints it again any time, and the portal opens with the same list by goal
([What to set up next](../guides/progressive-setup.md)). Nothing on it is
required for the steps below.

On a loopback address there is no sign-in and no token: the portal and the
API are open to anyone on this machine. `axe mono --auth` requires a sign-in
anyway (it writes `~/.config/axe/token` if missing and prints a one-time
sign-in link). On any other address, `axe mono --listen 0.0.0.0:8790`
requires the token or a sign-in unless you pass `--no-auth`, which prints a
loud warning. The split form, `axe server` plus `axe node` (optionally on
other machines), works as before and always requires the token when one
exists.

## 4. Run a first task, without a model

The `stub` agent notes where it ran and marks its task done, so this checks
the whole loop before any model is involved. Each task runs in its own
folder, `~/workspace/.runs/task-<id>`, created by the node.

```sh
axe task add --project demo --title "first task" --agent stub   # prints the task id
axe task list --all  # within a few seconds: 1  demo  done  1  first task
axe task log 1       # created, claimed, the stub's note, done
```

## 5. Install and log in to your agent

Already using [Claude Code](https://docs.anthropic.com/en/docs/claude-code)?
Skip to step 6. Otherwise install it and run `claude` once to log in. Codex
works too: a Codex runtime ([Runtimes](../concepts/runtimes.md)) runs the
built-in `codex` agent with no config entry. On a node without
`[runtimes]`, Codex or any other command goes in an `[agents.<name>]` table
([Configuration](../reference/config.md)).

## 6. Check your agent has the axe skill

```sh
axe skill show      # up to date (<version>)
axe skill install   # only if ~/.claude/skills/axe is missing (Claude Code installed after axe)
```

The installer wrote the skill to `~/.agents/skills/axe` and linked
`~/.claude/skills/axe` when `~/.claude` existed. It is built into the
binary and teaches the agent the task states, the commands and the spec
format. `axe upgrade` refreshes it with the binary.

## 7. Let your agent drive

Keep `axe mono` running: its node starts a `claude` session for each task
not pinned to another agent. Then, in your agent, ask in plain words, for example:

> Use the axe skill. Queue a task in project demo: add a README with one
> line describing the project. Then follow it until it is done and show me
> the log.

From here your agent queues tasks with an `## Outcome` and a `## Verify`,
the node runs each one in its own session, and you read results with
`axe task list` and `axe task log <id>`. Anything that needs you shows up in
`axe task list --state escalated`.

## 8. A first bot

A [bot](../primitives/bot.md) is an agent that stays: one resumed session,
woken by your messages, schedules and task events. With `axe mono` from step
3 still running:

```sh
cat > bot.json <<'JSON'
{
  "name": "ops",
  "project": "demo",
  "identity": "You are ops, the owner's chief of staff for the demo project.",
  "conduct": "Turn requests into tasks with an Outcome and a Verify. Follow them to done. Escalate only decisions."
}
JSON
axe bot add --file bot.json
axe bot wake ops --now --note "Queue a task with no repo: write a two-line poem about queues to poem.md and quote it in a note. Follow it to done."
axe bot log ops       # the wake, its run, the task it queued
axe task list --all   # the bot's task, done within a minute
```

A task that names a repo needs it registered first (see Next). Telegram is
the bot's usual interface: connect it with a BotFather token and a one-tap
pairing (`axe bot channel telegram connect ops`, [Telegram](../guides/telegram.md));
see also [Bot](../primitives/bot.md) and
[Runtimes from Telegram](../guides/runtimes-from-telegram.md).

## Next

- To work on a Git repo, register it: `axe repo set <name> <url>` (or a
  clone at `~/workspace/<name>` whose `origin/HEAD` is set), then
  `axe task add --repo <name> …`. Without it a run naming the repo
  escalates with "has no worktree base".
- Learn the [level model](../levels/index.md) and the
  [primitives](../primitives/index.md).
- Off loopback (a node on another machine) run `axe server` and `axe node`
  separately; the server needs a bearer token: see
  [Configuration](../reference/config.md).
