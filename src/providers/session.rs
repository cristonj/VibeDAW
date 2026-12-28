//! Conversations with the official clients, kept open between messages.
//!
//! A client needs a second or more to start, check the account and open a conversation, and then
//! its model reads the instructions and the whole song. So Vibe opens the next conversation
//! ahead of time, and a follow-up continues the last one and only says what changed since.
//! Opening one sends no prompt and nothing about the song.
use super::*;

/// How long an unused client stays, and how many.
const KEEP: Duration = Duration::from_secs(15 * 60);
const MOST: usize = 3;

/// One thread of Producer's and how many replies it holds. A session can only continue the
/// exact conversation it has already seen.
pub type Conversation = (u64, usize);
/// The provider and whether its client may search the web, fixed when a client starts.
type Kind = (Provider, bool);

/// A client with an open conversation.
pub(super) struct Session {
    pub rpc: Rpc,
    /// The client's own name for the conversation.
    pub id: String,
    pub server: tools::Server,
    /// Models, choices and limits as the client last reported them.
    pub catalog: Value,
    /// Sounds the model asked to hear, for a client that drops audio from tool results.
    pub sounds: Option<Sounds>,
    kind: Kind,
    seen: Option<Seen>,
    used: Instant,
}
pub(super) type Sounds = Arc<Mutex<Vec<Vec<u8>>>>;
struct Seen {
    conversation: Option<Conversation>,
    /// The song as the last message described it.
    song: Value,
}

#[derive(Default)]
struct Pool {
    ready: Vec<Session>,
    opening: Vec<Kind>,
    reaper: bool,
    /// Counts how often each provider was closed, so one still opening then is not kept.
    closed: [usize; Provider::COUNT],
}
static POOL: Mutex<Pool> = Mutex::new(Pool {
    ready: vec![],
    opening: vec![],
    reaper: false,
    closed: [0; Provider::COUNT],
});
static OPENED: Condvar = Condvar::new();
static REAPER: Condvar = Condvar::new();

