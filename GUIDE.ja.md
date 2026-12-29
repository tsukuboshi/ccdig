# ccdig ガイド

ccdig のコマンド・オプション・出力をすべて説明するリファレンスです。
インストール方法と使い道は、先に [README.ja.md](README.ja.md) を参照してください。

[English](GUIDE.md)

## コマンド

| コマンド | 出すもの | 専用のオプション |
| --- | --- | --- |
| `records` | `--type` で選んだ種類の依頼文・返答・ツールの呼び出し・ツールの結果・要約・思考ブロック 1 件につき 1 レコード。書かれた順に並ぶ | `--type`, `--tool`, `--touched`, `--status`, `--denial`, `--skill`, `--kind`, `--superseded`, `--final`, `--subagents`, `--turn`, `--around-records`, `--around-turns`, `--around-lines`, `--format`, `--fields`, `--time-format`, `--max-chars`, `--message-chars`, `--tool-chars`, `--no-preview` |
| `sessions` | 選ばれた依頼文を含むセッション 1 つにつき 1 レコード | `--type`, `--subagents`, `--touched`, `--touched-tool`, `--started-since`, `--started-until`, `--format`, `--fields`, `--time-format`, `--sort`, `--keep-pastes` |
| `stats` | `records` が出すレコードを `--by` のキーでまとめたグループ 1 つにつき 1 レコード | `--by`, `--min-count`, `--type`, `--tool`, `--touched`, `--status`, `--denial`, `--skill`, `--kind`, `--superseded`, `--final`, `--turn`, `--subagents`, `--format`, `--fields`, `--time-format`, `--sort` |
| `digest` | サイズ上限付きの、依頼文の Markdown ダイジェスト | `--kind`, `--superseded`, `--message-chars`, `--max-session-chars` |
| `version` | インストールされているバージョン | `--format` |

どのコマンドも、「共通オプション」の節のオプションも取ります。
`records`・`sessions`・`stats` のヘルプは、すべてのオプションを説明の見出しごとに並べた
索引から始まるので、`ccdig records --help | head -20` で全部の名前が分かります。

### records

`--type` はレコードの種類を選び、カンマ区切りでも繰り返しでも指定できます。
既定は `prompt,reply` です。

| 種類 | レコード |
| --- | --- |
| `prompt` | 人間が打った依頼文。テキスト、スラッシュコマンド、`!` で打ったコマンド、ダイアログへの回答、プランの承認と却下を含む。`records`・`stats`・`digest` では `--kind` で絞れる |
| `reply` | assistant のテキストブロック |
| `call` | ツールの呼び出しと、その結果 |
| `result` | ツールの結果。呼び出しのツールと入力付き |
| `summary` | コンテキストを圧縮したときに Claude Code が書く要約 |
| `thinking` | assistant の思考ブロックのうち、本文が残っているもの |

`thinking` は assistant の思考ブロックを、ほかの種類と同じくマスクして出します。
Claude Code は多くの思考ブロックで署名だけを残し、本文を残しません。
そうしたブロックは出さず、`stats` が `empty_thinking_count` に数えます。
本文が無いので、`!` で始まらないパターンには一致しません。

`--type` も、`--tool` や `--kind` のような種類を選ぶオプションも付けずに `--grep` か `--igrep` で検索すると、ツール呼び出しやツール結果にも一致があれば、その件数を出力の後に stderr へ書きます。
たとえば `ccdig: 2 tool calls and 1 result also match; list them with --type prompt,reply,call,result` です。
数えるには一覧するのと同じくらいの時間がかかるので、要らなければ `--type` を付けてください。
この行は終了ステータスを変えず、`--on-skip fail` でも同じです。ツール呼び出しは入力で一致するので、
`Write` や `Edit` が書いた本文は、呼び出しの `input.content` や `input.new_string` で見つかります。

次の 9 つのオプションは、一部の種類にだけ効きます。

| フラグ | 効く種類 | 残すもの |
| --- | --- | --- |
| `--tool` | `call`, `result` | このツールの呼び出しとその結果 |
| `--touched` | `call`, `result` | このファイル、またはこのディレクトリ以下のファイルの編集・書き込みと、それを名指す Bash のコマンド |
| `--status` | `result` | この状態の結果。`error` か `ok` |
| `--denial` | `result` | この理由で実行されなかった呼び出しの結果。`user-rejected` など |
| `--skill` | `reply`, `thinking`, `call`, `result` | そのスキルの実行中に書かれたレコード |
| `--kind` | `prompt` | この打ち方の依頼文。`text` はユーザーが打った文、`slash` は `/review` などのスラッシュコマンド、`bash` は `!` で打ったコマンド、`rejection` は `The user doesn't want to proceed with this tool use.` のように却下したツール呼び出し、`answer` は `AskUserQuestion` のダイアログへの回答、`plan` は `User has approved your plan.` のように承認した、または却下した計画 |
| `--superseded` | `prompt` | `true` なら、代わりに別の依頼文を送り直された依頼文。`false` ならそれ以外で、送り直した依頼文は最後の 1 件に畳まれる。既定の `any` なら両方 |
| `--final` | `reply` | `true` なら、各ターンの最後の返答。`false` ならそれより前の返答。`records` と `stats` だけ |
| `--subagents` | `reply`, `thinking`, `call`, `result` | サブエージェントの履歴も含める |

- `--tool`・`--touched`・`--denial`・`--skill`・`--kind` は、共通の絞り込みと同じく
  繰り返し指定でき、先頭の `!` も使えます。`--tool`・`--denial`・`--skill`・
  `--kind` は、`--status`・`--type`・`--branch` と同じく `--kind text,slash` のように
  カンマ区切りでも並べられます。`--touched` はカンマを含みうるパスを取るので、
  繰り返しだけで指定します。`--final` は `true` か `false` を、`--superseded` はそれに `any` を加えて
  取ります。
- `--tool`・`--touched`・`--status`・`--denial`・`--skill`・`--kind`・
  `--superseded`・`--final` は、調べる値を持つ種類だけを絞り、持たない
  種類はそのまま残します。そのため
  `ccdig records --type prompt,reply,call --skill tdd` は、すべての依頼文と、
  `tdd` の実行中に書かれた返答と呼び出しを残します。
- `--type` を省略すると、`records` は付けた `--tool`・`--status`・`--denial`・`--skill`・
  `--kind`・`--superseded` がすべて効く種類だけを出します。`ccdig records --tool Bash` なら、`Bash` の
  呼び出しとその結果です。
  `--touched` は呼び出しだけを出します。結果も出すと、同じ呼び出しが
  2 回並ぶためです。`--kind` と `--superseded` は依頼文を出します。
  付けたフラグに共通して効く種類が無ければ、どれかが効く種類をすべて出します。
  `ccdig records --kind text --tool Bash` なら、依頼文と `Bash` の呼び出しと結果です。
- この 9 つのフラグは、効く種類が `--type` に無いとエラーになります。
  `--kind` は上の種類しか取らないので、`--kind call` は `--type` を
  案内するエラーになります。
- `--type` を付けず、上のフラグも `--subagents` 以外を付けずに
  検索すると、依頼文と返答だけが対象になります。
  ツールの呼び出しも読むなら `--type prompt,reply,call` を付けます。
  呼び出しの入力は長くなりがちなので、`--limit` で出力を小さく保てます。
  `--message-chars` と `--tool-chars` で本文を切り、`--fields` で
  キーを省くこともできます。
- 質問への回答には、選んだ選択肢のプレビュー（ASCII の図や表）が
  `selected preview:` の後に入り、依頼文の半分近くを占めることがあります。
  `--no-preview` を付けると、回答の `text` と `questions`、`AskUserQuestion` の
  呼び出しの `input` と結果からプレビューを省き、ラベルとメモだけを残します。
  `digest` は常にこの形です。
- 呼び出しは結果を持つので、`--type call` だけでも、質問への回答のような
  ツールの返したものが抜けません。`--type result` は結果を単独で並べます。
  中断したときのように、同じファイルに結果が無い呼び出しの結果は `null` です。
  結果を持つ呼び出しを出力したときは、その数を stderr と Markdown・HTML の
  件数の行に出します。出力を共有する前などに結果を外すには
  `--fields '!result'` を付けます。
- サブエージェントの履歴は、`--subagents` を付けない限り読みません。
  サブエージェントに渡された指示は人間が打った依頼文ではないので、出力
  されません。出力されるのは、その返答・呼び出し・結果のうち `--type` で
  選んだ種類です。`--subagents` だけなら返答が出ます。呼び出しも読むなら
  `--type prompt,reply,call` を付けます。
- `--touched` は、`Edit`・`MultiEdit`・`Write` の `file_path`、
  `NotebookEdit` の `notebook_path`、`Bash` のコマンドの各語を読みます。
  語は、空白・引用符と、`;`・`>`・`=`・`,`・`:` などの文字で区切ります。
  値は、スラッシュかバックスラッシュで区切った要素がパスの要素の中に続けて
  現れれば一致します。そのため `src/cli` は `/repo/src/cli/args.rs` に一致し、
  `/repo/src/client.rs` には一致しません。`/` で始まる値はルートから照合します。
  要素にはグロブも使えます。`*` は要素の中の任意の文字列、`?` は 1 文字、要素
  `**` は 0 個以上の要素に一致するので、`src/**/*.rs` は `/repo/src/cli/args.rs` にも
  `/repo/src/main.rs` にも一致します。
  先頭に `!` を付けた値は、パスを変える呼び出しの中からそのパスを除くので、
  読むだけの呼び出しは残りません。`/` と `.` 以外の要素が無い値はエラーです。
  コマンドは書かれたまま照合するので、コマンド中の相対パスは相対パスの値に
  しか一致せず、`cat` のように読むだけのコマンドも一致します。そうした
  コマンドは `--tool '!Bash'` で除けます。パスは、`--project` と同じく
  マスクする前の値で照合します。
- `--superseded` はファイルを最後まで読まないと決まらないので、0 より大きい
  `--around-records` とは併用できません。
- `--around-records N` は、`--grep` か `--igrep` に一致した各レコードの前後 N 件の
  レコードも出します。一致した返答が答えた依頼文などです。対象は、
  `--type` で選んだ種類のうち、ほかの絞り込みをすべて通る、同じファイルの
  レコードです。これらは `matched` が false で、Markdown では種類の後に
  `(context)` が付きます。`!` 付きのパターンで除いたレコードは、前後の
  レコードとしても出ません。`!` で始まらないパターンが必要です。
  `--kind` も絞り込みなので、差し戻したプランを、間の返答を挟まずに前後の依頼文と並べて読めます:
  `ccdig records --type prompt --kind plan,text --grep 'want to proceed' --around-records 1 --format md`。
- `--around-turns N` は、`--grep` か `--igrep` に一致したレコードがある
  ターンと、その前後 N ターンのレコードも出します。`--around-records` の
  レコードの代わりにターンで数えます。ターンは `--final` と `--superseded`
  が残した一致で決まり、`--turn` も効きます。サブエージェントのレコードは
  すべてターン 0 なので、そこで一致すると記録全体が出ます。
  `--around-records` とは併用できません。
- `--around-lines N` は、各レコードで `--grep` か `--igrep` に一致した行を、
  前後 N 行と一緒に `matches` に並べます。Markdown と HTML では、全文の
  代わりにその行を出します。Markdown は行番号の後に一致した文字列を添え、
  HTML は一致した部分に印を付けます。付けなければ、JSON と JSON Lines は
  一致した行だけを並べます。

次の 4 つのオプションは、ターンを選ぶか、一致の前後を出します。

| フラグ | 働き |
| --- | --- |
| `--turn N\|FROM-TO` | これらのターンのレコードを残す。番号は transcript のファイルごとに、Markdown と HTML の見出しと同じく振る。カンマ区切りか繰り返しで指定する。`0` は最初の依頼文より前のレコードとサブエージェントのレコードを残し、先頭の `!` はターンを除く。「レコードのキー」の節の `turn` を参照 |
| `--around-records N` | `--grep` か `--igrep` に一致した各レコードの前後 N 件のレコードも出す。それらの `matched` は false |
| `--around-turns N` | `--grep` か `--igrep` に一致したレコードがあるターンと、その前後 N ターンのレコードも出す。それらの `matched` は false |
| `--around-lines N` | 各レコードで `--grep` か `--igrep` に一致した行を、前後 N 行と一緒に `matches` に並べる |

次の 5 つのオプションは出力の形を決めます。

