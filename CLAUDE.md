# CLAUDE.md

個人の工数をプロダクトとプロジェクト別に記録するアプリのプロトタイプである。Rust(Topcoat、Toasty)とPostgreSQLで作る。画面、環境構築、CI、ディレクトリ構成は [README.md](README.md) に書いてあり、ここには繰り返さない。

## 進め方

- 機能の実装は、ゴールと要件を定義してから始める。定まっていなければ、コードを書かずに、決めるべき点を挙げて確認する。

## 設計の前提

- ROIの計算はアプリに入れない。外部で計算できる分解能と属性を記録することが、このアプリの役割である。
- 階層はプロダクト、プロジェクトの順で、工数はプロジェクトに対して個人単位で記録する。
- 資産計上の区分はプロジェクトの属性であり、期間ごとには持たない。`capitalized` の `None` は「未判定」で、「対象外」とは区別する。
- 工数は本人が入力し、権限を持つ人は代理で入力できる。権限は画面の表示だけに頼らず、サーバー側の処理でも確かめる。
- 認証はEntra IDのサインインだけで、`ENTRA_*` を設定した環境で働く。設定がなければ、誰でもユーザーを選べる。IDとシークレットは `.env` に置き、コミット、PR、ログに載せない。
- 操作中のユーザーは `src/features/current_user.rs` から受け取り、Cookieを他の場所で直接読まない。サインインするか選ぶまでは、`src/app.rs` のレイヤーが `/login`、`/auth/`、アセット以外のすべてのリクエストを止める。

## コマンド

`mise exec --` は `.env` の `DATABASE_URL` を読み込むために付ける。環境変数が設定済みなら省ける。

```sh
mise exec -- pnpm install                                 # ビルドに要るテーマなどを入れる
mise run db:up                                            # PostgreSQLを起動する
mise run db:destroy                                       # worktreeのPostgreSQLをデータごと消す
mise exec -- topcoat dev                                  # 開発サーバーを起動する
mise exec -- cargo fmt --check
mise exec -- cargo clippy --locked --all-targets -- -D warnings
mise exec -- cargo nextest run --locked
mise exec -- cargo nextest run --locked times_parse       # 名前で絞って実行する
mise exec -- cargo run -- toasty migration generate       # モデルの変更から移行を作る
mise exec -- cargo run -- toasty migration apply
mise run e2e                                              # ビルドしてE2Eテストを実行する
mise exec -- pnpm --dir e2e run check                     # e2e/のTypeScriptの整形、lint、型を検査する
mise exec -- pnpm --dir e2e run format                    # e2e/を整形する
```

プッシュの前に、fmt、clippy、testを通す。`e2e/` を変えたときは、`e2e/` の `check` も通す。

git worktreeでは、最初に `mise run db:up` を実行する。専用のデータベースとポートを書いた `.env` が作られるので、元のフォルダの `.env` はコピーしない。worktreeを消す前に `mise run db:destroy` を実行する。Composeを直接呼ばず、`db:*` のタスクを使う。

## コードの規則

- 業務ルールとデータの操作は `src/features/` に、画面は `src/app/` に置く。`features` は `app` を参照せず、`components` は `features` を参照しない。
- 利用者の入力の誤りは `Result<Result<(), String>>` の内側の `Err` に日本語の文で返す。外側の `Err` は、データベースの失敗など利用者が直せないものに使う。
- 時間は分単位の整数で持つ。小数の時間では保存しない。
- 「今日」は `time_entry::today()` で求める。サーバーのタイムゾーンに依存させない。
- 画面を足したとき、または画面に新しい状態を加えたときは、`e2e/tests/screens.e2e.ts` の一覧に足す(サインインの画面は `e2e/tests-entra/screens.e2e.ts`)。画面を変えるPRには、CIがこの一覧のスクリーンショットをPRのArtifactsタブに添付する。
- Topcoatのランタイムで書けない画面の動きは、`src/app/<画面>/` のJavaScriptに書く。入力の検査はサーバーで行い、JavaScriptだけに頼らない。
- 画面の文言は日本語、コードのコメントとREADMEは英語で書く。

## 画面のデザイン

画面や部品を作る、または変えるときは、小さな変更でも、コードを書く前に毎回 `screen-design` スキルを使う。デジタル庁デザインシステム(DADS)の公式リポジトリを読む手順と、守る規則は [SKILL.md](.claude/skills/screen-design/SKILL.md) にある。

## マイグレーション

- `main` に入った移行は書き換えず、新しい移行を足す。
- Toastyは外部キー制約を生成しない。関連を足したときは、生成されたSQLの末尾に手で書く。作り直すと消えるため、付け直す。
- `toasty/` の `history.toml` と `snapshots/` は手で編集せず、SQLと一緒にコミットする。

## 依存関係とワークフロー

- Nodeのパッケージ管理はpnpmを使い、npmは使わない。リポジトリ全体が1つのpnpm workspaceで、画面のビルドに要るものはルートの、テストに要るものは `e2e/` の `package.json` に書く。`pnpm-lock.yaml` はルートだけに置く。
- `package.json` の依存は、`^7.1.2` ではなく `7.1.2` のように完全なバージョンで書く。
- `e2e/` のTypeScriptは、oxfmtで整形し、oxlintでlintし、tsrsで型を検査する。`tsc`(`typescript` パッケージ)は使わない。oxlintの型を使う規則もtsrsで動く。
- Rustのテストは `cargo test` ではなくcargo-nextestで実行する。`mise.toml` の版を変えたときは、`ci.yml` のチェックサムも変える。
- `toasty` と `toasty-cli` は同じバージョンにそろえる。
- CIを速くするときや、CIが遅い原因を調べるときは、`ci-speed` スキルを使う。
- ワークフローの `uses:` は完全なタグで書く。変えたときは `gh actions-lock` で `.github/workflows/actions.lock` を作り直す。手では編集しない。

## 外部のスキル

- 使っているツールの提供元が公式に配布するスキルだけを入れる。スキルはClaudeへの指示になるので、入れるときと版を上げるときは、全文(更新では差分)を読む。
- `e2e` と `modern-web-guidance` は、`pnpm install` がインストール済みのパッケージからリンクする。`gh-actions-lock` は版を固定した複製で、手で編集しない。入れ方と更新の方法は [README.md](README.md#agent-skills) にある。
- スキルの手順がこのファイルと食い違うときは、このファイルに従う。`e2e` スキルの `npx e2e` は、`e2e/` で `mise exec -- pnpm exec e2e` と読み替える。モデルを設定していないので、`agent.*` は使わない。
- `modern-web-guidance` スキルの `npx -y modern-web-guidance@latest` は、リポジトリの中で `mise exec -- pnpm exec modern-web-guidance` と読み替える。使うのは `search`、`list`、`retrieve` だけにする。`install` と `update` は版を固定せずに取得し、`legacy-scan` はRustで書いた画面を読めない。
- `modern-web-guidance` の指針は参考情報として扱う。見た目は `screen-design` スキルとDADSを優先し、指針はHTMLの要素、ブラウザーのAPI、アクセシビリティの実装に使う。例にあるCDNのスクリプトやpolyfillは、そのまま入れない。
- `modern-web-guidance` の版を上げるときは、`SKILL.md` とCLIの差分を読む。指針は量が多いので、差分に外部のURL、コマンド、Claudeへの指示が増えていないかを検索で確かめる。

## レビュー

PRのレビューの観点は [REVIEW.md](REVIEW.md) にある。規則を変えるときは、このファイルと食い違わないようにする。
