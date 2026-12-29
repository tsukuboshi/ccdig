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
付けるとエージェントや自分が読む Markdown を出します。人に渡すときは
`--format html` で 1 枚のページにします。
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
  CCDIG_INSTALL_DIR=~/bin bash -s -- v0.1.5
```

## ユースケース

### セッションを読み返す

トランスクリプトを開かずに、セッションで何を頼み、どういう結論になったかを読めます。
依頼文と各ターンの最後の返答だけを並べれば、長いセッションでも経緯を追えます。
長い本文は切り詰めて読み、気になったところだけ続きを読めます。

```sh
# ユーザーが打った依頼文だけを、1 件 300 字で読む
# --kind text: ユーザーが打った文だけを残し、コマンド・回答・プラン・
# 却下は除く
# --superseded false: 送り直した依頼文は最後に送ったものだけ残す
ccdig records --session 1a2b --type prompt --kind text --superseded false --message-chars 300

# セッションの経緯を、依頼文と各ターンの結論で読む
# --final true: 各ターンの最後の返答（そのターンの結論）だけを残す
ccdig records --session 1a2b --type prompt,reply --final true --format md

# ターン 76 と 95 の結論だけを読む
# --turn: Markdown と HTML の見出しに出るターン番号で絞る
ccdig records --session 1a2b --turn 76,95 --type reply --final true --format md

# 返答を 1500 字ずつに切り詰めて読む
ccdig records --session 1a2b --type reply --message-chars 1500 --format md

# 切れたところから続きを読む
# --message-chars FROM-TO: 切り詰めた本文の末尾に出る範囲を渡す
ccdig records --session 1a2b --turn 76 --type reply --message-chars 1501-3000 --format md

# JSON や Markdown に書かれた時刻の記録から先を読む
# --since: オフセット付きの時刻を書かれたまま渡す。--tz に関わらずその瞬間を指す
ccdig records --session 1a2b --since 2026-10-15T09:01:00+09:00 --type prompt,reply --format md

# 別のセッションの続きを始める前に、何を頼み、
# 各ターンでどうなったかを読む
ccdig records --session 1a2b --type prompt,reply --final true --superseded false --format md

# 毎回付けるオプションは shell の関数にまとめる
# 使うときは ccread --session 1a2b
ccread() { ccdig records --type reply --message-chars 1500 --format md "$@"; }
```

### 過去のセッションを探す

過去のセッションで何を決めたか、何を試したかを探せます。
まず `sessions` で語句によく一致したセッションに当たりを付け、`records` で一致の前後を読むと、そのときの依頼と返答を流れごと追えます。
Claude Code の中から実行すれば、Claude 自身にほかのセッションを探させることもできます。そのときは今のセッションを除き、出力を小さくして読むトークンを抑えます。
ファイルのパスで探せば、そのファイルを変えたセッションと時刻が分かり、どの依頼による変更だったかを後から確かめられます。

```sh
# 依頼文で "deploy" に最も多く触れたセッションを、最初に一致した行付きで出す
# --session '!current': 今動いているセッションを除く
# --sort prompt-matches: 返答で引用しただけのセッションを後に回す
ccdig sessions --session '!current' --igrep deploy --sort prompt-matches \
  --fields '!usage' --limit 10

# 見つけたセッションの場所を出す: フルの ID、開始したディレクトリ、
# transcript のパス、再開するコマンド
# （Markdown の Session 列は ID の先頭 8 文字）
ccdig sessions --session b799 --format json --fields session,cwd,file,resume_command

# "deploy" に触れたセッションを、細い表で出す
# --fields: 選んだ列だけにし、どのセッションでも同じになる列を省く
ccdig sessions --igrep deploy --fields session,match_counts,first_match,session_titles \
  --format md

# 移動したリポジトリのセッションを、移動前と移動後の両方から出す
# --project: ~/work/blog と ~/src/blog の blog のように、
# ディレクトリ名の一部で選ぶ
ccdig sessions --project blog --format md

# 名前と、それが置き換えた前の名前のどちらかに触れたセッションを 1 回で探す
# （--igrep old-name --igrep new-name でも同じセッションが出る）
ccdig sessions --session '!current' --igrep 'old-name|new-name' --sort prompt-matches \
  --format md

# "deploy" と "rollback" の両方に触れたセッションを出す
# --grep-mode all: どのパターンにも、どこかのレコードで一致したものに絞る
ccdig sessions --igrep deploy --igrep rollback --grep-mode all --format md

# "box" に単語として触れたセッションを出す（"inbox" や "sandbox" は含めない）
ccdig sessions --igrep '\bbox\b' --format md

# 今のディレクトリで 1 週間に始めたセッションを、
# 最初の依頼文付きで出す
# --keep-pastes: 最初の依頼文の貼り付けを縮めずに出す
ccdig sessions --project . --started-since 2026-10-05 --started-until 2026-10-11 \
  --keep-pastes --format md

# 当たりを付けたセッションで、一致したレコードと前後 2 件を読む
ccdig records --session b799 --igrep deploy --around-records 2 --format md