| フラグ | 働き |
| --- | --- |
| `--format` | `jsonl`（既定）は 1 行に 1 つの JSON オブジェクト、`json` は 1 つの文書、`md` はエージェントや自分が読む Markdown、`html` は人に渡す 1 枚のページ、`lines` は検索に一致した 1 行につき 1 行を書く（例: `2026-10-15T09:00:00+09:00<TAB>1a2b3c4d<TAB>prompt<TAB>please deploy it`）。`lines` には `--grep` か `--igrep` が要る。`--fields` は各行の前の列を `timestamp`・`session`・`project`・`type`・`turn`・`tool` から指定した順に選び、既定は `timestamp,session,type`。`session` は ID の先頭 8 文字を書く。行をまたいで一致したレコードと前後の文脈は行を書かない |
| `--max-chars N` | 本文の文字数の合計が N 以下に収まる間だけレコードを出す。数え方は `stats` の `chars` と同じで、`--message-chars` と `--tool-chars` の後の本文に、呼び出しが持つ結果も足す。依頼文は Markdown に出る分を数え、`--fields` が残す `plan`・`bash_output`・`questions` の質問と選択肢の文言を足す。質問やプランの承認の有無が本文の代わりに出るときは本文を数えず、検索で一致した行だけが出るときは本文だけを数える。超えるレコードから後は出さず（最初の 1 件で超えるか、収まるのが前後の文脈だけなら 0 件）、その件数を stderr と、Markdown と HTML では文書の末尾に 1 行出す。レコードが時刻順に並び（サブエージェントを含まない 1 つのセッションなど）、`--fields` が `timestamp` を残すときは、その行に、出さなかった最初のレコードの時刻を秒の端数まで `--since` の値として示し、そこから続きを読める。出した最初のレコードが同じ時刻に書かれたものなら、続きでも同じレコードが出るので示さない |
| `--message-chars N` | 依頼文・返答・要約の本文の先頭 N 文字を残し、`… (M more characters, next: N+1-2N)` を付ける。`--message-chars FROM-TO` は、`cut -c` と同じく 1 から数えて FROM から TO までの文字を `(K characters before) …` の後に残すので、切ったときに示された範囲で続きを読める。依頼文が承認または差し戻したプランも切り、切ったプランの数を stderr に 1 行出す |
| `--tool-chars N` | ツールの入力にある文字列と、ツールの結果の出力（呼び出しが持つ結果も含む）に同じことをする。ファイル全体を書く `Write` で出力が埋まらずに済む。`FROM-TO` も取る。その場合、入力の文字列のうち TO - FROM + 1 文字以下のもの（ファイルのパスのように、その文字数で切ったときに切られなかったもの）はそのまま残す |
| `--no-preview` | 質問への回答と、`AskUserQuestion` の呼び出しとその結果から、選んだ選択肢のプレビューを省き、ラベルとメモを残す |

### sessions

選ばれた依頼文を含むセッション 1 つにつき 1 レコードを出します。絞り込みは
依頼文に適用されます。`--format` は `jsonl`（既定）・`json`・`md`・`html` を取ります。

| フラグ | 働き |
| --- | --- |
| `--type` | `--grep` と `--igrep` が検索し、`match_counts` に数えるレコードの種類を、`records --type` と同じ形で選ぶ。既定は `prompt,reply` |
| `--subagents` | 各セッションのサブエージェントの履歴にある一致、`--touched` が調べる呼び出し、`commits` も、そのセッションに数える |
| `--touched PATH` | このファイルかこのディレクトリ以下のファイルを編集・書き込みした呼び出しか、そのパスを名指しした Bash コマンドがあるセッションを残す。先頭に `!` を付けると、そうした呼び出しが無いセッションを残す。`sessions --touched src/report.rs --subagents` で、サブエージェントの呼び出しも含めて、ファイルを書いたセッションを探せる。`records --type call --touched notes/plan.md --tool Write,Edit,MultiEdit --fields timestamp,tool,input` で、そのファイルへの書き込みと編集を順に取り出せる |
| `--touched-tool NAME` | `--touched` で数える呼び出しを、このツールのものに絞る。カンマ区切りでも繰り返しでも指定でき、先頭に `!` を付けると、そのツールの呼び出しを除く |
| `--started-since`, `--started-until` | フィルタに関係なく、最初の依頼文がその間にあるセッションを残す |
| `--sort SORT` | 既定の `time` は新しい順、`prompt-matches`・`reply-matches`・`total-matches` は一致の多い順に並べる |
| `--keep-pastes` | `first_prompt` の貼り付けを、Claude Code が書いたまま残す |

- `--grep` と `--igrep` は、依頼文か返答が一致したセッションを選び、
  `match_counts` に、探した種類ごとの一致した件数を 0 も含めて
  `{"prompt": 4, "reply": 8}` のように入れます。ある語に最も多く触れた
  セッションから読めます。`--type` を付けると、`records --type` と同じく
  ほかの種類のレコードも検索します（例: `--type prompt,reply,call,result`）。
  `--subagents` を付けると、各セッションのサブエージェントの履歴にある
  返答・呼び出し・結果での一致も、そのセッションに数えます。サブエージェントに
  渡された指示は依頼文ではないので、検索しません。どちらも `!` で始まらない
  パターンが必要です。パターンを重ねると、いずれかに一致したセッションを
  選びます。`--grep-mode all` を付けると、すべてのパターンに一致したセッション
  を選びます。1 つのレコードで一致しても、別々のレコードで一致してもかまいま
  せん。`match_counts` は、このときもいずれかに一致したレコードの件数です。
  ほかのキーは、`--grep` が無いときと同じく、
  ほかの絞り込みで残ったすべての依頼文から作ります。ただし、`!` 付きの
  パターンで除いた依頼文は数えません。Markdown には
  `12 (prompt 4, reply 8)` のような `Matches` 列が加わります。一致の無い
  種類は省き、一致した種類が 1 つなら内訳も省きます。`!` で始まらない
  パターンが無ければ、`match_counts` は `null` です。
- Claude Code の中から検索すると、検索を頼んだ依頼文自身が一致します。
  そのため、ccdig を実行しているセッションが一覧に入ったときは、出力の後に
  標準エラーへ除き方を 1 行書きます:
  `ccdig: the session ccdig runs in matches too; leave it out with --session '!current'`。
  `--session current` か `--session '!current'` を指定したときは、扱いが
  決まっているので書きません。この行は終了ステータスを変えません。
- `prompt_count` と `started_at` は、選ばれた依頼文の件数と最初の時刻です。
  `ended_at` は、範囲内でそのセッションの最後の依頼文・返答・ツール呼び出し・
  ツール結果の時刻なので、依頼文が 1 件のセッションでも作業の終わりが分かります。
  ツールの呼び出しを却下したときに打ったコメントも、依頼文として数えます。
  質問への回答、プランへの応答、`!` で打ったシェルコマンドも同じです。
  コメント・回答・プランへの応答は答えた先のターンに含まれるので、`prompt_count` は
  `records` の見出しが番号を振るターンの数より多くなることがあります。
- `started_at`・`first_prompt`・`cwd`・`branch`・`prompt_count` は選ばれた依頼文の
  ものなので、`--since`・`--until`・`--branch` で変わります。Markdown は、
  これらのうち指定したフラグを、表に出ているこれらの列の名前とともに、表の上に
  1 行で示します。英語では
  `- Started and Prompts are of the prompts --branch keeps`
  のように書きます。
- `first_prompt` は、選ばれた最初の依頼文です。`first_match` の `text` と
  同じく、マスク後、1 行にまとめて 200 文字で切ります。タイトルの無い
  セッションも見分けられます。貼り付けは `<pasted_content>` タグごと
  `[pasted N chars: line…]` に縮め、空でない最初の行を 40 文字まで添えます。
  貼り付けの後に打った文が見え、何を貼り付けたかも分かります。`digest` も
  同じく縮めます。`--keep-pastes` を付けると、Claude Code が
  書いたまま残します。
- `started_at`、`prompt_count`、`first_prompt` は選ばれた依頼文から作るので、
  `--since` などのフィルタで変わります。範囲内で再開したセッションは、
  再開したときの依頼文から並びます。
  `--started-since` と `--started-until` は `--since` と `--until` と同じ形式を
  受け付け、フィルタに関係なく最初の依頼文がその間にあるセッションを残します。
  `ccdig sessions --started-since 2026-11-16 --started-until 2026-11-22`
  は、その週に始まったセッションを最初の依頼文から並べます。
  再開で作られたコピーは、コピー元の依頼文から始まるので、自分の最初の
  依頼文の時刻に始まったとみなします。コピー元と見分けるため、この 2 つは
  すべてのトランスクリプトを読みます。
- `--touched PATH` は、そのファイルかそのディレクトリ以下のファイルを
  編集・書き込みした呼び出しか、そのパスを名指しした Bash コマンドがある
  セッションを残します。対象は `records --touched` と同じです。先頭に `!`
  を付けると、そうした呼び出しが一度も無いセッションを残します。
  `ccdig sessions --touched '!lint/rules' --touched-tool Edit,Write`
  は、`lint/rules` を一度も編集していないセッションを並べます。
  `records` の `!` はレコードを外しますが、ここではセッションを外します。
  `--touched-tool` は数える呼び出しをそのツールに絞り、`--touched` と一緒に使います。
  再開で作られたコピーが繰り返す呼び出しはコピー元の分として数えるので、
  `records --touched` が出す呼び出しのセッションと一致します。
  `--subagents` を付けると、サブエージェントの呼び出しも親のセッションに数えます。
- `models` は、`usage` が合計する応答を書いたモデルを、`records` の
  `model` と同じくマスクし、最初に書いた順に 1 回ずつ並べます。
  リクエストが失敗したときのように Claude Code 自身が書いた返答は
  `<synthetic>` を名乗るので、除きます。応答が無ければ、`models` は
  `[]` です。
- `commits` は、そのセッションの Bash の呼び出しが範囲内で作ったコミットを、
  `hash` と `subject` の組で並べます。件名はマスクし、`--mask-report` で
  数えます。`[main 1a2b3c4] Add the parser` のように `git commit` が出した行から
  読み、つないだコマンドのコミットはすべて、修正したコミットは 1 件として
  足します。フックが呼び出しを失敗にしてもコミットはできているので、成否は
  問いません。`--subagents` を付けると、サブエージェントのコミットも加えます。
  Markdown と HTML は、`--fields` で `commits` を名指ししたときだけ列にします
  （例: `sessions --fields session,session_titles,commits --format md`）。
- Markdown と HTML のセッションの表は、既定で `started_at`・
  `session`・`project`・`prompt_count`・`session_titles` をこの順に
  出します。一致があれば `match_counts` と `first_match` を
  `prompt_count` の後に加えます。Session 列はレコードの見出しと同じく ID の
  先頭 8 文字で、表の中に先頭が同じ ID があれば、違う文字まで伸ばします。
  Project 列は `project_name` で、`--fields` では `project` でも
  `project_name` でも名指し・除外できます。JSON と JSON Lines には
  どちらも全体が入ります。`ended_at`・`cwd`・`branch`・`models`・
  `first_prompt` は、`--fields` で名指ししたときだけ、レコードのキーの順に列に
  します（例:
  `ccdig sessions --fields started_at,ended_at,session,project,cwd,branch,prompt_count,session_titles --format md`）。
  `--fields` で除いたキーの列は出しません。
  Title 列は `Plan the move → Move the blog` のように最初と最後のタイトルを
  出し、同じなら 1 つだけ出します。`--fields` で `session_titles` を指定しても
  同じです。`--fields` は列を選ぶだけで、中身は変えません。すべてのタイトルは JSON と JSON Lines の
  `session_titles` にあります。
- `first_match` は、そのセッションで検索が最初に一致したレコードです。
  レコードを読まずにセッションを見極められます。中身は `type`・`timestamp`・
  そのファイルでのターン `turn`（`records --turn` が取る番号。サブエージェントの
  履歴では 0）・本文でパターンが一致した行番号 `line`・その行（マスク後、1 行にまとめて
  200 文字で切ったもの）の `text` です。一致が行をまたぐときは、`line` が
  `null` で、`text` は本文全体の先頭です。
  `spans` は、`!` で始まらないパターンがその `text` のどこに一致したかを
  `[start, end]` の組で並べます。0 から数えたコードポイントの位置で、終わりは
  含まないので、jq の `.text[start:end]` や Python のスライスで一致した部分を
  取り出せます。位置は書かれたとおりの `text`（空白をまとめ、切った後）で
  数え、切った先の一致は除きます。
  `!` で始まらないパターンが無ければ、`first_match` は
  `null` です。Markdown には `Matches` の隣に `First match` 列が加わり、
  一致した部分を太字にします。`foo(bar)baz` の `(bar)` のように、前後の文字の
  せいで CommonMark が太字と読まない一致はコードスパンにします。
  ターンを前に添えます（例: `turn 12: `）。HTML は一致した部分に印を付けます。
