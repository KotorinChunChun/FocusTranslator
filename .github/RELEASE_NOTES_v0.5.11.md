原文に `\u5f85\u3063\u305f` と書かれていれば、翻訳画面で「待った」と読めます。

[アプリの概要と使い方（README）](https://github.com/KotorinChunChun/FocusTranslator/blob/v0.5.11/README.md)

## ダウンロード

Windows 11 x64 向けです。使い方に合わせて1種類を選んでください。

| 使い方 | ファイル |
| --- | --- |
| 単体でインストール | `FocusTranslator-Standalone-0.5.11-Setup.exe` |
| KotorinToysの一覧から導入・更新 | `FocusTranslator-0.5.11-setup.exe`（管理用。KotorinToys本体は含みません） |
| フォルダーに展開して利用 | `focus-translator_v0.5.11.zip` |

`FocusTranslator-packages.json` は管理用の配布台帳、`focus-translator_v0.5.11_SHA256SUMS.txt` はファイルの照合用です。

[EdgeでGitHub Releasesからダウンロードする手順](https://github.com/KotorinChunChun/KotorinToys/blob/main/docs/github-release-download-edge.md)

## インストール・更新

単体版はFocusTranslatorを終了してから `Standalone` の付いたファイルを実行します。ZIP版は新しいフォルダーに展開して `focus-translator.exe` を起動します。KotorinToysで管理中の方は一覧で「アップデート」を選んでください。設定と履歴を引き継ぐには同じ種類で更新してください。

## 署名

アプリ本体と単体版セットアップにはKotorinChunChunの開発者署名とタイムスタンプがあります。自己署名のため、環境によっては発行元が信頼されていないと表示されます。管理用セットアップは未署名で、KotorinToysが配布台帳のSHA-256を照合します。

## 主な変更

- 原文の `\uXXXX` を文字に変換して【Unicodeデコード結果】に表示します。絵文字のように2組で1文字になる形式も読めます。
- 以前からあるパーセントデコードと同じく、変換に翻訳エンジンを使いません。両形式が混在するときはUnicodeを優先し、二重に変換しません。
- 単体版のファイル名に `Standalone` を追加しました。

[不具合の報告](https://github.com/KotorinChunChun/FocusTranslator/issues)