# 最後の返答が "deploy" に触れたターンと、その前後 1 ターンを読む
ccdig records --session b799 --type prompt,reply --final true --igrep deploy \
  --around-turns 1 --format md

# 長い返答は、一致した行と前後 1 行だけを読む
ccdig records --type reply --igrep deploy --around-lines 1 --format md

# ほかのセッションの依頼文・返答・ツールの呼び出しから、
# "deploy" に触れたものを 20 件まで探す
# --grep '!WIP': 大文字の "WIP" を含むものを除く
# （--igrep は大文字と小文字を区別しない）
ccdig records --session '!current' --type prompt,reply,call --igrep deploy \
  --grep '!WIP' --format md --limit 20

# 同じ検索を JSON Lines で、Claude が読むために小さく出す
# --message-chars, --tool-chars: 本文とツールの入出力を切り詰める
# --fields: どのレコードでも同じになるキーを省く
ccdig records --session '!current' --type prompt,reply,call --igrep deploy \
  --message-chars 500 --tool-chars 200 \
  --fields '!agent,!session_title,!project,!project_name,!cwd,!branch'

# セッションを依頼文と最後の返答で読む
# --max-chars: 本文を 20000 字までに収め、
# 収まらなかった件数と、続きを読む --since を stderr に出す
ccdig records --session b799 --type prompt,reply --final true --max-chars 20000

# "deploy" に触れた行を 1 行ずつ並べ、たくさんの一致をざっと見る
# --format lines: 一致した行を、時刻・セッション・種類の後に 1 行ずつ出す
ccdig records --type prompt,reply,call --igrep deploy --format lines

# 同じ一致行を件数付きでまとめる
# --fields type: 各行の前を種類だけにして、uniq -c で同じ行を数える
ccdig records --type prompt,reply,call,result --igrep deploy --format lines --fields type | sort | uniq -c | sort -rn

# src/main.rs を変えた呼び出しを、セッションと時刻とツールだけで出す
ccdig records --touched src/main.rs --fields session,timestamp,tool

# src の下の Rust ファイルを、深さを問わず変えた呼び出し
# --touched 'src/**/*.rs': * はパスの要素の中、** は要素をまたいで一致する
ccdig records --touched 'src/**/*.rs' --fields session,timestamp,tool

# src/cli を編集・書き込みしたセッションを出す
# --touched-tool: パスを名指ししただけの Bash コマンドを除く
ccdig sessions --touched src/cli --touched-tool Edit,Write --format md
```

### LLM に文脈を渡す

`digest` は、選んだセッションの依頼文を、大きさの上限付きの Markdown にまとめます。
ログ全体ではなく何を頼んだかだけを LLM に渡せるので、前のセッションの続きを新しいセッションで始めるときや、1 週間の依頼文から週報の下書きを作らせるときに使えます。
どういう結論になったかを渡すときは、各ターンの最後の返答を切り詰めて渡します。

```sh
# セッションで頼んだことを 4000 字までにまとめ、
# その続きを新しいセッションで始める
# digest は、送り直す前の依頼文を既定で除く
ccdig digest --session 1a2b --max-session-chars 4000

# 1 週間分の依頼文を、週報の材料にまとめる
# --message-chars, --max-session-chars: 1 件 300 字・1 セッション 2000 字まで
ccdig digest --since 2026-10-05 --until 2026-10-11 \
  --message-chars 300 --max-session-chars 2000

# 今のディレクトリのほかのセッションの結論を、
# 作業前に Claude に読ませる
# --message-chars 800: 1 件 800 字に切り詰める
ccdig records --project . --session '!current' --type reply --final true \
  --message-chars 800 --format md

# ブランチ feature/login での依頼文を、PR をエージェントにレビューさせる材料にする
ccdig digest --branch feature/login
```

### ログを人に共有する

セッションを会話の流れのまま 1 枚の HTML ページにして、人に渡せます。
Markdown はエージェントや自分が読むためのもので、人に渡すのは、何も入れずにブラウザで読めるページです。
よくある秘密情報は既定でマスクされ、顧客名やリポジトリ名もファイルに書いておけば `［repo1］` のような表記に置き換わります。何をいくつマスクしたかは、渡す前に確かめられます。
HTML のページはスクリプトを動かさず外部から何も読み込まないので、作業の経緯として PR に添える、エージェントが何を実行して何を変えたかを顧客に渡す、PDF にして報告書に添付する、といった使い方ができます。
マスクの効き方を確かめる出力は秘密情報をそのまま含むので、人に渡さず、トランスクリプトに残る Claude Code の中でも実行しないでください。

```sh
# 1 セッションを、メールアドレス・IP アドレス・ユーザー名・
# ファイルに書いた値もマスクして出す
# --mask-report text: 何をいくつマスクしたかを stderr に出す
ccdig records --session 1a2b --format html --mask email,ip,user \
  --mask-values @secrets.json --mask-report text > session.html

# 同じセッションをマスクせずに出し、マスクの効き方を手元で確かめる
# Claude Code の中ではなく手元の端末で実行し、人に渡さない
ccdig records --session 1a2b --format html --no-mask > unmasked.html