- `read_match_command` は、最初の一致から続きを読むコマンドです。
  `ccdig records --session <id> --turn 12` のように、そのターンのレコードを
  出します。ツールの呼び出しでの一致には `--type prompt,reply,call` を付け、
  サブエージェントの履歴での一致にはターンの代わりに `--subagents --turn 0` を
  付けます。検索が無ければ `null` です。Markdown と HTML は、`--fields` で
  名指ししたときだけ列にします
  （例: `sessions --igrep deploy --fields session,first_match,read_match_command --format md`）。
- `--sort prompt-matches` は依頼文の一致が多いセッションから、
  `--sort reply-matches` は返答の一致が多いセッションから、
  `--sort total-matches` はすべての種類の一致が多いセッションから並べます。
  その種類で同数なら全種類の一致の多い順、それも同数なら新しい順にし、
  `--limit` は並べ替えた後の先頭 N 件を残します。`--type` で除いた種類での
  並べ替えはエラーです。`!` で始まらない
  パターンが必要です。既定の `--sort time` は、選ばれた最初の依頼文の
  時刻の新しい順に並べ、`git log` と同じく `--limit N` は最近の N 件を残します。再開で作られたコピーはコピー元の依頼文を繰り返すので、
  その最初の依頼文の位置に並び、`started_at` の順からずれることがあります。
- `resume_command` は、そのセッションを transcript が始まったディレクトリで再開する
  コマンドです。範囲や絞り込みで何が残っても、そのディレクトリを使います。例えば
  `cd /Users/alice/blog && claude --resume <session id>` の形で、POSIX シェルで
  クォートが要る部分はクォートします。Claude Code はセッションをそのディレクトリ
  ごとに保存するため、そこで実行する形にしています。コマンドを
  作れないときは `resume_command` が `null` になり、`resume_unavailable` が理由を示します。
  transcript に `cwd` が無ければ `no-cwd`、マスクで書き換わるなら `cwd-masked`、
  worktree を消した後のように今はディレクトリが無ければ `cwd-missing`、
  `--root` が zip で、Claude Code がそこから再開できなければ `in-archive` です。
  Markdown にはどちらも出しません。

レコードは次のキーをこの順に持ちます。

| キー | 中身 |
| --- | --- |
| `agent` | `claude-code` |
| `session` | セッション ID |
| `session_title` | 最後のタイトル。`records` と同じ名前で、無ければ `null` |
| `session_titles` | セッションに付いたすべてのタイトル。変わるたびに 1 つずつ順に並べるので、長いセッションの話題の移り変わりが分かる。無ければ `[]`。再開や分岐で作られたコピーは、コピーしたレコードと一緒に引き継いだタイトルを除き、自分のタイトルが無ければ引き継いだうちの最後の 1 つを残す。`records` と `stats --by session` は最後のタイトルを `session_title` として書く |
| `project` | プロジェクトのディレクトリ名 |
| `project_name` | ホームディレクトリを除いた名前。レコードのものと同じ |
| `cwd`, `branch` | 選ばれた最初の依頼文のもの。その行に記録が無ければ `null` |
| `branches` | セッション本体の transcript の行が乗っていたすべての git ブランチ。初めて現れた順に 1 つずつ並べ、無ければ `[]`。Markdown と HTML は `--fields` で名指ししたときだけ列にするので、`sessions --branch feat/x --fields session,started_at,branches --format md` でブランチのセッションを探せる |
| `file` | transcript のファイル |
| `modified_at` | ファイルの最終書き込み時刻 |
| `started_at`, `ended_at`, `prompt_count`, `first_prompt`, `match_counts`, `first_match`, `read_match_command` | 上のとおり |
| `usage` | トークン数。「トークン数」の節を参照 |
| `models`, `commits` | 上のとおり |
| `resume_command`, `resume_unavailable` | 上のとおり |

### stats

`records` が出すレコードを `--by` で指定したキーでまとめ、グループ 1 つに
つき 1 レコードを出します。`--type`・`--tool`・`--touched`・`--status`・
`--denial`・`--skill`・`--kind`・`--superseded`・`--subagents` と絞り込みは
`records` と同じくレコードを選ぶので、
ここでも `--type` の既定は `prompt,reply` です。`--format` は
`jsonl`（既定）・`json`・表になる `md` と `html` を取ります。

```sh
# 1 週間のツールの呼び出しを、ツールごとに入力の長さと合わせて数える
ccdig stats --by tool --type call --since 2026-11-16 --until 2026-11-22

# スキルごとの出力トークン数を、多い順に出す
ccdig stats --by skill --type reply,call --since 2026-11-01 --sort output-tokens

# ユーザーが差し戻したプランの数を、週ごとに出す
ccdig stats --by week --type result --tool ExitPlanMode --status error

# パターンごとに、当たった依頼文の数と、そのセッション数・週数を出す
ccdig stats --type prompt --kind text --igrep 'commit' --igrep '^continue' --by grep
```

| フラグ | 働き |
| --- | --- |
| `--by KEY` | これらのキーで、指定した順にまとめる（カンマ区切りか繰り返しで指定）。キーは `session`・`project`・`branch`・`type`・`tool`・`command`・`skill`・`subagent`・`subagent_type`・`model`・`kind`・`denial`・`status`・`grep`・`day`・`week`・`month`。省くと全レコードで 1 グループで、レコードが無ければ `count` が 0 の 1 行を書く（`stats --since 2099-01-01 \| jq .count` が読める）。指定したときは、レコードが無ければ何も出さない |
| `--min-count N` | レコードが N 件未満のグループを出さない。`--type thinking` のときは、本文が残っていない思考ブロックも数える |
| `--sort SORT` | `count`（既定）・`chars`・`output-tokens`・`cache-read-tokens` は多い順、`key` はキーの値の順で、`grep` のグループはパターンを打った順。同じ値のグループはキーの順に並ぶ |
| `--limit N` | 並べ替えた後の先頭 N グループを残す |

- `day` は `2026-11-25`、`week` は月曜始まりの ISO 8601 週で `2026-W48`、
  `month` は `2026-11` の形で書き、どれも `--tz` のタイムゾーンで決めます。
  `week` の後には、その週の月曜と日曜を `week_start` と `week_end` に
  `2026-11-23`・`2026-11-29` の形で書きます。
- `grep` は、先頭に `!` の無い `--grep` と `--igrep` のパターンごとに
  グループを作り、値は打ったとおりのパターンです。履歴を 1 回読むだけで
  パターンごとに数えられます。2 つのパターンに当たるレコードは両方の
  グループに入るので、件数の合計はレコード数より多くなることがあります。
  同じパターンを 2 回指定しても 1 グループです。`--sort key` では、
  グループはパターンを打った順に、`--grep` のものから並びます。
  このようなパターンが必要で、同じパターンを `--grep` と `--igrep` の
  両方に指定すると、2 つが 1 グループになってしまうのでエラーです。
- `kind` は `kind` キーと同じく依頼文の打ち方で、`model` は返答・思考ブロック・
  ツールの呼び出しのモデルです。`denial` と `status` はツールの結果のもので、
  `--denial` と `--status` が取る語で書きます。そのため
  `--type result --by denial,tool` で、実行されなかった呼び出しを理由と
  ツールごとに数えられます。`--type result` か、`--denial` のように結果を
  選ぶフラグが必要です。`--by tool` での依頼文のようにキーを持たない
  レコードと、`--by skill` でのスキル外の返答のようにキーが空のレコードは、
  値が `null` のグループに入り、`--sort key` ではほかのグループの後に並びます。
- `subagent` はサブエージェントのファイル名で、`subagent_type` は
  `records` の `subagent_type` キーと同じく、`Explore` のような種類です。
  `--subagents --type call --by subagent_type` で、サブエージェントの種類ごとに
  ツールの呼び出しを数えられます。セッション自身のレコードと、種類の分からない
  サブエージェントのレコードは、どちらも値が `null` のグループに入ります。
  `--by subagent_type,subagent` で両者を分けられます。
- キーはマスク後の値なので、`--mask-values` を使うとプロジェクトはラベルで
  まとまります。
- `--by command` は、Bash の呼び出しをコマンドの先頭でまとめます。コメントでない
  最初の行から、先頭の `cd` と、プログラムの前の変数の設定を除き、プログラム名を
  取ります。2 語目がフラグ（`sed -n` など）か、サブコマンドを取るプログラム
  （`git diff` など）なら、2 語目までを含めます。フラグに `=` で値が付いていれば、
  その前だけを残します。
  `ccdig stats --type call --tool Bash --by command --min-count 5` で、
  `permissions.allow` に足すルールの候補を並べられます。ほかのツールの呼び出しは
  `null` のグループに入り、`--type call` が要ります。
- Markdown と HTML は、`Chars` が何を数えたかを表の上に書き、`usage` と
  `call_durations_ms` が全行 `null` のとき（`--by tool` の `usage` など）は、その列を
  省きます。JSON と JSON Lines は省かずに書きます。
- `--final` と `--turn` は `records` と同じくレコードを残すので、
  `stats --type prompt,reply --final true --fields count,chars` は
  `records --type prompt,reply --final true` が出すものを数えます。
- `--around-records`・`--around-turns`・`--around-lines`・`--message-chars`・`--tool-chars` は、
  数える対象が変わってしまうのでエラーです。`--subagents` の無い
  `--by subagent` と `--by subagent_type` も、サブエージェントのレコードが
  すべて外れるのでエラーです。

レコードは次のキーをこの順に持ちます。

| キー | 中身 |
| --- | --- |
| `--by` のキー | その値。`--by` で指定した順に並ぶ。値が無ければ `null` |
| `session_title`, `project`, `file` | `--by session` のときだけ、セッションの最後のタイトル・プロジェクト・transcript のファイル。空なら `null`。`records --session` にそのまま渡せる |
| `count` | レコードの件数。`--type thinking` のときは、本文が残っている思考ブロックだけを数える |
| `empty_thinking_count` | `--type thinking` のときだけ、本文が残っていない思考ブロックの件数。`count` と `chars` には入らない。ほかのときは `null` |
| `chars` | マスク後の本文の文字数。ツールの呼び出しは入力の compact JSON、ほかの種類は本文を数える。トークン数はモデルに依存するので、`usage` が持つ。`--tool-chars` は入力の文字列を 1 つずつ切るので、測るものが違う |
| `session_count` | レコードを含むセッションの数。`--by session` のときは 1 で、Markdown と HTML は `--fields` で名指ししない限りその列を省く |
| `week_count` | レコードを含む ISO 8601 週の数。`--tz` のタイムゾーンで決める。`--by week` と `--by day` のときは 1 で、Markdown と HTML は `--fields` で名指ししない限りその列を省く |
| `first_at`, `last_at` | 最初と最後のレコードの時刻。`timestamp` と同じ形で書く。レコードが無い行では `null` |
| `usage` | トークン数。「トークン数」の節を参照。`--type` が `reply`・`call`・`thinking` のどれも選ばないときは `null` |
| `call_durations_ms` | 呼び出しから結果までのミリ秒数の分布。`count`・`median`・`p90`・`p95`・`max` を持ち、分位数は nearest-rank 方式で求める。結果を得た呼び出しが無いときと、`--type` が `call` を選ばないときは `null`。Markdown と HTML では後ろの 4 つを `Median ms`・`P90 ms`・`P95 ms`・`Max ms` の列で示す |

### digest

依頼文の Markdown ダイジェストを、サイズの上限付きで出します。絞り込みは
依頼文に適用され、`records` と同じく `--kind` と `--superseded` も効きます。
ただし `--superseded` の既定は `false` で、打ち直された依頼文を除きます。
`--superseded any` で残せます。ツールの呼び出しを却下したときに打ったコメントは、
前に `(rejection)` を付けて並べます。質問への回答には `(answer)`、
プランへの応答には `(plan)` を付けます。`!` で打ったシェルコマンドは `!` で分かります。貼り付けは `<pasted_content>` タグごと
`sessions` の `first_prompt` と同じく `[pasted N chars: line…]` に縮め、空でない
最初の行を 40 文字まで添えて、打った文が見えるようにします。回答からは、選んだ
選択肢のプレビュー（`selected preview:`）を除きます。`records` は `--no-preview` を
付けない限りどちらも残します。タイトルの無いセッションの見出しには、`(untitled)` に
続けて、最初に並べた依頼文の冒頭 60 文字を出すので、セッションを見分けられます。
返答の後に続く依頼文の下には、その直前の返答の最初の 1 行を `- previous reply:`（`--lang ja` では `- 直前の返答:`）で添えます。
「4つに絞りましょう」のような短い依頼文も、何への返事か分かります。先頭から
依頼文が残すのと同じ文字数で切り詰め、`--max-session-chars` の文字数にも数えます。