fn reap_idle() {
    let mut pool = lock(&POOL);
    loop {
        let now = Instant::now();
        let ended: Vec<_> = pool
            .ready
            .extract_if(.., |s| now.saturating_duration_since(s.used) >= KEEP)
            .collect();
        if !ended.is_empty() {
            drop(pool);
            drop(ended);
            pool = lock(&POOL);
            continue;
        }
        let next = pool.ready.iter().map(|s| s.used + KEEP).min();
        pool = match next {
            Some(deadline) => {
                REAPER
                    .wait_timeout(pool, deadline.saturating_duration_since(now))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
            None => REAPER.wait(pool).unwrap_or_else(PoisonError::into_inner),
        };
    }
}

pub(super) fn bind_options(options: &mut Options, shared: &Shared) {
    options.log = shared.log.clone();
    options.draft = shared.draft.clone();
    options.board = shared.board.clone();
}

pub(super) fn prepare_prompt(
    r: &Request,
    wav: Option<&[u8]>,
    options: &Options,
    hears: bool,
) -> Result<Prompt> {
    let mut prompt = r.prepare(wav)?;
    prompt.configure(options, hears);
    if !r.attachments.is_empty() {
        prompt.data["attachments"] = Value::Array(
            r.attachments
                .iter()
                .enumerate()
                .map(|(i, f)| f.describe(i, hears))
                .collect(),
        );
    }
    Ok(prompt)
}

/// Opens a conversation in the background unless one already fits the next message.
pub fn warm(provider: Provider, web: bool, next: Option<Conversation>) {
    if crate::updates::installing(provider) {
        return;
    }
    if provider == Provider::Claude || provider.external() {
        return;
    }
    let kind = (provider, web);
    let mut pool = lock(&POOL);
    if pool.opening.contains(&kind) || pool.ready.iter().any(|s| s.fits(kind, next)) {
        return;
    }
    pool.opening.push(kind);
    let closed = pool.closed[provider.slot()];
    drop(pool);
    thread::spawn(move || {
        let opened = Session::open(kind, Default::default());
        let mut pool = lock(&POOL);
        pool.opening.retain(|k| *k != kind);
        let current = pool.closed[provider.slot()] == closed;
        drop(pool);
        if current && let Ok(session) = opened {
            session.keep()
        }
        OPENED.notify_all();
    });
}
/// Ends every idle client, for closing Vibe.
pub fn close() {
    Provider::ALL.into_iter().for_each(leave);
}
/// Ends one provider's idle clients, for signing out and updating. The others stay open.
pub fn leave(provider: Provider) {
    let mut pool = lock(&POOL);
    pool.closed[provider.slot()] += 1;
    let ended: Vec<_> = pool
        .ready
        .extract_if(.., |s| s.kind.0 == provider)
        .collect();
    drop(pool);
    drop(ended);
}
/// Sends one message, in the conversation it continues when that is still open.
pub(super) fn send(
    provider: Provider,
    shared: Arc<Shared>,
    request: Request,
    expected: Option<&Connected>,
    options: Options,
) -> Result<Output> {
    // An OpenCode model can route to a different service. Never carry client state
    // between these requests. Cue supplies the same recent chat as for Claude.
    if provider.external() {
        let selected = expected.context("Connect this provider first.")?;
        if provider.port().is_some() {
            return local::send(provider, shared, request, selected, options);
        }
        let rpc = selected.setup.start(provider, shared)?;
        return external::open(rpc, provider)?.turn(request, expected, options);
    }
    if provider == Provider::Claude {
        return claude::send(shared, request, expected, options);
    }
    let kind = (provider, options.web);
    let mut session = match take(kind, request.conversation, &shared) {
        Some(session) => session,
        None => Session::open(kind, shared)?,
    };
    let output = session.turn(request, expected, options)?;
    session.keep();
    Ok(output)
}
/// The session that fits best, waiting for one that is almost open.
fn take(kind: Kind, next: Option<Conversation>, shared: &Arc<Shared>) -> Option<Session> {
    let mut pool = lock(&POOL);
    loop {
        let fits = |s: &Session| s.fits(kind, next);
        let best = pool.ready.iter().position(|s| fits(s) && s.seen.is_some());
        if let Some(i) = best.or_else(|| pool.ready.iter().position(fits)) {
            let mut session = pool.ready.remove(i);
            if session.serve(shared.clone()) {
                return Some(session);
            }
            continue;
        }
        if !pool.opening.contains(&kind) || shared.cancel.load(SeqCst) {
            return None;
        }
        lock(&shared.progress).stage("Opening session");
        pool = OPENED
            .wait_timeout(pool, Duration::from_millis(100))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

impl Session {
    fn open(kind: Kind, shared: Arc<Shared>) -> Result<Self> {
        let (provider, web) = kind;
        let rpc = Rpc::configured(provider, shared, web)?;
        match provider {
            Provider::Claude => bail!("Claude Code starts per request"),
            Provider::OpenAI => codex::open(rpc, web),
            Provider::Google => google::open(rpc, web, google::saved_personal_login),
            _ => bail!("This client starts per request"),
        }
    }
    pub fn new(rpc: Rpc, kind: Kind, id: &str, server: tools::Server, catalog: Value) -> Self {
        Self {
            rpc,
            id: id.into(),
            server,
            catalog,
            sounds: None,
            kind,
            seen: None,
            used: Instant::now(),
        }
    }
    pub fn provider(&self) -> Provider {
        self.kind.0
    }
    /// True until the first message, which carries the instructions.
    pub fn is_new(&self) -> bool {
        self.seen.is_none()
    }
    /// True when this session has said nothing yet, or holds exactly the conversation so far.
    pub fn fits(&self, kind: Kind, next: Option<Conversation>) -> bool {
        self.kind == kind
            && self
                .seen
                .as_ref()
                .is_none_or(|s| next.is_some() && s.conversation == next)
    }
    /// Reports to another job from here on. False when the client has ended.
    pub fn serve(&mut self, shared: Arc<Shared>) -> bool {
        let rpc = &mut self.rpc;
        let alive = rpc.attach(shared);
        rpc.deadline = Instant::now() + SETUP;
        rpc.stream = Default::default();
        while rpc.lines.try_recv().is_ok() {}
        alive
    }
    /// Sets the session aside for the next message.
    fn keep(mut self) {
        // A job stops its own client when it is dropped, so an idle one belongs to none.
        if !self.serve(Default::default()) {
            return;
        }
        self.used = Instant::now();
        let mut pool = lock(&POOL);
        pool.ready.push(self);
        let excess = pool.ready.len().saturating_sub(MOST);
        let ended: Vec<_> = pool.ready.drain(..excess).collect();
        let start_reaper = !pool.reaper;
        pool.reaper = true;
        drop(pool);
        drop(ended);
        if start_reaper {
            thread::spawn(reap_idle);
        } else {
            REAPER.notify_one();
        }
    }
    pub fn turn(
        &mut self,
        request: Request,
        expected: Option<&Connected>,
        options: Options,
    ) -> Result<Output> {
        let started = Instant::now();
        self.rpc.meter.take();
        let output = self.answer(request, expected, options);
        // A turn that failed halfway was used all the same.
        let model = expected.map_or("", |c| c.model.as_str());
        ledger::finish(
            self.kind.0,
            model,
            started,
            output.is_ok(),
            self.rpc.meter.take(),
        );
        output
    }
    fn answer(
        &mut self,
        request: Request,
        expected: Option<&Connected>,
        options: Options,
    ) -> Result<Output> {
        match self.kind.0 {
            Provider::Claude => claude::turn(self, request, options),
            Provider::OpenAI => codex::turn(self, request, expected, options),
            Provider::Google => google::turn(
                self,
                request,
                expected,
                options,
                google::saved_personal_login,
            ),
            _ => external::turn(self, request, expected, options),
        }
    }
    /// The message to send, with the mix when it was attached. A continued conversation
    /// already has the instructions, the earlier messages and the rest of the song.
    pub fn message(
        &mut self,
        r: &Request,
        options: &Options,
        hears: bool,
    ) -> Result<(Prompt, Option<Vec<u8>>)> {
        let wav = if r.audio {
            self.rpc.stage("Rendering mix");
            Some(audio::preview(&r.project, r.beat)?)
        } else {
            None
        };
        self.rpc.stage("Preparing your project");
        let mut prompt = prepare_prompt(r, wav.as_deref(), options, hears)?;
        let song = prompt.data["session"].clone();
        let seen = self.seen.replace(Seen {
            conversation: r.conversation.map(|(thread, turns)| (thread, turns + 1)),
            song,
        });
        if let Some(seen) = seen {
            prompt.follow(&seen.song);
        }
        prompt.check()?;
        Ok((prompt, wav))
    }
    /// Runs one message. The client owns the conversation from here: it plans, calls Vibe's
    /// tools as often as it needs and can be redirected while the same draft stays open.
    pub fn run(
        &mut self,
        r: &Request,
        prompt: &Prompt,
        hears: bool,
        mut options: Options,
        send: impl FnOnce(&mut Rpc) -> Result<()>,
    ) -> Result<Output> {
        let shared = self.rpc.shared.clone();
        bind_options(&mut options, &shared);
        let sounds = self.sounds.clone();
        let (desk, work) = mpsc::channel();
        self.server.attend(Some(desk.clone()));
        let proposal = thread::scope(|scope| {
            let worker = scope.spawn(move || {
                let cancel = || shared.cancel.load(SeqCst);
                // Vibe's own work counts as an update, whichever provider asked for it.
                let signal = |event| lock(&shared.progress).event(event);
                let stage = |s| signal(progress::Event::Stage(s));
                let mut draft = prompt.workspace(r, options, hears, &cancel, &stage);
                for item in work {
                    match item {
                        tools::Work::Call { tool, args, reply } => {
                            signal(progress::Event::Reply);
                            #[cfg(test)]
                            tools::Call::begin(&tool, &args);
                            let mut answer = draft.call(&tool, &args);
                            #[cfg(test)]
                            tools::Call::end(&answer);
                            if let Some(sounds) = &sounds
                                && !answer.wavs.is_empty()
                            {
                                lock(sounds).append(&mut answer.wavs);
                                answer.text.push_str(
                                    "\nThe sound comes in your next message. To hear it, end your turn now without replying.",
                                );
                            }
                            signal(progress::Event::Reply);
                            let _ = reply.send(answer);
                        }
                        tools::Work::Finish(text) => return Some(draft.finish(&text)),
                    }
                }
                None
            });
            let rpc = &mut self.rpc;
            rpc.answer.clear();
            let sent = send(rpc).and_then(|_| rpc.check());
            // Nothing can land after the reply.
            self.server.attend(None);
            if sent.is_ok() {
                let _ = desk.send(tools::Work::Finish(std::mem::take(&mut rpc.answer)));
            }
            drop(desk);
            let done = worker.join();
            sent?;
            done.ok().flatten().context("Cue's draft was interrupted")?
        })?;
        self.rpc.check()?;
        Ok(Output::Reply(proposal))
    }
}