# マスクした値を、git のメールアドレスも含めて 1 つずつ確かめる
# --reveal-masked: マスクした値を stderr にだけ出す
# Claude Code の中ではなく手元の端末で実行し、人に渡さない
ccdig records --session 1a2b --mask git-email --reveal-masked > /dev/null

# 米国西海岸のメンバーに渡すログを出す
# --tz: 時刻を相手の現地時刻で出す
ccdig records --session 1a2b --format html --tz America/Los_Angeles > session.html

# 顧客向けに、ターン 1〜3 と 7 を 1 枚のページにし、渡す前に絞り込んで
# 確かめる
# --fields '!result': 呼び出しの結果を除く
# --no-preview: 質問のプレビューを除く
# --forbid: ファイルに並べた名前がページに残っていれば、
# 書き出す前に止める
ccdig records --session 1a2b --turn 1-3,7 --type prompt,reply,call --fields '!result' \
  --no-preview --forbid @do-not-share.txt --format html --mask-report text > session.html

# 顧客向けに、エージェントが実行したシェルのコマンドを、
# 入出力を 2000 字で切って出す
# --lang ja: 見出しやラベルを日本語にする
ccdig records --session 1a2b --tool Bash --tool-chars 2000 --lang ja \
  --format html --mask-report text > commands.html
```

### 利用量を集計する

プロジェクト・月・スキルごとに、件数・セッション数・トークン数を集計できます。
案件ごとの AI の利用量を把握したり、よく使うスキルを見つけたりするのに使えます。
別のマシンから写したトランスクリプトも集計でき、スクリプトから定期的に集計することもできます。

```sh
# プロジェクトごと・月ごとの件数とトークン数
ccdig stats --by project,month --since 2026-10-01 --until 2026-10-31

# 今のディレクトリのプロジェクトの利用量を月ごとに追う
ccdig stats --project . --by month

# スキルごとの出力トークン数を、多い順に出す
ccdig stats --by skill --type reply,call --since 2026-10-01 --sort output-tokens

# 1 か月分のセッションの所要時間（分）
# --time-format unix: 時刻を jq で引き算できる秒で出す
ccdig sessions --since 2026-10-01 --until 2026-10-31 --time-format unix \
  --fields session_titles,started_at,ended_at |
  jq '{title: .session_titles[-1], minutes: ((.ended_at - .started_at) / 60 | floor)}'

# 写したトランスクリプトの 1 か月分を、スクリプト向けに JSON で集計する
# --root: 別のマシンから写したものなど、
# ほかの場所にあるトランスクリプトを読む
# --format json: 実行時の期間とマスクを件数と一緒に書き出す
# --on-skip fail: 読めない行があれば終了ステータス 4 にし、
# 読めなかった分を利用の少ない月と取り違えないようにする
# リダイレクトは先に既存のファイルを空にするので、新しいファイルに書き、
# ccdig が成功したときだけ置き換える
ccdig stats --by project,month --since 2026-10-01 --until 2026-10-31 \
  --root ~/backup/claude/projects --format json --on-skip fail > usage.json.new &&
  mv usage.json.new usage.json

# Claude Code が消したセッションを、バックアップの zip から一覧する
# --root: ~/.claude/projects を固めた zip も、展開せずに
# そのまま読む
ccdig sessions --root ~/backup/claude-projects.zip --since 2025-01-01 --format md
```

### Claude Code の使い方を見直す

権限ルールで止まった呼び出し、自分で断った呼び出し、よく実行した Bash のコマンドを数えて、`settings.json` の allow / deny を調整する材料にできます。
繰り返し失敗しているコマンドや、スキルの手順のどこで失敗しているかも見つけられます。
プランの差し戻しや出し直しが多いセッションは、最初の依頼で条件が足りていなかった印です。差し戻したときに打ったコメントから、後から足した条件を読めます。

```sh
# 権限ルールで止まった呼び出しを、ツールごとに数える
ccdig stats --denial permission-rule --by tool --since 2026-10-05 --until 2026-10-11

# よく実行した Bash のコマンドを数え、permissions.allow の候補にする
# --by command: git diff のような先頭の部分ごとに数える
ccdig stats --by command --type call --tool Bash --since 2026-10-05 --until 2026-10-11

# 自分で断った呼び出し
ccdig records --denial user-rejected --format md

# 失敗した Bash の呼び出し
# --subagents: サブエージェントの分も含める
ccdig records --type result --tool Bash --status error --subagents --format md

# スキル weekly-report の実行中に失敗した呼び出し
ccdig records --type result --skill weekly-report --status error --format md

# サブエージェントの種類ごとの件数とトークン数
# --by subagent_type: Explore などの種類ごとに数える
ccdig stats --by subagent_type --subagents --since 2026-10-01

# プランの承認を 2 回以上求めたセッション
ccdig stats --by session --type call --tool ExitPlanMode --min-count 2

# 差し戻したプランと、そのとき打ったコメント
# --kind plan: 依頼文として残ったプランへの応答を選ぶ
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
