//! Claude Code's running sub-agents, read from the files it keeps in its
//! config directory.
//!
//! Each Claude Code process registers its conversation in
//! `sessions/<pid>.json`, so the foreground pid a session's backend reports
//! names the conversation. Its sub-agents write `agent-<id>.jsonl` and
//! `agent-<id>.meta.json` under `projects/<slug>/<session id>/subagents/`,
//! and a workflow's agents under `subagents/workflows/<run id>/`. None of this
//! is a published format, so a file that does not parse is skipped.
//!
//! A sub-agent runs until it hands its report back (`toolEndsTurn`) or the
//! user interrupts it, and dies with its process. After a plain reply it
//! still runs while background work it started has not reported back in a
//! `<task-notification>`. Claude Code marks an ended agent `finished` in its
//! meta file, so a scan folds only the transcripts of unmarked agents, line
//! by line, and reads only what was appended since the last.

use std::collections::{HashMap, HashSet, hash_map};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, io};

use alacritree_subagents::follow::Follow;
use alacritree_subagents::jobs::Blocking;
use alacritree_subagents::{Home, Host, Scan, Side, Subagent, SubagentError, SubagentSource};
use serde::Deserialize;

/// What Claude Code writes as a user turn when the user stops an agent,
/// mid-reply or mid-tool.
const INTERRUPTED: &str = "[Request interrupted by user";

/// Where Claude Code keeps its state on each side: `CLAUDE_CONFIG_DIR` when
/// set, the way Claude Code itself resolves it, else `~/.claude`.
pub fn home() -> Home {
    Home::new("CLAUDE_CONFIG_DIR", ".claude")
}

/// A Claude Code process, as it registered itself.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Registration {
    /// The conversation the process holds now.
    session_id: String,
    /// The directory it started in, which names its transcripts' folder.
    cwd: PathBuf,
    /// When the process started. A resumed conversation keeps the transcripts
    /// of agents that died with an earlier process, and none written before
    /// this is still running.
    started_at: Option<SystemTime>,
}

