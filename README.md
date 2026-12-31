# time-tracker

A [Topcoat](https://github.com/tokio-rs/topcoat) application that records each person's time per project, detailed enough to calculate ROI elsewhere.

- `/login`: sign in with Microsoft Entra ID if it is [configured](#signing-in-with-microsoft-entra-id). Otherwise, pick who you are. Every other page sends you here first, and `切り替える` in the top right corner comes back to it. While nobody is registered, it registers the first person instead, who can enter time for others.
- `/members`: the people who record time, and whether each can enter time for others.
- `/products`: the products that projects belong to.
- `/projects`: projects with their number, product, whether their cost is capitalized as an asset, and their total time. The number is the id in the database, and finds the project on `/time`. Changing whether the cost of a project with time is capitalized warns that past time is affected too.
- `/time`: a calendar of one month with the time per project and day, and below it a table to enter the chosen day's time. The table lists what is recorded on the day, then the five projects used last. There is no button to save: a row is recorded when you leave it or press Enter, and one that cannot be recorded says why and does not hold up the others. A changed or deleted entry can be brought back until you leave the page. If somebody else changed an entry meanwhile, the row asks whose values to keep. Leaving for another day, person, or page records the row you are in, and asks only if something could not be recorded. If you can enter time for others, choose whose time to show; an entry names who saved it when that is not the person it belongs to. The day and the person are in the URL.
- `/export`: everyone's total time in a period, with what to check before passing it on, and two CSV files of the same period. One has a row per entry, the other a row per person, including those without time. Both hold minutes. Text that a spreadsheet would run as a formula starts with a `'`. Only people who can enter time for others can open it or download the files.

Without Entra ID configured there is no sign-in: `/login` asks for no password, and anyone can pick anyone. Either way, everyone who gets in can change who can enter time for others. A layer in [`app.rs`](src/app.rs) keeps every request to the other pages, including procedures, shards, and routes, behind the login page, and [`current_user.rs`](src/features/current_user.rs) finds the user.

## Development

Install the Topcoat CLI:

```sh
cargo install topcoat-cli
```

Create `.env`, which [mise](https://mise.jdx.dev) loads into the environment, and start PostgreSQL:

```sh
cp .env.example .env
mise run db:up
```

Install the Node.js packages. The build reads the design system's theme from them and fails without it. Repeat this whenever `pnpm-lock.yaml` changes:

```sh
mise exec -- pnpm install
```

Create the database tables by applying the migrations:

```sh
mise exec -- cargo run -- toasty migration apply
```

After changing a model, generate a migration and apply it:

```sh
mise exec -- cargo run -- toasty migration generate
mise exec -- cargo run -- toasty migration apply
```

Toasty does not generate foreign keys. Before applying a migration that adds a relation, add its foreign key to the SQL by hand.

Start the development server, which rebuilds the application when you edit its source:

```sh
mise exec -- topcoat dev
```

Then open <http://127.0.0.1:3000>.

### Logs

The application logs to standard output, with one line per request: its method, route, client address, status, and duration. `RUST_LOG` in `.env` sets what is shown, in the [syntax of `tracing-subscriber`](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html#directives), and defaults to `info`. To also see the SQL that each request runs:

```sh
RUST_LOG=info,toasty::query=debug
```

Requests for assets that succeed are logged at `debug`. The logs leave out the values passed to SQL, such as names and notes. The `toasty migration` commands do not log.

Behind a reverse proxy, the client address is the proxy's. To log the one from its `X-Forwarded-For` header instead, list the addresses or networks of your proxies in `TRUSTED_PROXIES`. The header is ignored from anyone else, because clients can fake it:

```sh
TRUSTED_PROXIES=127.0.0.1,10.0.0.0/8
```

- List every proxy that a request passes through. For an AWS Application Load Balancer (ALB), whose addresses change, list the CIDR blocks of its subnets, and keep its `X-Forwarded-For` mode at the default, `append`.
- Nginx must pass on two headers. Without `Host`, forms sent through it can fail with a 403 that is not logged, because the application takes them for requests from another site:

  ```nginx
  proxy_set_header Host $http_host;
  proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
  ```
- The application listens on `127.0.0.1`. If the proxy runs on another machine, set `HOST` to an address it can reach.

### Signing in with Microsoft Entra ID

Without configuration, anyone can pick any member on the login page. To sign in instead, register a single-tenant application in Entra ID with a client secret and a redirect URI of the type Web, and set all of these in `.env`:

```sh
ENTRA_TENANT_ID=...
ENTRA_CLIENT_ID=...
ENTRA_CLIENT_SECRET=...
ENTRA_REDIRECT_URL=http://localhost:3000/auth/callback
```

- `ENTRA_REDIRECT_URL` must match the registered URI, and its port must be the application's `PORT`. Open the application at the same host, `localhost`, because the browser keeps the cookies of `127.0.0.1` apart.
- With only some of them set, the application does not start.
- Session cookies are `Secure`. Chromium accepts them from `localhost` without HTTPS, but not every browser does.
- The first sign-in registers a member with the name from Entra ID. If a member already has that name, the sign-in fails, because it may be somebody else. There is no way yet to connect members who were registered by hand to their accounts.
- Signing out ends the session here, not the one at Microsoft. Sessions last 12 hours, also for someone who was removed from the tenant in the meantime.

The E2E tests in `e2e/tests-entra` run against a stand-in for Entra ID.

### Several worktrees at once

Each linked [git worktree](https://git-scm.com/docs/git-worktree) gets a PostgreSQL container, data, and ports of its own, so several can run side by side. In a new worktree, skip `cp .env.example .env` and start with:

```sh
mise run db:up
```

The first run writes the worktree's `.env` with a Compose project name and free ports for PostgreSQL and the application. Then continue with `pnpm install` and the migrations as above. `topcoat dev` prints the address to open. If something else later takes one of the ports, delete `.env` and run `db:up` again; the data stays.

- A worktree that already has a `.env`, such as a copy of the main checkout's, is moved to its own empty database on the next `db:up`.
- Until `db:up` has run, `DATABASE_URL` is empty in a worktree, so commands fail instead of using the main checkout's database. This also hides a `DATABASE_URL` that you exported yourself.
- Browsers share cookies between ports. Open one worktree at `127.0.0.1` and another at `localhost` to pick a different current user in each.

Git does not remove containers with a worktree. Delete them, with the data, before removing it:

```sh
mise run db:destroy
```

For worktrees that are already gone, list what they left behind, and add `--force` to delete it:

```sh
mise run db:prune
```

Neither command touches the main checkout's database.

The main checkout's Compose project is named after its directory. If yours is not called `time-tracker` and you have data from before worktrees were supported, add `COMPOSE_PROJECT_NAME=time-tracker` to its `.env` to keep using that data.

## Design

The screens borrow from the [Digital Agency Design System](https://design.digital.go.jp/dads/) (DADS) of Japan: its colors, focus indicator, control sizes, and form and table conventions. They do not follow all of it, and leave out the agency's logo and illustrations. This application is not made or endorsed by the Digital Agency.

- [`@digital-go-jp/tailwind-theme-plugin`](https://www.npmjs.com/package/@digital-go-jp/tailwind-theme-plugin) is the official Tailwind CSS v4 theme. pnpm installs it, and Dependabot proposes updates.
- [`styles.css`](styles.css) builds on that theme and gives its colors roles, such as `primary` and `border`. There is no dark theme, because DADS does not define one.
- [`src/components`](src/components) holds the controls. Wrap a control in `field` for its label, required mark, and support text, and put data in `table`.
- When changing a component, take the states and sizes from the [official HTML examples](https://github.com/digital-go-jp/design-system-example-components-html), whose `develop-component` skill explains their CSS rules.

## Continuous integration

[`ci.yml`](.github/workflows/ci.yml) runs on every pull request and on pushes to `main`. It checks formatting, Clippy warnings, and tests, applies the migrations to an empty PostgreSQL 18 database, and fails if a model changed without a migration. It also checks the TypeScript in `e2e/`, and [`actions.lock`](.github/workflows/actions.lock), both described below. Run the first three locally before pushing:

```sh
mise exec -- cargo fmt --check
mise exec -- cargo clippy --locked --all-targets -- -D warnings
mise exec -- cargo nextest run --locked
```

The tests run on [cargo-nextest](https://nexte.st), which `mise install` installs at the version in [`mise.toml`](mise.toml). CI downloads the same version and verifies it against the checksum in `ci.yml`, so change both together. nextest does not run doctests.

CI writes a report with the result and time of every test, and the output of those that failed. It is on the summary page of every `ci.yml` run, and on pull requests also in the **Artifacts** tab as `Rustテストレポート`, [like the E2E results](#results-on-pull-requests). A failed test also appears as an annotation on the line where it panicked, up to 10 per run. [`rust-test-report.py`](scripts/rust-test-report.py) builds it from the JUnit XML that nextest's `ci` profile writes. To see it locally:

```sh
mise exec -- cargo nextest run --locked --profile ci
python3 scripts/rust-test-report.py target/nextest/ci/junit.xml
```

The jobs that build the application run on Arm runners (`ubuntu-26.04-arm`) and use the stable Rust that ships with the runner image. It can be a few weeks older than the one mise installs, so the newest Clippy lints may show up locally first.

`actions.lock` pins every action the workflows use to a commit. Do not edit it by hand. After adding a workflow or changing a `uses:`, regenerate it with [gh-actions-lock](https://github.com/github/gh-actions-lock) and commit the result:

```sh
gh extension install github/gh-actions-lock
gh actions-lock
```

## Code review

[`claude-review.yml`](.github/workflows/claude-review.yml) asks Claude to review a pull request when it is opened, reopened, or marked ready for review. Every run posts the review's output as one comment, and fails if it cannot. Findings can also appear as inline comments. Later pushes are not reviewed. To request another review, add the `claude-review` label, removing it first if it is already there. Drafts and pull requests from forks and Dependabot are skipped.

The workflow needs the repository secret `CLAUDE_CODE_OAUTH_TOKEN`, which `claude setup-token` generates. Reviews count toward that Claude subscription's usage. [`REVIEW.md`](REVIEW.md) sets what the review looks for, and changes to it apply once they are on `main`.

## Project structure

| Path | Contents |
| --- | --- |
| `src/app.rs`, `src/app/` | The route tree: the router, layouts, pages, and routes. |
| `src/app/*/*.js` | Browser code of single pages, for what Topcoat's runtime does not cover. The server renders the markup and checks every input. |
| `src/features.rs`, `src/features/` | Everything one feature owns, such as its data and business rules. |
| `src/components.rs`, `src/components/` | Shared UI components that belong to no single feature. |
| `src/db.rs` | The database connection. |
| `src/telemetry.rs` | Logging, including the line for every request. |
| `.claude/skills/` | Instructions that Claude Code loads only for the work they cover, such as designing screens. Some come from [the tools themselves](#agent-skills). |
| `scripts/worktree-db.sh` | Gives each git worktree its own PostgreSQL. The `db:*` mise tasks call it. |
| `toasty/` | The database migrations. Commit them with your code. |
| `e2e/` | The end-to-end tests, which are TypeScript and run on Node.js. A package of the pnpm workspace. |
| `package.json`, `pnpm-workspace.yaml`, `pnpm-lock.yaml` | The root of the pnpm workspace, with the packages the build needs. |

Pages in `app` use features and components. A feature can use shared components but never imports from `app`, and shared components never import from a feature.

## Agent skills

Three of the skills in `.claude/skills/` are published by the makers of the tools or, for the web platform, by the Google Chrome team:

- `e2e`, for writing, running, and debugging the end-to-end tests, ships in the `e2e` package. `pnpm install` links it, as `permissions` in [`pnpm-workspace.yaml`](pnpm-workspace.yaml) allows, so it always matches the installed version. The link is not committed, and pnpm maintains the `.gitignore` next to it.
- `modern-web-guidance`, for looking up current HTML, CSS, and browser API practices, ships in the [`modern-web-guidance`](https://github.com/GoogleChrome/modern-web-guidance) package and is linked the same way. Its command searches the guides inside the package, so it works offline:

  ```sh
  mise exec -- pnpm exec modern-web-guidance search "responsive data table"
  mise exec -- pnpm exec modern-web-guidance retrieve responsive-table
  ```

  By default, the command sends Google the search query, the guide IDs, the OS, and the name of the coding agent. [`.mwgrc`](.mwgrc) turns that off for everyone who runs it inside this repository.
- `gh-actions-lock`, for updating `actions.lock` and reading its findings, is a copy pinned to a release. To move it to another release, run this and commit the result:

  ```sh
  gh skill install github/gh-actions-lock gh-actions-lock --agent claude-code --pin v0.5.1 --force
  ```

Two are written for this repository: `screen-design`, for the [design](#design), and `ci-speed`, for finding what makes CI slow. The latter adapts the prompts in GitHub's tutorial [Keep CI fast with a continuous agent loop](https://docs.github.com/en/copilot/tutorials/automate-workflows/speed-up-ci) (CC BY 4.0), whose automations are not available in public repositories.

Claude follows these files as instructions, so read what changed before merging an update to any of them, including a Dependabot update of `e2e` or `modern-web-guidance`.

## End-to-end tests

The tests in `e2e/tests` drive the application in Chromium with [e2e](https://e2e.com). With PostgreSQL running, build the application and run them:

```sh
mise run e2e
```

Each run creates its own database on the server that `DATABASE_URL` names and drops it afterwards, so the tests do not touch your development data. The first run downloads Chromium.

Every test empties its database, so tests cannot share one application. To run several at a time anyway, [`run-all.ts`](e2e/run-all.ts) starts four runs that each take a quarter of the tests and have a database and an application of their own, next to the run with sign-in, and merges their results into one report.

To rerun one test without rebuilding, name its file and line:

```sh
cd e2e
mise exec -- pnpm exec e2e run tests/time.e2e.ts:124
```

Such a run writes its report to `e2e/.e2e/` itself instead of `e2e/.e2e/report/`.

[`e2e.yml`](.github/workflows/e2e.yml) runs the same tests on every pull request and on pushes to `main`, and keeps the report as an artifact. It caches the Topcoat CLI by version, so only a new `topcoat` version in `Cargo.lock` compiles the CLI again.

### Static checks

Three tools check the TypeScript in `e2e/`. They need neither the application nor a database, and [`ci.yml`](.github/workflows/ci.yml) runs them in a job of their own. Run them all, or fix the formatting:

```sh
mise exec -- pnpm --dir e2e run check
mise exec -- pnpm --dir e2e run format
```

- [Oxfmt](https://oxc.rs/docs/guide/usage/formatter) formats the files, configured in [`.oxfmtrc.json`](e2e/.oxfmtrc.json).
- [Oxlint](https://oxc.rs/docs/guide/usage/linter) lints them, configured in [`.oxlintrc.json`](e2e/.oxlintrc.json). Its type-aware rules, such as the one that finds a missing `await`, run on tsrs.
- [tsrs](https://github.com/oxc-project/tsrs), a Rust port of the TypeScript 7 compiler, checks the types with [`tsconfig.json`](e2e/tsconfig.json). It takes the place of `tsc`.

### Results on pull requests

[`e2e.yml`](.github/workflows/e2e.yml) attaches these to every pull request as [pull request artifacts](https://docs.github.com/en/pull-requests/reference/pull-request-artifacts). Later pushes add a version to the same artifact.

- `E2Eレポート`: an HTML page with the result and the steps of every test, also when the run fails. Each failed test shows the screen when it failed. GitHub refuses large pages, so above 1 MB one without images takes its place, or a list of the tests with their results if that is too large as well. The run's `e2e-report` artifact has the full page.
- `画面`: a screenshot of every screen, when the pull request changes the screens (`src/app.rs`, `src/app`, `src/components.rs`, `src/components`, `styles.css`, the root `package.json`, or `tests/screens.e2e.ts`) and the tests pass.

Open the pull request's **Artifacts** tab to see them. The tab is a public preview, so turn on "Pull Request Artifacts" under Feature preview in your GitHub profile menu if it is missing. Pull requests from forks and Dependabot are skipped, because their token cannot publish.

[`screens.e2e.ts`](e2e/tests/screens.e2e.ts) lists the screens and the data they show, except those of signing in, which are in [`tests-entra`](e2e/tests-entra/screens.e2e.ts). Running the tests locally writes the same images to `e2e/.e2e/screens`.

### Failures

When a test fails, start with `e2e/.e2e/report/results/<test>/trace.md`, or open `e2e/.e2e/report/report.html` in a browser. The runs of the full suite share the log of the application, `e2e/.e2e/logs/app.log`.

## Learn more

- [Getting started](https://github.com/tokio-rs/topcoat/blob/main/docs/getting_started.md)
- [Guides](https://github.com/tokio-rs/topcoat/tree/main#learn-topcoat)
