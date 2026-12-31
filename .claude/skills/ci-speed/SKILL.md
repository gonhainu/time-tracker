---
name: ci-speed
description: GitHub ActionsのCIを速くするときの手順と規則。CIやE2Eが遅い、時間がかかる、短縮したいと言われたとき、遅い原因を調べるとき、.github/workflows/の変更で実行時間が変わるときに使う。
---

# CIの短縮

GitHub Docsの[Keep CI fast with a continuous agent loop](https://docs.github.com/en/copilot/tutorials/automate-workflows/speed-up-ci)(CC BY 4.0)のプロンプトを、このリポジトリに合わせて書き直したものである。

CIの時間は、プッシュからすべてのチェックが終わるまでの時間とする。ワークフローは並列に動くので、縮める対象は最も遅いジョブである。最速や最遅の1回ではなく、中央値で比べる。

## 1. 測る

直近の成功した実行を5回以上選び、ジョブと手順ごとの秒数を出す。

```sh
gh run list --workflow e2e.yml --status success --limit 10
gh api "repos/{owner}/{repo}/actions/runs/<実行のID>/jobs" --jq '.jobs[]
  | "\n\(.name) \((.completed_at|fromdate)-(.started_at|fromdate))秒",
    (.steps[] | select(.completed_at) | "\((.completed_at|fromdate)-(.started_at|fromdate))\t\(.name)")'
```

- 遅い手順は `gh run view <実行のID> --log` の時刻で、何を待っているかまで調べる。
- `Cargo.lock` を変えた直後は依存をコンパイルし直すので、ほかの実行と分けて比べる。
- 実行ごとの差が大きい手順は、外部のサーバーからのダウンロードを疑う。

## 2. 1つずつ直す

- 最も長い遅れから、小さく戻しやすい変更で直す。効果を測れるように、関係のない変更を混ぜない。
- テストと検査を減らさない。再試行を増やして失敗を隠さない。
- ワークフローの権限を広げず、シークレットに触れない。
- 数秒の短縮のために、仕組みを複雑にしない。
- CIとE2Eのワークフローは分けたままにし、ビルドするジョブはArmのランナーで動かす。
- 前に試して効果がなかった変更は、新しい根拠がなければ繰り返さない。マージされたPRと閉じたPRを先に検索する。

## 3. 確かめる

- 変更前と同じ条件の実行と比べる。差が小さいときは、2回まで追加で実行する。
- テストの件数が変更前と同じかを確かめる。
- 効果がなければ、変更を取り下げる。
- PRの本文に、変更前後の秒数と実行へのリンクを書く。見込みと実測は分けて書く。