| フラグ | 既定 | 働き |
| --- | --- | --- |
| `--message-chars N\|FROM-TO` | 300 | 依頼文をそれぞれ N 文字で切る。FROM-TO では 1 から数えたその範囲の文字を残し、切れた続きを読む。`records` と同じく `… (M more characters, next: N+1-2N)` のような注記を付け、注記は `--max-session-chars` に数えない |
| `--max-session-chars N` | 2000 | セッションごとに最大 N 文字まで並べる |

Claude Code の中から実行するときは、`--session '!current'` で実行中の
セッションを除けます。

```sh
ccdig digest --kind text --since 2026-11-16 --session '!current'
```

### version

`ccdig version` はインストールされているバージョンを出します。
`ccdig --version` と `ccdig -V` も同じものを出します。
`--format json` では、バージョンと一緒に `schema_version` と `filter_version` を出します。
この 2 つの意味は「JSON の包み」の節にあります。

```json
{"version":"0.1.5","schema_version":26,"filter_version":"strict-v6"}
```

## 共通オプション

どのコマンドも、次のオプションをコマンド名の前にも後にも置けます。繰り返し
指定できるフラグの値は、前後で足し合わせます。

### 絞り込み

| フラグ | 残すもの |
| --- | --- |
| `--since`, `--until` | 開始から終了までのレコード。日付の `YYYY-MM-DD` か、分か秒までの時刻の `YYYY-MM-DDTHH:MM[:SS]` で指定し、`T` は空白でもよく、`--tz` で解釈する。JSON が書くオフセット付きの時刻（`2026-10-15T09:01:00.538+09:00` や `2026-10-15T00:01:00Z`）も受け付け、`--tz` に関わらずその瞬間を指す。`--until` では、その秒の終わりまで、小数秒があればその瞬間までを含む。`sessions` では、`started_at` と `first_prompt` が範囲内の最初の依頼文のものになる |
| `--tz` | 日の境界と出力の時刻（Markdown も JSON も）をこの IANA タイムゾーンで扱う。既定はシステムのタイムゾーン（`TZ`、なければ `/etc/localtime`） |
| `--project` | ディレクトリ名か cwd にこの値を含むプロジェクト。先頭に `=` を付けると、ディレクトリ名がこの値か、このパスで起動したセッションに Claude Code が付ける名前に一致するものに絞る。`.` は `=` と今の作業ディレクトリを渡すのと同じで、親ディレクトリで起動してその下へ移ったセッションも、`.claude/worktrees` の下のような worktree で起動したセッション（Claude Code が別の名前を付ける）も含まない。両方を探すときは、`--project blog` のように共通する名前の一部を渡す。`\=` で始めると `=` を含む値の部分一致になる |
| `--session` | ID がこの値で始まるセッション。`current` なら ccdig を実行しているセッション。ID 全体と一致すればそのセッションを選ぶ。短い ID のように、ほかの絞り込みが残すセッションのうち複数の ID の先頭に当たるだけの値は、git の短いハッシュと同じく、候補を並べたエラーになる。先頭の `!` で外すときは、当たるものをすべて外す |
| `--branch` | この git ブランチ上のレコード。`--branch main,develop` のようにカンマ区切りでも繰り返しでも指定できる |
| `--grep` | テキストが正規表現に一致するレコード。`sessions` は、`--type` でほかの種類（例: `--type prompt,reply,call,result`）を指定しない限り、依頼文と返答を探す |
| `--igrep` | 同じく、大文字小文字を区別せずに一致するレコード |
| `--grep-mode` | `all` なら、`--grep` と `--igrep` のいずれか（既定の `any`）ではなく、すべてのパターンに一致するレコード |

- `--project`・`--session`・`--branch`・`--grep`・`--igrep` は繰り返し
  指定でき、いずれかの値に一致するレコードを残します。`--grep-mode all` を
  付けると、`--grep` と `--igrep` のパターンは、すべてに一致したレコードだけを
  残し、`sessions` ではレコード全体ですべてに一致したセッションを残します。
  このとき 1 つのレコードに両方を求めるなら、
  `(?s)deploy.*rollback|rollback.*deploy` のように 1 つのパターンに書きます。
- 先頭に `!` を付けた値は、逆に一致するレコードを除きます。たとえば
  `--session '!1a2b'` は 1 つを除くすべてのセッションを、`--grep '!WIP'` は
  `WIP` に触れたレコードを除いた残りを出します。`!` で始まる値そのものに
  一致させるときは `\!` と書きます。たいていのシェルでは `!` が履歴展開に
  なるので、引用符で囲んでください。
- `--session current` は、Claude Code が ccdig を実行しているセッションを
  指し、`CLAUDE_CODE_SESSION_ID` から読みます。`--session '!current'` で、
  検索している当のセッションを除けます。Claude Code の外では `current` は
  エラーになります。`records` と `sessions` の検索が実行中のセッションを
  出すときは、`sessions` の節のとおり標準エラーにそう書きます。
  `--session` で `current` を指定したときは書きません。
- 1 つのセッションに絞るときは ID 全体を渡してください。ID が別の ID の
  先頭と同じなら、そちらにも一致します。Claude Code は transcript を
  セッションの ID で名付けるので、`--session` は名前が値で始まる
  transcript とそのサブエージェントの transcript だけを開き、1 セッションを
  速く読めます。行を残すのは、その transcript の名前と行の `sessionId` が
  どちらも値で始まるときだけです。`!` で始まる値だけなら、すべての
  transcript を読みます。
- `--grep` は、出力されるときのテキスト、つまりマスク後のテキストを
  検索します。そのため、秘密情報をその値で探し当てることはできません。
  対象は、依頼文や返答のテキスト、呼び出しの入力を詰めた JSON、結果の
  テキストです。呼び出しは入力だけで照合し、持っている結果では照合しないので、
  コマンドの出力を探すときは `--type result` が要ります。例:
  `ccdig records --type result --tool Bash --igrep 'permission denied'`。

### 入力

| フラグ | 働き |
| --- | --- |
| `--root` | このディレクトリの下の履歴を読む。ディレクトリを固めた zip も展開せずに読む（「ファイル」の節）。`<zip>#<dir>` は zip の中のディレクトリ `<dir>` から読む（値は最後の `#` で分ける）。既定は「環境変数」の節の変数で決まり、なければ `~/.claude/projects` |
| `--on-skip` | ファイルや行を読めなかったときの扱い。`warn`（既定）は報告して続け、`fail` は出力を書いたうえで終了コード 4 で終える。「読み飛ばす行」の節を参照 |

### マスクの指定

よくある秘密情報は、フラグを付けなくてもマスクします。次のフラグでマスクする
ものを変えます。ルールの一覧は「マスク」の節にあります。

| フラグ | 働き |
| --- | --- |
| `--mask` | マスクを足す。カンマ区切りか繰り返しで、`aws-account`・`aws-profile`・`email`・`git-name`・`git-email`・`git-user`・`ip`・`user`。先頭に `!` を付けると、その名前の組み込みのルールを外す（`'!credential-assignment'` など） |
| `--mask-values` | ラベルから値の一覧への JSON オブジェクト（先頭が `@` ならそのファイル）にある値をマスクする。繰り返し指定できる |
| `--mask-report` | 各ルールが何回マスクしたかを、`text` か `json` で stderr に書く |
| `--reveal-masked` | 伏せた値ごとの件数も stderr に書く。`--mask-report` がなければ `text` で書く。秘密そのものを出すので、共有せず、Claude Code の中では実行しない |
| `--no-mask` | マスクをすべて切る。`--mask` や `--mask-values` とは一緒に使えない |
| `--forbid` | マスクした後の出力に、書き出す形のままか形式がエスケープする前の形でこの正規表現が一致すれば、何も書かずに終了コード 3 で止まり、パターンごとの一致数と最初の一致を stderr に書く。繰り返し指定でき、先頭が `@` ならファイルから 1 行 1 パターンで読む |

### 出力の指定

| フラグ | コマンド | 働き |
| --- | --- | --- |
| `--limit N` | `records`, `sessions`, `stats`, `digest` | 先頭 N 件のレコードを出す。`stats` では先頭 N グループ |
| `--fields` | `records`, `sessions`, `stats` | 指定したキーだけを書く。先頭に `!` を付けると、そのキーを除く |
| `--lang` | `records`, `sessions`, `stats`, `digest` | Markdown・HTML・`digest` がレコードの周りに書く文言を、`en`（既定）か `ja` で書く |
| `--time-format` | `records`, `sessions`, `stats` | JSON と JSON Lines の時刻を、`rfc3339`（既定）・`unix`・`unix-ms` のいずれかで書く |

`--limit N` は先頭 N 件のレコードを出します。`--around-records` か `--around-turns` を付けたときは、
一致したレコードを N 件数え、最後に一致したレコードの後ろの文脈も残します。
`stats` では先頭 N グループを残します。`records` と `sessions` は、残さなかった
ものがあると、その件数を標準エラーに書きます。例:
`ccdig: --limit 40 left out the next 12 records; raise it to list them`。
`--format` はコマンドごとに違います。「コマンド」の節を参照してください。

`records`・`sessions`・`stats` は `--fields` も受け付けます。JSON と JSON Lines
で、指定したキーだけを、レコードが書く順に出します（カンマ区切りか
繰り返しで指定）。Markdown と HTML では、そのキーの部分と列だけを出します。
絞り込みと同じく先頭に `!` を付けたキーは逆に除くので、
`--fields '!agent,!session_title,!project,!project_name,!cwd,!branch'` は JSON と
JSON Lines で、同じセッションのどのレコードにも繰り返し入るキーを省き、
`sessions --fields '!usage'` はトークン数を省きます。Markdown と HTML は
これらのキーをレコードごとには書かないので、読むときに `--fields` は要りません。コマンドが書かない
キーを指定するとエラーです。別の名前のキーのつもりで打った名前には、
`--fields: "time" is not a key; use "timestamp"` のように、そのキーを示します。Markdown と HTML でも、各見出しの種類は常に出し、
`records` の `usage` のように Markdown に出ないキーは
指定しても何も変わりません。`--fields '!session_title'` や
`--fields text` のように `session_title` を残さない `--fields` は、
セッションごとの見出しも消し、Markdown はセッションの間を `---` で区切ります。

`--lang ja` を付けると、Markdown・HTML・`digest` がレコードの周りに書く文言を
日本語にします。見出し、ラベル、列名と、
`… (1900 more characters, next: 101-200)` のような切り詰めの跡が対象です。
既定は `en` です。レコード自体の本文、ツール名、`input.<key>` の名前、
`denial` の値、件数行の種類名（`--type` に渡す値）はそのまま残します。
JSON と JSON Lines はレコードだけを書くので、`--lang` を付けるとエラーに
なり、`CCDIG_LANG` は使いません。警告、エラー、`--mask-report` の行、
`--help` は英語のままです。

`records`、`sessions`、`stats` には `--time-format` もあり、JSON と JSON Lines
がすべての時刻をどう書くかを決めます。`rfc3339`（既定）は
`2026-06-04T15:46:21.133+09:00` の形式、`unix` と `unix-ms` は Unix エポックからの
秒数（小数つき）とミリ秒数（整数）で、数値として書きます。
jq の `strptime` は小数秒も `+09:00` のようなオフセットも読めませんが、数値なら
そのまま引き算できます。たとえば
`ccdig records --time-format unix-ms | jq '.timestamp'` は数値を出します。
Markdown は時刻を、秒までの RFC 3339 に `--tz` のオフセットを付けて
`2026-10-13T10:25:01+09:00` のように書きます。読んだエージェントは、その時刻を
書かれたまま `--since` や `--until` に渡せます。HTML は人が読むための時刻を
`2026-10-13 10:25:01 JST` のように書きます。どちらもほかの形を取らないので、
`--time-format` を付けるとエラーになります。

### 環境変数

| 変数 | 既定値を与えるフラグ | 値 |
| --- | --- | --- |
| `CCDIG_ROOT` | `--root` | ディレクトリか、それを固めた zip。`CLAUDE_CONFIG_DIR` より優先する |
| `CLAUDE_CONFIG_DIR` | `--root` | Claude Code 自身の変数。その下の `projects` ディレクトリをルートにする |
| `CLAUDE_CODE_SESSION_ID` | `--session current` | Claude Code 自身の変数。ccdig を実行しているセッションの ID |
| `CCDIG_ON_SKIP` | `--on-skip` | `warn` か `fail` |
| `CCDIG_LANG` | `--lang` | `en` か `ja`。`--lang` を取らない形式では使わないが、それ以外の値はそこでもエラーになる |
| `CCDIG_MASK` | `--mask` | カンマ区切りの一覧 |
| `CCDIG_MASK_VALUES` | `--mask-values` | JSON オブジェクト 1 つ、または `@` とファイル |
| `CCDIG_FORBID` | `--forbid` | 正規表現 1 つ、または `@` とファイル |

