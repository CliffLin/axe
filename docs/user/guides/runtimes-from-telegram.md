---
title: "Runtimes from Telegram"
description: "Accounts, their logins and a read-only routing view from the Telegram owner command /runtimes; routing changes by free text."
---

Paths in `crates/axe-core/src/`, `crates/axe-telegram/src/`, `crates/axe-node/src/`, `crates/axe-server/src/` or `crates/axe/src/` (a file is in one) unless noted.

**Accounts: `/runtimes`.** A runtime is an *account* (one harness, one
login); Telegram calls it by its display name (`claude-1` is *Claude 1*,
`routing::display`). On a node with `[runtimes] dir`, `/runtimes` lists every
logged-in account on one line: its state (working, needs login, nearly out,
out until a time, out of credit, failing), its one meter and its live runs,
with an `!` line on top for the first account that needs you
(`runtime_views::accounts_text`). The meter comes from the login
(`Runtime::meter`, `harness::Meter`): a subscription login (Claude web
sign-in or setup token) shows its share of the week (`20% of week`); an API
key or a provider key is billed per use and shows the last 7 days' spend
from axe's own cost records (`$1.84 this week`, `usage::runtime_spend`);
Codex shows none. One button per account (marked
`!` when it needs you), *Add account* and *Routing →*; with no account yet,
*Log in Claude* / *Log in Codex* (`telegram::accounts_screen`). Every
button edits the same message in place (`Gateway::runtimes_press`); account
screens never change what a bot or task runs on.

- **An account** shows its state, its week or spend and live runs (and, on
  a runtime that holds several provider keys, one line per provider), with
  *Log in* when it needs one, *Check* when it is out of credit, *Remove…*
  and *Back* (`telegram::account_screen`).
- **Add account** asks for the provider, then the login method
  (`telegram::add_screen`, `telegram::login_screen`). Add (login first)
  writes `<dir>/<name>/runtime.toml` under the next free name (`claude-2`)
  with its own `login_dir` (`<dir>/<name>/home`, linking the owner's
  instructions, settings and skills from the CLI's default directory, never
  its credentials). It is not listed and takes no runs until its login check
  passes (`Runtime::pending`; a second Add of that harness reuses it); then
  it shares the harness's work with the others. A chat bot with no runtime
  gets it as its primary; if axe had paused it because its runs failed for
  want of a runtime, it resumes and its queued messages run once the login
  passes (`bot::edit`). An Add that does not end in a login leaves nothing
  behind: *Cancel* drops it at once, and it is removed when its first login
  fails its check, or when none passed within `runtime::ADD_LOGIN_WAIT`
  (`added_at` in its `state.json`), with a card saying so.
- **Remove…** asks to confirm, saying how many runs are going and how many
  bots use the account as their primary (`runtime_views::remove_text`). The
  node refuses while the account has live runs and deletes `<dir>/<name>`
  (its stored credentials, and its login directory when that is inside); a
  login directory elsewhere, such as the CLI's default, is left in place. A
  session that ran on it starts fresh elsewhere (`Registry::remove`).

The node applies Add and Remove between picks, and they persist: the
registry directory is the state, so hand-written runtimes keep working
beside them.

**Routing, view only.** *Routing →* shows, in one read-only message, what
each bot runs on (primary → backup, the model and effort of its `bot=` rule,
and live: on its backup or waiting), what tasks run on per project (the
default rule and each `label=` rule, as their ordered `use` lists; other
rules are counted), and what would wait if a working account ran out
(`routing::Routing`, `runtime_views::routing_text`). Its only button is *←
Runtimes*. To change routing, tell the bot in free text ("give tn-cos Codex
1 as backup"): it runs `axe bot set` or `axe rule add` / `axe rule rm` and
replies with the result (the bot protocol's "Routing (free text)",
`crates/axe-core/src/bot_protocol.md`). Older `/runtimes` messages' Primary
and Backup buttons only answer that they are retired.

**Cards.** The ops bot (`[telegram] ops_bot`, default the first bot) sends
you one card when an account needs a login or is out of quota (the result
of a login you started goes to that chat instead; see below), saying what
moved and what waits meanwhile, with *Log in*, *Routing →* (when something
waits) and *Runtimes* (`Gateway::runtime_alert`, `runtime_views::alert_text`).
A weekly quota at or above 80% (`routing::NEARLY_OUT`) sends one *nearly out*
card per account per quota window: the node raises it once per window
(`runtime::nearly_out_window`, `Registry::set_quota`) and the server skips it
while that window's card is open. When the account works again its card is
edited to "Claude 1 works again." and loses its buttons; a nearly-out card
is edited the same way when its window resets, and a removed account's
card says it was removed (`telegram::runtime_cards`,
`telegram::close_runtime_card`). Nearly out is the week's only: an account
billed per use gets none.

**Out of credit.** A provider that refuses for lack of prepaid credit (HTTP
402) puts the account *out of credit*: limited with no end time, so its work
moves or waits as for any account that is out, and it never lapses on its
own (`Registry::mark_run`). One card goes out on the first 402: "Claude 2 is
out of credit. Top up, then tap Check." with *Check* and *Runtimes*. *Check*
runs the account's login check now (`Axe::runtime_check`, the node's
`Registry::check_now`); a passing check ends it and edits the card to
"Claude 2 works again.", a failing one replies that it is still out. On an
account that holds several provider keys only that provider's login is out
("OpenCode 1: DeepSeek is out of credit."), and the account keeps working
on the others.

**Logins from Telegram.** *Log in* offers the account's login methods
(`runtime::login_methods`); re-login of a working account stays in the CLI
(`axe runtimes login`):

- **Claude Code.** *Sign in on web*: the node runs `claude auth login` with its
  stdin kept open, relays the claude.ai link, and the code the page shows
  comes back in a sealed form and goes to that stdin (`Runtime::device_login`,
  `sealed::Desk::relay_code`); a passing login removes a stored token or API
  key, which would hide it. A login still running two minutes after its code
  (the CLI asks again for a code it cannot use, such as one missing its
  `#...` part) is stopped and fails, with a card, and a new sign-in can start
  (`runtime::DEVICE_CODE_WAIT`); one that never gets a code is stopped after
  an hour (`runtime::DEVICE_LOGIN_MAX`). While a sign-in waits, another of
  the same account is refused. Or *Paste token* (a `claude setup-token` token) or *Paste API key* arrives in a
  sealed form (see [Sealed forms and messages](../concepts/sealed-forms.md)). It is kept as `<name>/login/CLAUDE_CODE_OAUTH_TOKEN`
  or `ANTHROPIC_API_KEY` (0600) and set in the runtime's environment, where it
  takes precedence over the login directory.
- **Codex.** *Paste API key*: the key arrives in a sealed form and goes to `codex login
  --with-api-key` on stdin. Or *Device code*: `codex login --device-auth` runs on the
  node, and its link and code are relayed to the owner.

A login made this way is checked at once (`runtime::Registry::check_now`)
and the outcome comes as a card: ready for all bots and tasks (and whether
anything uses the account yet), or what the check said
(`runtime_views::alert_text`). That card, and the one saying an added
account got no login in time, comes in the chat you started the login from,
from that bot, not from the ops bot (`Gateway::login_started`, kept in
memory: after a server restart it falls back to the ops bot). An
account that needs a login is also rechecked every few minutes
(`runtime::PROBE_EVERY`).
