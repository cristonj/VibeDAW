//! One user-initiated pass over Vibe and the clients used by Cue.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

static INSTALLING: [AtomicBool; Provider::COUNT] =
    [const { AtomicBool::new(false) }; Provider::COUNT];

pub fn installing(p: Provider) -> bool {
    INSTALLING[p.slot()].load(Ordering::Acquire)
}

struct Reservation(&'static AtomicBool);
impl Drop for Reservation {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub struct Target {
    pub provider: Provider,
    pub configured: bool,
    pub busy: bool,
    pub override_path: bool,
}

#[derive(Default, Clone)]
pub struct Batch {
    pub running: bool,
    pub total: usize,
    pub current: Option<Provider>,
    pub rows: Vec<(Provider, Outcome)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Updated(String),
    Current(String),
    Checked(String),
    Managed(&'static str),
    Busy,
    Missing,
    Failed(String),
}

impl Updates {
    pub fn batch(&self) -> Batch {
        self.shared.lock().unwrap().batch.clone()
    }
    pub fn running(&self) -> bool {
        self.shared.lock().unwrap().batch.running
    }
    fn begin(&self, total: usize) -> bool {
        let mut shared = self.shared.lock().unwrap();
        if shared.batch.running
            || matches!(
                shared.app,
                AppUpdate::Checking
                    | AppUpdate::Downloading(..)
                    | AppUpdate::Ready(_)
                    | AppUpdate::Handoff(_)
            )
        {
            return false;
        }
        shared.generation += 1;
        shared.batch = Batch {
            running: true,
            total,
            ..Default::default()
        };
        shared.app = AppUpdate::Checking;
        true
    }

    pub fn update_all(&self, ctx: &Context, targets: Vec<Target>) {
        if !self.begin(targets.len()) {
            return;
        }
        let planned = targets
            .into_iter()
            .map(|mut t| {
                let guard = if t.skip().is_none() {
                    let slot = &INSTALLING[t.provider.slot()];
                    if slot.swap(true, Ordering::AcqRel) {
                        t.busy = true;
                        None
                    } else {
                        Some(Reservation(slot))
                    }
                } else {
                    None
                };
                (t, guard)
            })
            .collect::<Vec<_>>();
        ctx.request_repaint();
        let (this, ctx) = (self.clone(), ctx.clone());
        std::thread::spawn(move || {
            this.run_pass(
                &ctx,
                planned,
                latest(),
                |target| this.update_one(&ctx, target),
                |r| this.fetch(&ctx, r),
            );
        });
    }
    fn run_pass(
        &self,
        ctx: &Context,
        planned: Vec<(Target, Option<Reservation>)>,
        release: Result<Release>,
        update: impl Fn(&Target) -> Result<Outcome>,
        fetch: impl FnOnce(Release) -> Result<(String, Package)>,
    ) {
        match &release {
            Ok(r) if newer(&r.version, CURRENT) => {
                self.set_app(ctx, AppUpdate::Available(r.version.clone()))
            }
            Ok(_) => self.set_app(ctx, AppUpdate::UpToDate),
            Err(e) => self.set_app(
                ctx,
                AppUpdate::Failed(format!("Could not check Vibe. {e:#}")),
            ),
        }
        // Run installers in sequence. Global npm clients often share a prefix.
        for (target, _reservation) in planned {
            let p = target.provider;
            self.shared.lock().unwrap().batch.current = Some(p);
            ctx.request_repaint();
            let row = update(&target).unwrap_or_else(|e| {
                let why = format!("{e:#}");
                self.set_client(ctx, p, ClientUpdate::Failed(why.clone()));
                Outcome::Failed(why)
            });
            let mut shared = self.shared.lock().unwrap();
            if row == Outcome::Missing && !target.configured {
                shared.batch.total -= 1;
            } else {
                shared.batch.rows.push((p, row));
            }
            shared.batch.current = None;
            drop(shared);
            ctx.request_repaint();
        }
        if let Ok(r) = release
            && newer(&r.version, CURRENT)
        {
            self.set_app(ctx, AppUpdate::Downloading(r.version.clone(), 0.));
            let state = match fetch(r) {
                Ok((version, package)) => {
                    self.shared.lock().unwrap().package = Some(package);
                    AppUpdate::Ready(version)
                }
                Err(e) => AppUpdate::Failed(format!("Vibe download failed. {e:#}")),
            };
            self.set_app(ctx, state);
        }
        self.shared.lock().unwrap().batch.running = false;
        ctx.request_repaint();
    }
    fn update_one(&self, ctx: &Context, t: &Target) -> Result<Outcome> {
        if let Some(reason) = t.skip() {
            return Ok(reason);
        }
        let p = t.provider;
        let Some(client) = Client::find(p) else {
            self.set_client(ctx, p, ClientUpdate::Missing);
            return Ok(Outcome::Missing);
        };
        let package = client.npm_package(p);
        if package.is_none() && !client.borrowed && client.native_update(p).is_err() {
            return Ok(Outcome::Managed("Use the original installer"));
        }
        if client.borrowed && p != Provider::Google {
            return Ok(Outcome::Managed("Managed by another app"));
        }
        let before = client.read_version(p)?;
        let latest = package.map(npm_latest).transpose()?;
        if let Some(version) = &latest {
            ensure!(
                parse(&before).is_some(),
                "Could not compare the installed version {before}"
            );
            if !newer(version, &before) {
                self.set_client(
                    ctx,
                    p,
                    ClientUpdate::Updated {
                        version: before.clone(),
                        changed: false,
                    },
                );
                return Ok(Outcome::Current(before));
            }
        }
        self.set_client(ctx, p, ClientUpdate::Updating(before.clone()));
        crate::providers::leave(p);
        client.update(p, latest.as_deref())?;
        let after = Client::find(p)
            .context("Could not find the client after updating")?
            .read_version(p)?;
        if let Some(wanted) = latest {
            ensure!(
                after == wanted || newer(&after, &wanted),
                "Expected {wanted}, but Cue still finds {after}. Check the installation path."
            );
        }
        let changed = after != before;
        self.set_client(
            ctx,
            p,
            ClientUpdate::Updated {
                version: after.clone(),
                changed,
            },
        );
        Ok(if changed {
            Outcome::Updated(after)
        } else {
            Outcome::Checked(after)
        })
    }
}

impl Target {
    fn skip(&self) -> Option<Outcome> {
        if self.busy {
            return Some(Outcome::Busy);
        }
        if self.override_path || self.provider.custom() {
            return Some(Outcome::Managed("Custom executable"));
        }
        Some(Outcome::Managed(match self.provider {
            Provider::Ollama => "Update in Ollama",
            Provider::LmStudio => "Update in LM Studio",
            Provider::Vllm => "Update in the server environment",
            _ => return None,
        }))
    }
}

impl Client {
    /// Never substitute a different package for an older or repackaged client.
    fn npm_manifest(&self, p: Provider) -> Option<(&'static str, String)> {
        let name = package(p)?;
        let prefix = self.npm.as_ref()?;
        let modules = if cfg!(unix) {
            prefix.join("lib/node_modules")
        } else {
            prefix.join("node_modules")
        };
        let root = modules.join(name);
        let entry = self.script.as_ref().unwrap_or(&self.exe);
        if !fs::canonicalize(entry)
            .ok()?
            .starts_with(fs::canonicalize(&root).ok()?)
        {
            return None;
        }
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("package.json")).ok()?).ok()?;
        if manifest["name"] != name {
            return None;
        }
        Some((name, manifest["version"].as_str()?.to_owned()))
    }
    pub(super) fn npm_package(&self, p: Provider) -> Option<&'static str> {
        self.npm_manifest(p).map(|(name, _)| name)
    }
    fn read_version(&self, p: Provider) -> Result<String> {
        if let Some((_, version)) = self.npm_manifest(p) {
            return Ok(version);
        }
        if p == Provider::Mistral {
            return self
                .mistral_install()
                .map(|(v, _)| v)
                .context("Check the Mistral Vibe installation");
        }
        self.version()
    }
    /// Only upgrade the Python environment that owns this entry point.
    fn mistral_install(&self) -> Option<(String, Command)> {
        let exe = fs::canonicalize(&self.exe).ok()?;
        let root = exe.parent()?.parent()?;
        let site = if cfg!(windows) {
            root.join("Lib/site-packages")
        } else {
            fs::read_dir(root.join("lib"))
                .ok()?
                .flatten()
                .find(|e| e.file_name().to_string_lossy().starts_with("python"))?
                .path()
                .join("site-packages")
        };
        let version = fs::read_dir(site).ok()?.flatten().find_map(|e| {
            let n = e.file_name();
            let v = n
                .to_str()?
                .strip_prefix("mistral_vibe-")?
                .strip_suffix(".dist-info")?;
            parse(v).map(|_| v.to_owned())
        })?;
        let mut cmd = if root.join("uv-receipt.toml").is_file() {
            let mut c = quiet(Path::new("uv"));
            c.args(["tool", "upgrade", "mistral-vibe"]);
            c
        } else if root.join("pipx_metadata.json").is_file() {
            let mut c = quiet(Path::new("pipx"));
            c.args(["upgrade", "mistral-vibe"]);
            c
        } else {
            let python = root.join(if cfg!(windows) {
                "python.exe"
            } else {
                "bin/python"
            });
            if !python.is_file() {
                return None;
            }
            let mut c = quiet(&python);
            c.args([
                "-I",
                "-m",
                "pip",
                "install",
                "--no-input",
                "--disable-pip-version-check",
                "--upgrade",
                "mistral-vibe",
            ]);
            c
        };
        cmd.env_remove("PIP_TARGET").env_remove("PIP_PREFIX");
        Some((version, cmd))
    }
    pub(super) fn native_update(&self, p: Provider) -> Result<Command> {
        ensure!(
            self.script.is_none() && self.npm.is_none(),
            "Use the original package manager"
        );
        let mut cmd = quiet(&self.exe);
        match p {
            Provider::OpenAI
            | Provider::Claude
            | Provider::Google
            | Provider::Grok
            | Provider::Copilot
            | Provider::Droid
            | Provider::Kiro
            | Provider::Goose
            | Provider::Junie => {
                cmd.arg("update");
            }
            Provider::OpenCode => {
                ensure!(
                    !self
                        .exe
                        .components()
                        .any(|c| c.as_os_str() == "ai.opencode.desktop"),
                    "Update OpenCode Desktop in its app"
                );
                cmd.arg("upgrade");
            }
            Provider::Kimi => {
                cmd.args(["upgrade", "-y"]);
            }
            Provider::Mistral => {
                return self
                    .mistral_install()
                    .map(|(_, cmd)| cmd)
                    .context("Use the original Mistral installer");
            }
            Provider::Muse => {
                #[cfg(windows)]
                {
                    let launcher = self.exe.with_file_name(".muse-launcher.ps1");
                    ensure!(launcher.is_file(), "Use the Muse launcher");
                    cmd = quiet(Path::new("powershell.exe"));
                    cmd.args(["-NoProfile", "-NonInteractive", "-File"])
                        .arg(launcher);
                }
                cmd.env("MUSE_SYNC_UPDATE", "1")
                    .env("MUSE_UPDATE_INTERVAL_SECONDS", "0")
                    .arg("--version");
            }
            _ => bail!("Managed externally"),
        }
        Ok(cmd)
    }
}

