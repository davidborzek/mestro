# Contributing

The contributor guide — layout, dev setup, building for another image,
CI and supply-chain checks, the Slint pin, the Music Assistant protocol
notes, UI rules, logging and the web app — lives in the docs:
[docs/development/contributing.md](docs/development/contributing.md).

The hard rules, in short:

- format with `nix develop -c treefmt` (the pre-commit hook refuses
  unformatted commits);
- Conventional Commits in English (`feat(web): …`, `fix(wifi): …`);
- run everything through the dev shell, the checks are listed in
  [AGENTS.md](AGENTS.md);
- update the docs when behavior or config changes: `docs/development/configuration.md`,
  `docs/development/remote-protocol.md` and `docs/development/image/` (see AGENTS.md).
