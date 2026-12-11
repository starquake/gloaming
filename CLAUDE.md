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

- **GitHub.** Pull requests, comments, releases and anything else on
  GitHub are made as the bot account as well. If only the owner's login is
  available (`gh auth status` shows `starquake`), do not act under it:
  say so and ask the owner.

- **No attribution lines** in commit messages or pull request
  descriptions.
