# OpenHinoVoice on macOS (`ohv-desktop`)

macOS（Apple Silicon 推奨）では、v1 系デスクトップアプリ `ohv-desktop`（GPUI + Metal 描画）が利用できます。

## 対応状況

| 機能 | 実装 |
| --- | --- |
| GUI / オーバーレイ | `gpui_platform_macos` (Metal) + プライマリディスプレイ中央配置 PopUp |
| 音声認識（既定） | 純 Rust `ohv-haas-ternary`（`Haas-ja-v1.5` Ternary / Q4、ARM64 NEON 対応） |
| 音声認識（任意） | `speech.cpp` v0.20.0+（Metal、`libspeech.4.dylib` / `libspeech.dylib` または `speech` CLI） |
| マイク入力 | CoreAudio (`cpal`) |
| 効果音 | `afplay` |
| メニューバー常駐 | `tray-icon` (`NSStatusItem`、待機時はテンプレートアイコン、録音中は赤ドット) |
| グローバルショートカット | CoreGraphics `CGEventTap`（開始/確定キー、録音中の `Enter` 確定 / `Esc` キャンセル） |
| クリップボード / 自動貼付 | `pbcopy` (UTF-8) + Accessibility 許可時の `Cmd+V` (`CGEventPost`) |
| 二重起動防止 | Unix ドメインソケット（`$XDG_RUNTIME_DIR` または `/tmp`） |
| ローカル MCP サーバー | `ohv-desktop --mcp`（stdio） |

## 必要な権限（macOS）

初回利用時は「システム設定 → プライバシーとセキュリティ」で以下を許可してください。

1. **マイク**: 音声を録音するために必要です。
2. **アクセシビリティ**: グローバルショートカット（`F8` / `Ctrl+Space` など）および自動貼り付け（`Cmd+V`）に必要です。
   - アクセシビリティ権限が未付与でもアプリは起動し、手動コピーおよびウィンドウ内操作は動作します。権限付与後は約 2 秒以内に `CGEventTap` が自動で有効化されます。

## 導入と `.app` バンドル作成

Release 成果物（`ohv-desktop-v*-macos-arm64`）または GitHub Actions の `macos-ohv-desktop-<sha>` artifact を配置したあと、実行権限を付与します。

```bash
chmod +x ./ohv-desktop
./ohv-desktop
```

macOS の `.app` バンドルとしてまとめたい場合は、同梱のスクリプトを使用できます。

```bash
./scripts/package-macos-app.sh ./ohv-desktop target/macos-app 1.1.0
open target/macos-app/OpenHinoVoice.app
```

配布バイナリは未署名（アドホック署名・公証なし）のため、Gatekeeper の確認が出た場合は「システム設定 → プライバシーとセキュリティ」から許可してください。

## 起動オプション

- `--background`: メインウィンドウを開かずにメニューバーへ常駐起動します（メニューバーが有効な場合）。
- `--mcp`: GUI やオーディオを初期化せず、stdio MCP サーバーとして起動します。
- `--overlay-demo`: オーバーレイピルの表示確認デモを開きます。

## `speech.cpp`（任意）の探索パス

ネイティブ `Haas-ja-v1.5` モデルは追加ランタイム不要で動作します。GGUF モデル（`speech.cpp`）を使う場合、以下の順に探索します。

- ライブラリ (`libspeech.4.dylib` / `libspeech.dylib`):
  1. `OHV_SPEECH_LIB_PATH` 環境変数
  2. `~/.local/lib/`
  3. `/opt/homebrew/lib/`
  4. `/usr/local/lib/`
  5. ダイナミックリンカのデフォルト探索パス
- CLI (`speech`):
  1. `~/.local/bin/speech`
  2. `/opt/homebrew/bin/speech`
  3. `/usr/local/bin/speech`
  4. `PATH`

公式インストーラー（任意）:

```bash
curl -fsSL https://raw.githubusercontent.com/nyosegawa/speech.cpp/main/install.sh | sh
```