- `--mask`・`--mask-values`・`--forbid` は、いつもマスクするものや探すものを
  入れておく `CCDIG_MASK`・`CCDIG_MASK_VALUES`・`CCDIG_FORBID` に足します。
  `--mask ip` を 1 回付けても変数の分は残ります。1 回だけ外すときは
  `CCDIG_MASK= ccdig ...` のように変数を空にします。
- ほかのフラグは、対応する変数を置き換えます。
- `--no-mask` はマスクの変数を無視します。
- 空の変数は未設定と同じに扱います。

## 出力の形式

### 名前の決まり

フラグとその値、キーは次の決まりに従うので、ひとつの名前からほかの名前を
推測できます。

1. 同じ概念は、フラグ、`--by` の値、キーで同じ語を使います。例えば
   `--session`、`--by session`、`session` です。
2. キーはスネークケース、フラグとその値はケバブケースです。`--fields` と
   `--by` はキーを値に取ります（例: `--fields first_at`）。
3. 時刻のキーは `started_at` のように `_at` で終わります。レコード自身の
   `timestamp` だけは例外です。
4. 件数のキーは `prompt_count` のように `_count` で、種類ごとの内訳は
   `match_counts` のように `_counts` で終わります。`stats` の `count` と
   `chars` はそのままです。
5. 本文を 1 つずつ切るフラグは `--message-chars` のように `--<what>-chars`（what は対象）、
   そこで列挙を打ち切る上限は `--max-session-chars` のように
   `--max-<scope>-chars`（scope は範囲）で、出力全体の上限は `--max-chars` です。
6. `--kind` や `--tool` のように決まった語や名前を取る繰り返しフラグは、
   カンマ区切りも受けます。`--grep`、`--touched`、`--project` のように
   正規表現、パス、名前の一部を取るフラグは繰り返しだけです。
7. キーは常に書きます。該当しない値や分からない値は `null`、項目の無い
   リストは `[]` です。`text`、`typed`、`notes` のように人や Claude が書いた
   本文だけは、空なら `""` です。
8. 文章では、`--type` が選ぶものをレコードの type（種類）、`--kind` が選ぶ
   依頼文の打ち方を kind（打ち方）と呼び分けます。
9. Markdown と HTML では、`--fields` でキーを名指しすると、その列を出すか
   どうかだけが変わり、列の中身は変わりません。

### レコードのキー

`ccdig records --type prompt` は 1 行に 1 つのオブジェクトを書きます。

```json
{"type":"prompt","agent":"claude-code","agent_version":"2.1.326",
 "session":"<uuid>","session_title":"Weekly report draft",
 "session_title_then":"Weekly report draft",
 "project":"-Users-alice-blog","project_name":"blog","cwd":"/Users/alice/blog","branch":"main",
 "timestamp":"2026-10-13T10:00:01+09:00","turn":1,
 "text":"/weekly-report last week","kind":"slash","slash_command":"/weekly-report",
 "questions":[],"plan":null,"approved":null,"bash_output":null,"permission_mode":null,"superseded":false,"redacted":false,
 "source":{"file":"/Users/alice/.claude/projects/-Users-alice-blog/<uuid>.jsonl",
           "line":3,"uuid":"<entry uuid>"},
 "matched":true,"matches":[]}
```

どのレコードも、`--type` の名前で種類を表す `type` で始まります。ほかの
種類も、`type` から `turn` までの同じキーで始まり、`redacted`・
`source`・`matched`・`matches` で終わります。

| 種類 | 間に入るキー |
| --- | --- |
| `reply`, `thinking` | `text`, `final`, `reply_to`, `model`, `skill`, `subagent`, `subagent_type`, `subagent_description`, `parent_tool_use_id`, `usage` |
| `call` | `tool`, `input`, `plan_missing`, `plan_source`, `tool_use_id`, `result`, `result_at`, `duration_ms`, `skill`, `subagent`, `subagent_type`, `subagent_description`, `parent_tool_use_id`, `usage` |
| `result` | `tool`, `input`, `tool_use_id`, `status`, `denial`, `text`, `subagent`, `subagent_type`, `subagent_description`, `parent_tool_use_id` |
| `summary` | `text` |

`input` は、ツールを呼び出したときの引数を、ツールごとのキーで持ちます。
`--fields` が選べるのは一番外側のキーだけなので、中のキーは jq で取り出します。

| ツール | `input` のキー |
| --- | --- |
| `Edit`, `MultiEdit`, `Write`, `Read` | `file_path` |
| `NotebookEdit` | `notebook_path` |
| `Bash` | `command`, `description` |
| `Grep`, `Glob` | `pattern`, `path` |
| `AskUserQuestion` | `questions` |
| `Agent`, `Task` | `subagent_type`, `description`, `prompt` |

```sh
ccdig records --type call --tool Edit | jq -r '.input.file_path'
ccdig records --type call --tool Bash | jq -r '[.timestamp, .input.command] | @tsv'
```

`--fields` で除かない限り、どのキーも常に出力されます。依頼文の `kind` は打ち方（`slash` か `text`）で、
`!` で打ったシェルコマンドなら `bash`、ツールの呼び出しを却下したときに
打ったコメントなら `rejection`、質問への回答なら `answer`、プランへの
応答なら `plan` です。レコードの種類は `--type` で選ぶ `type` です。
Markdown と HTML の見出しは、最初の 4 つが `Prompt`、`answer` が `Answer`、
`plan` が `Plan` です。

- `project_name` は、`project` から Claude Code が先頭に書いたホームディレクトリを
  除いた名前です。`HOME` が `/Users/alice` なら、`-Users-alice-blog` は `blog` に
  なります。ホームディレクトリそのものは `~`、ほかの場所のプロジェクトは `project`
  のままです。
- 呼び出しの `result` は、同じファイルにあるその結果の内容（マスク後）で、
  結果と同じ `status`・`denial`・`text` を持ちます。ファイルに結果が無ければ
  `null` です。
- 呼び出しの `result_at` はその結果が書かれた時刻で、`timestamp` と同じ
  タイムゾーンで書きます。`duration_ms` は呼び出しから結果までのミリ秒数で、
  `AskUserQuestion` ならユーザーが回答にかけた時間です。
  `ccdig records --type call --tool AskUserQuestion --fields timestamp,duration_ms`
  のように取り出せます。ファイルに結果が無ければ、どちらも `null` です。
  結果の時刻が呼び出しより前なら、`duration_ms` だけがそうなります。
- `ExitPlanMode` の呼び出しの結果は、プランが呼び出しの入力と同じなら
  プラン本文を省き、`## Approved Plan:` の下に `(the plan in the call's input)`
  と書きます。`result` でも結果の `text` でも同じです。ユーザーが編集した
  プランは入力と違うので、そのまま残します。
- サブエージェントをバックグラウンドで起動した `Agent` か `Task` の呼び出しの結果は、
  `Async agent launched successfully.` だけにします。`result` でも結果の
  `text` でも同じです。エージェントの ID、出力ファイルのパス、その後に続く注意書きは
  Claude Code 向けのものだからです。
- `turn` は、履歴ファイルでそのレコードまでにある打ち方が `text`・`slash`・`bash` の
  依頼文の数で、書かれた順に、打ち直された依頼文も含めて数えます。レコードは
  直前の依頼文と同じ番号になり、2 つ目の依頼文への返答なら `turn` は 2 です。
  ダイアログへの回答と、却下した呼び出しへのコメントは、その前の依頼文と同じ
  番号です。最初の依頼文より前と、サブエージェントの履歴では 0 です。
  `records --turn 1-3,7` は、Markdown と HTML の見出しに出る番号どおり、
  ファイルごとに数えたそのターンのレコードを残します。`0` は最初の依頼文より前と
  サブエージェントのレコードを残し、先頭の `!` はそのターンを除きます。
- ターンが返答を求めないときに Claude Code がモデル `<synthetic>` として書く
  `No response requested.` だけの返答は除きます。
- `matched` は、`--around-records` か `--around-turns` が一致の前後に出したレコードでは `false`、
  それ以外のレコードでは `true` です。
- `matches` は、`--around-lines` を付けたとき、`--grep` か `--igrep` に一致した
  行とその前後の行を順に並べます。`field` はその行がある文字列で、呼び出し
  以外は `text`、呼び出しでは入力の中の場所（`input.command` や
  `input.edits[0].new_string` など）です。英数字・`_`・`-` 以外を含むキーは
  `input["a.b"]` のように引用します。
  `line` はその文字列での 1 始まりの行番号、`text` はマスク後の行、`matched` は
  パターンに一致した行かどうか、`spans` はその項目自身の `text` のどこに
  一致したかを、コードポイントで数えた `[start, end]` の組で示します。
  `first_match` の `text` は空白をまとめて切ったものですが、こちらは
  空白を残した行そのままです。`--message-chars` や `--tool-chars` で切ったときは
  切った先の組を除き、一致した行の前後の行では `[]` です。パターンは 1 行ずつ試すので、`^` と
  `$` は各行の先頭と末尾に一致します。また、行をまたぐ一致、呼び出しの
  キー名への一致、`\\` のように呼び出しを詰めた JSON のエスケープが要る
  一致では行が並ばず、レコードを全文で出します。`--around-lines` が無ければ、
  JSON と JSON Lines は一致した行だけを並べ、Markdown は行を並べずに
  レコードを全文で出します。`!` で始まらないパターンが無ければ
  `matches` は空です。
- `session_title_then` は、その行が書かれた時点のセッションのタイトルで、
  Claude Code が最初のタイトルを書く前は `null` です。Claude Code はタイトルを
  元になった依頼文の後に書くので、タイトルを変えた依頼文には変わる前の
  タイトルが付きます。`session_title` は最後のタイトルで、セッションの
  すべてのレコードに付きます。
- 打ち方が `rejection` の依頼文は、`AskUserQuestion` と `ExitPlanMode` 以外の
  ツールの呼び出しを却下したときに打ったコメントです。呼び出しの結果と同じ
  行にあるので、`source.uuid` は結果と同じで、ツール名は結果の `tool` で
  分かります。
- 打ち方が `answer` の依頼文は、`AskUserQuestion` のダイアログでユーザーが
  答えたものです。選んだ選択肢か自分の言葉で打った回答で、前後の
  Claude Code の定型文を除きます。質問を却下したときに打ったコメントも
  これに含みます。"clarify" を選んだときに Claude Code が書く定型文は
  コメントに含めず、コメントなしで却下した質問は依頼文になりません。
- 打ち方が `plan` の依頼文は、`ExitPlanMode` でプランを示されたときに
  ユーザーが答えたものです。承認したときとコメントなしで差し戻したときは
  Claude Code の定型文の最初の 1 文、コメントを付けて差し戻したときは
  そのコメントです。`answer` と `plan` も `rejection` と同じく、呼び出しの
  結果と同じ行にあります。
- 打ち方が `answer` の依頼文の `questions` は、Claude Code が
  した質問の一覧です。質問ごとに `question`、提示した選択肢を順に並べた
  `options`、ユーザーが書いたものを持ちます。書いたものは、選択肢の代わりや
  選んだものの後に自分の言葉で打った `typed` と、付けたメモの `notes` で、
  無ければ空です。選択肢は `label`、`description` と `preview`（どちらも
  無ければ空）、ユーザーが選んだかを表す `picked` です。
  Claude Code が本文とは別に記録する回答から読むので、それを記録しない
  バージョンの回答では `questions` は空です。選択肢も本文と同じくマスクしますが、
  `--grep` の検索対象には入らないので、パターンは本文にだけ一致します。
  Markdown と HTML では、`--fields` で `questions` を除かない限り、回答を本文の
  代わりにこの一覧で示し、選んだものに印を付けます。HTML ではプレビューを
  折りたたみます。質問を却下したときのコメントは、最後の質問に自分で
  打った回答として示します。ほかの打ち方では `questions` は空です。
