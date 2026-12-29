# CLAUDE.md

個人の工数をプロダクトとプロジェクト別に記録するアプリのプロトタイプである。Rust(Topcoat、Toasty)とPostgreSQLで作る。画面、環境構築、CI、ディレクトリ構成は [README.md](README.md) に書いてあり、ここには繰り返さない。

## 進め方

- 機能の実装は、ゴールと要件を定義してから始める。定まっていなければ、コードを書かずに、決めるべき点を挙げて確認する。

## 設計の前提

- ROIの計算はアプリに入れない。外部で計算できる分解能と属性を記録することが、このアプリの役割である。
- 階層はプロダクト、プロジェクトの順で、工数はプロジェクトに対して個人単位で記録する。
- 資産計上の区分はプロジェクトの属性であり、期間ごとには持たない。`capitalized` の `None` は「未判定」で、「対象外」とは区別する。
- 工数は本人が入力し、権限を持つ人は代理で入力できる。権限は画面の表示だけに頼らず、サーバー側の処理でも確かめる。
- 現段階では認証を作らない。操作中のユーザーは `src/features/current_user.rs` から受け取り、Cookieを他の場所で直接読まない。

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
- 画面を足したとき、または画面に新しい状態を加えたときは、`e2e/tests/screens.e2e.ts` の一覧に足す。画面を変えるPRには、CIがこの一覧のスクリーンショットをPRのArtifactsタブに添付する。
- 画面の文言は日本語、コードのコメントとREADMEは英語で書く。

## 画面のデザイン

画面や部品を作る、または変えるときは、毎回、先にデジタル庁デザインシステム(DADS)の公式リポジトリを読む。記憶や既存の画面だけを根拠にしない。

```sh
git clone --depth 1 https://github.com/digital-go-jp/design-system-example-components-html <リポジトリの外の作業用ディレクトリ>
```

- `.agents/skills/develop-component/SKILL.md` のCSSの規則(フォーカス、ホバー、エラー、無効、強制カラー)に従う。DADS自体を開発する人向けなので、`dads-` のクラス名、`@layer` の禁止、Storybook、テストの規則は適用しない。
- 大きさ、色、状態は `src/components/<部品>/` のCSSで、使い方は同じ場所の `.md` で確かめる。部品のCSSは複製せず、Tailwindのクラスで書く。
- スタイルは、公式のTailwind CSS v4テーマ `@digital-go-jp/tailwind-theme-plugin` を土台にする。pnpmで入れ、リポジトリに複製しない。文字、角丸、影はテーマのクラス(`text-std-16N-170`、`rounded-8`、`shadow-1`)を直接使い、色は `styles.css` で決めた役割(`primary`、`border` など)で指定する。
- 参考にするのであって、全面準拠はしない。従わない点は、理由をPRの本文に書く。
- デジタル庁のロゴとイラストは使わず、行政のサイトと誤認される見せ方をしない。
- 読めなかったときは、推測で進めず、そのことをPRの本文に書く。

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
- ワークフローの `uses:` は完全なタグで書く。変えたときは `gh actions-lock` で `.github/workflows/actions.lock` を作り直す。手では編集しない。

## レビュー

PRのレビューの観点は [REVIEW.md](REVIEW.md) にある。規則を変えるときは、このファイルと食い違わないようにする。
