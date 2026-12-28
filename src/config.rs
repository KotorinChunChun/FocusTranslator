// 設定の永続化 (%APPDATA%\FocusTranslator\config.json)
// APIキーは DPAPI で暗号化した base64 を保存する。
use crate::util;
use serde::{Deserialize, Serialize};
use std::io::Write;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub enum ApiType {
    #[default]
    Gemini,
    OpenAI,
    Claude,
    /// ローカルのllama-server.exe (OpenAI互換API)。呼び出し自体はOpenAIと同じ経路を使うが、
    /// 設定画面の種別選択でURL/モデル名をllama.cpp向けの既定値に自動入力するため独立させる
    /// (SPECv0.5.2追補)。
    LlamaCpp,
    /// Hugging Face Inference Providers (OpenAI互換ルーター, `router.huggingface.co`)。
    /// 呼び出し自体はOpenAIと同じ経路を使う (SPECv0.5.5)。
    HuggingFace,
    /// OpenRouter (OpenAI互換API, `openrouter.ai`)。呼び出し自体はOpenAIと同じ経路を使う (SPECv0.5.5)。
    OpenRouter,
    /// GitHub Models (OpenAI互換API, `models.github.ai`)。認証はGitHubのPersonal Access Token。
    /// 呼び出し自体はOpenAIと同じ経路を使う (SPECv0.5.5)。
    GitHubModels,
    /// NVIDIA NIM (build.nvidia.com のAPIカタログ, OpenAI互換API)。
    /// 呼び出し自体はOpenAIと同じ経路を使う (SPECv0.5.5)。
    NvidiaNim,
    /// Ollama (ローカルサーバ, OpenAI互換API `/v1/chat/completions`)。APIキー不要。
    /// モデル名はユーザーが `ollama pull` 済みのタグに依存するため既定値は空欄 (SPECv0.5.5)。
    Ollama,
    /// LM Studio (ローカルサーバ, OpenAI互換API `/v1/chat/completions`)。APIキー不要。
    /// モデル名は読み込み済みモデルのidに依存するため既定値は空欄 (SPECv0.5.5)。
    LmStudio,
    /// ログイン済みのCodex CLIを非対話モードで呼び出す。
    CodexCli,
    /// ログイン済みのClaude Code CLIを非対話モードで呼び出す。
    ClaudeCli,
    /// ログイン済みのGitHub Copilot CLIを非対話モードで呼び出す。
    CopilotCli,
    /// ログイン済みのGemini CLIを非対話モードで呼び出す。
    GeminiCli,
    /// ログイン済みのKimi CLIを非対話モードで呼び出す。既定モデルはKimi K3。
    KimiCli,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ApiProfile {
    pub name: String,
    pub api_type: ApiType,
    pub model_name: String,
    pub api_url: String,
    pub api_key_enc: String,
    /// CLI種別の実行ファイル。空欄なら種別ごとのコマンド名をPATHから自動検出する。
    /// API種別では使用しない。
    pub cli_path: String,
    pub ocr_prompt: String,
    pub translate_prompt: String,
    pub explain_prompt: String,
    /// 応答の最大トークン数 (SPECv0.5.3)。Claudeは max_tokens が必須のため常に適用
    /// (0 なら既定の DEFAULT_MAX_TOKENS)。Gemini/OpenAI互換は 1 以上のときのみ
    /// リクエストへ付与し、0 ならプロバイダ既定に任せる。
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
}

/// max_tokens の既定値。従来のClaude固定値(1024)では長いMarkdown解説が途中で切れるため
/// 引き上げた (SPECv0.5.3)。
pub const DEFAULT_MAX_TOKENS: u32 = 4096;

fn default_max_tokens() -> u32 {
    DEFAULT_MAX_TOKENS
}

/// 認証必須のクラウドAPIの公式エンドポイント。これらのURLで呼び出す場合はAPIキーが必須。
/// (ローカルサーバ等、既定と異なるURLを指すプロファイルはAPIキー空欄でも呼び出しを許容する)
const MAJOR_API_URLS: [&str; 7] = [
    crate::llm_api::GEMINI_URL_BASE,
    crate::llm_api::DEFAULT_OPENAI_URL,
    crate::llm_api::DEFAULT_CLAUDE_URL,
    crate::llm_api::DEFAULT_HUGGINGFACE_URL,
    crate::llm_api::DEFAULT_OPENROUTER_URL,
    crate::llm_api::DEFAULT_GITHUB_MODELS_URL,
    crate::llm_api::DEFAULT_NVIDIA_NIM_URL,
];

impl ApiProfile {
    pub fn get_key(&self) -> String {
        crate::util::dpapi_decrypt(&self.api_key_enc)
    }
    pub fn set_key(&mut self, plain: &str) {
        if plain.is_empty() {
            self.api_key_enc.clear();
        } else {
            self.api_key_enc = crate::util::dpapi_encrypt(plain);
        }
    }

    /// このプロファイルの呼び出しにAPIキーが必須か。公式エンドポイント(完全一致)のみ必須で、
    /// ローカルサーバ等の非公式URLはキー空欄でも呼び出しを許容する。
    /// チップ表示判定 (is_ready) と実呼び出し (llm_api::call) の双方がこの判定を共用する。
    pub fn requires_key(&self) -> bool {
        MAJOR_API_URLS.contains(&self.api_url.trim())
    }

    /// このプロファイルの呼び出しが外部へのデータ送信になるか (SPECv0.5.3)。
    /// URLのホストが localhost / 127.0.0.1 / [::1] ならローカル送信とみなし、
    /// 外部送信の同意ダイアログを出さない。URL未設定は既定の公式APIへ解決されるため外部扱い。
    pub fn is_external(&self) -> bool {
        if self.api_type.is_cli() {
            return true;
        }
        let url = self.api_url.trim();
        if url.is_empty() {
            return true;
        }
        let rest = url.split("://").nth(1).unwrap_or(url);
        if let Some(v6) = rest.strip_prefix('[') {
            // IPv6リテラル (例: http://[::1]:8080/...)
            return v6.split(']').next().unwrap_or("") != "::1";
        }
        let host = rest.split(['/', ':']).next().unwrap_or("");
        !matches!(host, "localhost" | "127.0.0.1")
    }

    /// このプロファイルで呼び出しを試みても失敗しないと分かる状態か(ボタンのグレーアウト判定用)。
    /// API URL/モデル名が未設定なら必ず失敗する。APIキーの空欄自体は許容するが、
    /// Gemini/Claude/ChatGPTの主要な公式URLではAPIキーが無いと必ず失敗するため許容しない。
    pub fn is_ready(&self) -> bool {
        if self.api_type.is_cli() {
            return crate::llm_cli::resolve_executable(self).is_ok();
        }
        if self.api_url.trim().is_empty() || self.model_name.trim().is_empty() {
            return false;
        }
        if self.get_key().is_empty() && self.requires_key() {
            return false;
        }
        true
    }
}

/// プロバイダ種別ごとの既定モデル名と既定URL (設定UIの種別切替・マイグレーションで共用)
impl ApiType {
    pub fn is_cli(&self) -> bool {
        matches!(
            self,
            ApiType::CodexCli
                | ApiType::ClaudeCli
                | ApiType::CopilotCli
                | ApiType::GeminiCli
                | ApiType::KimiCli
        )
    }

    pub fn cli_command(&self) -> Option<&'static str> {
        match self {
            ApiType::CodexCli => Some("codex"),
            ApiType::ClaudeCli => Some("claude"),
            ApiType::CopilotCli => Some("copilot"),
            ApiType::GeminiCli => Some("gemini"),
            ApiType::KimiCli => Some("kimi"),
            _ => None,
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            ApiType::Gemini => "gemini-3.6-flash",
            ApiType::OpenAI => "gpt-4o-mini",
            ApiType::Claude => "claude-haiku-4-5-20251001",
            ApiType::LlamaCpp => "gemma-4-e2b",
            ApiType::HuggingFace => "mistralai/Mistral-7B-Instruct-v0.3",
            ApiType::OpenRouter => "openai/gpt-4o-mini",
            ApiType::GitHubModels => "openai/gpt-4o-mini",
            ApiType::NvidiaNim => "meta/llama-3.1-8b-instruct",
            // ローカルサーバは導入済みモデルに依存するため既定値を決め打てない。空欄のまま
            // 「接続確認」ボタンで実際に導入されているモデルを調べてから入力してもらう。
            ApiType::Ollama | ApiType::LmStudio => "",
            // CLIはOCR・翻訳の応答速度と定額枠の節約を優先し、公式に軽量とされる候補を使う。
            ApiType::CodexCli => "gpt-5.6-luna",
            ApiType::ClaudeCli => "haiku",
            ApiType::CopilotCli => "claude-haiku-4.5",
            ApiType::GeminiCli => "gemini-2.5-flash-lite",
            ApiType::KimiCli => "k3-256k",
        }
    }
    pub fn default_url(&self) -> &'static str {
        match self {
            ApiType::Gemini => crate::llm_api::GEMINI_URL_BASE,
            ApiType::OpenAI => crate::llm_api::DEFAULT_OPENAI_URL,
            ApiType::Claude => crate::llm_api::DEFAULT_CLAUDE_URL,
            ApiType::LlamaCpp => crate::llama_server::DEFAULT_URL,
            ApiType::HuggingFace => crate::llm_api::DEFAULT_HUGGINGFACE_URL,
            ApiType::OpenRouter => crate::llm_api::DEFAULT_OPENROUTER_URL,
            ApiType::GitHubModels => crate::llm_api::DEFAULT_GITHUB_MODELS_URL,
            ApiType::NvidiaNim => crate::llm_api::DEFAULT_NVIDIA_NIM_URL,
            ApiType::Ollama => crate::llm_api::DEFAULT_OLLAMA_URL,
            ApiType::LmStudio => crate::llm_api::DEFAULT_LMSTUDIO_URL,
            ApiType::CodexCli
            | ApiType::ClaudeCli
            | ApiType::CopilotCli
            | ApiType::GeminiCli
            | ApiType::KimiCli => "",
        }
    }

    /// APIキー取得ページのURL (設定画面の【キーを入手】ボタン用。SPECv0.5.5)。
    /// ローカルサーバ(LlamaCpp)はAPIキー自体が不要なため空文字を返す。
    pub fn key_url(&self) -> &'static str {
        match self {
            ApiType::Gemini => "https://aistudio.google.com/apikey",
            ApiType::OpenAI => "https://platform.openai.com/api-keys",
            ApiType::Claude => "https://console.anthropic.com/settings/keys",
            ApiType::LlamaCpp => "",
            ApiType::HuggingFace => "https://huggingface.co/settings/tokens",
            ApiType::OpenRouter => "https://openrouter.ai/settings/keys",
            ApiType::GitHubModels => "https://github.com/settings/tokens",
            ApiType::NvidiaNim => "https://build.nvidia.com",
            ApiType::Ollama | ApiType::LmStudio => "",
            ApiType::CodexCli => "https://developers.openai.com/codex/cli/",
            ApiType::ClaudeCli => "https://code.claude.com/docs/en/overview",
            ApiType::CopilotCli => {
                "https://docs.github.com/en/copilot/how-tos/set-up/install-copilot-cli"
            }
            ApiType::GeminiCli => "https://github.com/google-gemini/gemini-cli",
            ApiType::KimiCli => "https://www.kimi.com/help/kimi-code/cli-getting-started",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(default)]