- 打ち方が `plan` の依頼文の `approved` は、ユーザーがプランを承認したなら
  `true`、差し戻したなら `false` です。ほかの打ち方では `null` です。
  Markdown と HTML では、`--fields` で `approved` を除かない限り、`plan` を本文の
  代わりに `Approve` と `Reject`（日本語では承認と差し戻し）の 2 択の質問で
  示し、選んだ方に印を付けます。差し戻したときのコメントは、自分で打った
  回答として示します。Claude Code はダイアログに出した選択肢を記録しない
  ので、この文言は ccdig のものです。
- 打ち方が `plan` の依頼文の `plan` は、ユーザーが承認したプランか、
  差し戻したプランです。ユーザーが編集して承認したなら、編集後のプランです。
  Claude Code の定型文が承認したプランを繰り返さない古いバージョンの履歴では、
  呼び出しの入力のプランです。プランも本文と同じくマスクし、
  `--message-chars` で本文と同じく切りますが、`--grep` の検索対象には
  入りません。Markdown では選択肢の下にテキストブロックで出し、HTML では
  そこに折りたたんで出します。`--fields` で `plan` を除くと出ません。
  ほかの打ち方では `plan` は `null` です。
- 打ち方が `bash` の依頼文は、`!` で打ったシェルコマンドです。本文は
  打ったとおり `!` の後にコマンドを続けたものです。Claude Code は `!` を
  除き、それ以外は打ったとおりに記録します。打った依頼文と同じく `turn` を進めます。`bash` の `bash_output` は、コマンドが
  書いたもので、Claude Code がその次に書く行から読みます。標準出力の後に、
  次の行から標準エラーを続け、Claude Code が書いた文字参照は文字に戻します。
  本文と同じくマスクし、ツールの出力と同じく `--tool-chars` で切りますが、
  `--grep` の検索対象には入りません。Markdown ではコマンドの下に
  テキストブロックで出し、HTML ではそこに折りたたんで出します。`--fields` で
  `bash_output` を除くと出ません。ほかの打ち方と、ファイルに出力が無い
  コマンドでは、`bash_output` は `null` です。
- `final` は、履歴ファイルでそのターンの最後にある返答で `true` です。
  調べる内容を予告するような途中の返答の後に、そのターンが行き着いた返答です。
  絞り込みで何が残るかに関わらずファイル全体で決まり、まだ続いている
  ターンでは、その時点で最後の返答になります。思考ブロックでは常に `null` で、`--final` は思考ブロックを残します。
  Markdown と HTML はそうした返答の種類の後に `(final)`（`--lang ja` では
  `(最終)`）を書き、
  `records --type prompt,reply --final true --format md` でセッションを
  依頼文と各依頼の行き着いた先として読めます。`--final` は、`--superseded` と
  同じく `--around-records` と併用できません。応答の最初のレコードを `--final true`
  が除くと、その応答の `usage` は、同じ応答で次に残るレコードに移ります。
  残るレコードが無ければ、どこにも出ません。バックグラウンドのタスクが
  終わったときに Claude Code が書くタスク通知も応答を始めるので、通知ごとの
  最後の返答も `final` です。`reply_to` は返答の応答が何に答えたかで、
  `prompt` か `notification` です。どちらより前（サブエージェントの記録など）と
  思考ブロックでは `null` です。Markdown と HTML は、通知への最後の返答の後に
  `(final, to notification)`（`--lang ja` では `(最終、通知への回答)`）を書き、
  ターンが行き着いた返答と、その途中の通知への返答を見分けられるようにします。
  `--final true` のときは、出したテキストの依頼文のうち、
  絞り込みに関わらずファイル全体でそのターンに返答の無いもの（中断したターンなど）の数を
  stderr に 1 行書きます。返答を求めないシェルコマンドとスラッシュコマンドは数えません。
- `superseded` は、ユーザーがファイル内で後から別の依頼文を代わりに
  送った依頼文で `true` です。同じ行の後に続く依頼文のことで、Esc で
  依頼文を書き直したときや、返答を中断して送り直したときに生じます。
  `rejection` に代わりの依頼文が付くことはありません。
- `denial` は、呼び出しが実行されなかった理由を表す Claude Code の名前で、
  `user-rejected`・`permission-rule`・`automode-blocked`・`cancelled`
  などです。実行されたときは `null` です。Claude Code がこれを記録する前の
  セッションでは、結果のテキストから `user-rejected` だけを読みます。
  どの理由でも `status` は `error` です。
- 依頼文は、貼り付けたテキストを Claude Code が書いた位置に
  `<pasted_content id="...">` タグで囲んだまま持ちます。縮めるのは
  `digest` と、`sessions` の `first_prompt` だけです。打った文だけを読むときは、jq でタグごと除きます。

  ```sh
  ccdig records --type prompt | jq '.text |= gsub(
    "<pasted_content id=\"[0-9a-f]+\">(.|\n)*?</pasted_content id=\"[0-9a-f]+\">"; "")'
  ```

- `agent_version` は、その行を書いた Claude Code のバージョン（`2.1.326` など）です。
  このキーより古い履歴では `null` です。
- `permission_mode` は、Claude Code が依頼文の行に記録したモード
  （`default`・`plan`・`auto` など）です。行に記録が無ければ `null` で、
  スラッシュコマンドや古いセッションでは Claude Code が書きません。
- `subagent` は、セッション本体では `null` で、サブエージェントでは
  `agent-1a2b` のようなファイル名です。サブエージェントのレコードは、
  そのセッションの `session` と `session_title` を持ちます。セッション
  本体の transcript の最終書き込みが `--since` より前なら、タイトルは `null` です。
- `subagent_type`・`subagent_description`・`parent_tool_use_id` は、
  サブエージェントがどう起動されたかを表します。順に、`Explore` のような種別、
  呼び出し側が書いた目的（本文と同じくマスクします）、起動した呼び出しの
  `tool_use_id` です。その呼び出しはセッション本体の transcript にあり、
  別のサブエージェントが起動したサブエージェントなら、そのサブエージェントの
  transcript にあります。つまり、サブエージェント自身のファイルの外でその
  `tool_use_id` を持つレコードが親です。値はサブエージェントの transcript の隣の
  `.meta.json` から取ります（Claude Code が書く形式を観測したもの）。
  セッション本体、そのファイルが無いとき、書かれていないとき（呼び出しから
  起動されない、フォークしたサブエージェントで動くスキルなど）は `null` です。
- `input` は `tool_use` ブロックの入力に、Claude Code が行の
  `wireToolInputs` に保存した切り詰められていない値を重ねたものです。
  そのため、`ExitPlanMode` の `plan` のようにモデルが送らなかったキーも
  残ります。
  呼び出しが見つからなかった結果は、`tool` も `input` も `null` です。
- `ExitPlanMode` の `plan` と `planFilePath` は Claude Code が計画ファイルから
  書き足します。そのため、計画ファイルをまだ書いていなかったとき（計画ファイルを
  呼び出しと同じメッセージで書いたときなど）は、入力を `{}` と書きます。
  `input` に `plan` が無いか空の呼び出しは、transcript でその前にあった、
  `.claude/plans/` 以下のファイルへの `Write` の `content` を `plan` に、
  そのパスを `planFilePath` に補います。使うのは、`planFilePath` が指す
  ファイル、無ければ一つ前の `ExitPlanMode` の呼び出し以降に最後に書いた
  ファイルです。結果がエラーの `Write`（ユーザーが却下したときなど）は
  使いません。その後に同じファイルへの `Edit` か `MultiEdit` があったときも、
  中身が分からないので補いません。補えなかった呼び出しは
  `plan_missing: true` を持ち、`input` は元のままです。`ExitPlanMode` の
  ほかの呼び出しは `plan_missing: false`、ほかのツールの呼び出しは
  `plan_missing: null` です。`plan_source` は `input` の計画の出どころで、
  Claude Code が入力に書いたものなら `input`、プランファイルから補ったものなら
  `file`、計画が無いときとほかのツールでは `null` です。種類が `plan` の依頼文の計画も、
  同じ入力から取ります。計画は次のように読めます。

  ```sh
  ccdig records --type call --tool ExitPlanMode | jq -r 'select(.plan_missing | not) | .input.plan'
  ```

- `usage` は応答のトークン数です。「トークン数」の節を参照してください。
- `timestamp` は、`sessions` のレコードの時刻と同じく、`--tz` のゾーンの
  その時点のオフセットを付けた RFC 3339 で、
  `2026-10-13T10:00:01+09:00` のように書きます。日を区切ったゾーンで
  時刻を読めます。UTC は `Z` と書きます。

### トークン数

`usage` は応答のトークン数を持ちます。

```json
{"input":12,"output":340,"cache_read":51000,"cache_creation":800}
```

- 1 回の応答は同じトークン数を持つ複数の行に分けて書かれるため、ファイルの
  中で、その応答のうち絞り込みで残った最初の返答・思考ブロック・呼び出しだけが
  値を持ちます。残りと、
  トークン数の無い行は `null` です。
- 記録を足しても全体になるとは限りません。思考だけの応答のように返答も
  呼び出しも無い応答は、`--type thinking` でそのブロックを出さない限り、
  トークン数を載せる記録がありません。`--type` や
  絞り込みで記録がすべて外れた応答も同じです。
- `sessions` のレコードは最後に、範囲内のセッションの応答を 1 回ずつ足した
  同じ 4 つのキーを `usage` に持ちます。そのため `sessions` は assistant の
  行も読みます。
- `stats` のレコードの `usage` は、そのレコードが運ぶトークン数の合計です。
  1 回の応答は 1 回だけ数え、記録が 1 件でも残った応答だけが入るので、
  `sessions` の合計とは一致しません。`--by tool`・`command`・`type`・`kind`・
  `denial`・`status`・`grep` では 1 回の
  応答の記録が別々のグループに入るので `usage` は `null` で、
  `--sort output-tokens` と `--sort cache-read-tokens` はエラーです。トークン数を運ぶ記録が
  無いときと、`--type prompt` のように `--type` がトークン数を運ぶ
  種類をどれも選ばないときも `null` です。このとき
  `--sort output-tokens`・`--sort cache-read-tokens` はエラーです。

### JSON の包み

`--format json` は、レコードをバージョンと実行時のフラグで包みます。

```json
{"schema_version":26,"filter_version":"strict-v6","version":"0.1.5",
 "run":{"since":"2026-10-05","until":"2026-10-11","tz":"Asia/Tokyo",
        "mask":["email","user"],"mask_values":["repo","person"],
        "no_mask":false},
 "items":[...]}
```

| キー | 中身 |
| --- | --- |
| `schema_version` | レコードや包みのキーが増えたり、減ったり、意味が変わったりするたびに上がる番号 |
| `filter_version` | 「依頼文とみなすもの」の節のルールセットの名前。ルールの変更で残る依頼文が変わりうるときは必ず変わる |
| `version` | 文書を書いたバージョン。`ccdig version --format json` と同じ |
| `run` | 指定されたままの `--since`・`--until`・`--tz`（指定が無ければ `null`）、`--mask` の名前、`!` 付きの外したルールの名前、値を除いた `--mask-values` のラベル、`--no-mask`。レコードの欠けが履歴の欠落なのか、狭い条件で実行したためなのかを見分けられる |
| `items` | レコード |

スクリプトは出力を読む前に、`ccdig version --format json` で `schema_version` と
`filter_version` を確かめられます。

### Markdown

`records --format md` は、出すレコードの件数を種類別に、`--around-records` が
前後のレコードとして足した件数、結果を出す呼び出しの件数と合わせて最初に示します
（例: `- Records: 7 (prompt 4, call 3) + 2 context, 3 calls with their results`）。0 件なら
`- Records: 0` です。`sessions` と `stats` は、出すセッションかグループの
件数を最初に示し、`sessions` の検索では一致の件数も種類別に示します。
セッションの表には、`records --session` と `--project` に渡せる
`Session` 列と `Project` 列があります。Markdown は、ダイジェストも含めて、見出しとコードフェンスの
前後には要らない空行を入れず、段落の間、表の前、`---` の前の空行は残します。

