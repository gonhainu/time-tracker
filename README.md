# time-tracker

A [Topcoat](https://github.com/tokio-rs/topcoat) application.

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

Create the database tables by applying the migrations:

```sh
mise exec -- cargo run -- toasty migration apply
```

After changing a model, generate a migration and apply it:

```sh
mise exec -- cargo run -- toasty migration generate
mise exec -- cargo run -- toasty migration apply
```

Start the development server, which rebuilds the application when you edit its source:

```sh
mise exec -- topcoat dev
```

Then open <http://127.0.0.1:3000>.

## Continuous integration

[`ci.yml`](.github/workflows/ci.yml) runs on every pull request and on pushes to `main`. It checks formatting, Clippy warnings, and tests, applies the migrations to an empty PostgreSQL 18 database, and fails if a model changed without a migration. It also checks [`actions.lock`](.github/workflows/actions.lock), described below. Run the first three locally before pushing:

```sh
mise exec -- cargo fmt --check
mise exec -- cargo clippy --locked --all-targets -- -D warnings
mise exec -- cargo test --locked
```

`actions.lock` pins every action the workflows use to a commit. Do not edit it by hand. After adding a workflow or changing a `uses:`, regenerate it with [gh-actions-lock](https://github.com/github/gh-actions-lock) and commit the result:

```sh
gh extension install github/gh-actions-lock
gh actions-lock
```

## Code review

[`claude-review.yml`](.github/workflows/claude-review.yml) asks Claude to review a pull request when it is opened, reopened, or marked ready for review. Later pushes are not reviewed. To request another review, add the `claude-review` label, removing it first if it is already there. Drafts and pull requests from forks and Dependabot are skipped.

The workflow needs the repository secret `CLAUDE_CODE_OAUTH_TOKEN`, which `claude setup-token` generates. Reviews count toward that Claude subscription's usage. [`REVIEW.md`](REVIEW.md) sets what the review looks for, and changes to it apply once they are on `main`.

## Project structure

| Path | Contents |
| --- | --- |
| `src/app.rs`, `src/app/` | The route tree: the router, layouts, pages, and routes. |
| `src/features.rs`, `src/features/` | Everything one feature owns, such as its data and business rules. |
| `src/components.rs`, `src/components/` | Shared UI components that belong to no single feature. |
| `src/db.rs` | The database connection. |
| `toasty/` | The database migrations. Commit them with your code. |

Pages in `app` use features and components. A feature can use shared components but never imports from `app`, and shared components never import from a feature.

## Learn more

- [Getting started](https://github.com/tokio-rs/topcoat/blob/main/docs/getting_started.md)
- [Guides](https://github.com/tokio-rs/topcoat/tree/main#learn-topcoat)