/// Do not let an interactive installer or a full output pipe block later clients.
pub(super) fn run(command: &mut Command, timeout: Duration) -> Result<std::process::Output> {
    use std::io::Seek;
    let mut out = tempfile::tempfile()?;
    let mut err = tempfile::tempfile()?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(err.try_clone()?)
        .spawn()?;
    let at = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if at.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("The client did not finish. Check its installer and try again.");
        }
        std::thread::sleep(Duration::from_millis(70));
    };
    let read = |file: &mut fs::File| -> Result<Vec<u8>> {
        file.rewind()?;
        let mut bytes = vec![];
        file.take(65536).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    Ok(std::process::Output {
        status,
        stdout: read(&mut out)?,
        stderr: read(&mut err)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_failed_client_does_not_block_the_next_client_or_the_app() {
        let updates = Updates::default();
        assert!(updates.begin(2));
        let targets = [Provider::Grok, Provider::Claude]
            .into_iter()
            .map(|provider| {
                (
                    Target {
                        provider,
                        configured: true,
                        busy: false,
                        override_path: false,
                    },
                    None,
                )
            })
            .collect();
        let release = Release {
            version: "99.0.0".into(),
            assets: vec![],
        };
        updates.run_pass(
            &Context::default(),
            targets,
            Ok(release),
            |t| {
                if t.provider == Provider::Grok {
                    bail!("offline")
                }
                Ok(Outcome::Updated("3.0".into()))
            },
            |r| {
                Ok((
                    r.version,
                    Package {
                        kind: Kind::WindowsInstaller,
                        path: "test.msi".into(),
                    },
                ))
            },
        );
        assert_eq!(updates.app(), AppUpdate::Ready("99.0.0".into()));
        let batch = updates.batch();
        assert!(!batch.running);
        assert_eq!(
            batch.rows,
            vec![
                (Provider::Grok, Outcome::Failed("offline".into())),
                (Provider::Claude, Outcome::Updated("3.0".into()))
            ]
        );
        assert_eq!(batch.current, None);
    }

    #[test]
    fn updates_do_not_overlap_or_lose_a_verified_download() {
        let u = Updates::default();
        assert!(u.begin(3));
        assert!(!u.begin(3));
        let mut shared = u.shared.lock().unwrap();
        shared.batch.running = false;
        shared.app = AppUpdate::Ready("2.0.0".into());
        drop(shared);
        assert!(!u.begin(2));
        assert_eq!(u.app(), AppUpdate::Ready("2.0.0".into()));
    }
    #[test]
    fn local_custom_and_busy_clients_never_run_commands() {
        let target = |p| Target {
            provider: p,
            configured: true,
            busy: false,
            override_path: false,
        };
        for p in [
            Provider::Ollama,
            Provider::LmStudio,
            Provider::Vllm,
            Provider::Custom(0),
        ] {
            assert!(matches!(target(p).skip(), Some(Outcome::Managed(_))));
        }
        let mut t = target(Provider::Grok);
        assert_eq!(t.skip(), None);
        t.busy = true;
        assert_eq!(t.skip(), Some(Outcome::Busy));
        t.busy = false;
        t.override_path = true;
        assert!(matches!(t.skip(), Some(Outcome::Managed(_))));
    }
    #[test]
    fn only_upgrade_the_package_that_owns_the_executable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir
            .path()
            .join(if cfg!(unix) {
                "lib/node_modules"
            } else {
                "node_modules"
            })
            .join("@opencode/cli");
        fs::create_dir_all(&root)?;
        fs::write(
            root.join("package.json"),
            r#"{"name":"@opencode/cli","version":"2.4.1"}"#,
        )?;
        let mut c = Client {
            exe: root.join("opencode"),
            npm: Some(dir.path().into()),
            borrowed: false,
            script: None,
        };
        fs::write(&c.exe, "")?;
        assert_eq!(c.npm_package(Provider::OpenCode), Some("@opencode/cli"));
        assert_eq!(c.npm_package(Provider::Copilot), None);
        assert!(c.native_update(Provider::OpenCode).is_err());
        c.exe = dir.path().join("opencode");
        fs::write(&c.exe, "")?;
        assert_eq!(c.npm_package(Provider::OpenCode), None);
        Ok(())
    }
    #[test]
    fn native_commands_are_explicit() {
        let c = Client {
            exe: "client".into(),
            npm: None,
            borrowed: false,
            script: None,
        };
        for (p, args) in [
            (Provider::Grok, vec!["update"]),
            (Provider::OpenCode, vec!["upgrade"]),
            (Provider::Kimi, vec!["upgrade", "-y"]),
        ] {
            assert_eq!(
                c.native_update(p).unwrap().get_args().collect::<Vec<_>>(),
                args
            );
        }
        assert!(c.native_update(Provider::Custom(0)).is_err());
        assert!(c.native_update(Provider::Vllm).is_err());
    }
}