pub struct DisplayOptions {
    pub source: bool,
    pub translation: bool,
    pub explanation: bool,
    pub auto: bool,
    pub follow: bool,
    pub interval: u64,
}
impl Default for DisplayOptions {
    fn default() -> Self {
        Self {
            source: true,
            translation: true,
            explanation: true,
            auto: false,
            follow: true,
            interval: 200,
        }
    }
}
impl DisplayOptions {
    pub fn normalize(&mut self) {
        if !self.source && !self.translation && !self.explanation {
            self.translation = true;
        }
        if !matches!(self.interval, 100 | 200 | 500 | 1000) {
            self.interval = 200;
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub display: DisplayOptions,
    pub result_view: crate::engine::choices::ResultView,
    /// ホールドキー(1つ目): "なし" | "Ctrl" | "LCtrl" | "RCtrl" | "Shift" | "LShift" |
    /// "RShift" | "Alt" | "LAlt" | "RAlt" | "Win" | "LWin" | "RWin" | "F8"
    pub hold_key: String,
    /// ホールドキー(2つ目)。両方「なし」の場合は無効、片方だけ「なし」の場合は単独キー。
    pub hold_key2: String,
    /// 押下中の対象表示と解放時コピーに使う単独キー。
    pub text_capture_key: String,
    pub instant_text_shortcut: String,
    pub instant_image_shortcut: String,
    pub shortcut_bindings: Option<crate::copy_shortcuts::Bindings>,
    pub instant_copy_feedback: bool,
    /// GetAsyncKeyState の監視周期 (ms)
    pub poll_ms: u32,
    /// ホールドピン留めまでの秒数 (既定: 3秒)
    pub pin_hold_seconds: u32,
    /// 範囲指定ホットキー (例: "Ctrl+Alt+Shift+T")
    pub region_hotkey: String,
    /// 既定OCRエンジン: "oneocr" | "win" | "paddle" | "llm"
    pub default_ocr: String,
    /// 既定翻訳エンジン: "local" | "deepl" | "google" | "llm"
    pub default_translator: String,
    /// 訳先言語 (原文がCJKの場合は自動で "en" へ反転)
    pub target_lang: String,
    /// 翻訳元言語 (既定 en)
    pub source_lang: String,
    pub deepl_key_enc: String,
    pub google_key_enc: String,

    // API Profile設定
    pub api_profiles: Vec<ApiProfile>,
    /// v0.5.6のCLI既定プロファイルを一度だけ追加済みか。削除後に復活させないための印。
    pub cli_profiles_seeded: bool,
    /// セッション中に実際に使用中のLLMプロファイル (チップ切替やキャプチャ開始で変わる)。
    pub active_api_profile: String,
    /// 既定LLMプロファイル (設定画面でのみ変更)。右Ctrl起動時に active_api_profile の初期値となる。
    /// これはあくまで「起動時にどれを選ぶか」を決める役割で、現行オーバーレイには波及しない。
    /// フィールド単独の #[serde(default)] により、旧設定 (このフィールド自体が無い) を
    /// 読み込んだときは Config::default() の "Gemini" ではなく空文字列にフォールバックする。
    /// load() 側はこの空文字列を「既定プロファイル未確定 = 旧設定」の目印として使う。
    #[serde(default)]
    pub default_api_profile: String,

    // 旧バージョンのAPI設定 (読み取り専用・保存しない)
    #[serde(default, skip_serializing)]
    pub gemini_key_enc: String,
    #[serde(default, skip_serializing)]
    pub gemini_model: String,
    #[serde(default, skip_serializing)]
    pub gpt_url: String,
    #[serde(default, skip_serializing)]
    pub gpt_key_enc: String,
    #[serde(default, skip_serializing)]
    pub gpt_model: String,
    #[serde(default, skip_serializing)]
    pub gemini_translate_prompt: String,
    #[serde(default, skip_serializing)]
    pub gemini_ocr_prompt: String,
    #[serde(default, skip_serializing)]
    pub gemini_explain_prompt: String,
    /// 外部送信同意: テキスト送信 / 画像送信
    pub consent_text: bool,
    pub consent_image: bool,
    pub autostart: bool,
    pub perf_log: bool,
    /// 実行ログをSQLiteに記録する (既定OFF)
    pub log_enabled: bool,
    /// デバッグモード: OCR時にキャプチャ画像をPNG保存 (既定OFF)
    pub debug_mode: bool,
    /// LLMへプロンプトを送る際、対象アプリ全体のスクリーンショットに対象箇所を
    /// 赤枠で示して添付する。プライバシーを優先して既定OFF。
    pub send_full_screenshot_to_llm: bool,
    /// 領域表示 (キャプチャキー側): キャプチャキー(hold_key)押下中、UIA要素や
    /// キャプチャ範囲を枠表示するデバッグ機能 (既定OFF)
    pub detect_enabled: bool,
    /// プレビューキー: 実際の翻訳は行わず、検出範囲の枠表示だけを確認できるキー
    /// (hold_key と同じ表記に「なし」を加えたもの、既定は「なし」)
    pub detect_key: String,
    /// プレビューキー(2つ目)。両方「なし」の場合は無効、片方だけ「なし」の場合は単独キー。
    pub detect_key2: String,
    /// 領域表示 (プレビューキー側): プレビューキー(detect_key)押下中も枠表示するか (既定OFF)
    pub preview_detect_enabled: bool,
    /// 旧既定LCtrlから「なし」への一度限りの移行を適用済みか。
    /// フィールド欠落時だけfalseにするため、Config::defaultのtrueとは別指定する。
    #[serde(default = "preview_key_none_not_migrated")]
    pub preview_key_none_migrated: bool,
    /// 認識ログの保持上限件数
    pub log_max_records: u32,
    /// 初回起動時のセットアップ提案ダイアログを表示済みか
    pub first_launch_done: bool,
    /// オーバーレイの配色テーマ: "system" (Windowsのアプリモードに追従) | "light" | "dark"
    pub overlay_theme: String,
    /// 起動時にローカルLLMサーバー(llama-server.exe)を自動起動するか (SPECv0.5.2追補)
    pub llama_auto_start: bool,
    /// ローカルLLMサーバーの待受ポート
    pub llama_port: u32,
    /// ローカルLLMサーバーに読み込ませるGGUFモデルファイルの明示パス。
    /// 空文字なら既定の管理下ディレクトリ (llama_install::model_path()) を使う。
    /// LM Studio等で既にダウンロード済みのGGUFを再利用したい場合に設定する (SPECv0.5.2追補)。
    pub llama_model_path: String,
    /// 画像入力対応(VLM)用mmproj(マルチモーダル投影)ファイルのパス。空文字なら既定の
    /// 管理下ディレクトリを使う。ファイルが存在すればサーバー起動時に --mmproj で渡され、
    /// 同一ポートのまま画像入力にも対応する (SPECv0.5.2追補)。
    pub llama_mmproj_path: String,
    /// UIAよりもOCRを優先させる対象アプリのexeファイル名一覧 (SPECv0.5.5)。
    /// TeamViewer/RDP/VMware等、リモート画面や仮想環境を表示するアプリでは、UIAで
    /// 取得できるのは自アプリ(操作ウィンドウ)の要素であって実際に画面に映っている
    /// リモート/仮想環境側の内容ではないため、これらのアプリでは選択文字列・UIAテキストの
    /// 経路を飛ばし常にOCR(画面キャプチャの文字認識)で読み取る。大文字小文字は区別しない。
    #[serde(default = "default_ocr_priority_apps")]
    pub ocr_priority_apps: Vec<String>,
    /// FocusTranslatorの認識自体を行わない対象アプリのexeファイル名一覧 (SPECv0.5.5)。
    /// ここに登録したアプリ上でホットキーを押しても、一切認識・オーバーレイ表示を行わない。
    /// 大文字小文字は区別しない。既定は空(誰も除外しない)。
    #[serde(default)]
    pub disabled_apps: Vec<String>,
    /// アプリ自身の表示名・開発者名を画面上で空白化するBossGuard。
    #[serde(default)]
    pub boss_guard: bool,
}

fn default_ocr_priority_apps() -> Vec<String> {
    vec!["TeamViewer.exe".to_string()]
}

fn preview_key_none_not_migrated() -> bool {
    false
}

/// 旧版で復元できる最後の設定を、最初のCLIプロファイル保存前に保持する。
fn backup_config_before_cli(path: &std::path::Path) -> std::io::Result<()> {
    use std::io::ErrorKind;

    let backup = path.with_file_name("config.before-cli.json");
    if backup.try_exists()? {
        return Ok(());
    }
    let previous = match std::fs::read(path) {
        Ok(previous) => previous,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let Ok(previous_config) = serde_json::from_slice::<Config>(&previous) else {
        return Ok(());
    };
    if previous_config
        .api_profiles
        .iter()
        .any(|profile| profile.api_type.is_cli())
    {
        return Ok(());
    }
    let mut file = std::fs::File::create_new(&backup)?;
    if let Err(error) = file.write_all(&previous).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(backup);
        return Err(error);
    }
    Ok(())
}

/// 翻訳プロンプトの既定値 (SPECv0.5.3: 既に訳先言語ならそのまま返す指示を追加)
pub const DEFAULT_GEMINI_TRANSLATE_PROMPT: &str = "Translate the following text from {{source_lang}} to {{target_lang}}. If the text is already in {{target_lang}}, output it unchanged. Output only the translation.\n\n{{original_text}}";
/// v0.5.2 までの翻訳プロンプト既定値 (SPECv0.5.3でテンプレートを変更したため移行判定用)
const OLD_TRANSLATE_PROMPT_V52: &str = "Translate the following text from {{source_lang}} to {{target_lang}}. Output only the translation.\n\n{{original_text}}";
/// OCR+翻訳統合プロンプトの既定値
pub const DEFAULT_GEMINI_OCR_PROMPT: &str = "Extract the text in this image and translate it from {{source_lang}} to {{target_lang}}. Respond with JSON only: {\"source\": \"<extracted text>\", \"translation\": \"<translation>\"}";
/// 解説プロンプトの既定値 (SPECv0.5.4: UIAパス → UIAノード詳細 {{uia_detail}} へ差し替え)
pub const DEFAULT_GEMINI_EXPLAIN_PROMPT: &str = "以下は、Windowsアプリケーションの中で表示されているテキストです。\nこれが何か {{target_lang}} で説明してください。\nアプリのUIなら機能や用途の解説を、コンテンツなら意味の解説をお願いします。\n画像が添付されている場合、それは対象アプリ全体のスクリーンショットで、赤枠で囲んだ箇所が解説対象の表示位置です。画面全体の文脈も参考にしてください。\n\n## 解説をして欲しい表示テキスト\n{{original_text}}\n\n## 参考情報\n\n### 上記テキストが表示されている実行ファイル名\n{{app_exe}}\n\n### 上記テキストが表示されているウィンドウタイトル\n{{app_title}}\n\n### 上記テキストが表示されているコントロールのUIAノード詳細\n{{uia_detail}}";
/// v0.5.3 の解説プロンプト既定値 (SPECv0.5.4でテンプレートを変更したため、移行判定用に保持する)
const OLD_EXPLAIN_PROMPT_V53: &str = "以下は、Windowsアプリケーションの中で表示されているテキストです。\nこれが何か {{target_lang}} で説明してください。\nアプリのUIなら機能や用途の解説を、コンテンツなら意味の解説をお願いします。\n画像が添付されている場合、それは対象アプリ全体のスクリーンショットで、赤枠で囲んだ箇所が解説対象の表示位置です。画面全体の文脈も参考にしてください。\n\n## 解説をして欲しい表示テキスト\n{{original_text}}\n\n## 参考情報\n\n### 上記テキストが表示されている実行ファイル名\n{{app_exe}}\n\n### 上記テキストが表示されているウィンドウタイトル\n{{app_title}}\n\n### 上記テキストが表示されているコントロールのUIAパス\n{{uia_path}}";
/// v0.3 までの解説プロンプト既定値 (設定移行の判定用。当時の文言そのままで比較する)
const OLD_EXPLAIN_PROMPT: &str = "Explain the grammar, nuances, and background of the following text in {{target_lang}}.\n{{glossary}}\n\n{{original_text}}";
/// v0.4〜v0.5.1 までの解説プロンプト既定値 (SPECv0.5.2でテンプレートを変更したため、
/// 移行判定用にこの文言のまま保持する)
const OLD_EXPLAIN_PROMPT_V4: &str = "以下は、{{app_title}} というタイトルのWindowsアプリケーションの中で表示されているテキストです。\nこれが何か{{target_lang}}で説明してください。\nアプリのUIなら機能や用途の解説を、コンテンツなら意味の解説をお願いします。\n\n## 実行ファイル名\n{{app_exe}}\n\n## UIAパス\n{{uia_path}}\n\n## 表示テキスト\n{{original_text}}";
/// v0.5.2 の解説プロンプト既定値 (SPECv0.5.3でテンプレートを変更したため、移行判定用に
/// 当時の文言そのままで保持する。「表示されてている」の誤記も当時のまま)
const OLD_EXPLAIN_PROMPT_V52: &str = "以下は、Windowsアプリケーションの中で表示されているテキストです。\nこれが何か {{target_lang}} で説明してください。\nアプリのUIなら機能や用途の解説を、コンテンツなら意味の解説をお願いします。\n\n## 解説をして欲しい表示テキスト\n{{original_text}}\n\n## 参考情報\n\n### 上記テキストが表示されてている実行ファイル名\n{{app_exe}}\n\n### 上記テキストが表示されてているウィンドウタイトル\n{{app_title}}\n\n### 上記テキストが表示されているコントロールのUIAパス\n{{uia_path}}";

/// 初回起動時・マイグレーション時に生成する既定LLMプロファイルの名前一覧
pub const DEFAULT_PROFILE_NAMES: [&str; 4] = ["Gemini", "GPT", "Claude", "LocalLLM"];
pub const DEFAULT_CLI_PROFILE_NAMES: [&str; 5] = [
    "Codex CLI",
    "Claude CLI",
    "GitHub Copilot CLI",
    "Gemini CLI",
    "Kimi Code CLI",
];

/// 既定LLMプロファイルをその名前から新規生成する (設定に同名プロファイルが無いときの
/// 初期値/バックフィル用)。
fn seed_profile(name: &str) -> ApiProfile {
    let (api_type, model_name, api_url): (ApiType, String, String) = match name {
        "Gemini" => (
            ApiType::Gemini,
            ApiType::Gemini.default_model().into(),
            ApiType::Gemini.default_url().into(),
        ),
        "GPT" => (
            ApiType::OpenAI,
            ApiType::OpenAI.default_model().into(),
            ApiType::OpenAI.default_url().into(),
        ),
        "Claude" => (
            ApiType::Claude,
            ApiType::Claude.default_model().into(),
            ApiType::Claude.default_url().into(),
        ),
        "LocalLLM" => (
            ApiType::LlamaCpp,
            ApiType::LlamaCpp.default_model().into(),
            ApiType::LlamaCpp.default_url().into(),
        ),
        "Codex CLI" => (
            ApiType::CodexCli,
            ApiType::CodexCli.default_model().into(),
            String::new(),
        ),
        "Claude CLI" => (
            ApiType::ClaudeCli,
            ApiType::ClaudeCli.default_model().into(),
            String::new(),
        ),
        "GitHub Copilot CLI" => (
            ApiType::CopilotCli,
            ApiType::CopilotCli.default_model().into(),
            String::new(),
        ),
        "Gemini CLI" => (
            ApiType::GeminiCli,
            ApiType::GeminiCli.default_model().into(),
            String::new(),
        ),
        "Kimi Code CLI" => (
            ApiType::KimiCli,
            ApiType::KimiCli.default_model().into(),
            String::new(),
        ),
        _ => (
            ApiType::Gemini,
            ApiType::Gemini.default_model().into(),
            ApiType::Gemini.default_url().into(),
        ),
    };
    ApiProfile {
        name: name.into(),
        api_type,
        model_name,
        api_url,
        api_key_enc: String::new(),
        cli_path: String::new(),
        ocr_prompt: DEFAULT_GEMINI_OCR_PROMPT.into(),
        translate_prompt: DEFAULT_GEMINI_TRANSLATE_PROMPT.into(),
        explain_prompt: DEFAULT_GEMINI_EXPLAIN_PROMPT.into(),
        max_tokens: DEFAULT_MAX_TOKENS,
    }
}

/// プロンプトのプレースホルダ置換に使う実行時コンテキスト (SPECv0.4 §7.1)。
/// 該当しない項目 (UIA経路の ocr_engine、翻訳前の translated_text 等) は空文字のままにする。
#[derive(Default, Clone)]
pub struct PromptContext {
    /// OCRまたはUIAで取得した翻訳前の原文
    pub original_text: String,
    /// 翻訳エンジンの処理を通過した後の訳文 (翻訳前は空文字)
    pub translated_text: String,
    /// 対象アプリケーションのウィンドウタイトル
    pub app_title: String,
    /// 対象アプリケーションの実行ファイル名
    pub app_exe: String,
    /// UIA取得時の要素のパス (画像OCR時は空文字)
    pub uia_path: String,
    /// UIAノード詳細JSON (SPECv0.5.4 §10: 解説プロンプトの {{uia_detail}} 用。画像OCR時は空文字)
    pub uia_detail: String,
    /// 実行されたOCRエンジン名 (UIA経路は空文字)
    pub ocr_engine: String,
    /// 実行された翻訳エンジン名 (翻訳前は空文字)
    pub tr_engine: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            display: DisplayOptions::default(),
            result_view: Default::default(),
            hold_key: "RCtrl".into(),
            hold_key2: "なし".into(),
            text_capture_key: "F8".into(),
            instant_text_shortcut: crate::copy_shortcuts::DEFAULT_TEXT.into(),
            instant_image_shortcut: crate::copy_shortcuts::DEFAULT_IMAGE.into(),
            shortcut_bindings: None,
            instant_copy_feedback: true,
            poll_ms: 100,
            pin_hold_seconds: 3,
            region_hotkey: "Ctrl+Alt+Shift+T".into(),
            default_ocr: "oneocr".into(),
            default_translator: "local".into(),
            target_lang: "ja".into(),
            source_lang: "en".into(),
            deepl_key_enc: String::new(),
            google_key_enc: String::new(),
            api_profiles: Vec::new(),
            cli_profiles_seeded: false,
            active_api_profile: "Gemini".into(),
            default_api_profile: "Gemini".into(),
            gemini_key_enc: String::new(),
            gemini_model: "gemini-3.6-flash".into(),
            gpt_url: "https://api.openai.com/v1/chat/completions".into(),
            gpt_key_enc: String::new(),
            gpt_model: "gpt-4o-mini".into(),
            gemini_translate_prompt: DEFAULT_GEMINI_TRANSLATE_PROMPT.into(),
            gemini_ocr_prompt: DEFAULT_GEMINI_OCR_PROMPT.into(),
            gemini_explain_prompt: DEFAULT_GEMINI_EXPLAIN_PROMPT.into(),
            consent_text: false,
            consent_image: false,
            autostart: false,
            perf_log: false,
            log_enabled: false,
            debug_mode: false,
            send_full_screenshot_to_llm: false,
            detect_enabled: false,
            detect_key: "なし".into(),
            detect_key2: "なし".into(),
            preview_detect_enabled: false,
            preview_key_none_migrated: true,
            log_max_records: 5000,
            first_launch_done: false,
            overlay_theme: "system".into(),
            llama_auto_start: false,
            llama_port: crate::llama_server::DEFAULT_PORT,
            llama_model_path: String::new(),
            llama_mmproj_path: String::new(),
            ocr_priority_apps: default_ocr_priority_apps(),
            disabled_apps: Vec::new(),
            boss_guard: false,
        }
    }
}

