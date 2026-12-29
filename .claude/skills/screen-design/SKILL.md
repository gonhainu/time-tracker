---
name: screen-design
description: デジタル庁デザインシステム(DADS)を参考に、画面や部品を作るときの手順と規則。画面、部品、見た目、Tailwindのクラス、styles.cssを作る、または変えるときは、小さな変更でも、コードを書く前に毎回使う。src/app/やsrc/components/の表示を変えるときも含む。
---

# 画面のデザイン

画面や部品を作る、または変えるときは、毎回、先にデジタル庁デザインシステム(DADS)の公式リポジトリを読む。記憶や既存の画面だけを根拠にしない。

```sh
git clone --depth 1 https://github.com/digital-go-jp/design-system-example-components-html <リポジトリの外の作業用ディレクトリ>
```

- `.agents/skills/develop-component/SKILL.md` のCSSの規則(フォーカス、ホバー、エラー、無効、強制カラー)に従う。DADS自体を開発する人向けなので、`dads-` のクラス名、`@layer` の禁止、Storybook、テストの規則は適用しない。
- 大きさ、色、状態は `src/components/<部品>/` のCSSで、使い方は同じ場所の `.md` で確かめる。部品のCSSは複製せず、Tailwindのクラスで書く。
- スタイルは、公式のTailwind CSS v4テーマ `@digital-go-jp/tailwind-theme-plugin` を土台にする。pnpmで入れ、リポジトリに複製しない。文字、角丸、影はテーマのクラス(`text-std-16N-170`、`rounded-8`、`shadow-1`)を直接使い、色は `styles.css` で決めた役割(`primary`、`border` など)で指定する。
- 参考にするのであって、全面準拠はしない。従わない点は、理由をPRの本文に書く。
- デジタル庁のロゴとイラストは使わず、行政のサイトと誤認される見せ方をしない。
- HTMLの要素、ブラウザーのAPI、アクセシビリティの実装は、`modern-web-guidance` スキルの指針でも確かめる。大きさ、色、余白、状態の見た目が指針とDADSで食い違うときは、DADSに従う。
- 読めなかったときは、推測で進めず、そのことをPRの本文に書く。