`records --format md` は、履歴ファイルごとのレコードを 1 つの見出しの下にまとめ、
見出しにはプロジェクト、セッションと、表示しているレコードに出てくるモデル・権限モード・
Claude Code のバージョンを、初めて出た順に 1 回ずつ記します。
各レコードは秒までの時刻、依頼文の後ならターン番号、種類の見出しの下に置きます。
`ExitPlanMode` のプランのように、呼び出しの入力のうち複数行にわたる文字列は、
残りの入力の後に `input.plan` のようなキー名を付けたテキストブロックで出し、
書かれたとおりに読めるようにします。
`Edit` は `old_string` と `new_string` を 1 つの `diff` ブロックで出し、
取り除く行に `-`、入れる行に `+` を付けます。
`Edit` は置き換える部分のテキストしか持たないため、比較はしません。
呼び出しは入力の下に結果を出し、その結果は、
`--around-lines` が一致した行を並べるときと、検索がその結果に一致して呼び出しには
一致しなかったとき（呼び出しは前後のレコードとして出ます）を除いて、単独では
出しません。`--limit` は JSON と同じく呼び出しの下に出した結果も数えるので、
Markdown と HTML には上限より少ないレコードが出ることがあります。
ツールの出力が JSON のオブジェクトか配列なら字下げし、`\u65e5` のような
エスケープを戻します。JSON と JSON Lines は、ツールが書いたままにします。
各レコードの見出しの末尾には、セッション ID の先頭 8 文字を付けます。`grep` などで
見出しだけを読んでも、どのセッションのレコードか分かります。`--fields '!session'` で
省け、HTML には書きません。サブエージェントのレコードは、自分の見出しのセッションの前にも
サブエージェント名を付けます（例: ``### 2026-10-13T10:25:01+09:00 - Tool call -
`Read` (ok) - `agent-1` - `aaaaaaaa` ``）。セッション本体のレコードと見分けられます。
この例のとおり、呼び出しの見出しにはツール名と、結果を持つときはその成否
（`(ok)` か `(error)`）も付けるので、失敗した呼び出しを見出しで探せます。
サブエージェントの transcript の見出しには、種別と、1 行にまとめた目的も
出します（例: ``- Subagent type: `Explore` ``）。

`--around-lines` を付けると、レコードは全文の代わりに一致した行を出します。
隣り合う行のかたまりごとに、どの行か、そのうちどれが一致したかを箇条書きで
示し、その後に行をテキストブロックで置きます。行番号はブロックの外に置くので、
ツールが読んだファイルの行番号など、本文の中の数字とは混ざりません。

````markdown
- Lines 41-43, matched 42
```text
...
```
````

Markdown とダイジェストの出力は、履歴のフィールドを信頼できない入力として
扱います。C0 の制御文字と DEL は、ESC の `␛` や単独の CR の `␍` のように
Control Pictures の記号で出し、C1 の制御文字と双方向テキストの上書き文字は
U+FFFD に置き換え、メタデータは 1 行にまとめ、タイトルはインラインの Markdown と HTML を
エスケープし、ダイジェストの依頼文はコードスパンに入れます。エスケープするのは
Markdown の構造を変える文字だけなので、`!gps > out & done` のように、`!` と行の途中の `>`、
文字参照を始めない `&` はそのまま出します。

### HTML

`records --format html` は 1 枚のページを標準出力に書きます。保存はリダイレクトで行います。
ページの先頭には、Markdown と同じ件数行と、ルールごとにマスクした件数を出します。マスクしていないときは `Not masked (--no-mask)` に当たる文言を出します。
transcript ファイルごとの区切りには、プロジェクト、セッション、Markdown と同じモデル・権限モード・Claude Code のバージョン、ブランチと、表示している記録のうち最も早いものと遅いものの時刻を出します。
絞り込みで両端の記録が落ちることがあるので、これはセッションの開始と終了の時刻ではありません。
各レコードは時刻・ターン・種類の見出しの下に置き、種類・行の ID・行の中のブロック番号から作った `id` を付けます（`reply-3f2a9c1e-…-0` など）。
絞り込みを変えても同じレコードへのリンクは変わりません。
行に ID がないレコードには、ページの中での位置から作った値を付けます（`r7` など）。

- 呼び出しは 1 行に折りたたみます。その行には、ツール名、入力の
  `command`・`file_path`・`pattern`・`url`・`query`・`description`・
  `skill`・`path` のうち最初にあるものの 1 行目（80 字で切る）、
  `ok`・`error`・`denied`・`no result` のバッジ（日本語では成功・エラー・却下・結果なし）を出します。
  結果はその中にさらに折りたたみます。Markdown と同じく単独で出る結果は、
  呼び出しへのリンクを持ち、呼び出しからも結果へリンクします。
- サブエージェントのレコードは、それを起動した呼び出しがページにあれば
  （`--type prompt,reply,call --subagents` のとき）その呼び出しの中に出し、
  なければ Markdown と同じくセッションの後ろの独立した区切りに出します。
- 要約は、文脈を圧縮した位置を示す区切りとして出し、本文は折りたたみます。
- `Edit` は Markdown と同じ形で変更を出し、取り除く行と入れる行を色分けします。
  コピーしても読めるよう、`-` と `+` は残します。
- 返答・思考・要約は Markdown として描画します（表と取り消し線を含む）。
  依頼文・入力・出力は書かれたままに出します。`--around-records` が足したレコードは
  薄く出し、`--around-lines` が並べる行のうち一致した行を強調します。
- 長い出力は切らず、枠の中でスクロールします。切るときは `--tool-chars` を使います。
- ページはシステムのダークモードに従います。印刷や PDF への保存では、
  Chrome と Edge 131、Firefox 143、Safari 18.4 以降なら折りたたみがすべて
  開きます。それより古いブラウザでは、先に折りたたみを開いてください。

ページは Markdown と同じく履歴のフィールドを信頼できない入力として扱い、さらにスクリプトを動かさず、外部から何も読み込みません。
`Content-Security-Policy` で、ページに書いたスタイルだけを許します。
本文はエスケープし、返答の中の生の HTML は文字として出し、リンクは `http` と `https` のアドレスだけを残し、画像は代替テキストだけを出すので、ページを開いても通信は起きません。

`sessions --format html` と `stats --format html` は、Markdown の表を 1 枚のページにします。
先頭はタイトル・件数行・マスクの状況で、records のページと同じです。
列は Markdown と同じで、数値は右寄せにし、時刻は `<time>` 要素で出します。
ID・パス・名前は折り返さず、ページより広い表はその中で横にスクロールします。

ページをチームの外に出す前に、次を確かめてください。

1. 内容に合わせたマスクを付けて作る。たとえば
   `--mask email,ip,user --mask-values @secrets.json` と
   `--mask-report text` を付けます。
2. 標準エラーに出た件数が、ページの先頭の件数と同じかを確かめる。
3. ページを開き、折りたたみを開くか印刷プレビューで、どのルールも知らない
   名前・パス・値がないかを通して読む。マスクが見つけるのは知っている形だけで、
   顧客が伏せておきたいものまでは知りません。

## 読むもの

### 依頼文とみなすもの

`user` エントリは、次のいずれかに当てはまると、最初に当てはまった理由で
除かれます。

1. `isMeta`・`isSidechain`・`isCompactSummary` のいずれかが付いている
2. `origin.kind` が `human` 以外である
3. `tool_result` ブロックを持つ。ただし、ユーザーがコメントを添えて
   呼び出しを却下した行なら、コメントを打ち方が `rejection` の依頼文として残す
   （下の 2 つの呼び出しなら `answer` か `plan`）。
   `AskUserQuestion` か `ExitPlanMode` の呼び出しに答えるブロックなら、
   答えを打ち方が `answer` か `plan` の依頼文として残す
4. `<system-reminder>`、`<task-notification>`、`<local-command-…>`、
   `<bash-stdout>`、`<user-prompt-submit-hook>` などのハーネスのタグで始まる。
   ただし、`!` で打ったシェルコマンド（`<bash-input>`）なら、コマンドを
   打ち方が `bash` の依頼文として残し、次の行の `<bash-stdout>` にある
   出力を持たせる
5. 空であるか、`[Request interrupted by user` の印である

ルール 4 は `origin.kind` が `human` でも適用されます。Claude Code は `!` に
よるシェルエスケープの出力も人間の入力として記録するためです。Claude Code が
`origin` を書くようになる前に記録されたセッションでは、ルール 2 を飛ばします。
思考ブロックは `--type thinking` のときだけ、本文が残っているものに限って出力します。

### ファイル

- 読むのは通常のファイルだけです。`<root>/<project>/<session>.jsonl` と、
  `--subagents` を付けたときは `<root>/<project>/<session>/subagents/*.jsonl`
  も読みます。`records` は、読むサブエージェントの transcript ごとに、隣にある
  同じ名前の `.meta.json`（1 MiB まで）も読みます。無いものと通常のファイルで
  ないものは何も表さず、読めないものやデコードできないものは警告します
  （`--on-skip fail` はこの警告も数えます）。
- シンボリックリンクはたどりません。
- `--root` が通常のファイルなら、名前によらず zip として読みます。名前が
  `.zip` で終わってもディレクトリならディレクトリとして読みます。zip でない
  ファイル、central directory が途中で切れた zip、複数のディスクに分けた zip は、
  終了ステータス 1 で止まります。zip の中のルートは zip の直下で、直下に
  `projects/` だけがあるときは（`~/.claude` で `zip -r x.zip projects` を
  実行して作った zip の形）そこです。`<zip>#<dir>` はディレクトリを指定し
  （例えばホームディレクトリで作った zip なら `x.zip#.claude/projects`）、
  `<zip>#` は直下を指します。zip に無いディレクトリを指定すると、終了
  ステータス 1 で止まります。値は最後の `#` で分けるので、zip のパスの `#` は
  そのまま書けますが、`<dir>` には含められません。値の全体と同じパスの
  ファイルがあれば、そのファイルを読み、`#` は名前の一部とみなします。
- zip でも、ディレクトリと同じエントリを読みます。シンボリックリンクの
  エントリ、名前が絶対パスのものや `..` を含むもの、データがほかのエントリと
  重なるもの（同じデータを何度も展開させる zip bomb の形）は読まず、ルートの
  下にあれば警告します。Finder が
  リソースフォークを置く `__MACOSX/` の下も読みません。名前は UTF-8 として読み、
  UTF-8 でなければコードページ 437 として読みます。区切りの `\` は `/` とみなし、
  先頭の `./` は除きます。新しい版を追記する更新で同じ名前が 2 回以上ある
  ときは、最後のエントリを読みます。
  読むのは stored と deflate のエントリだけです。暗号化したもの、ほかの方式で
  圧縮したもの、サイズや CRC-32 が zip の宣言と合わないものは警告し
  （`--on-skip fail` はこの警告も数えます）、宣言したサイズより多くは
  読みません。`file` キーはエントリを `<zip>#<name>` の形で示します。例えば
  `backup.zip#projects/-Users-alice-blog/<session id>.jsonl` です。
- エントリの最終更新時刻（`modified_at` に出る）は、zip にある Info-ZIP の
  拡張タイムスタンプ（UTC）です。`--since` は、その初日より前に書かれた
  エントリを、ファイルと同じく読まずに飛ばします。拡張タイムスタンプが
  無ければ DOS 時刻を、`--tz`、`TZ`、システムの順に決まるゾーンで読み、
  そのエントリは必ず読みます。DOS 時刻はゾーンを持たないので 1 日ずれることが
  あり、1980-01-01 に固定する書き込み器もあるためです。
- 再開したセッションは以前のエントリを繰り返しますが、両方の transcript を
  同じ実行で読めば、各エントリ（`uuid` と行内の位置で識別）は元の
  セッションで 1 回だけ出力されます。Claude Code はコピーに新しい
  セッションの ID を書くので、新しい ID の `--session` ではコピーも出ます。

### 読み飛ばす行

読めないディレクトリやファイル、デコードできない行、タイムスタンプのない行、
64 MiB を超える行は飛ばして stderr に報告し、残りの出力はそのまま書きます。
終了コードは 0 のままですが、`--on-skip fail`（または `CCDIG_ON_SKIP=fail`）
を付けると、出力を書いたうえで終了コード 4 で終えます。スクリプトは、
不完全な出力で前回の結果を置き換えずに済みます。

### 終了コード

終了コードで、実行がなぜ終わったかが分かります。スクリプトは、`--forbid` が
名前を見つけたのか、フラグを打ち間違えたのかを見分けられます。

| コード | いつ |
| --- | --- |
| 0 | 出力を書いた |
| 1 | 実行に失敗した。ファイルを読めない、出力を書けないなど |
| 2 | コマンドラインの誤り。知らないフラグ、フラグが受け付けない値、一緒に使えないフラグ |
| 3 | `--forbid` が探すものを見つけた。何も書いていない |
| 4 | `--on-skip fail` で入力を読み飛ばした。出力は書いた |

エラーは stderr の `ccdig: ` に続く 1 行です。フラグが受け付けない値のときは、
受け付ける値をその行に並べます。例:
`invalid value 'tool_call' for '--type <TYPE>': use call, prompt, reply, result, summary, or thinking`。

## マスク

`--no-mask` を付けない限り常に有効です。セッションのタイトル、ツールの
入力に含まれるすべての文字列、ツールの結果もマスクします。

### 組み込みのルール

次のルールは常に有効で、一致した部分を `***REDACTED***` に置き換えます。