/// How Claude Code process `pid` registered itself, or `None` when it has
/// not. The registry outlives a process that crashed, so only a pid that a
/// backend reports in the foreground is looked up.
fn registration(config_dir: &Path, pid: u32) -> Option<Registration> {
    let path = config_dir.join("sessions").join(format!("{pid}.json"));
    let raw: RawRegistration = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    (raw.pid == pid).then(|| Registration {
        session_id: raw.session_id,
        cwd: raw.cwd,
        started_at: raw.started_at.map(|ms| SystemTime::UNIX_EPOCH + Duration::from_millis(ms)),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRegistration {
    pid: u32,
    session_id: String,
    cwd: PathBuf,
    /// Epoch milliseconds.
    #[serde(default)]
    started_at: Option<u64>,
}

/// What an agent's meta file says about it.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Meta {
    agent_type: Option<String>,
    description: Option<String>,
    workflow_phase: Option<String>,
    /// The sub-agent that started it, absent for one the conversation started.
    parent_agent_id: Option<String>,
    /// Set once the agent has ended, whatever its transcript last says.
    finished: bool,
}

impl Meta {
    /// A row names it by its description; the hover text adds its workflow
    /// and phase, or for a plain sub-agent its type.
    fn subagent(self, id: String, workflow: Option<&str>) -> Subagent {
        let detail = match workflow {
            Some(workflow) => Some(
                [Some(workflow), self.workflow_phase.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            None => self.agent_type.clone(),
        };
        let name = self.description.or(self.agent_type).unwrap_or_else(|| id.clone());
        Subagent { id, name, detail, parent: self.parent_agent_id }
    }
}

/// Reads Claude Code's sub-agents across scans, remembering where each
/// session's transcripts are and how each transcript last ended.
#[derive(Debug)]
pub struct ClaudeSubagents {
    home: Home,
    /// Each session's folder under `projects/`, once found, by the config
    /// directory and session id it was found for.
    folders: HashMap<(PathBuf, String), PathBuf>,
    metas: HashMap<PathBuf, KnownMeta>,
    progress: Follow<Progress>,
    /// The Claude Code process each launcher pid runs, once found.
    launched: HashMap<u32, u32>,
    parent_of: fn(u32) -> Option<u32>,
}

/// A meta file as last read. Claude Code rewrites it while the agent runs,
/// so it is read again only when its mtime moves.
#[derive(Debug)]
struct KnownMeta {
    stamp: Option<SystemTime>,
    meta: Meta,
    /// The mtime it had when first seen, close to when the agent started.
    started: Option<SystemTime>,
    asked: bool,
}

impl ClaudeSubagents {
    /// Reads the Claude Code files in `home`, usually [`home()`].
    pub fn at(home: Home) -> Self {
        Self {
            home,
            folders: HashMap::new(),
            metas: HashMap::new(),
            progress: Follow::default(),
            launched: HashMap::new(),
            parent_of: native_parent,
        }
    }
}

/// A running sub-agent and when it started, for ordering.
type Found = (Option<SystemTime>, Subagent);

impl SubagentSource for ClaudeSubagents {
    fn scan(&mut self, hosts: &[Host], blocking: &Blocking) -> Scan {
        let mut scan = Scan::empty(hosts.len());
        let mut reached = HashSet::new();
        for (host, running) in hosts.iter().zip(&mut scan.running) {
            let Some(pid) = host.foreground.pid else { continue };
            let Some(dir) = self.home.on(&host.foreground.side, blocking) else { continue };
            let Some(session) = self.registration_for(&dir, host, pid) else { continue };
            reached.insert((dir.clone(), session.session_id.clone()));
            match self.running(&dir, &session) {
                Ok(agents) => running.extend(agents),
                Err(e) => scan.errors.push(e),
            }
        }
        self.progress.sweep();
        self.metas.retain(|_, known| std::mem::take(&mut known.asked));
        self.folders.retain(|key, _| reached.contains(key));
        let pids: HashSet<u32> = hosts.iter().filter_map(|host| host.foreground.pid).collect();
        self.launched.retain(|launcher, _| pids.contains(launcher));
        scan
    }
}

impl ClaudeSubagents {
    /// How the Claude Code process behind foreground `pid` registered itself:
    /// `pid` itself, or for a native Claude Code session whose launcher
    /// cannot `exec`, as on Windows, the launcher's child.
    fn registration_for(&mut self, dir: &Path, host: &Host, pid: u32) -> Option<Registration> {
        if let Some(session) = registration(dir, pid) {
            return Some(session);
        }
        if host.foreground.side != Side::Native || host.agent != Some("claude") {
            return None;
        }
        if let Some(session) = self.launched.get(&pid).and_then(|&child| registration(dir, child)) {
            return Some(session);
        }
        let child = list(&dir.join("sessions"))
            .ok()??
            .iter()
            .filter_map(|path| path.file_stem()?.to_str()?.parse::<u32>().ok())
            .find(|&child| (self.parent_of)(child) == Some(pid))?;
        self.launched.insert(pid, child);
        registration(dir, child)
    }

    /// `session`'s running sub-agents, oldest first.
    fn running(
        &mut self,
        config_dir: &Path,
        session: &Registration,
    ) -> Result<Vec<Subagent>, SubagentError> {
        let Some(folder) = self.folder(config_dir, session) else {
            return Ok(Vec::new());
        };
        let conversation = folder.join(&session.session_id);
        let root = conversation.join("subagents");
        let mut found = Vec::new();
        let since = session.started_at;
        self.collect(&root, None, since, &mut found)?;
        if let Some(runs) = list(&root.join("workflows"))? {
            let scripts = list(&conversation.join("workflows").join("scripts"))?
                .unwrap_or_default()
                .into_iter()
                .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
                .collect::<Vec<_>>();
            for run in runs {
                let Some(id) = run.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                let workflow = workflow_name(&scripts, id);
                self.collect(&run, workflow.as_deref(), since, &mut found)?;
            }
        }
        found.sort_by(|(a_at, a), (b_at, b)| (a_at, &a.id).cmp(&(b_at, &b.id)));
        Ok(found.into_iter().map(|(_, agent)| agent).collect())
    }

    /// The folder holding `session`'s transcripts. The slug Claude Code
    /// derives from the directory is tried first, and every folder searched
    /// when it misses, which is what a long path, shortened with a hash,
    /// needs.
    fn folder(&mut self, config_dir: &Path, session: &Registration) -> Option<PathBuf> {
        let key = (config_dir.to_path_buf(), session.session_id.clone());
        if let Some(folder) = self.folders.get(&key) {
            return Some(folder.clone());
        }
        let projects = config_dir.join("projects");
        let transcript = format!("{}.jsonl", session.session_id);
        let guess = projects.join(slug(&session.cwd));
        let folder = if guess.join(&transcript).is_file() {
            guess
        } else {
            fs::read_dir(&projects)
                .ok()?
                .flatten()
                .map(|entry| entry.path())
                .find(|dir| dir.join(&transcript).is_file())?
        };
        self.folders.insert(key, folder.clone());
        Some(folder)
    }

    /// What the meta file at `path` says, and when the agent started.
    fn meta(&mut self, path: &Path) -> (Meta, Option<SystemTime>) {
        let stamp = fs::metadata(path).and_then(|stat| stat.modified()).ok();
        let known = match self.metas.entry(path.to_path_buf()) {
            hash_map::Entry::Occupied(entry) if entry.get().stamp == stamp => entry.into_mut(),
            hash_map::Entry::Occupied(entry) => {
                let known = entry.into_mut();
                known.meta = read_meta(path);
                known.stamp = stamp;
                known
            },
            hash_map::Entry::Vacant(entry) => entry.insert(KnownMeta {
                stamp,
                meta: read_meta(path),
                started: stamp,
                asked: false,
            }),
        };
        known.asked = true;
        (known.meta.clone(), known.started)
    }

    /// The running agents in `dir`. A transcript is folded only for an agent
    /// its meta file does not mark finished and that was written since
    /// `since`, so a finished agent's transcript is never read.
    fn collect(
        &mut self,
        dir: &Path,
        workflow: Option<&str>,
        since: Option<SystemTime>,
        found: &mut Vec<Found>,
    ) -> Result<(), SubagentError> {
        for path in list(dir)?.unwrap_or_default() {
            let Some(id) = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_prefix("agent-")?.strip_suffix(".jsonl"))
            else {
                continue;
            };
            let (meta, started) = self.meta(&dir.join(format!("agent-{id}.meta.json")));
            if meta.finished {
                continue;
            }
            let written = fs::metadata(&path).and_then(|stat| stat.modified()).ok();
            if since.is_some_and(|since| written.is_some_and(|written| written < since)) {
                continue;
            }
            let running = self.progress.read(&path, Progress::fold).is_some_and(Progress::running);
            if !running {
                continue;
            }
            found.push((started, meta.subagent(id.to_owned(), workflow)));
        }
        Ok(())
    }
}

/// The folder name Claude Code files a directory's transcripts under: every
/// character other than an ASCII letter or digit becomes `-`.
fn slug(cwd: &Path) -> String {
    cwd.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// A workflow run's name, from the script Claude Code saved it as,
/// `<name>-<run id>.js`.
fn workflow_name(scripts: &[String], run: &str) -> Option<String> {
    let suffix = format!("-{run}");
    scripts
        .iter()
        .find_map(|stem| stem.strip_suffix(&suffix).filter(|name| !name.is_empty()))
        .map(str::to_owned)
}

/// The entries of `dir`, or `None` when it does not exist, which is the
/// common case for a session that has started no sub-agent.
fn list(dir: &Path) -> Result<Option<Vec<PathBuf>>, SubagentError> {
    match fs::read_dir(dir) {
        Ok(entries) => Ok(Some(entries.flatten().map(|entry| entry.path()).collect())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(SubagentError::List { path: dir.to_path_buf(), source }),
    }
}

/// The parent of native process `pid`, or `None` once it has exited.
fn native_parent(pid: u32) -> Option<u32> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let pid = Pid::from_u32(pid);
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        false,
        ProcessRefreshKind::nothing(),
    );
    Some(system.process(pid)?.parent()?.as_u32())
}

/// An agent's meta file, or the default for one that is missing or does not
/// parse.
fn read_meta(path: &Path) -> Meta {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// How far a sub-agent has got, folded from its transcript.
#[derive(Debug, Default)]
struct Progress {
    turn: Turn,
    /// Background work it started that has not reported back, by the id the
    /// report will name.
    pending: HashSet<String>,
    /// Background work already reported. A command that outlives its call's
    /// timeout has its launch recorded after its report.
    reported: HashSet<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// No turn yet: the agent has only just started.
    #[default]
    Starting,
    /// A reply still streaming, or a tool call out.
    Open,
    /// Stopped with a plain reply.
    Parked,
    /// Handed its report back, or interrupted.
    Ended,
}

impl Progress {
    fn running(&self) -> bool {
        match self.turn {
            Turn::Starting | Turn::Open => true,
            Turn::Parked => !self.pending.is_empty(),
            Turn::Ended => false,
        }
    }

    /// Fold in the entry on `line`. One that is not a turn, an attachment or
    /// a summary, changes nothing, and neither does one that does not parse.
    fn fold(&mut self, line: &[u8]) {
        let Ok(entry) = serde_json::from_slice::<Entry>(line) else {
            return;
        };
        let message = entry.message.unwrap_or_default();
        match entry.kind.as_str() {
            "assistant" => {
                let calls_tool = message.blocks().any(|block| block.kind == "tool_use");
                let stopped = matches!(
                    message.stop_reason.as_deref(),
                    Some("end_turn" | "stop_sequence" | "refusal")
                );
                self.turn = if stopped && !calls_tool { Turn::Parked } else { Turn::Open };
            },
            "user" => {
                for text in message.texts() {
                    self.settle(text);
                }
                if let Some(id) = entry.tool_use_result.and_then(Launched::id) {
                    if !self.reported.contains(&id) {
                        self.pending.insert(id);
                    }
                }
                let interrupted = message.texts().any(|text| text.starts_with(INTERRUPTED));
                self.turn = if entry.tool_ends_turn == Some(true) || interrupted {
                    Turn::Ended
                } else {
                    Turn::Open
                };
            },
            // The reply that answers a queued notification is its own entry,
            // so the notification leaves the turn as it was.
            "attachment" => {
                if let Some(Attachment { kind, prompt: Some(prompt) }) = &entry.attachment {
                    if kind == "queued_command" {
                        self.settle(prompt);
                    }
                }
            },
            _ => {},
        }
    }

    /// Drop the background work a `<task-notification>` in `text` reports.
    fn settle(&mut self, text: &str) {
        for id in notified_tasks(text) {
            self.pending.remove(id);
            self.reported.insert(id.to_owned());
        }
    }
}

/// The ids of the background work a `<task-notification>` reports on.
fn notified_tasks(text: &str) -> impl Iterator<Item = &str> {
    let body = text.find("<task-notification>").map_or("", |at| &text[at..]);
    body.split("<task-id>")
        .skip(1)
        .filter_map(|rest| rest.split_once("</task-id>").map(|(id, _)| id.trim()))
}

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    message: Option<Message>,
    #[serde(default, rename = "toolEndsTurn")]
    tool_ends_turn: Option<bool>,
    #[serde(default, rename = "toolUseResult", deserialize_with = "launched")]
    tool_use_result: Option<Launched>,
    #[serde(default, deserialize_with = "attachment_or_none")]
    attachment: Option<Attachment>,
}

/// Something Claude Code adds to a transcript between turns. A
/// `queued_command` carries input queued for the agent, such as a
/// `<task-notification>`, in `prompt`.
#[derive(Deserialize)]
struct Attachment {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default, deserialize_with = "text_or_none")]
    prompt: Option<String>,
}

/// An `attachment`, or `None` for one of another shape, so a change to it
/// costs the entry its attachment rather than the whole line.
fn attachment_or_none<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<Attachment>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(de)?).ok())
}