impl Config {
    pub fn path() -> std::path::PathBuf {
        util::config_dir().join("config.json")
    }

    pub fn load() -> Config {
        let mut cfg: Config = match std::fs::read_to_string(Self::path()) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Config::default(),
        };
        cfg.display.normalize();
        let mut migrated = false;
        // 既定プロファイル未確定 = このプロファイル管理の仕組み (default_api_profile) を
        // まだ経ていない旧設定。この間だけ「不足している既定プロファイルの補充」を行う。
        // 一度確定した後は、ユーザーが「Gemini」等の名前のプロファイルを削除しても
        // 二度と復活させない (でなければ削除ボタンがこの4名に対して機能しなくなる)。
        let needs_default_backfill = cfg.default_api_profile.is_empty();
        // マイグレーション (旧設定からプロファイルへ)
        if cfg.api_profiles.is_empty() {
            fn pick(v: &str, default: &str) -> String {
                if v.is_empty() {
                    default.into()
                } else {
                    v.into()
                }
            }
            let mut gemini = seed_profile("Gemini");
            gemini.model_name = pick(&cfg.gemini_model, ApiType::Gemini.default_model());
            gemini.api_key_enc = cfg.gemini_key_enc.clone();
            gemini.ocr_prompt = pick(&cfg.gemini_ocr_prompt, DEFAULT_GEMINI_OCR_PROMPT);
            gemini.translate_prompt = pick(
                &cfg.gemini_translate_prompt,
                DEFAULT_GEMINI_TRANSLATE_PROMPT,
            );
            gemini.explain_prompt = pick(&cfg.gemini_explain_prompt, DEFAULT_GEMINI_EXPLAIN_PROMPT);
            cfg.api_profiles.push(gemini);

            let mut gpt = seed_profile("GPT");
            gpt.model_name = pick(&cfg.gpt_model, ApiType::OpenAI.default_model());
            gpt.api_url = pick(&cfg.gpt_url, ApiType::OpenAI.default_url());
            gpt.api_key_enc = cfg.gpt_key_enc.clone();
            cfg.api_profiles.push(gpt);

            cfg.api_profiles.push(seed_profile("Claude"));
            cfg.api_profiles.push(seed_profile("LocalLLM"));
            cfg.active_api_profile = "Gemini".into();
            migrated = true;
        }
        // 既定プロファイルの不足分を補う: 過去バージョンでは既定プロファイルの一部
        // (例: Claude / LocalLLM) しか生成されないことがあった。旧設定の移行時のみ行う
        // (needs_default_backfill を参照)。既に同名プロファイルが存在する場合は変更しない
        // (利用者の編集内容を保持する)。
        if needs_default_backfill {
            for name in DEFAULT_PROFILE_NAMES {
                if !cfg.api_profiles.iter().any(|p| p.name == name) {
                    cfg.api_profiles.push(seed_profile(name));
                    migrated = true;
                }
            }
        }
        // v0.5.6導入時にCLIプロファイルを一度だけ追加する。フラグを保存した後は、利用者が
        // 削除したCLIプロファイルを次回起動で復活させない。
        if !cfg.cli_profiles_seeded {
            for name in DEFAULT_CLI_PROFILE_NAMES {
                if !cfg.api_profiles.iter().any(|p| p.name == name) {
                    cfg.api_profiles.push(seed_profile(name));
                }
            }
            cfg.cli_profiles_seeded = true;
            migrated = true;
        }
        // プレースホルダ移行 (SPECv0.4 §7.1): 旧 {{text}} を {{original_text}} へ一度きりで書き換える。
        // 旧既定の解説プロンプトのままなら、新しい既定テンプレートへ差し替える。
        // default_api_profile 未設定の旧構成は、当時の active をコピーして確定・永続化する。
        // (以後 active はセッション用に変動するため、ここで既定を固定しておく)
        if cfg.default_api_profile.is_empty() {
            cfg.default_api_profile = if cfg.active_api_profile.is_empty() {
                cfg.api_profiles
                    .first()
                    .map(|p| p.name.clone())
                    .unwrap_or_default()
            } else {
                cfg.active_api_profile.clone()
            };
            migrated = true;
        }
        // v0.5.6追加要望: 無効のまま保存されていた旧既定LCtrlだけを一度「なし」へ移す。
        // プレビュー表示を有効にしている設定と、移行後の手動選択は変更しない。
        if !cfg.preview_key_none_migrated {
            if !cfg.preview_detect_enabled && cfg.detect_key == "LCtrl" {
                cfg.detect_key = "なし".into();
            }
            cfg.preview_key_none_migrated = true;
            migrated = true;
        }
        // v0.5.6で追加した旧形式の「Ctrl+Shift」文字列を、2つの選択欄へ移行する。
        // 2つ目が「なし」のときだけ変換し、利用者が新形式で選んだ値は上書きしない。
        if cfg.hold_key == "Ctrl+Shift" && cfg.hold_key2 == "なし" {
            cfg.hold_key = "Ctrl".into();
            cfg.hold_key2 = "Shift".into();
            migrated = true;
        }
        if cfg.detect_key == "Ctrl+Shift" && cfg.detect_key2 == "なし" {
            cfg.detect_key = "Ctrl".into();
            cfg.detect_key2 = "Shift".into();
            migrated = true;
        }
        // 初期CLI統合時の既定名を、公式製品名「Kimi Code CLI」へ移行する。
        if !cfg.api_profiles.iter().any(|p| p.name == "Kimi Code CLI")
            && let Some(profile) = cfg
                .api_profiles
                .iter_mut()
                .find(|p| p.name == "Kimi K3" && p.api_type == ApiType::KimiCli)
        {
            profile.name = "Kimi Code CLI".into();
            if cfg.active_api_profile == "Kimi K3" {
                cfg.active_api_profile = profile.name.clone();
            }
            if cfg.default_api_profile == "Kimi K3" {
                cfg.default_api_profile = profile.name.clone();
            }
            migrated = true;
        }
        for p in &mut cfg.api_profiles {
            // v0.5.6追加要望: 旧CLIプロファイルの空欄を軽量既定モデルへ移行する。
            if p.api_type.is_cli() && p.model_name.trim().is_empty() {
                p.model_name = p.api_type.default_model().to_string();
                migrated = true;
            }
            for prompt in [
                &mut p.ocr_prompt,
                &mut p.translate_prompt,
                &mut p.explain_prompt,
            ] {
                if prompt.contains("{{text}}") {
                    *prompt = prompt.replace("{{text}}", "{{original_text}}");
                    migrated = true;
                }
            }
            if p.explain_prompt == OLD_EXPLAIN_PROMPT
                || p.explain_prompt == OLD_EXPLAIN_PROMPT_V4
                || p.explain_prompt == OLD_EXPLAIN_PROMPT_V52
                || p.explain_prompt == OLD_EXPLAIN_PROMPT_V53
            {
                p.explain_prompt = DEFAULT_GEMINI_EXPLAIN_PROMPT.into();
                migrated = true;
            }
            // 旧既定の翻訳プロンプトのままなら新しい既定へ差し替える (SPECv0.5.3)
            if p.translate_prompt == OLD_TRANSLATE_PROMPT_V52 {
                p.translate_prompt = DEFAULT_GEMINI_TRANSLATE_PROMPT.into();
                migrated = true;
            }
            // プロンプト欄が欠落した旧設定 (フィールド無し=空文字) は既定で補完する (SPECv0.5.3)
            for (prompt, default) in [
                (&mut p.ocr_prompt, DEFAULT_GEMINI_OCR_PROMPT),
                (&mut p.translate_prompt, DEFAULT_GEMINI_TRANSLATE_PROMPT),
                (&mut p.explain_prompt, DEFAULT_GEMINI_EXPLAIN_PROMPT),
            ] {
                if prompt.trim().is_empty() {
                    *prompt = default.into();
                    migrated = true;
                }
            }
            // 旧バージョンは Gemini の api_url を空欄のまま保存していた。
            // 実行時は url_or() が既定URLへ解決するため動作に支障は無いが、設定画面の
            // 表示が空欄のままになるので、ここで種別の既定URLへ補完しておく。
            if !p.api_type.is_cli() && p.api_url.is_empty() {
                p.api_url = p.api_type.default_url().into();
                migrated = true;
            }
        }
        if migrated {
            cfg.save();
        }
        cfg
    }

    pub fn save(&self) {
        if let Err(error) = self.try_save() {
            util::app_log(&format!("設定を保存できませんでした: {error}"));
        }
    }

    pub fn try_save(&self) -> std::io::Result<()> {
        use std::io::Write;
        let data = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let path = Self::path();
        if self
            .api_profiles
            .iter()
            .any(|profile| profile.api_type.is_cli())
        {
            backup_config_before_cli(&path)?;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temporary = path.with_extension(format!("{}.{}.tmp", std::process::id(), stamp));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let prepared = file.write_all(data.as_bytes());
        drop(file);
        let saved = prepared.and_then(|_| std::fs::rename(&temporary, &path));
        if saved.is_err() {
            let _ = std::fs::remove_file(temporary);
        }
        saved
    }

    pub fn deepl_key(&self) -> String {
        util::dpapi_decrypt(&self.deepl_key_enc)
    }
    pub fn google_key(&self) -> String {
        util::dpapi_decrypt(&self.google_key_enc)
    }

    pub fn active_profile(&self) -> Option<&ApiProfile> {
        self.api_profiles
            .iter()
            .find(|p| p.name == self.active_api_profile)
    }

    /// オーバーレイのOCR/翻訳チップに出すプロファイル一覧。呼び出しても必ず失敗すると
    /// 分かっているもの(is_ready()==false、主にAPIキー未設定の公式API)はチップ自体を
    /// 出さない (SPECv0.5追補: 従来はグレーアウト表示だったが非表示に変更)。
    pub fn ready_api_profiles(&self) -> impl Iterator<Item = &ApiProfile> {
        self.api_profiles.iter().filter(|p| p.is_ready())
    }

    /// プロンプトテンプレートのプレースホルダ置換 (SPECv0.4 §7.1)
    pub fn fill_prompt(&self, tmpl: &str, ctx: &PromptContext) -> String {
        // 旧バージョンのテンプレートに残る {{glossary}} は空文字へ畳む(用語集機能は廃止)
        tmpl.replace("{{source_lang}}", &self.source_lang)
            .replace("{{target_lang}}", &self.target_lang)
            .replace("{{original_text}}", &ctx.original_text)
            .replace("{{translated_text}}", &ctx.translated_text)
            .replace("{{glossary}}", "")
            .replace("{{app_title}}", &ctx.app_title)
            .replace("{{app_exe}}", &ctx.app_exe)
            .replace("{{uia_path}}", &ctx.uia_path)
            .replace("{{uia_detail}}", &ctx.uia_detail)
            .replace("{{ocr_engine}}", &ctx.ocr_engine)
            .replace("{{tr_engine}}", &ctx.tr_engine)
    }

    /// 設定欄1つ分のキー条件。左右指定のない修飾キーは左右どちらでもよい。
    pub fn key_requirement(key: &str) -> KeyRequirement {
        match key.trim() {
            "なし" => KeyRequirement::None,
            "Ctrl" => KeyRequirement::Either(0xA2, 0xA3),
            "LCtrl" => KeyRequirement::Single(0xA2),
            "RCtrl" => KeyRequirement::Single(0xA3),
            "Shift" => KeyRequirement::Either(0xA0, 0xA1),
            "LShift" => KeyRequirement::Single(0xA0),
            "RShift" => KeyRequirement::Single(0xA1),
            "Alt" => KeyRequirement::Either(0xA4, 0xA5),
            "LAlt" => KeyRequirement::Single(0xA4),
            "RAlt" => KeyRequirement::Single(0xA5),
            "Win" => KeyRequirement::Either(0x5B, 0x5C),
            "LWin" => KeyRequirement::Single(0x5B),
            "RWin" => KeyRequirement::Single(0x5C),
            "F8" => KeyRequirement::Single(0x77),
            "F9" => KeyRequirement::Single(0x78),
            "F10" => KeyRequirement::Single(0x79),
            _ => KeyRequirement::Single(0xA3),
        }
    }

    /// 2つのキー欄から作られる条件が現在押されているかを返す。
    /// 2欄とも有効な場合は、同じ物理キーを両方の条件へ使い回さない。
    #[cfg(test)]
    pub fn key_condition_down(
        first: &str,
        second: &str,
        mut is_down: impl FnMut(i32) -> bool,
    ) -> bool {
        let (masks, count) = key_condition_masks(first, second);
        masks[..count].iter().any(|mask| {
            PHYSICAL_KEYS
                .iter()
                .enumerate()
                .all(|(index, vk)| mask & (1 << index) == 0 || is_down(*vk))
        })
    }

    /// 片方の通常操作だけでもう片方の条件まで成立し得るキー設定を競合とみなす。
    /// 例: `Ctrl` と `LCtrl`、`Ctrl+Shift` と `LCtrl+Shift` は競合するが、
    /// `Ctrl` と `Shift` は同時押しを意図的に追加しない限り互いを発火させないため競合しない。
    pub fn key_conditions_conflict(
        first_a: &str,
        second_a: &str,
        first_b: &str,
        second_b: &str,
    ) -> bool {
        let (a_masks, a_count) = key_condition_masks(first_a, second_a);
        let (b_masks, b_count) = key_condition_masks(first_b, second_b);
        if a_count == 0 || b_count == 0 {
            return false;
        }
        a_masks[..a_count].iter().any(|a| {
            b_masks[..b_count]
                .iter()
                .any(|b| (a & b) == *a || (a & b) == *b)
        })
    }

    pub fn text_capture_conflicts(key: &str, hold: (&str, &str), preview: (&str, &str)) -> bool {
        matches!(
            key,
            "RCtrl" | "LCtrl" | "RShift" | "RAlt" | "F8" | "F9" | "F10"
        ) && (Self::key_conditions_conflict(key, "なし", hold.0, hold.1)
            || Self::key_conditions_conflict(key, "なし", preview.0, preview.1))
    }

    pub fn text_capture_vk(&self) -> i32 {
        let key = self.text_capture_key.as_str();
        if !matches!(
            key,
            "RCtrl" | "LCtrl" | "RShift" | "RAlt" | "F8" | "F9" | "F10"
        ) || Self::text_capture_conflicts(
            key,
            (&self.hold_key, &self.hold_key2),
            (&self.detect_key, &self.detect_key2),
        ) {
            return 0;
        }
        match Self::key_requirement(key) {
            KeyRequirement::Single(vk) => vk,
            _ => 0,
        }
    }

    /// 範囲指定ホットキーの (修飾キー, 仮想キー)。解析失敗時は Ctrl+Alt+Shift+T。
    pub fn region_hotkey_parsed(&self) -> (u32, u32) {
        parse_hotkey(&self.region_hotkey).unwrap_or((0x0002 | 0x0001 | 0x0004, b'T' as u32))
    }

    /// エンジンが利用可能か(キー・URL設定の有無)
    pub fn engine_available(&self, key: &str) -> bool {
        match key {
            "oneocr" => crate::oneocr::available(),
            "win" => true,
            "paddle" => crate::paddle_install::installed(),
            "llm" => self.active_profile().is_some_and(|p| p.is_ready()),
            "local" => crate::onnx_translate_install::installed(),
            "deepl" => !self.deepl_key_enc.is_empty(),
            "google" => !self.google_key_enc.is_empty(),
            _ => false,
        }
    }

    /// 指定exeがUIA優先度制御(常にOCRを優先)の対象アプリか (SPECv0.5.5)。大文字小文字を区別しない。
    pub fn is_ocr_priority_app(&self, exe: &str) -> bool {
        self.ocr_priority_apps
            .iter()
            .any(|e| e.eq_ignore_ascii_case(exe))
    }

    /// 指定exeが「実行しないアプリ」(認識自体を行わない対象)か (SPECv0.5.5)。大文字小文字を区別しない。
    pub fn is_disabled_app(&self, exe: &str) -> bool {
        self.disabled_apps
            .iter()
            .any(|e| e.eq_ignore_ascii_case(exe))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRequirement {
    None,
    Single(i32),
    Either(i32, i32),
}

const PHYSICAL_KEYS: [i32; 11] = [
    0xA2, 0xA3, 0xA0, 0xA1, 0xA4, 0xA5, 0x5B, 0x5C, 0x77, 0x78, 0x79,
];

fn requirement_candidates(requirement: KeyRequirement) -> ([i32; 2], usize) {
    match requirement {
        KeyRequirement::None => ([0, 0], 0),
        KeyRequirement::Single(vk) => ([vk, 0], 1),
        KeyRequirement::Either(left, right) => ([left, right], 2),
    }
}

fn physical_key_mask(vk: i32) -> u16 {
    PHYSICAL_KEYS
        .iter()
        .position(|candidate| *candidate == vk)
        .map(|index| 1 << index)
        .unwrap_or(0)
}

/// 条件を成立させる最小の物理キー集合を最大4通りまで列挙する。
/// 同じ物理キーを2欄へ割り当てる組み合わせは除外する。
fn key_condition_masks(first: &str, second: &str) -> ([u16; 4], usize) {
    let first = Config::key_requirement(first);
    let second = Config::key_requirement(second);
    let (first_keys, first_count) = requirement_candidates(first);
    let (second_keys, second_count) = requirement_candidates(second);
    let mut masks = [0u16; 4];
    let mut count = 0usize;

    let (left_keys, left_count, right_keys, right_count) = match (first_count, second_count) {
        (0, 0) => return (masks, 0),
        (0, _) => (second_keys, second_count, [0, 0], 0),
        (_, 0) => (first_keys, first_count, [0, 0], 0),
        _ => (first_keys, first_count, second_keys, second_count),
    };

    if right_count == 0 {
        for vk in left_keys.into_iter().take(left_count) {
            masks[count] = physical_key_mask(vk);
            count += 1;
        }
        return (masks, count);
    }

    for left in left_keys.into_iter().take(left_count) {
        for right in right_keys.into_iter().take(right_count) {
            if left == right {
                continue;
            }
            let mask = physical_key_mask(left) | physical_key_mask(right);
            if mask != 0 && !masks[..count].contains(&mask) {
                masks[count] = mask;
                count += 1;
            }
        }
    }
    (masks, count)
}

/// "Ctrl+Alt+Shift+T" のような表記を (MOD_*, VK) に変換
pub fn parse_hotkey(s: &str) -> Option<(u32, u32)> {
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    let mut mods = 0u32;
    let mut vk = 0u32;
    for part in s.split('+') {
        let p = part.trim();
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" => mods |= MOD_WIN,
            other => {
                let ch: Vec<char> = other.chars().collect();
                if ch.len() == 1 && ch[0].is_ascii_alphanumeric() {
                    vk = ch[0].to_ascii_uppercase() as u32;
                } else if let Some(n) = other.strip_prefix('f').and_then(|n| n.parse::<u32>().ok())
                    && (1..=24).contains(&n)
                {
                    vk = 0x70 + n - 1;
                }
            }
        }
    }
    if vk != 0 && mods != 0 {
        Some((mods, vk))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_capture_旧設定と複合キーの競合() {
        let mut cfg: Config =
            serde_json::from_str(r#"{"hold_key":"RCtrl","detect_key":"LCtrl"}"#).unwrap();
        assert_eq!(cfg.text_capture_vk(), 0x77);
        cfg.text_capture_key = "F9".into();
        let restored: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(restored.text_capture_vk(), 0x78);
        cfg.hold_key2 = "F9".into();
        assert_eq!(cfg.text_capture_vk(), 0);
        cfg.text_capture_key = "LCtrl".into();
        cfg.hold_key = "Ctrl".into();
        cfg.detect_key = "なし".into();
        assert_eq!(cfg.text_capture_vk(), 0);
        cfg.text_capture_key = "None".into();
        assert_eq!(cfg.text_capture_vk(), 0);
    }

    /// URLのホストで外部送信か否かを判定する (SPECv0.5.3: ローカルLLMは同意不要)
    #[test]
    fn is_external_はローカルホストのみ内部扱い() {
        let mut p = ApiProfile::default();
        for (url, expect) in [
            ("http://localhost:11434/v1/chat/completions", false),
            ("http://127.0.0.1:8080/v1/chat/completions", false),
            ("http://[::1]:8080/v1", false),
            ("https://api.openai.com/v1/chat/completions", true),
            (
                "https://generativelanguage.googleapis.com/v1beta/models",
                true,
            ),
            ("http://192.168.1.10:11434/v1/chat/completions", true),
            ("", true),
        ] {
            p.api_url = url.into();
            assert_eq!(p.is_external(), expect, "url={url}");
        }
    }

    #[test]
    fn cli既定モデルは軽量候補で空欄ではない() {
        for (api_type, expected) in [
            (ApiType::CodexCli, "gpt-5.6-luna"),
            (ApiType::ClaudeCli, "haiku"),
            (ApiType::CopilotCli, "claude-haiku-4.5"),
            (ApiType::GeminiCli, "gemini-2.5-flash-lite"),
            (ApiType::KimiCli, "k3-256k"),
        ] {
            assert_eq!(api_type.default_model(), expected);
        }
    }

    #[test]
    fn プレビューキーは既定で無効() {
        let cfg = Config::default();
        assert_eq!(cfg.detect_key, "なし");
        assert_eq!(cfg.detect_key2, "なし");
        assert_eq!(
            Config::key_requirement(&cfg.detect_key),
            KeyRequirement::None
        );
        assert!(!cfg.preview_detect_enabled);
        assert!(cfg.preview_key_none_migrated);
    }

    #[test]
    fn キー条件は左右指定と左右どちらでもを区別する() {
        assert_eq!(
            Config::key_requirement("Ctrl"),
            KeyRequirement::Either(0xA2, 0xA3)
        );
        assert_eq!(
            Config::key_requirement("LCtrl"),
            KeyRequirement::Single(0xA2)
        );
        assert_eq!(
            Config::key_requirement("Win"),
            KeyRequirement::Either(0x5B, 0x5C)
        );
    }

    #[test]
    fn 複合キーは異なる物理キーが両方押された場合だけ成立する() {
        assert!(Config::key_condition_down("Ctrl", "Shift", |vk| {
            matches!(vk, 0xA2 | 0xA1)
        }));
        assert!(!Config::key_condition_down("Ctrl", "LCtrl", |vk| {
            vk == 0xA2
        }));
        assert!(Config::key_condition_down("Ctrl", "LCtrl", |vk| {
            matches!(vk, 0xA2 | 0xA3)
        }));
        assert!(!Config::key_condition_down("LCtrl", "LCtrl", |vk| {
            vk == 0xA2
        }));
        assert!(Config::key_condition_down("LCtrl", "RCtrl", |vk| {
            matches!(vk, 0xA2 | 0xA3)
        }));
        assert!(!Config::key_condition_down("なし", "なし", |_| true));
    }

    #[test]
    fn 片方の操作がもう片方も発火させるキー条件を競合と判定する() {
        assert!(Config::key_conditions_conflict(
            "Ctrl", "なし", "LCtrl", "なし"
        ));
        assert!(Config::key_conditions_conflict(
            "Ctrl", "Shift", "LCtrl", "LShift"
        ));
        assert!(Config::key_conditions_conflict(
            "Ctrl", "なし", "LCtrl", "Shift"
        ));
        assert!(Config::key_conditions_conflict(
            "LCtrl", "RCtrl", "Ctrl", "なし"
        ));
        assert!(!Config::key_conditions_conflict(
            "Ctrl", "なし", "Shift", "なし"
        ));
        assert!(!Config::key_conditions_conflict(
            "LCtrl", "なし", "RCtrl", "なし"
        ));
        assert!(!Config::key_conditions_conflict(
            "なし", "なし", "Ctrl", "なし"
        ));
    }

    #[test]
    fn 旧形式の_ctrlと_shiftを2つのキー欄へ移行する() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "ft_compound_key_migration_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::set_var("FOCUSTRANSLATOR_DATA_DIR", &tmp);
        }
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            Config::path(),
            r#"{"hold_key":"Ctrl+Shift","detect_key":"Ctrl+Shift"}"#,
        )
        .unwrap();

        let cfg = Config::load();
        assert_eq!(cfg.hold_key, "Ctrl");
        assert_eq!(cfg.hold_key2, "Shift");
        assert_eq!(cfg.detect_key, "Ctrl");
        assert_eq!(cfg.detect_key2, "Shift");

        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::remove_var("FOCUSTRANSLATOR_DATA_DIR");
        }
    }

    #[test]
    fn 無効な旧既定lctrlを一度だけなしへ移行する() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("ft_preview_key_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::set_var("FOCUSTRANSLATOR_DATA_DIR", &tmp);
        }
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            Config::path(),
            r#"{"detect_key":"LCtrl","preview_detect_enabled":false}"#,
        )
        .unwrap();

        let cfg = Config::load();
        assert_eq!(cfg.detect_key, "なし");
        assert!(cfg.preview_key_none_migrated);
        let backup = tmp.join("config.before-cli.json");
        let previous = r#"{"detect_key":"LCtrl","preview_detect_enabled":false}"#;
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), previous);
        cfg.save();
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), previous);

        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::remove_var("FOCUSTRANSLATOR_DATA_DIR");
        }
    }

    #[test]
    fn boss_guardは既定で無効() {
        let cfg = Config::default();
        assert!(!cfg.boss_guard);
        assert_eq!(
            crate::util::app_display_name(false),
            crate::util::APP_DISPLAY_NAME
        );
        assert_eq!(
            crate::util::app_display_name(true),
            crate::util::HIDDEN_BRANDING
        );
    }

    #[test]
    fn 全体スクリーンショット送信は新規設定と旧設定の両方で既定off() {
        assert!(!Config::default().send_full_screenshot_to_llm);
        let old_config: Config = serde_json::from_str("{}").unwrap();
        assert!(!old_config.send_full_screenshot_to_llm);
    }

    #[test]
    fn kimi旧既定プロファイル名を公式名へ移行する() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("ft_kimi_name_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::set_var("FOCUSTRANSLATOR_DATA_DIR", &tmp);
        }
        let json = r#"{
            "api_profiles": [{"name":"Kimi K3","api_type":"KimiCli","model_name":"k3"}],
            "active_api_profile":"Kimi K3",
            "default_api_profile":"Kimi K3",
            "cli_profiles_seeded":true
        }"#;
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(Config::path(), json).unwrap();

        let cfg = Config::load();
        assert!(cfg.api_profiles.iter().any(|p| p.name == "Kimi Code CLI"));
        assert!(!cfg.api_profiles.iter().any(|p| p.name == "Kimi K3"));
        assert_eq!(cfg.active_api_profile, "Kimi Code CLI");
        assert_eq!(cfg.default_api_profile, "Kimi Code CLI");

        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::remove_var("FOCUSTRANSLATOR_DATA_DIR");
        }
    }

    /// 過去バージョンの設定 (Gemini/GPT の2プロファイルのみ・api_url欠落・
    /// default_api_profile未導入) を読み込むと、不足していた既定プロファイル
    /// (Claude / LocalLLM) が補われ、Gemini の api_url も
    /// 補完され、default_api_profile が確定することを確認する。
    #[test]
    fn load_backfills_missing_default_profiles_and_gemini_url() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("ft_config_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::set_var("FOCUSTRANSLATOR_DATA_DIR", &tmp);
        }

        let old_json = r#"{
            "hold_key": "RCtrl",
            "poll_ms": 100,
            "pin_hold_seconds": 3,
            "region_hotkey": "Ctrl+Alt+T",
            "default_ocr": "oneocr",
            "default_translator": "local",
            "target_lang": "ja",
            "source_lang": "en",
            "api_profiles": [
                {"name": "Gemini", "api_type": "Gemini", "model_name": "gemini-3.6-flash", "api_url": "", "api_key_enc": ""},
                {"name": "GPT", "api_type": "OpenAI", "model_name": "gpt-4o-mini", "api_url": "https://api.openai.com/v1/chat/completions", "api_key_enc": ""}
            ],
            "active_api_profile": "Gemini"
        }"#;
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(Config::path(), old_json).unwrap();

        let cfg = Config::load();

        assert_eq!(
            cfg.api_profiles.len(),
            9,
            "API/CLIの既定プロファイルが補われる"
        );
        for name in DEFAULT_PROFILE_NAMES {
            assert!(
                cfg.api_profiles.iter().any(|p| p.name == name),
                "{name} が存在する"
            );
        }
        for name in DEFAULT_CLI_PROFILE_NAMES {
            assert!(
                cfg.api_profiles.iter().any(|p| p.name == name),
                "{name} が存在する"
            );
        }
        let gemini = cfg
            .api_profiles
            .iter()
            .find(|p| p.name == "Gemini")
            .unwrap();
        assert_eq!(
            gemini.api_url,
            ApiType::Gemini.default_url(),
            "既存プロファイルのURL空欄が補完される"
        );
        assert_eq!(
            cfg.default_api_profile, "Gemini",
            "旧 active を引き継いで既定が確定する"
        );

        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::remove_var("FOCUSTRANSLATOR_DATA_DIR");
        }
    }

    /// default_api_profile が既に確定済み (=新形式の設定) であれば、利用者が既定名の
    /// プロファイル (例: "Gemini") を削除して保存した状態を再度読み込んでも、
    /// 不足分補充ロジックによって復活しないことを確認する (設定画面の削除ボタンの前提)。
    #[test]
    fn load_does_not_resurrect_deleted_default_named_profile_once_migrated() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("ft_config_test2_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::set_var("FOCUSTRANSLATOR_DATA_DIR", &tmp);
        }

        // "Gemini" を利用者が削除した後の状態を模した新形式設定 (default_api_profile 確定済み)
        let json = r#"{
            "hold_key": "RCtrl",
            "poll_ms": 100,
            "pin_hold_seconds": 3,
            "region_hotkey": "Ctrl+Alt+T",
            "default_ocr": "oneocr",
            "default_translator": "llm",
            "target_lang": "ja",
            "source_lang": "en",
            "api_profiles": [
                {"name": "GPT", "api_type": "OpenAI", "model_name": "gpt-4o-mini", "api_url": "https://api.openai.com/v1/chat/completions", "api_key_enc": ""},
                {"name": "Claude", "api_type": "Claude", "model_name": "claude-haiku-4-5-20251001", "api_url": "https://api.anthropic.com/v1/messages", "api_key_enc": ""},
                {"name": "LocalLLM", "api_type": "OpenAI", "model_name": "gemma4:e2b", "api_url": "http://localhost:11434/v1/chat/completions", "api_key_enc": ""}
            ],
            "active_api_profile": "GPT",
            "default_api_profile": "GPT"
        }"#;
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(Config::path(), json).unwrap();

        let cfg = Config::load();

        assert_eq!(
            cfg.api_profiles.len(),
            8,
            "API削除状態を保ちつつCLI既定値を一度追加する"
        );
        assert!(
            !cfg.api_profiles.iter().any(|p| p.name == "Gemini"),
            "Gemini は復活しない"
        );
        assert_eq!(cfg.default_api_profile, "GPT", "既定は変更されない");
        assert!(cfg.cli_profiles_seeded);
        let cfg2 = Config::load();
        assert_eq!(
            cfg2.api_profiles.len(),
            8,
            "CLIプロファイルは二重追加されない"
        );

        let _ = std::fs::remove_dir_all(&tmp);
        unsafe {
            std::env::remove_var("FOCUSTRANSLATOR_DATA_DIR");
        }
    }
}
