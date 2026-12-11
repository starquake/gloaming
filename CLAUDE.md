# Gloaming

## Identity: everything Claude does is done as starquake-bot

Work done by Claude in this repository carries the bot's name, not the
owner's.

- **Commits.** Author and committer are both the bot:

  ```
  starquake-bot <362090260+starquake-bot@users.noreply.github.com>
  ```

  The machine's git configuration names the owner, so give the identity
  with every command that makes a commit (commit, merge, rebase,
  cherry-pick, revert, tag -a):

  ```bash
  git -c user.name=starquake-bot -c user.email=362090260+starquake-bot@users.noreply.github.com -c commit.gpgsign=false commit …
  ```

  Signing is switched off for these commits because the signing key on
  this machine is the owner's, and the bot must not sign with it.

  Do not change `user.name` or `user.email` in the git configuration,
  neither globally nor for this repository: the owner commits here too.
  Before reporting a commit, check it with `git log -1 --format='%an %ae | %cn %ce'`.

- **Pushing.** Pushes go out with the bot's own SSH key, not the
  owner's. On the Linux development machine that key is
  `~/.ssh/starquake-bot_ed25519`; name it per command:

  ```bash
  git -c core.sshCommand="ssh -i ~/.ssh/starquake-bot_ed25519 -o IdentitiesOnly=yes -o IdentityAgent=none" push …
  ```

  `ssh -i ~/.ssh/starquake-bot_ed25519 -o IdentitiesOnly=yes -o IdentityAgent=none -T git@github.com`
  must answer "Hi starquake-bot!". Do not change the SSH configuration
  or the remote's address for this.

- **GitHub.** Pull requests, comments, releases and anything else on
  GitHub are made as the bot account as well. `gh` holds two logins and
  the owner's stays the active one; give the bot's per command and do
  not run `gh auth switch`:

  ```bash
  GH_TOKEN=$(gh auth token --user starquake-bot) gh …
  ```

  If the bot's key or login is missing on a machine, do not fall back
  to the owner's: say so and ask the owner.

- **Repository settings** are the owner's. Only when the owner asks for
  a change to them, make it with the owner's login (plain `gh`), and
  use that login for nothing else.

- **No attribution lines** in commit messages or pull request
  descriptions.

## Changes reach main through a pull request

Nothing is pushed to `main`; GitHub refuses it. Every change goes on its
own branch, is pushed as the bot, and gets a pull request opened as the
bot. Pull requests are merged by squashing, the only method the
repository allows, so the title and description of the pull request
become the commit on `main`: write them as a clear commit message.

Open the pull request and stop there. Merging is the owner's decision,
each time.