/// What a tool's result says it left running: a background command, or an
/// agent or workflow launched to run on its own.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Launched {
    background_task_id: Option<String>,
    status: Option<String>,
    agent_id: Option<String>,
    task_id: Option<String>,
}

impl Launched {
    fn id(self) -> Option<String> {
        let launched = self.status.as_deref() == Some("async_launched");
        self.background_task_id.or(if launched { self.agent_id.or(self.task_id) } else { None })
    }
}

/// A `toolUseResult`, which is an object for most tools but a bare string
/// for an error, so any shape but the one read here counts as none.
fn launched<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<Launched>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Shape {
        Launched(Launched),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Shape::deserialize(de)? {
        Shape::Launched(launched) => Some(launched),
        Shape::Other(_) => None,
    })
}

#[derive(Default, Deserialize)]
struct Message {
    #[serde(default)]
    stop_reason: Option<String>,
    #[serde(default)]
    content: Content,
}

impl Message {
    fn blocks(&self) -> impl Iterator<Item = &Block> {
        match &self.content {
            Content::Blocks(blocks) => blocks.as_slice(),
            _ => &[],
        }
        .iter()
    }

    fn texts(&self) -> impl Iterator<Item = &str> {
        let plain = match &self.content {
            Content::Text(text) => Some(text.as_str()),
            _ => None,
        };
        plain.into_iter().chain(self.blocks().filter_map(|block| block.text.as_deref()))
    }
}

