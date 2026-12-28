//! Launch recipes for locally installed ACP clients. Never run a package manager
//! or a shell. Launch settings belong to this computer, never to songs or chats.
use super::*;

#[derive(Default, Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Setup {
    pub label: String,
    pub executable: String,
    /// One literal argument per line. Only for a custom client.
    pub arguments: String,
    pub port: Option<u16>,
    pub text_only: bool,
}

pub struct Preset {
    pub name: &'static str,
    pub binary: &'static str,
    pub args: &'static [&'static str],
    pub url: &'static str,
    pub hint: &'static str,
    #[cfg(windows)]
    npm: Option<&'static str>,
}

impl Provider {
    pub fn custom(self) -> bool {
        matches!(self, Self::Custom(_))
    }
    pub fn port(self) -> Option<u16> {
        match self {
            Self::Ollama => Some(11434),
            Self::LmStudio => Some(1234),
            Self::Vllm => Some(8000),
            _ => None,
        }
    }
    pub fn preset(self) -> Option<Preset> {
        let (name, binary, args, url, hint, _npm): (
            _,
            _,
            &'static [&'static str],
            _,
            _,
            Option<&str>,
        ) = match self {
            Self::Copilot => (
                "GitHub Copilot",
                "copilot",
                &["--acp", "--stdio"],
                "https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli",
                "Run copilot and sign in with GitHub.",
                Some("@github/copilot/npm-loader.js"),
            ),
            Self::Mistral => (
                "Mistral Vibe",
                "vibe-acp",
                &[],
                "https://docs.mistral.ai/vibe/code/use-vibe-in-other-ides",
                "Complete Mistral setup in the terminal with vibe.",
                None,
            ),
            Self::Kimi => (
                "Kimi Code",
                "kimi",
                &["acp"],
                "https://github.com/MoonshotAI/kimi-code",
                "Sign in to Moonshot in Kimi Code.",
                Some("@moonshot-ai/kimi-code/dist/main.mjs"),
            ),
            Self::Qwen => (
                "Qwen Code",
                "qwen",
                &["--acp"],
                "https://github.com/QwenLM/qwen-code",
                "Choose an account or model in Qwen Code.",
                Some("@qwen-code/qwen-code/cli-entry.js"),
            ),
            Self::Kiro => (
                "Kiro CLI",
                "kiro-cli",
                &["acp"],
                "https://kiro.dev/docs/cli/acp/",
                "Sign in to Kiro CLI before connecting.",
                None,
            ),
            Self::Droid => (
                "Factory Droid",
                "droid",
                &["exec", "--output-format", "acp-daemon"],
                "https://docs.factory.ai/cli/getting-started/quickstart",
                "Run droid and sign in to Factory.",
                Some("droid/bin/droid"),
            ),
            Self::Junie => (
                "JetBrains Junie",
                "junie",
                &["--acp=true"],
                "https://junie.jetbrains.com/",
                "Set up JetBrains Junie CLI first.",
                None,
            ),
            Self::Goose => (
                "Goose",
                "goose",
                &["acp"],
                "https://block.github.io/goose/",
                "Run goose configure to choose a model.",
                None,
            ),
            Self::Pi => (
                "Pi",
                "pi-acp",
                &[],
                "https://github.com/svkozak/pi-acp",
                "Install the pi-acp adapter and configure Pi.",
                Some("pi-acp/dist/index.js"),
            ),
            _ => return None,
        };
        Some(Preset {
            name,
            binary,
            args,
            url,
            hint,
            #[cfg(windows)]
            npm: _npm,
        })
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Ollama => "Start Ollama and pull a model before connecting.",
            Self::LmStudio => "Start the local server in LM Studio’s Developer tab.",
            Self::Vllm => "Start vLLM with a model on this computer.",
            Self::Custom(_) => {
                "Choose a trusted executable. Arguments are saved locally in plain text. Leave out keys and passwords."
            }
            Self::OpenCode => "Use /connect in OpenCode 2 to add accounts and models.",
            Self::Grok => "Sign in with grok login in a terminal.",
            Self::Muse => "Sign in with muse login in a terminal.",
            _ => self.preset().map_or("", |p| p.hint),
        }
    }
}

impl Setup {
    pub fn title(&self, p: Provider) -> String {
        if let Provider::Custom(n) = p {
            if !self.label.trim().is_empty() {
                return self.label.trim().to_owned();
            }
            return format!("Custom ACP {}", n + 1);
        }
        p.title().into()
    }
    pub fn validate(&self, p: Provider) -> Result<()> {
        ensure!(self.port != Some(0), "Enter a port from 1 to 65535.");
        ensure!(
            self.label.chars().count() <= 48 && !self.label.contains(char::is_control),
            "Use a shorter provider name."
        );
        ensure!(
            self.arguments.len() <= 4096
                && !self.arguments.contains('\0')
                && self.arguments.lines().count() <= 32,
            "Use up to 32 arguments, one per line."
        );
        if p.custom() || !self.executable.is_empty() {
            ensure!(
                Path::new(self.executable.trim()).is_absolute(),
                "Choose the full path to a trusted executable."
            );
        }
        Ok(())
    }
    pub(crate) fn executable(&self, p: Provider) -> Result<CommandPath> {
        if !self.executable.trim().is_empty() {
            let path = PathBuf::from(self.executable.trim());
            ensure!(
                executable_file(&path),
                "Cannot run this file. Choose an installed executable."
            );
            return Ok((path, None));
        }
        if let Some(exe) = p.executable() {
            return Ok((exe, None));
        }
        #[cfg(windows)]
        if let Some(script) = p.preset().and_then(|preset| preset.npm) {
            // Windows npm shims are .cmd files. Use node with the package's own entry point.
            let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
                .filter(|d| d.is_absolute())
                .collect();
            if let Some(roaming) = env::var_os("APPDATA") {
                dirs.push(PathBuf::from(roaming).join("npm"));
            }
            if let Some(js) = dirs
                .iter()
                .map(|d| d.join("node_modules").join(script))
                .find(|s| s.is_file())
                && let Some(node) = dirs
                    .iter()
                    .map(|d| d.join("node.exe"))
                    .find(|exe| executable_file(exe))
            {
                return Ok((node, Some(js)));
            }
        }
        bail!(
            "{} wasn’t found. Install the client or choose its executable.",
            p.title()
        )
    }
    pub(super) fn start(&self, p: Provider, shared: Arc<Shared>) -> Result<Rpc> {
        self.validate(p)?;
        let (exe, script) = self.executable(p)?;
        sweep_abandoned_sessions(&env::temp_dir());
        let dir = tempfile::Builder::new().prefix(SESSION).tempdir()?;
        let mut cmd = command::bare(&exe, dir.path())?;
        if let Some(script) = script {
            cmd.arg(script);
        }
        if p.custom() {
            cmd.args(self.arguments.lines().filter(|s| !s.is_empty()));
        } else {
            external::configure(&mut cmd, dir.path(), p)?;
        }
        let mut rpc = Rpc::launch(cmd, dir, shared)?;
        rpc.deadline = Instant::now() + Duration::from_secs(60);
        Ok(rpc)
    }
}
pub(crate) type CommandPath = (PathBuf, Option<PathBuf>);
