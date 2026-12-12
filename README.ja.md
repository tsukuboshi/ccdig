# ccdig

[![CI](https://github.com/tsukuboshi/ccdig/actions/workflows/ci.yml/badge.svg)](https://github.com/tsukuboshi/ccdig/actions/workflows/ci.yml)

Claude Code の会話履歴から、必要なログだけを整形・マスクして取り出す
CLI です。
セッションを読み返す、過去のやり取りを探す、LLM や人に渡す、
集計して使い方を振り返る、といった用途に使えます。
期間・プロジェクト・セッション・ブランチ・語句・レコードの種類・ツール・
成否・スキルを組み合わせて必要な部分に絞り込み、`stats` で件数や
トークン数を数えられます。`records`・`sessions`・`stats` は、
端末でもパイプでも既定で加工しやすい JSON Lines を出し、`--format md` を
付けると読みやすい Markdown を出します。`--format html` で、
そのまま人に渡せる 1 枚のページも出せます。
よくある秘密情報は既定でマスクし、メールアドレス・IP アドレス・ユーザー名・
指定した値も追加でマスクできます。

[English](README.md)

## インストール

各[リリース](https://github.com/tsukuboshi/ccdig/releases)に、
Apple silicon の macOS 向けビルド済みバイナリを添付しています。
[tsukuboshi/tap](https://github.com/tsukuboshi/homebrew-tap) の tap から
Homebrew で入れられ、新しいリリースは `brew upgrade ccdig` で入ります。

```sh
brew install tsukuboshi/tap/ccdig
```

Homebrew を使わない場合、次のコマンドは最新のバイナリを、
リリースに載っている SHA-256 と照合した上で `~/.local/bin` に置きます。

```sh
curl -fsSL https://github.com/tsukuboshi/ccdig/releases/latest/download/install.sh | bash
```

ほかのリリースを入れるにはそのタグを渡し、`ccdig` を別のディレクトリに
置くには `CCDIG_INSTALL_DIR` を設定します。
そのディレクトリが `PATH` に入っていなければスクリプトが追加の仕方を示し、
シェルの設定ファイルは書き換えません。
`curl` で取得するので、公証を受けていないバイナリでも macOS に隔離されません。
ブラウザでリリースを取得すると隔離されます。

```sh
curl -fsSL https://github.com/tsukuboshi/ccdig/releases/latest/download/install.sh |
  CCDIG_INSTALL_DIR=~/bin bash -s -- v0.1.2
```

## ユースケース

### セッションを読み返す

トランスクリプトを開かずに、何を頼み、どういう結論になったかを読めます。
`--kind text` はユーザーが打った言葉だけを残し、プラン・ダイアログへの回答・スラッシュコマンドなど、ほかの種類をすべて除きます。
`--superseded false` は送り直した依頼文を最後に送ったものにまとめます。
`--final true` は各ターンの最後の返答、つまりそのターンの結論だけを残し、`--turn` は Markdown と HTML の見出しに出る番号でターンを絞ります。
`--message-chars` で切った本文は、文字の範囲を指定して続きから読めます。

```sh
# セッションでユーザーが打った依頼文だけを、1 件 300 字で、
# 送り直したものは最後の 1 件だけ残して読む
ccdig records --session 1a2b --type prompt --kind text --superseded false --message-chars 300

# セッションの経緯を、依頼文と各ターンの最後の返答で読む
ccdig records --session 1a2b --type prompt,reply --final true --format md

# ターン 76 と 95 の結論だけを読む
ccdig records --session 1a2b --turn 76,95 --type reply --final true --format md

# セッションの返答を 1500 字ずつに切り詰めて読む。Markdown は繰り返すキーを
# レコードごとには書かないので、--fields は要らない
ccdig records --session 1a2b --type reply --message-chars 1500 --format md

# 切れたところから続きを読む
ccdig records --session 1a2b --turn 76 --type reply --message-chars 1501-3000 --format md

# 別セッションの続きをする。何を頼んだか（送り直したものは最後の 1 件）と、
# 各ターンの結論を読む
ccdig records --session 1a2b --type prompt,reply --final true --superseded false --format md

# 毎回付ける指定は shell の関数にまとめる。使うときは ccread --session 1a2b
ccread() { ccdig records --type reply --message-chars 1500 --format md "$@"; }
```

### 過去のセッションを探す

Claude Code の中から ccdig を呼ぶと、ほかのセッションで決めたことや試したことを探せます。
いま動いているセッションは `current` で除け、どのセッションでも同じキーを省いて本文を切り詰めれば、結果を読むトークンも抑えられます。
`--igrep` は大文字と小文字を区別せず、`--grep` は区別し、先頭に `!` を付けたパターンは一致したレコードを除きます。
まず `sessions` でよく一致したセッションに当たりを付け、`records --around-records` で一致の前後を読むと、
そのときの依頼と返答を流れごと追えます。
`--started-since` と `--started-until` で 1 週間に始めたセッションを最初の依頼文付きで一覧でき、`--project .` で今のディレクトリのものに絞れます。

ファイルの編集や書き込みをパスで検索すると、そのファイルを変えたセッションと時刻が分かり、
いつの、どの依頼による変更だったかを後から確かめられます。

```sh
# 依頼文で "deploy" に最も多く触れたセッションを、最初に一致した行付きで出す。
# 返答で引用しただけのセッションは後に回る
ccdig sessions --session '!current' --igrep deploy --sort prompt-matches \
  --fields '!usage' --limit 10

# "deploy" に触れたセッションを細い表で出す。--fields で選んだ列だけにし、
# 繰り返すプロジェクトやディレクトリの列を省く
ccdig sessions --igrep deploy --fields session,match_counts,first_match,session_titles \
  --format md

# ~/work/blog から ~/src/blog へのように移動したリポジトリのセッションを、
# ディレクトリ名に共通する部分で、移動前と移動後の両方から出す
ccdig sessions --project blog --format md

# "deploy" と "rollback" の両方に、どこかのレコードで触れたセッションを出す
ccdig sessions --igrep deploy --igrep rollback --grep-mode all --format md

# "box" に単語として触れたセッションを出す（"inbox" や "sandbox" は含めない）
ccdig sessions --igrep '\bbox\b' --format md

# 今のディレクトリで 1 週間に始めたセッションを、最初の依頼文の貼り付けを
# 縮めずに出す
ccdig sessions --project . --started-since 2026-10-05 --started-until 2026-10-11 \
  --keep-pastes --format md

# 当たりを付けたセッションで、一致したレコードと前後 2 件を読む
ccdig records --session b799 --igrep deploy --around-records 2 --format md

# 最後の返答が deploy に触れたターンと、その前後 1 ターンを読む
ccdig records --session b799 --type prompt,reply --final true --igrep deploy \
  --around-turns 1 --format md

# 長い返答は、一致した行と前後 1 行だけを読む
ccdig records --type reply --igrep deploy --around-lines 1 --format md

# ほかのセッションの依頼文・返答・ツールの呼び出しから deploy に触れたものを、
# 大文字の WIP を含むものを除いて 20 件まで検索する
ccdig records --session '!current' --type prompt,reply,call --igrep deploy \
  --grep '!WIP' --format md --limit 20

# 同じ検索を JSON Lines で、同じキーを省き、
# 本文とツールの入出力を切り詰めて出す
ccdig records --session '!current' --type prompt,reply,call --igrep deploy \
  --message-chars 500 --tool-chars 200 \
  --fields '!agent,!session_title,!project,!cwd,!branch'

# セッションを依頼文と最後の返答で、本文 20000 文字までに収めて読み、
# 収まらなかったレコードの件数を stderr で知る
ccdig records --session b799 --type prompt,reply --final true --max-chars 20000

# src/main.rs を変えた呼び出しを、セッションと時刻とツールだけで出す
ccdig records --touched src/main.rs --fields session,timestamp,tool

# src/cli を編集・書き込みしたセッションを、名指ししただけの Bash コマンドを
# 除いて出す
ccdig sessions --touched src/cli --touched-tool Edit,Write --format md
```

### LLM に文脈を渡す

`digest` は、選んだセッションの依頼文を、大きさの上限付きの Markdown にまとめます。
ログ全体を渡さずに、過去のセッションで何を頼んだかを LLM に渡せるので、前のセッションの続きを新しいセッションで始めるときや、1 週間の依頼文から週報の下書きを作らせるときに使えます（`digest` は既定の `--superseded false` で、送り直す前の依頼文を除きます）。
セッションがどういう結論になったかを渡すときは、各ターンの最後の返答を切り詰めて渡します。

```sh
# セッションで頼んだことを 4000 字までにまとめ、
# その続きを新しいセッションで始める
ccdig digest --session 1a2b --max-session-chars 4000

# 1 週間分の依頼文を、送り直す前のものを除き、
# 1 件 300 字・1 セッション 2000 字までの週報の材料にまとめる
ccdig digest --since 2026-10-05 --until 2026-10-11 \
  --message-chars 300 --max-session-chars 2000

# 今のディレクトリのほかのセッションの結論を、1 件 800 字で
# Claude に作業前に読ませる
ccdig records --project . --session '!current' --type reply --final true \
  --message-chars 800 --format md
```

### ログを人に共有する

1 セッションを会話の流れのまま Markdown にし、秘密情報を既定でマスクして渡せます。
顧客名やリポジトリ名もファイルに書いておけば `［repo1］` のような表記に置き換わり、
`--mask-report` で何をいくつマスクしたかを渡す前に確かめられるので、社外や別チームに見せるログもそのまま作れます。
`--no-mask` は書かれたままのログを、`--reveal-masked` はマスクした値を 1 つずつ出すので、マスクで何が隠れたかを手元の端末で見比べられます。どちらの出力も人に渡さず、トランスクリプトに残る Claude Code の中では実行しないでください。
PR のレビュアーにはブランチで絞った依頼文のダイジェストを作業の経緯として添えられ、別のタイムゾーンの相手には `--tz` で時刻を現地の表記にそろえて渡せます。

`records --format html` は、同じレコードを 1 枚のページにし、ツール呼び出しをツール名・何をしたか・成否の 1 行に折りたたみます。
スクリプトを動かさず外部から何も読み込まないページなので、作業の経緯として PR に添える、エージェントが何を実行して何を変えたかの記録として顧客に渡す、PDF にして報告書に添付する、うまくいったセッションを事例として共有する、といった使い方ができます。
顧客に渡す前に、`--turn` で共有するターンに絞り、`--fields '!result'` で呼び出しの結果を、`--no-preview` で質問のプレビューを除き、ファイルに並べた名前が残っていれば `--forbid` で止めます。
`--lang ja` を付けると、見出しやラベルが日本語になります。
何が出るか、外に出す前に何を確かめるかは [HTML](GUIDE.ja.md#html) を参照してください。

```sh
# 1 セッションを、メールアドレス・IP アドレス・ユーザー名・ファイルに書いた値もマスクして出す
ccdig records --session 1a2b --format md --mask email,ip,user \
  --mask-values @secrets.json --mask-report text

# 同じセッションをマスクせずに出し、マスクの効き方を手元で確かめる
# （この出力は人に渡さない）
ccdig records --session 1a2b --format md --no-mask

# git のメールアドレスも含め、マスクした値を stderr にだけ出す。
# Claude Code の中ではなく手元の端末で実行し、人に渡さない
ccdig records --session 1a2b --mask git-email --reveal-masked > /dev/null

# ブランチ feature/login での依頼文を、PR に添えるダイジェストにする
ccdig digest --branch feature/login

# 米国西海岸のメンバーに渡すログを、現地時刻で出す
ccdig records --session 1a2b --format md --tz America/Los_Angeles

# 顧客向けに、ターン 1〜3 と 7 を、呼び出しの結果と質問のプレビューを除いて出し、
# ファイルに並べた名前がページに残っていれば
# 書き出す前に止める
ccdig records --session 1a2b --turn 1-3,7 --type prompt,reply,call --fields '!result' \
  --no-preview --forbid @do-not-share.txt --format html --mask-report text > session.html

# 顧客向けに、エージェントが実行したシェルのコマンドを、入出力を 2000 字で切り、
# 見出しやラベルを日本語にして出す
ccdig records --session 1a2b --tool Bash --tool-chars 2000 --lang ja \
  --format html --mask-report text > commands.html
```

### 利用量を集計する

プロジェクト・月・スキルごとに、件数・セッション数・トークン数を集計できます。
案件ごとの AI の利用量を把握したり、よく使うスキルを見つけたりするのに使えます。
`--time-format unix` を付けると時刻を jq で引き算できる秒で出すので、セッションごとの所要時間なども計算できます。
`--root` を付けると、別のマシンから写したものなど、ほかの場所にあるトランスクリプトを集計できます。
スクリプトから使うときは、`--format json` で実行時の期間とマスクを件数と一緒に書き出し、
`--on-skip fail` で読めない行があれば終了ステータス 4 にすると、読めなかった分が利用の少ない月に紛れません。
リダイレクトは先に既存のファイルを空にするので、新しいファイルに書き、ccdig が成功したときだけ古いファイルに上書きします。

```sh
# プロジェクトごと・月ごとの件数とトークン数
ccdig stats --by project,month --since 2026-10-01 --until 2026-10-31

# 今のディレクトリのプロジェクトの利用量を月ごとに追う
ccdig stats --project . --by month

# スキルごとの出力トークン数を、多い順に出す
ccdig stats --by skill --type reply,call --since 2026-10-01 --sort output-tokens

# 1 か月分のセッションの所要時間（分）を、秒で出した時刻から計算する
ccdig sessions --since 2026-10-01 --until 2026-10-31 --time-format unix \
  --fields session_titles,started_at,ended_at |
  jq '{title: .session_titles[-1], minutes: ((.ended_at - .started_at) / 60 | floor)}'

# 写したトランスクリプトの 1 か月分を、スクリプト向けに JSON で集計する
ccdig stats --by project,month --since 2026-10-01 --until 2026-10-31 \
  --root ~/backup/claude/projects --format json --on-skip fail > usage.json.new &&
  mv usage.json.new usage.json
```

### Claude Code の使い方を見直す

権限ルールで止まった呼び出しや、自分で断った呼び出しをツールごとに、よく実行した Bash のコマンドを `git diff` のような先頭の部分ごとに数えられます。
`settings.json` の allow / deny を調整するときの材料になります。
失敗した呼び出しもサブエージェントの分まで拾えるので繰り返し失敗しているコマンドが見つかり、
スキルで絞ればそのスキルの手順のどこで失敗しているかも分かります。
`--by subagent_type` は、`Explore` などのサブエージェントを種類ごとに数えます。

プランの差し戻しや出し直しが多いセッションは、最初の依頼で条件が足りていなかった印です。
プランへの応答は、差し戻したときに打ったコメントも含めて `kind` が `plan` の依頼文として残るので、
後から足した条件をそのまま読めます。

```sh
# 権限ルールで止まった呼び出しを、ツールごとに数える
ccdig stats --denial permission-rule --by tool --since 2026-10-05 --until 2026-10-11

# よく実行した Bash のコマンドを先頭の部分ごとに数え、permissions.allow の候補にする
ccdig stats --by command --type call --tool Bash --since 2026-10-05 --until 2026-10-11

# 自分で断った呼び出し
ccdig records --denial user-rejected --format md

# 失敗した Bash の呼び出しを、サブエージェントも含めて出す
ccdig records --type result --tool Bash --status error --subagents --format md

# スキル weekly-report の実行中に失敗した呼び出し
ccdig records --type result --skill weekly-report --status error --format md

# サブエージェントの種類ごとの件数とトークン数
ccdig stats --by subagent_type --subagents --since 2026-10-01

# プランの承認を 2 回以上求めたセッション
ccdig stats --by session --type call --tool ExitPlanMode --min-count 2

# 差し戻したプランと、そのとき打ったコメント
ccdig records --kind plan --fields session_title,approved,text | jq 'select(.approved | not)'
```

## リファレンス

| コマンド | 出すもの |
| --- | --- |
| [`records`](GUIDE.ja.md#records) | 依頼文・返答・ツールの呼び出し・ツールの結果・要約・思考ブロック 1 件につき 1 レコード。書かれた順に並ぶ |
| [`sessions`](GUIDE.ja.md#sessions) | 選ばれた依頼文を含むセッション 1 つにつき 1 レコード |
| [`stats`](GUIDE.ja.md#stats) | レコードを `--by` のキーでまとめたグループ 1 つにつき 1 レコード |
| [`digest`](GUIDE.ja.md#digest) | サイズ上限付きの、依頼文の Markdown ダイジェスト |
| [`version`](GUIDE.ja.md#version) | インストールされているバージョン |

各コマンドとそのオプション、どのコマンドにも使える共通オプション、
出力の形式とキー、会話履歴から読むもの、値のマスクの仕組みは
[GUIDE.ja.md](GUIDE.ja.md) で説明しています。

## 対象範囲

- Claude Code のみ。

## 困ったときは

<https://github.com/tsukuboshi/ccdig/issues> に Issue を作成してください。
実際の会話履歴は決して添付せず、合成した行で問題を再現してください。
脆弱性の報告は [SECURITY.md](SECURITY.md) を参照してください。

## 開発への参加

[CONTRIBUTING.md](CONTRIBUTING.md) を参照してください。

## メンテナー

[@tsukuboshi](https://github.com/tsukuboshi)

## ライセンス

[MIT](LICENSE)