- AWS の認証情報: `AWS_SECRET_ACCESS_KEY` 形式の名前に `=` か `:` が続く
  もの、credentials ファイル、`aws sts` の JSON（`SecretAccessKey`、
  `SessionToken`）、単独の `AKIA` / `ASIA` アクセスキー ID
- GitHub（`ghp_`、`gho_`、`ghu_`、`ghs_`、`ghr_`、`github_pat_`）、GitLab、
  npm のトークン
- Anthropic と OpenAI の `sk-` キー、Google の API キー・OAuth トークン・
  クライアントシークレット、Stripe のキーと Webhook シークレット、SendGrid
  のキー
- Slack のトークンと Webhook URL、JWT
- `Authorization` ヘッダーの認証情報と `Bearer` トークン
- URL 中のパスワード（`postgres://user:…@host`）と、`mysql` などの `-p` に
  続けて書いたパスワード
- PEM と PGP の秘密鍵ブロック
- 認証情報らしい名前に代入された値:
  - 形は `name=value`、`name: value`、`name => value`、`--name=value`、
    `?name=value`、エスケープされた JSON 内の同じ形
    （`\"password\":\"...\"`）、パスワードとトークンを表す日本語です。
    引用符で囲まれた値は閉じ引用符までマスクするため、空白を含む
    パスフレーズも丸ごと隠れます。引用符のない値は印字可能な ASCII に
    限るため、区切りの後に続く文章は残ります
  - 名前は `_`・`.`・`-` と camelCase で分割します。`token`・`secret`・
    `password` のような強い語は、単独でもパートの末尾でも該当し
    （`PGPASSWORD`）、`key` や `auth` のような弱い語は、別のパートと
    並んだときだけ該当します（`api_key` は該当し、`key` は該当しない）
  - パスや URL、データベースのキーを表す名前（`token_path`、
    `primary_key`）、数量を表す名前の後の数字（`token_limit: 100000`）、
    参照（`$VAR`、`ENV[...]`、`<placeholder>`、`%s`、`\u0000`）、コード
    （`self.token`、`config[`、`last_token`）、型名（`token: string`）で
    ある値はそのまま残します
  - 認証情報の属性や使う場所を表す語で終わる名前（`tokenEndpoint`、
    `tokenHost`、`credentialProviderVendor`、`secret_name`。語は
    `callback`・`domain`・`endpoint`・`host`・`issuer`・`kind`・`name`・
    `provider`・`redirect`・`server`・`type`・`vendor`）の後では、ラベルの
    形の値（`CustomOauth2`、`my-app/prod/db`）と、ユーザー部・クエリ・
    フラグメント・ランダムらしいパスの部分のない URL
    （`https://api.box.com/oauth2/token`）を残します。ランダムらしい値は
    そこでも伏せ、ほかの認証情報らしい名前の後の URL もすべて伏せます。
    Webhook のようにパスに秘密を持つ URL があるためです
- ツールの入力では、認証情報を表すキーの下の文字列（`{"password": "..."}`
  など）を、同じ基準でマスクします

### 追加のマスク

次のマスクは既定では切ってあります。`--mask` で、どのコマンドにも足せます。
`--mask email,user` のように、カンマ区切りでも繰り返しでも指定できます。

| 値 | マスクするもの |
| --- | --- |
| `aws-account` | 文脈のある 12 桁の AWS アカウント ID。ARN の中、`Account`・`AWS_ACCOUNT_ID`・`OwnerId`・`AWS` のプリンシパルなどの名前への代入、ECR・S3・コンソールのサインインのホスト名、`--account-id` や `--owners` の後、`PS1` や `PROMPT` の括弧の中、「アカウント」の直後（カンマ区切りの並びも含む）と、同じ行か、見出しならその次の行の括弧の中。括弧の中の ID の隣にあるプロファイル名やアカウント名も伏せる。単独の 12 桁は残す |
| `aws-profile` | 文脈のある AWS のプロファイル名。`--profile` の後、`AWS_PROFILE`・`AWS_DEFAULT_PROFILE`・`profile` キーへの代入、`[profile name]`・`[sso-session name]`・認証情報ファイルの見出し、`source_profile`。文中の名前は残す |
| `email` | メールアドレス。`git@github.com:` のような SSH のリモートは除く |
| `git-name` | git config の `user.name`。大文字・小文字を問わない。未設定ならコマンドは失敗する。URL やパスの中でも伏せるので、GitHub の owner 名と同じなら `https://github.com/<name>/repo` の owner も伏せる。残したいときは `git-email` だけを指定する |
| `git-email` | git config の `user.email`。大文字・小文字を問わない。未設定ならコマンドは失敗する |
| `git-user` | `git-name` と `git-email` の両方。どちらかが未設定ならコマンドは失敗する |
| `ip` | `127.x.x.x`・`0.0.0.0`・`255.255.255.255` 以外の IPv4 アドレスと、3 グループ以上の IPv6 アドレス |
| `user` | ユーザー名（`$HOME` の最後の部分）。大文字・小文字を問わず、区切りが `.`・`_`・`-` のどれでも。そのため `-Users-alice-b-blog` のようなプロジェクトのディレクトリ名の中でも |

これらのマスクと `--mask-values` は、本文でないフィールド、つまり
`project`・`cwd`・`branch`・ファイルのパス・`tool`・`model`・
`skill`・`subagent`・`subagent_type`・`command`・ツールの入力のキーと、stderr の警告にもかかります。
ツールの入力のキーには組み込みのルールもかけるので、トークンのような秘密が
キーになっていてもマスクされます。

- マスクした結果、前のキーと同じになったキー（伏せたファイルのパス 2 つ
  など）には `#2`・`#3` と番号を付け、どちらの値も残します。
- IPv4 のルールは `1.2.3.4` のような単独のバージョン番号とアドレスを区別
  できないため、それもマスクします。`v1.2.3.4` のように英字やドットの後に
  続くものは残ります。
- ユーザー名と `git-name`・`git-email` は、英数字以外の文字の後に加え、
  色（`ESC[31m`）などの端末の制御シーケンスとその表記（`\e[31m`、
  `\033[31m`）、パーセントエンコード（`%2F`）、エスケープした改行（`\n`）の
  後でもマスクします。`malice` のように別の英字のすぐ後に続くものは残ります。
- 下の名前だけのような、ユーザー名の一部だけの形は残ります。伏せたいときは
  `--mask-values` に書いてください。
- ID から離れて単独で出る AWS のアカウント名は残ります。伏せたいときは
  `--mask-values` に書いてください。

### ラベル付きの値

`--mask-values` は、ラベルから値の一覧への JSON オブジェクトにある値を、
どこに現れても、書いたとおりに（大文字と小文字を区別して）マスクします。

```json
{"repo": ["acme-billing", "acme-portal"],
 "person": [["Taro Yamada", "yamada"], "Hanako Sato"],
 "": ["secret-word"]}
```

- ラベルの下の値は、ラベルと番号を全角の角かっこで囲んだものに置き換わり、
  番号はラベルごとに渡した順に振ります。`acme-billing` は `［repo1］`、
  `acme-portal` は `［repo2］` になるので、名前を伏せたまま 2 つの
  リポジトリのレコードを区別できます。
- 値の代わりに一覧を書くと、その中の表記はどれも同じ番号になり、
  `Taro Yamada` と `yamada` はどちらも `［person1］` です。
- `""` の下の値は `***REDACTED***` になります。
- 先頭が `@` なら、`--mask-values @secrets.json` のようにオブジェクトを
  ファイルから読みます。
- 繰り返し指定でき、番号はオブジェクトをまたいで続き、2 回渡した値は最初の
  ラベルのままです。
- 形の崩れたオブジェクトを渡すとコマンドは止まります。

### 件数の報告

`--mask-report text` は、出力の後で stderr に、出力したレコードの中で各
ルールが何回マスクしたかを多い順に書きます。

```text
ccdig: masked 3 by github-token, 2 by values/repo, 1 by email
```

`--mask-report json` は同じ内容を 1 つのオブジェクトで書きます。

```json
{"masked":{"github-token":3,"values/repo":2,"email":1}}
```

`--reveal-masked` は、伏せた値ごとの件数を多い順に書き足します。リポジトリの
URL の中の `git-name` のように、マスクが伏せすぎていないかを手元の端末で
確かめられます。`--mask-report` がないときの既定の `text` では、件数の行に
続けて値ごとに 1 行書きます。

```text
ccdig: masked 2 by values/repo, 1 by git-name
ccdig: masked 2 by values/repo: "acme-billing"
ccdig: masked 1 by git-name: "alice"
```

`json` では、同じオブジェクトの `revealed` に入れます。

```json
{"masked":{"values/repo":2,"git-name":1},"revealed":{"values/repo":{"acme-billing":2},"git-name":{"alice":1}}}
```

- 絞り込みや `--limit` で出力しなかったレコードは数えません。
- 値そのものを書くのは `--reveal-masked` だけで、`text` では引用符で囲み、
  制御文字はエスケープして stderr にだけ書きます。出力と HTML のページの
  先頭は付けないときと同じです。値は伏せた秘密そのものなので、この出力は
  共有したりログに残したりしないでください。また、Claude Code の中ではなく
  自分の端末で実行してください。Claude Code の中で実行すると値がトランスクリプトに
  引用された形で残り、後で同じ値をマスクしても一致しないことがあります。
- 数えるのは各レコードの全フィールドで、形式が省くフィールドも数えます。
  Markdown と HTML は JSON のツールの出力を字下げし、デコードで現れた文字列も
  マスクするので、同じレコードでも `--format jsonl` より件数が多くなることが
  あります。HTML のページの先頭には報告と同じ件数が出ます。Markdown・HTML・
  `digest` はフィールドを省いたり本文を切ったりするので、見えるマスクが件数より
  少ないことがあります。

| ルールの名前 | 数えるもの |
| --- | --- |
| `aws-key-id`・`credential-assignment` など | 組み込みのルール。見つけるものの名前が付いている |
| `credential-key` | ツールの入力で、キーを理由に丸ごと伏せた文字列 |
| `email`・`ip` など `--mask` の値 | そのマスク。`git-user` は `git-email` と `git-name` に分けて数える |
| `values` | `--mask-values` の `""` の下の値 |
| `values/` とラベル | `--mask-values` のそのラベルの下の値 |

組み込みのルールが秘密でない値を伏せたときは、報告でルールの名前を確かめ、
先頭に `!` を付けた `--mask` でそのルールを外します。ほかのルールは
そのまま効きます。シェルが `!` を解釈するので、値は引用符で囲みます。

```sh
ccdig records --session 1a2b --format md --mask '!credential-assignment'
```

- 外せる名前は上の表の組み込みのルールの名前です。知らない名前はエラーに
  なります。
- `credential-assignment` は認証情報らしい名前の後の値、`credential-key` は
  ツールの入力でそうしたキーの下の文字列を伏せるルールで、片方を外しても
  もう片方は残ります。
- `--format json` の `run.mask` には、外したルールが `!` 付きで載ります。
  どの形式でも、出力の後に標準エラーへ外したルールを 1 行書くので、
  `CCDIG_MASK` で外したルールも見落としません:
  `ccdig: left out of masking: credential-assignment; the secrets it finds are not masked`。

### 制約

- `--no-mask` は、秘密情報も含めて書かれたとおりに出します。自分の端末で
  マスクの結果を確かめるためのものです。
- パターンは特徴的なプレフィックスか認証情報らしい名前を手がかりにするため、
  それを持たない秘密情報は見逃します。たとえば空白で区切った
  `--password value` や、`snake_case` の識別子のように見える値です。
  属性を表す名前の後のラベルの形の秘密も、`DB_PASSWORD_NAME=hunter2` の
  ように残ります。
- ツールの結果には、ツールが読んだもの、つまりファイルの中身・環境変数・
  コマンドの出力がそのまま入ります。
- `records` が呼び出しと結果に出すツールの入力には、`Write` の呼び出しの中身のように、
  書いたものが入ります。

マスクは安全網として扱い、出力を共有する前に自分で中身を確かめてください。
`--forbid` がその助けになります。
顧客名やリポジトリ名など外に出せないものを 1 行 1 つの正規表現で並べておけば、マスクした後の出力にどれかが残っている限り、何も書かずに終了コード 3 で止まります。
大文字と小文字を区別しないときはパターンに `(?i)` を付けます。
書き出す形のままの出力に加えて、形式がエスケープや強調をする前のレコードの文字列も見るので、`Johnson & Johnson` は、ページに `Johnson &amp; Johnson` と書かれていても止めます。
`--fields` で外したキーは見ません。