/// A message's content: a prompt's plain string, or a list of blocks. Any
/// other shape is kept as opaque, so a change to it costs the entry its
/// content rather than its turn.
#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Blocks(Vec<Block>),
    Other(serde::de::IgnoredAny),
}

impl Default for Content {
    fn default() -> Self {
        Self::Blocks(Vec::new())
    }
}

#[derive(Deserialize)]
struct Block {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default, deserialize_with = "text_or_none")]
    text: Option<String>,
}

/// A block's `text`, or `None` for one that carries something other than a
/// string under that name.
fn text_or_none<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    Ok(match serde_json::Value::deserialize(de)? {
        serde_json::Value::String(text) => Some(text),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use alacritree_subagents::{ForegroundProgram, Side, jobs};

    use super::*;

    const SESSION: &str = "0b4c3662-b176-4e0f-8efa-42b2e70d80de";

    fn assistant(stop: Option<&str>, blocks: &str) -> String {
        let stop = stop.map_or("null".to_owned(), |s| format!("\"{s}\""));
        format!(
            r#"{{"type":"assistant","message":{{"role":"assistant","stop_reason":{stop},"content":[{blocks}]}}}}"#
        )
    }

    fn tool_result(ends_turn: bool) -> String {
        format!(
            r#"{{"type":"user","toolEndsTurn":{ends_turn},"message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t","content":[{{"type":"text","text":"ok"}}]}}]}}}}"#
        )
    }

    const TEXT: &str = r#"{"type":"text","text":"done"}"#;
    const TOOL_USE: &str = r#"{"type":"tool_use","id":"t","name":"Bash","input":{}}"#;
    const ATTACHMENT: &str =
        r#"{"type":"attachment","attachment":{"type":"total_tokens_reminder","text":"x"}}"#;
    const INTERRUPT: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#;
    const PROMPT: &str =
        r#"{"type":"user","message":{"role":"user","content":"Map the service install"}}"#;

    fn running(lines: &[&str]) -> bool {
        let mut progress = Progress::default();
        for line in lines {
            progress.fold(line.as_bytes());
        }
        progress.running()
    }

    fn running_owned(lines: &[String]) -> bool {
        running(&lines.iter().map(String::as_str).collect::<Vec<_>>())
    }

    fn launched_in_background(id: &str) -> String {
        format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t","content":"Command running in background with ID: {id}."}}]}},"toolUseResult":{{"stdout":"","stderr":"","interrupted":false,"backgroundTaskId":"{id}"}}}}"#
        )
    }

    fn agent_launched(id: &str) -> String {
        format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t","content":"Async agent launched"}}]}},"toolUseResult":{{"isAsync":true,"status":"async_launched","agentId":"{id}"}}}}"#
        )
    }

    fn notified(id: &str) -> String {
        format!(
            r#"{{"type":"user","message":{{"role":"user","content":"[SYSTEM NOTIFICATION - NOT USER INPUT]\n\n<task-notification>\n<task-id>{id}</task-id>\n<status>completed</status>\n</task-notification>"}}}}"#
        )
    }

    /// A notification as current Claude Code queues it into the agent's
    /// transcript, while a turn is open or after it parked.
    fn queued_notification(id: &str) -> String {
        format!(
            r#"{{"parentUuid":"p","isSidechain":true,"agentId":"a1","attachment":{{"type":"queued_command","prompt":"<task-notification>\n<task-id>{id}</task-id>\n<tool-use-id>toolu_01</tool-use-id>\n<status>completed</status>\n</task-notification>","commandMode":"task-notification","origin":{{"kind":"task-notification","producer":"session-task"}}}},"type":"attachment","uuid":"u"}}"#
        )
    }

    /// A tool error, whose `toolUseResult` is a bare string.
    const BLOCKED: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"Blocked","is_error":true}]},"toolUseResult":"Error: Blocked: standalone sleep 60."}"#;

    #[test]
    fn a_turn_ends_on_a_reply_that_calls_no_tool() {
        assert!(!running(&[PROMPT, &assistant(Some("end_turn"), TEXT)]));
        assert!(running(&[PROMPT, &assistant(Some("tool_use"), TOOL_USE)]));
        assert!(running(&[PROMPT, &assistant(None, TEXT)]), "a reply still streaming");
    }

    #[test]
    fn a_tool_result_keeps_the_turn_open_unless_it_ends_it() {
        assert!(running(&[&assistant(Some("tool_use"), TOOL_USE), &tool_result(false)]));
        assert!(!running(&[&assistant(Some("tool_use"), TOOL_USE), &tool_result(true)]));
    }

    #[test]
    fn an_interrupt_ends_the_turn_and_a_new_prompt_reopens_it() {
        assert!(!running(&[PROMPT, &assistant(None, TEXT), INTERRUPT]));
        assert!(running(&[PROMPT, &assistant(Some("end_turn"), TEXT), PROMPT]));
    }

    #[test]
    fn entries_that_are_not_turns_are_passed_over() {
        assert!(running(&[
            &assistant(Some("tool_use"), TOOL_USE),
            &tool_result(false),
            ATTACHMENT
        ]));
        assert!(!running(&[PROMPT, &assistant(Some("end_turn"), TEXT), ATTACHMENT]));
        assert!(
            !running(&[PROMPT, &assistant(Some("end_turn"), TEXT), r#"{"type":"assist"#]),
            "a line still being written"
        );
    }

    /// The run that showed a turn's end is not the agent's: it started a
    /// background `sleep`, stopped with a plain reply to wait on it, was woken
    /// by its report, and only then handed back.
    #[test]
    fn an_agent_waiting_on_its_own_background_work_is_still_running() {
        let bash = assistant(Some("tool_use"), TOOL_USE);
        let mut lines = vec![
            PROMPT.to_owned(),
            bash.clone(),
            BLOCKED.to_owned(),
            bash,
            launched_in_background("b3hklaplj"),
            assistant(Some("end_turn"), TEXT),
        ];
        assert!(running_owned(&lines), "parked on its background sleep");
        lines.push(notified("b3hklaplj"));
        assert!(running_owned(&lines), "woken by the sleep's report");
        lines.extend([assistant(Some("tool_use"), TOOL_USE), tool_result(true)]);
        assert!(!running_owned(&lines), "handed back");
    }

    #[test]
    fn a_plain_reply_with_every_report_in_has_finished() {
        assert!(!running_owned(&[
            PROMPT.to_owned(),
            agent_launched("a9416fcb657e364d1"),
            notified("a9416fcb657e364d1"),
            assistant(Some("end_turn"), TEXT),
        ]));
        assert!(running_owned(&[
            PROMPT.to_owned(),
            agent_launched("a9416fcb657e364d1"),
            assistant(Some("end_turn"), TEXT),
        ]));
    }

    #[test]
    fn handing_back_or_an_interrupt_ends_the_run_whatever_is_still_out() {
        let out = launched_in_background("b1");
        assert!(!running(&[PROMPT, &out, &tool_result(true)]));
        assert!(!running(&[PROMPT, &out, INTERRUPT]));
    }

    #[test]
    fn a_notification_names_each_task_it_reports() {
        let text = concat!(
            "<task-notification>\n<task-id>a</task-id>\n</task-notification>\n",
            "<task-notification>\n<task-id> b </task-id>",
        );
        assert_eq!(notified_tasks(text).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(notified_tasks("<task-id>x</task-id>, outside any notification").count(), 0);
    }

    #[test]
    fn the_slug_replaces_everything_but_letters_and_digits() {
        assert_eq!(
            slug(Path::new("/home/me/.alacritree/worktrees/app-1e59/fix_it")),
            "-home-me--alacritree-worktrees-app-1e59-fix-it"
        );
    }

    /// A session whose backend reports process `pid` on `side` in the
    /// foreground.
    fn host_on(side: Side, pid: u32) -> Host {
        let foreground = ForegroundProgram {
            side,
            pid: Some(pid),
            argv: vec!["claude".into()],
            cwd: Some(PathBuf::from("/work/app")),
        };
        Host { foreground, agent: Some("claude") }
    }

    struct Dir(tempfile::TempDir);

    impl Dir {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        fn path(&self) -> &Path {
            self.0.path()
        }

        fn write(&self, relative: &str, text: &str) {
            let path = self.path().join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn append(&self, relative: &str, line: &str) {
            use std::io::Write;
            let mut file =
                fs::OpenOptions::new().append(true).open(self.path().join(relative)).unwrap();
            writeln!(file, "{line}").unwrap();
        }

        /// Claude Code process 42, holding a conversation started in
        /// `/work/app` and filed under that directory's slug. Answers the
        /// conversation's folder.
        fn conversation(&self) -> String {
            self.write(
                "sessions/42.json",
                &format!(
                    r#"{{"pid":42,"sessionId":"{SESSION}","cwd":"/work/app","kind":"interactive"}}"#
                ),
            );
            let folder = "projects/-work-app";
            self.write(&format!("{folder}/{SESSION}.jsonl"), &format!("{PROMPT}\n"));
            format!("{folder}/{SESSION}")
        }

        /// Scan one host per pid, each running that pid in the foreground.
        fn scan(&self, source: &mut ClaudeSubagents, pids: &[u32]) -> Vec<Vec<Subagent>> {
            let hosts: Vec<Host> = pids.iter().map(|&pid| host_on(Side::Native, pid)).collect();
            let scan = scan_hosts(source, &hosts);
            assert!(scan.errors.is_empty(), "{:?}", scan.errors);
            scan.running
        }

        fn source(&self) -> ClaudeSubagents {
            ClaudeSubagents::at(home().with(Side::Native, Some(self.path().to_path_buf())))
        }
    }

    fn scan_hosts(source: &mut ClaudeSubagents, hosts: &[Host]) -> Scan {
        jobs::on_this_thread(|blocking| source.scan(hosts, blocking))
    }

    fn names(running: &[Vec<Subagent>]) -> Vec<Vec<&str>> {
        running.iter().map(|agents| agents.iter().map(|a| a.name.as_str()).collect()).collect()
    }

    #[test]
    fn a_registration_is_read_only_under_the_pid_it_names() {
        let home = Dir::new();
        home.conversation();
        home.write("sessions/7.json", "{ not json");
        home.write("sessions/8.json", &format!(r#"{{"pid":9,"sessionId":"{SESSION}","cwd":"/"}}"#));
        assert_eq!(
            registration(home.path(), 42),
            Some(Registration {
                session_id: SESSION.into(),
                cwd: PathBuf::from("/work/app"),
                started_at: None,
            })
        );
        assert_eq!(registration(home.path(), 7), None);
        assert_eq!(registration(home.path(), 8), None, "a file under another pid's name");
        assert_eq!(registration(home.path(), 99), None);
    }

    #[test]
    fn only_running_agents_are_listed_with_what_their_meta_says() {
        let home = Dir::new();
        let dir = home.conversation();
        home.write(
            &format!("{dir}/subagents/agent-a1.meta.json"),
            r#"{"agentType":"Explore","description":"Map the service install","spawnDepth":1}"#,
        );
        home.write(
            &format!("{dir}/subagents/agent-a1.jsonl"),
            &format!("{PROMPT}\n{}\n", tool_result(false)),
        );
        home.write(&format!("{dir}/subagents/agent-a2.meta.json"), r#"{"description":"Finished"}"#);
        home.write(
            &format!("{dir}/subagents/agent-a2.jsonl"),
            &format!("{PROMPT}\n{}\n", assistant(Some("end_turn"), TEXT)),
        );
        home.write(
            &format!("{dir}/subagents/agent-a3.meta.json"),
            r#"{"agentType":"haiku-worker","description":"Read the unit file","parentAgentId":"a1","spawnDepth":2}"#,
        );
        home.write(&format!("{dir}/subagents/agent-a3.jsonl"), &format!("{PROMPT}\n"));
        let running = home.scan(&mut home.source(), &[42]);
        assert_eq!(running, vec![vec![
            Subagent {
                id: "a1".into(),
                name: "Map the service install".into(),
                detail: Some("Explore".into()),
                parent: None,
            },
            Subagent {
                id: "a3".into(),
                name: "Read the unit file".into(),
                detail: Some("haiku-worker".into()),
                parent: Some("a1".into()),
            },
        ]]);
    }

    /// A launcher that cannot `exec`, as on Windows, runs Claude Code as its
    /// child, so the session's foreground pid is the launcher's. Claude Code
    /// run directly is found under its own pid as before.
    #[test]
    fn a_wrapped_claude_is_found_through_its_launcher_and_a_direct_one_as_itself() {
        let home = Dir::new();
        let dir = home.conversation();
        home.write(&format!("{dir}/subagents/agent-a1.jsonl"), &format!("{PROMPT}\n"));
        let mut source = home.source();
        source.parent_of = |pid| (pid == 42).then_some(7);
        let wrapped = host_on(Side::Native, 7);
        let direct = host_on(Side::Native, 42);
        let codex = Host { agent: Some("codex"), ..host_on(Side::Native, 7) };
        let scan = scan_hosts(&mut source, &[wrapped, direct, codex]);
        assert_eq!(names(&scan.running), [vec!["a1"], vec!["a1"], vec![]]);
    }

    #[test]
    fn only_the_registered_process_lists_its_conversations_agents() {
        let home = Dir::new();
        let dir = home.conversation();
        home.write(&format!("{dir}/subagents/agent-a1.jsonl"), &format!("{PROMPT}\n"));
        assert_eq!(names(&home.scan(&mut home.source(), &[7, 42])), [vec![], vec!["a1"]]);
    }

    /// A pid on a WSL side names a process in the distro, whose registry
    /// lives in the distro's home rather than here. Each side's process 42 is
    /// its own.
    #[test]
    fn a_program_in_a_distro_is_read_from_the_distros_home() {
        let (here, distro) = (Dir::new(), Dir::new());
        here.conversation();
        let dir = distro.conversation();
        distro.write(&format!("{dir}/subagents/agent-a1.jsonl"), &format!("{PROMPT}\n"));
        let ubuntu = Side::Wsl("Ubuntu".into());
        let home = home()
            .with(Side::Native, Some(here.path().to_path_buf()))
            .with(ubuntu.clone(), Some(distro.path().to_path_buf()));
        let hosts = [host_on(ubuntu, 42), host_on(Side::Native, 42)];
        let scan = scan_hosts(&mut ClaudeSubagents::at(home), &hosts);
        assert_eq!(names(&scan.running), [vec!["a1"], vec![]]);
    }

    #[test]
    fn a_workflow_agent_carries_its_run_name_and_phase() {
        let home = Dir::new();
        let dir = home.conversation();
        let run = "wf_77077ed6-501";
        home.write(&format!("{dir}/workflows/scripts/aut-968-labos-run-id-{run}.js"), "");
        home.write(
            &format!("{dir}/subagents/workflows/{run}/agent-b1.meta.json"),
            r#"{"agentType":"workflow-subagent","description":"implement:labos","workflowPhase":"Implement"}"#,
        );
        home.write(
            &format!("{dir}/subagents/workflows/{run}/agent-b1.jsonl"),
            &format!("{PROMPT}\n"),
        );
        home.write(
            &format!("{dir}/subagents/workflows/{run}/journal.jsonl"),
            r#"{"type":"launched"}"#,
        );
        let running = home.scan(&mut home.source(), &[42]);
        assert_eq!(running[0][0].name, "implement:labos");
        assert_eq!(running[0][0].detail.as_deref(), Some("aut-968-labos-run-id, Implement"));
    }

    #[test]
    fn an_agent_drops_off_once_its_transcript_ends_the_turn() {
        let home = Dir::new();
        let dir = home.conversation();
        let transcript = format!("{dir}/subagents/agent-a1.jsonl");
        home.write(&transcript, &format!("{PROMPT}\n"));
        let mut source = home.source();
        assert_eq!(names(&home.scan(&mut source, &[42])), [["a1"]]);
        home.append(&transcript, &assistant(Some("end_turn"), TEXT));
        assert_eq!(names(&home.scan(&mut source, &[42])), [Vec::<&str>::new()]);
    }

    /// Current Claude Code reports background work in a `queued_command`
    /// attachment rather than a user turn. The report lands mid-turn or after
    /// the agent parked, and either way the agent has finished once it parks
    /// with nothing out.
    #[test]
    fn a_report_queued_as_an_attachment_settles_a_parked_agent() {
        let home = Dir::new();
        let dir = home.conversation();
        let bash = assistant(Some("tool_use"), TOOL_USE);
        let mid_turn = [
            PROMPT.to_owned(),
            bash.clone(),
            launched_in_background("b1"),
            bash.clone(),
            tool_result(false),
            queued_notification("b1"),
            assistant(Some("end_turn"), TEXT),
        ];
        let after_parking = [
            PROMPT.to_owned(),
            bash,
            launched_in_background("b2"),
            assistant(Some("end_turn"), TEXT),
            queued_notification("b2"),
        ];
        home.write(&format!("{dir}/subagents/agent-a1.jsonl"), &(mid_turn.join("\n") + "\n"));
        home.write(&format!("{dir}/subagents/agent-a2.jsonl"), &(after_parking.join("\n") + "\n"));
        assert_eq!(names(&home.scan(&mut home.source(), &[42])), [Vec::<&str>::new()]);
    }

    /// Claude Code can record a background command's launch after the report
    /// that it finished, when the command outlived its call's timeout. A
    /// report settles the task whichever line comes first.
    #[test]
    fn a_report_written_before_its_launch_still_settles_the_task() {
        let home = Dir::new();
        let dir = home.conversation();
        let lines = [
            PROMPT.to_owned(),
            assistant(Some("tool_use"), TOOL_USE),
            queued_notification("b1"),
            launched_in_background("b1"),
            assistant(Some("end_turn"), TEXT),
        ];
        home.write(&format!("{dir}/subagents/agent-a1.jsonl"), &(lines.join("\n") + "\n"));
        assert_eq!(names(&home.scan(&mut home.source(), &[42])), [Vec::<&str>::new()]);
    }

    #[test]
    fn an_agent_its_meta_marks_finished_is_not_listed() {
        let home = Dir::new();
        let dir = home.conversation();
        home.write(&format!("{dir}/subagents/agent-a1.jsonl"), &format!("{PROMPT}\n"));
        home.write(&format!("{dir}/subagents/agent-a1.meta.json"), r#"{"finished":true}"#);
        home.write(&format!("{dir}/subagents/agent-a2.jsonl"), &format!("{PROMPT}\n"));
        home.write(&format!("{dir}/subagents/agent-a2.meta.json"), r#"{"finished":false}"#);
        assert_eq!(names(&home.scan(&mut home.source(), &[42])), [["a2"]]);
    }

    /// `SendMessage` resumes a finished agent under the same id, and Claude
    /// Code rewrites its meta file without the mark.
    #[test]
    fn a_finished_agent_resumed_is_listed_again() {
        let home = Dir::new();
        let dir = home.conversation();
        let meta = format!("{dir}/subagents/agent-a1.meta.json");
        home.write(&format!("{dir}/subagents/agent-a1.jsonl"), &format!("{PROMPT}\n"));
        home.write(&meta, r#"{"finished":true}"#);
        let mut source = home.source();
        assert_eq!(names(&home.scan(&mut source, &[42])), [Vec::<&str>::new()]);
        home.write(&meta, "{}");
        fs::File::options()
            .write(true)
            .open(home.path().join(&meta))
            .unwrap()
            .set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        assert_eq!(names(&home.scan(&mut source, &[42])), [["a1"]]);
    }

    /// Sub-agents die with their Claude Code process, so a transcript last
    /// written before the live process started is over, however it ends.
    #[test]
    fn an_agent_last_written_before_its_process_started_is_not_listed() {
        let home = Dir::new();
        let dir = home.conversation();
        let started = SystemTime::now() - Duration::from_secs(60);
        let started_ms = started.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis();
        home.write(
            "sessions/42.json",
            &format!(
                r#"{{"pid":42,"sessionId":"{SESSION}","cwd":"/work/app","startedAt":{started_ms}}}"#
            ),
        );
        let cut_off = format!("{PROMPT}\n{}\n", assistant(None, TEXT));
        home.write(&format!("{dir}/subagents/agent-old.jsonl"), &cut_off);
        home.write(&format!("{dir}/subagents/agent-new.jsonl"), &cut_off);
        fs::File::options()
            .write(true)
            .open(home.path().join(format!("{dir}/subagents/agent-old.jsonl")))
            .unwrap()
            .set_modified(started - Duration::from_secs(3600))
            .unwrap();
        assert_eq!(names(&home.scan(&mut home.source(), &[42])), [["new"]]);
    }

    #[test]
    fn a_folder_the_slug_misses_is_found_by_its_transcript() {
        let home = Dir::new();
        home.write(
            "sessions/42.json",
            &format!(r#"{{"pid":42,"sessionId":"{SESSION}","cwd":"/a/very/long/path"}}"#),
        );
        home.write(&format!("projects/-shortened-12ab/{SESSION}.jsonl"), "");
        home.write(
            &format!("projects/-shortened-12ab/{SESSION}/subagents/agent-a1.jsonl"),
            &format!("{PROMPT}\n"),
        );
        assert_eq!(names(&home.scan(&mut home.source(), &[42])), [["a1"]]);
    }

    #[test]
    fn a_session_with_no_transcript_yet_has_no_agents() {
        let home = Dir::new();
        home.write(
            "sessions/42.json",
            &format!(r#"{{"pid":42,"sessionId":"{SESSION}","cwd":"/work/app"}}"#),
        );
        assert_eq!(names(&home.scan(&mut home.source(), &[42])), [Vec::<&str>::new()]);
    }
}
