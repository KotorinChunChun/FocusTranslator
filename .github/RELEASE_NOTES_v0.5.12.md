翻訳結果に、使用中の候補とお気に入りが並びます。「その他」で☆を押すと、よく使う候補を登録できます。

字幕などを一度囲むと、同じ場所の文字が変わるたびに訳文を更新できます。範囲指定翻訳の結果で「継続翻訳を開始」を押してください。ツールを切り替えず、そのまま読み続けられます。

[アプリの概要と使い方（README）](https://github.com/KotorinChunChun/FocusTranslator/blob/v0.5.12/README.md)

## ダウンロード

Windows 11 x64 向けです。使い方に合わせて1種類を選んでください。

| 使い方 | ファイル |
| --- | --- |
| 単体でインストール | `FocusTranslator-Standalone-0.5.12-Setup.exe` |
| KotorinToysの一覧から導入・更新 | `FocusTranslator-0.5.12-setup.exe`（管理用。KotorinToys本体は含みません） |
| フォルダーに展開して利用 | `focus-translator_v0.5.12.zip` |

`FocusTranslator-packages.json` は管理用の配布台帳、`focus-translator_v0.5.12_SHA256SUMS.txt` はファイルの照合用です。

[EdgeでGitHub Releasesからダウンロードする手順](https://github.com/KotorinChunChun/KotorinToys/blob/main/docs/github-release-download-edge.md)

## インストール・更新

単体版はFocusTranslatorを終了してから `Standalone` の付いたファイルを実行します。ZIP版は新しいフォルダーに展開して `focus-translator.exe` を起動します。KotorinToysで管理中の方は一覧で「アップデート」を選んでください。設定と履歴を引き継ぐには同じ種類で更新してください。v0.5.11からの更新で設定、翻訳履歴、保存画像の引き継ぎを確認しました。

## 署名

アプリ本体と単体版セットアップにはKotorinChunChunの開発者署名とタイムスタンプがあります。自己署名のため、環境によっては発行元が信頼されていないと表示されます。管理用セットアップは未署名で、KotorinToysが配布台帳のSHA-256を照合します。

## 確認範囲と制限

Windows 11で、ウィンドウの移動、文字の読み取り、PLaMo 3 Translateによる翻訳、停止と再開を確認しました。継続翻訳には導入済みの日英・英日ONNXモデルか、PC上の対応するローカルLLMが必要です。翻訳モデルは同梱していません。複数のウィンドウにまたがる範囲には対応していません。短時間で切り替わる字幕は読み飛ばすことがあります。

## 主な変更

- 原文・翻訳結果・解説ごとにお気に入りを保存できます。「表示」から全候補の一覧にも戻せます。
- 入力内容を折りたたみ、訳文を太字にしました。「入力内容」を開くと画像や読み取り元を確認できます。
- 範囲指定の結果から、囲み直さずに継続翻訳を始められます。トレイと「1. 操作」で設定した専用キーからも開始できます。既定のキーは変更していません。
- 「表示」で原文・訳文・解説を切り替えられます。訳文だけの小さなパネルも移動できます。自動解説は初期状態でオフです。翻訳専用のPLaMoでは自動解説を利用できません。
- 確認間隔やウィンドウへの追従を選べます。「停止」で最後の翻訳を残し、×またはEscで閉じます。
- 継続中はPC内で処理し、継続分を履歴に記録しません。最初の単発翻訳には設定済みの翻訳先と履歴設定が適用されます。

## 関連リンク

- [使い方](https://github.com/KotorinChunChun/FocusTranslator/blob/v0.5.12/README.md#使い方)
- [不具合の報告](https://github.com/KotorinChunChun/FocusTranslator/issues)
