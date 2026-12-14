//! Resident WSL helper: one long-lived `sh` per distro, spoken to over its
//! stdio pipe. It serves `RUN`, `PROBE`, `WATCH` and the hello line without a
//! per-call `wsl.exe` spawn. The wire protocol is the seam a future compiled
//! helper would slot behind; nothing outside this module knows it exists.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use strum::VariantArray;

use crate::tools::Tool;

/// Bumped only when the request/response framing changes incompatibly; a
/// client seeing any other version treats the helper as unusable and stays
/// on one-shot spawns. `3` adds `WATCH`, which an older helper does not know.
/// `4` adds the pid and working directory to a `PROBE` answer. `5` adds its
/// command line.
pub const PROTOCOL_VERSION: &str = "5";

/// The programs the hello resolves, in the order its fields carry them.
/// `HELPER_SCRIPT` spells the same list.
pub const HELLO_TOOLS: &[Tool] = Tool::VARIANTS;

/// Login-shell-resolved tool paths and the distro-side runtime dir, from
/// the helper's hello line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    /// One entry per [`HELLO_TOOLS`] name, `None` where the tool wasn't on
    /// the login shell's PATH at helper start.
    paths: Vec<Option<String>>,
    pub runtime_dir: String,
}

impl Capabilities {
    pub fn path(&self, program: &str) -> Option<&str> {
        let slot = HELLO_TOOLS.iter().position(|tool| tool.name() == program)?;
        self.paths.get(slot)?.as_deref()
    }
}

/// A request-side payload field: base64, or `-` for the empty payload.
/// Tab is IFS whitespace in sh, so an empty field would be collapsed away
/// by the dispatcher's field splitting; base64 can never produce a bare
/// `-`, so the encodings stay disjoint.
fn encode_field(payload: &str) -> String {
    if payload.is_empty() { "-".to_string() } else { B64.encode(payload) }
}

pub fn encode_run(id: u64, script: &str, args: &[&str]) -> String {
    let mut line = format!("{id}\tRUN\t{}", encode_field(script));
    for arg in args {
        line.push('\t');
        line.push_str(&encode_field(arg));
    }
    line.push('\n');
    line
}

pub fn encode_probe(id: u64, key: &str) -> String {
    format!("{id}\tPROBE\t{key}\n")
}

/// A watch on a Linux directory. The path is base64 for the same reason a
/// `RUN` field is: a tab in it would split the request.
pub fn encode_watch(id: u64, path: &str) -> String {
    format!("{id}\tWATCH\t{}\n", encode_field(path))
}

pub fn parse_hello(line: &str) -> Option<Capabilities> {
    // Strip only line terminators. trim_end() would also eat the tab before
    // a legitimately empty trailing field.
    let mut fields = line.trim_end_matches(['\r', '\n']).split('\t');
    if fields.next()? != "hello" || fields.next()? != PROTOCOL_VERSION {
        return None;
    }
    let mut decode = || -> Option<String> {
        let raw = B64.decode(fields.next()?).ok()?;
        Some(String::from_utf8_lossy(&raw).trim().to_string())
    };
    let paths = HELLO_TOOLS
        .iter()
        .map(|_| decode().map(|path| (!path.is_empty()).then_some(path)))
        .collect::<Option<Vec<_>>>()?;
    let runtime_dir = decode()?;
    Some(Capabilities { paths, runtime_dir })
}

/// One response off the helper's stdout: `<id>\t<exit>\t<len>\n` followed
/// by exactly `len` raw payload bytes.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub id: u64,
    pub exit: i32,
    pub payload: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
#[error("malformed helper frame header: {header:?}")]
pub struct MalformedFrame {
    header: String,
}

/// Incremental response parser fed arbitrary read chunks; complete frames
/// come out as they close. A malformed header is unrecoverable, because the
/// byte count is the only framing and there is no resync point. It surfaces
/// as an error for the caller to tear the client down on.
#[derive(Default)]
pub struct FrameReader {
    buf: Vec<u8>,
}

impl FrameReader {
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Frame>, MalformedFrame> {
        self.buf.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            let Some(newline) = self.buf.iter().position(|&b| b == b'\n') else {
                return Ok(frames);
            };
            let Some((id, exit, len)) = parse_header(&self.buf[..newline]) else {
                return Err(self.malformed(newline));
            };
            let Some(payload_start) = newline.checked_add(1) else {
                return Err(self.malformed(newline));
            };
            let Some(frame_end) = payload_start.checked_add(len) else {
                return Err(self.malformed(newline));
            };
            if self.buf.len() < frame_end {
                return Ok(frames);
            }
            frames.push(Frame { id, exit, payload: self.buf[payload_start..frame_end].to_vec() });
            self.buf.drain(..frame_end);
        }
    }

    fn malformed(&self, newline: usize) -> MalformedFrame {
        MalformedFrame { header: String::from_utf8_lossy(&self.buf[..newline]).into_owned() }
    }
}

fn parse_header(line: &[u8]) -> Option<(u64, i32, usize)> {
    let text = std::str::from_utf8(line).ok()?;
    let mut fields = text.trim_end_matches('\r').split('\t');
    // `wc -c` output may carry leading blanks on some implementations.
    let id = fields.next()?.trim().parse().ok()?;
    let exit = fields.next()?.trim().parse().ok()?;
    let len = fields.next()?.trim().parse().ok()?;
    fields.next().is_none().then_some((id, exit, len))
}

use std::path::Path;

/// The distro-side helper, passed verbatim as the single argument of
/// `wsl.exe --exec sh -c`. POSIX sh only, so dash and busybox ash both run
/// it. Shape: capability hello, dead-pidfile GC, a background writer that
/// owns stdout, then the request dispatcher on stdin, whose `PING` answers
/// with an unrouted frame so a caller can tell a stalled dispatcher from a
/// slow one. Responses all leave through the writer, whose FIFO completion
/// lines are far under PIPE_BUF, so concurrent jobs never interleave frames.
/// Commentary lives here, not in the script, so every byte shipped into the
/// distro earns its keep.
///
/// Empty request fields arrive as `-` (see `encode_field`); decoded args
/// lose trailing newlines to command substitution, which no current caller
/// passes. Stdin EOF ends the dispatcher; the EXIT trap removes the temp
/// dir and `kill 0` takes the writer and any in-flight jobs down with the
/// process group, so a job can never deadlock on the deleted FIFO. Relay
/// death normally arrives as SIGHUP, because every `--exec` session gets a
/// controlling pty the shell owns and losing it signals the foreground
/// group. The HUP trap below routes that through the same EXIT trap. A
/// dispatcher that is already dead under a still-live relay, or one killed
/// outright before the signal lands, reaches no trap at all. A start sweeps
/// those predecessors' directories the way the pidfile GC already sweeps
/// stale session pids.
pub const HELPER_SCRIPT: &str = r##"
set -u
b64() { printf %s "$1" | base64 | tr -d '\n'; }
s=$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f7)
[ -x "$s" ] || s=${SHELL:-/bin/sh}
caps=$("$s" -lc 'command -v git || echo; command -v gh || echo; command -v delta || echo; command -v doppler || echo; command -v herdr || echo; command -v tuicr || echo; command -v task || echo; command -v zellij || echo; command -v hc || echo' 2>/dev/null)
rt=${XDG_RUNTIME_DIR:-/tmp}/alacritree
printf 'hello\t5'
i=1
while [ "$i" -le 9 ]; do
  printf '\t%s' "$(b64 "$(printf %s "$caps" | sed -n "${i}p")")"
  i=$((i + 1))
done
printf '\t%s\n' "$(b64 "$rt")"
mkdir -m 700 -p "$rt"
for f in "$rt"/session-*.pid; do
  [ -e "$f" ] || continue
  p=$(cat "$f" 2>/dev/null)
  case $p in ''|*[!0-9]*) rm -f "$f"; continue;; esac
  [ -d "/proc/$p" ] || rm -f "$f"
done
for d in "$rt"/helper-*; do
  [ -d "$d" ] || continue
  p=${d##*helper-}
  case $p in ''|*[!0-9]*) continue;; esac
  [ -d "/proc/$p" ] && continue
  [ -p "$d/done" ] && ( exec 3<>"$d/done" ) 2>/dev/null
  rm -rf "$d"
done
t=$rt/helper-$$
[ -p "$t/done" ] && ( exec 3<>"$t/done" ) 2>/dev/null
rm -rf "$t"
mkdir -m 700 "$t" || exit 1
mkfifo "$t/done" || exit 1
trap 'rm -rf "$t"; kill 0 2>/dev/null' EXIT
# Losing the pty (every --exec session gets one) delivers SIGHUP to the
# foreground group; without this, dash and busybox ash both terminate on an
# untrapped HUP without running the EXIT trap above.
trap 'exit' HUP
(
  exec 3<>"$t/done"
  while read -r id code <&3; do
    out="$t/$id.out"
    n=$(wc -c < "$out" 2>/dev/null) || n=0
    printf '%s\t%s\t%s\n' "$id" "$code" "${n:-0}"
    cat "$out" 2>/dev/null
    rm -f "$out"
  done
) &
TAB=$(printf '\t')
while IFS=$TAB read -r id kind rest; do
  case $kind in
  RUN)
    (
      script=
      set --
      first=1
      line=$rest
      while [ -n "$line" ]; do
        case $line in
        *"$TAB"*) field=${line%%"$TAB"*}; line=${line#*"$TAB"} ;;
        *) field=$line; line= ;;
        esac
        if [ "$field" = - ]; then dec=; else dec=$(printf %s "$field" | base64 -d 2>/dev/null); fi
        if [ "$first" = 1 ]; then script=$dec; first=0; else set -- "$@" "$dec"; fi
      done
      sh -c "$script" sh "$@" > "$t/$id.out" 2>/dev/null
      printf '%s %s\n' "$id" "$?" >> "$t/done"
    ) &
    ;;
  PROBE)
    # In the background, and reading /proc with the read builtin, so a probe
    # that scans every process neither forks per process nor holds up the
    # requests queued behind it.
    # The answer is the program's pid, comm and working directory, tab
    # separated, then a NUL and its command line, or nothing for an idle
    # shell. A tab in the directory cannot shift the fields before it.
    (
      comm= p= stat= fg= cwd=
      read -r p 2>/dev/null < "$rt/session-$rest.pid"
      case $p in ''|*[!0-9]*) p= ;; esac
      if [ -n "$p" ] && [ -d "/proc/$p" ]; then
        read -r stat 2>/dev/null < "/proc/$p/stat"
        after=${stat##*')'}
        set -- $after
        pgrp=${3:-}
        tpgid=${6:-}
        case $tpgid in ''|*[!0-9]*) tpgid= ;; esac
        if [ -n "$tpgid" ] && [ "$tpgid" != "$pgrp" ]; then
          read -r comm 2>/dev/null < "/proc/$tpgid/comm"
          fg=$tpgid
          # A launcher (chezmoi edit, git commit) stays the group leader while
          # the editor it spawned shares its group; when the leader is not itself
          # a nav TUI, scan the group so the nvim on screen is still recognized.
          case $comm in
          nvim*|vim*|tmux*|zellij*|herdr*) ;;
          *)
            for sf in /proc/[0-9]*/stat; do
              gs=
              read -r gs 2>/dev/null < "$sf"
              [ -n "$gs" ] || continue
              set -- ${gs##*')'}
              [ "${3:-}" = "$tpgid" ] || continue
              m=
              read -r m 2>/dev/null < "${sf%/stat}/comm"
              case $m in nvim*|vim*|tmux*|zellij*|herdr*) comm=$m; fg=${sf%/stat}; fg=${fg#/proc/}; break;; esac
            done
            ;;
          esac
        elif [ -n "$tpgid" ]; then
          # An attach that execs straight into its TUI leaves the TUI as its own
          # group leader, so the tty's foreground group is the pidfile process
          # itself. Only a nav TUI counts here: an idle shell is its own leader
          # too, and reporting its comm would read as a foreground job.
          m=
          read -r m 2>/dev/null < "/proc/$tpgid/comm"
          case $m in nvim*|vim*|tmux*|zellij*|herdr*) comm=$m fg=$tpgid ;; esac
        fi
      fi
      if [ -n "$comm" ]; then
        # `cd -P` resolves the link with a builtin, so no process is forked.
        cd -P "/proc/$fg/cwd" 2>/dev/null && cwd=$PWD
        printf '%s\t%s\t%s\0' "$fg" "$comm" "$cwd" > "$t/$id.out"
        cat "/proc/$fg/cmdline" >> "$t/$id.out" 2>/dev/null
      else
        : > "$t/$id.out"
      fi
      printf '%s 0\n' "$id" >> "$t/done"
    ) &
    ;;
  PING) printf '0 0\n' >> "$t/done" & ;;
  WATCH)
    # In the background, so a watch that waits for a change neither holds the
    # read loop nor delays a RUN or PROBE queued behind it. inotifywait when
    # the distro has it; otherwise a stat of the replica files, the same
    # comparison the tab makes, run inside the distro. A missing directory
    # answers at once, and the caller locates again.
    (
      if [ "$rest" = - ]; then dir=; else dir=$(printf %s "$rest" | base64 -d 2>/dev/null); fi
      out="$t/$id.out"
      if [ -z "$dir" ] || [ ! -d "$dir" ]; then
        printf '%s\n' missing > "$out"
      else
        stamp() {
          s=
          for f in taskchampion.sqlite3 taskchampion.sqlite3-wal; do
            if [ -f "$dir/$f" ]; then
              s="$s $(stat -c '%s %y' "$dir/$f" 2>/dev/null)"
            else
              s="$s -"
            fi
          done
          printf %s "$s"
        }
        before=$(stamp)
        if command -v inotifywait >/dev/null 2>&1; then
          # A write between the stamp and the registration is invisible to
          # inotify, so each wait is short and the stamp is compared after it.
          waited=0
          while [ "$waited" -lt 3600 ]; do
            inotifywait -qq -t 5 -e close_write,move,create,delete,attrib "$dir" 2>/dev/null
            [ "$(stamp)" = "$before" ] || break
            waited=$((waited + 5))
          done
        else
          i=0
          while [ "$i" -lt 36000 ]; do
            [ "$(stamp)" = "$before" ] || break
            sleep 0.1
            [ "$(stamp)" = "$before" ] || break
            i=$((i + 1))
          done
        fi
        after=$(stamp)
        if [ "$after" = "$before" ]; then word=same; else word=changed; fi
        if command -v inotifywait >/dev/null 2>&1; then printf '%s bounded\n' "$word" > "$out"; else printf '%s stat\n' "$word" > "$out"; fi
      fi
      printf '%s 0\n' "$id" >> "$t/done"
    ) &
    ;;
  esac
done
"##;

/// Login-shell shim for shimmed WSL sessions: publish the shell's PID under
/// the probe key, then become the user's login shell. `exec` makes the
/// pidfile PID *be* the shell, so the helper's tpgid walk starts from the
/// right place. wsl.exe's own no-`--exec` launch would start the login
/// shell too but gives no way to learn its PID; re-resolving through
/// `getent` is the documented divergence, with `/bin/sh` only as a last
/// resort. Single line: it travels through ConPTY command-line quoting.
pub const SHIM_SCRIPT: &str = r##"d=${XDG_RUNTIME_DIR:-/tmp}/alacritree; mkdir -p "$d" 2>/dev/null && printf %s $$ > "$d/session-$1.pid"; s=$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f7); [ -x "$s" ] || s=/bin/sh; exec "$s" -l"##;

/// argv for a session alacritree constructs itself (`ShellChoice::Wsl`,
/// auto-by-location): the shim with the probe key as `$1`.
pub fn shim_invocation(distro: &str, workdir: &Path, probe_key: &str) -> (String, Vec<String>) {
    ("wsl.exe".to_string(), vec![
        "-d".to_string(),
        distro.to_string(),
        "--cd".to_string(),
        workdir.to_string_lossy().into_owned(),
        "--exec".to_string(),
        "sh".to_string(),
        "-c".to_string(),
        SHIM_SCRIPT.to_string(),
        "sh".to_string(),
        probe_key.to_string(),
    ])
}

/// Probe-key shim for a `[[ui.profiles]]` entry that launches wsl.exe.
/// Only argv this parser fully understands is wrapped: any mix of
/// `-d`/`--distribution <distro>` and `--cd <dir>`, nothing else. An
/// unknown flag or a positional command may not be a plain login shell, so
/// it runs unmodified and simply probes as unknown. Returns the rewritten
/// argv plus the explicit distro. `None` means the default distro, which the
/// caller resolves, since only `wsl::distros` knows which that is.
pub fn wrap_profile_argv(
    program: &str,
    args: &[String],
    probe_key: &str,
) -> Option<(Vec<String>, Option<String>)> {
    if !is_wsl_program(program) {
        return None;
    }
    let (mut wrapped, distro, rest) = split_leading_flags(args)?;
    if !rest.is_empty() {
        return None;
    }
    wrapped.extend([
        "--exec".to_string(),
        "sh".to_string(),
        "-c".to_string(),
        SHIM_SCRIPT.to_string(),
        "sh".to_string(),
        probe_key.to_string(),
    ]);
    Some((wrapped, distro))
}

/// Command shim for an argv that already names what to run: publish the PID
/// under the probe key, then become that command. `SHIM_SCRIPT` cannot
/// stand in, since its `exec` is hard-wired to the login shell and would
/// drop the command. The `exec` here keeps the pidfile PID on the process
/// that owns the tty, where the helper's `PROBE` starts its walk. One
/// line, for `SHIM_SCRIPT`'s reason.
pub const EXEC_SHIM_SCRIPT: &str = r##"d=${XDG_RUNTIME_DIR:-/tmp}/alacritree; mkdir -p "$d" 2>/dev/null && printf %s $$ > "$d/session-$1.pid"; shift; exec "$@""##;

/// Keeps a shimmed session's tty reporting the pixel size ConPTY drops. `$1`
/// is the probe key, then the request's sequence number and a cell's width
/// and height in pixels. WSL zeroes the pixels on every grid change and
/// screen-buffer switch, so a detached watcher restores the grid times the
/// cell while the shell lives, and the watcher of the highest sequence
/// number is the one left running. It writes only onto a grid unchanged
/// since its last check, so a resize landing between its read and its
/// write is not undone.
pub const PIXEL_SIZE_SCRIPT: &str = r##"d=${XDG_RUNTIME_DIR:-/tmp}/alacritree
command -v perl >/dev/null 2>&1 || exit 0
perl -e '
use Fcntl qw(:DEFAULT :flock);
use POSIX ();
use Time::HiRes qw(time sleep);
POSIX::setsid();
my ($dir, $key, $sequence, $cell_width, $cell_height) = @ARGV;
my $marker = "$dir/pixels-$key.pid";
sysopen(my $m, $marker, O_RDWR | O_CREAT) or exit;
flock($m, LOCK_EX) or exit;
my ($old, $old_sequence) = split(" ", <$m> // "");
my $cmdline = "";
if ($old && open(my $c, "<", "/proc/$old/cmdline")) {
    local $/;
    $cmdline = <$c> // "";
    close $c;
}
if (index($cmdline, "\0$key\0") >= 0) {
    exit if $old_sequence > $sequence;
    kill "TERM", $old;
}
seek($m, 0, 0);
truncate($m, 0);
print $m "$$ $sequence";
close $m;
my ($pid, $deadline) = (0, time + 30);
until ($pid) {
    exit if time > $deadline;
    sleep 0.05;
    open(my $p, "<", "$dir/session-$key.pid") or next;
    $pid = <$p> // 0;
    close $p;
}
my $tty = readlink("/proc/$pid/fd/0") // exit;
exit unless $tty =~ m{^/dev/pts/\d+$};
sysopen(my $t, $tty, O_RDWR | O_NOCTTY | O_NONBLOCK) or exit;
my ($size, $last_grid) = (pack("S4", 0, 0, 0, 0), "");
while (kill 0, $pid) {
    if (ioctl($t, 0x5413, $size)) {
        my ($rows, $columns, $width, $height) = unpack("S4", $size);
        my $want_width = $columns * $cell_width;
        my $want_height = $rows * $cell_height;
        $want_width = 65535 if $want_width > 65535;
        $want_height = 65535 if $want_height > 65535;
        my $grid = "$rows $columns";
        if ($grid eq $last_grid && ($width != $want_width || $height != $want_height)) {
            ioctl($t, 0x5414, pack("S4", $rows, $columns, $want_width, $want_height));
        }
        $last_grid = $grid;
    }
    sleep 0.02;
}
close $t;
if (open($m, "<", $marker)) {
    my ($owner) = split(" ", <$m> // "");
    close $m;
    unlink $marker if ($owner // 0) == $$;
}
' "$d" "$@" </dev/null >/dev/null 2>&1 &
"##;

/// Probe-key shim for a wsl.exe argv whose `--exec` carries a command, the
/// shape a multiplexer attach takes. The command runs under
/// [`EXEC_SHIM_SCRIPT`] rather than the login-shell shim, so the session
/// that was asked for is still the session that runs. An argv this parser
/// does not fully understand gets `None` and runs unmodified, probing as
/// unknown.
pub fn wrap_exec_argv(program: &str, args: &[String], probe_key: &str) -> Option<Vec<String>> {
    if !is_wsl_program(program) {
        return None;
    }
    let (mut wrapped, _, rest) = split_leading_flags(args)?;
    let [exec, command @ ..] = rest else { return None };
    if exec != "--exec" || command.is_empty() {
        return None;
    }
    wrapped.extend([
        "--exec".to_string(),
        "sh".to_string(),
        "-c".to_string(),
        EXEC_SHIM_SCRIPT.to_string(),
        "sh".to_string(),
        probe_key.to_string(),
    ]);
    wrapped.extend(command.iter().cloned());
    Some(wrapped)
}

pub fn is_wsl_program(program: &str) -> bool {
    // The argv comes from a Windows host, so the program path uses Windows
    // separators. Split on them explicitly rather than via `Path`, whose
    // separator set depends on the compilation target.
    let file_name = program.rsplit(['\\', '/']).next().unwrap_or(program);
    Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.eq_ignore_ascii_case("wsl"))
}

/// The directory a `wsl.exe` argv starts in through `--cd`, as written.
pub fn launch_dir(args: &[String]) -> Option<String> {
    let (flags, ..) = split_leading_flags(args)?;
    flags.chunks(2).rfind(|pair| pair[0] == "--cd").map(|pair| pair[1].clone())
}

/// The leading `-d`/`--distribution <distro>` and `--cd <dir>` flags, the
/// distro they name, and whatever follows them. A flag missing its value
/// gets `None`, because the rest of the argv then means something this
/// parser cannot see.
pub fn split_leading_flags(args: &[String]) -> Option<(Vec<String>, Option<String>, &[String])> {
    let mut distro = None;
    let mut flags = Vec::new();
    let mut rest = args;
    while let Some((arg, tail)) = rest.split_first() {
        match arg.as_str() {
            "-d" | "--distribution" => {
                let (name, tail) = tail.split_first()?;
                distro = Some(name.clone());
                flags.push(arg.clone());
                flags.push(name.clone());
                rest = tail;
            },
            "--cd" => {
                let (dir, tail) = tail.split_first()?;
                flags.push(arg.clone());
                flags.push(dir.clone());
                rest = tail;
            },
            _ => break,
        }
    }
    Some((flags, distro, rest))
}

use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::time::{Duration, Instant};

use crate::wsl;

/// Batch scripts can legitimately run long (worktree add on a cold cache);
/// probes are two `/proc` reads and only ever gate a keypress decision.
const RUN_TIMEOUT: Duration = Duration::from_secs(60);
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
/// A watch waits inside the distro for up to an hour. The client bound is
/// past that, so a quiet watch answers as `Quiet` rather than a dead helper.
const WATCH_TIMEOUT: Duration = Duration::from_secs(3700);
/// A broken distro must not cause a spawn storm.
const RESPAWN_COOLDOWN: Duration = Duration::from_secs(30);

/// The two periods the liveness decision reads. A struct rather than
/// constants so a test can drive the wait loop in milliseconds; production
/// only ever uses `DEFAULT`.
struct Timing {
    /// How often a waiter pings and re-examines the transport. Matches the
    /// period zed's remote client uses for the same job.
    slice: Duration,
    /// Six slices. VS Code's equivalent tolerates four and AMQP two, both
    /// against peers that are not sharing vCPUs with the judge.
    silence_limit: Duration,
    /// How long a helper may take to say hello. It covers a cold distro boot
    /// and the user's login profile, so it is generous.
    hello_limit: Duration,
}

impl Timing {
    const DEFAULT: Self = Self {
        slice: Duration::from_secs(5),
        silence_limit: Duration::from_secs(30),
        hello_limit: Duration::from_secs(120),
    };
}

/// A slice whose own sleep ran well past what it asked for was descheduled,
/// so the silence it measured says nothing about the far end.
fn starved(asked: Duration, slept: Duration) -> bool {
    slept > asked.saturating_mul(2)
}

/// Whether an expired slice is evidence the transport is dead.
///
/// `silence` is how long the caller has *observed* no bytes, which is not
/// the same as how old the last byte is. After a resume the last byte is
/// legitimately hours old with nobody watching.
fn wedged(timing: &Timing, asked: Duration, slept: Duration, silence: Duration) -> bool {
    !starved(asked, slept) && silence > timing.silence_limit
}

static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

/// Why a request produced no result, which is the distinction the fallback
/// rule keys on. `NotWritten` never reached the helper and is safe to re-run
/// as a one-shot. `NoReply` was written and may have executed, and batch
/// scripts have side effects, so it must surface as an error, never a silent
/// retry.
#[derive(Debug, Clone, thiserror::Error)]
pub enum TransportError {
    /// Never reached the helper. The I/O error is the source, shared so a
    /// watch can hand the same failure to every tab waiting on it.
    #[error("{}", .0)]
    NotWritten(Arc<std::io::Error>),
    #[error("{0}")]
    NoReply(String),
}

pub struct HelperClient {
    distro: String,
    /// Boxed rather than a `ChildStdin` so a test can stand a fake helper
    /// behind the same client the app uses.
    stdin: Mutex<Option<Box<dyn Write + Send>>>,
    pending: Mutex<HashMap<u64, mpsc::Sender<Frame>>>,
    next_id: AtomicU64,
    /// Requests written, for a test that asks whether a quiet tab sent one.
    #[cfg(any(test, feature = "test-support"))]
    sent: AtomicU64,
    /// `WATCH` requests written. Two tabs on one replica share one.
    #[cfg(any(test, feature = "test-support"))]
    watches_sent: AtomicU64,
    capabilities: OnceLock<Capabilities>,
    down: AtomicBool,
    /// Kept so a teardown can end a `wsl.exe` that stopped draining its
    /// pipes. Dropping stdin only reaches a helper still listening for the
    /// EOF.
    child: Mutex<Option<std::process::Child>>,
    /// Monotonic base for `last_bytes_at`, which is stored as elapsed
    /// milliseconds so the read path stays lock-free.
    started: Instant,
    /// Milliseconds since `started` at the last successful read off the
    /// helper's stdout. Bytes, not frames, because a partially delivered
    /// frame is still proof the far end is producing output.
    last_bytes_at: AtomicU64,
    timing: Timing,
}

fn lock<'a, T>(mutex: &'a Mutex<T>) -> std::sync::MutexGuard<'a, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl HelperClient {
    /// Spawn the helper for `distro`. Returns once the process launch is
    /// attempted; readiness (the hello line) arrives asynchronously on the
    /// reader thread. Failures leave the client marked down so the
    /// registry's cooldown sees them like any other death.
    // Launching the resident helper is this function's job; the child is
    // long-lived and never waited on here.
    #[allow(clippy::disallowed_methods)]
    fn spawn(distro: &str) -> Arc<Self> {
        let client = Arc::new(Self {
            distro: distro.to_string(),
            stdin: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            #[cfg(any(test, feature = "test-support"))]
            sent: AtomicU64::new(0),
            #[cfg(any(test, feature = "test-support"))]
            watches_sent: AtomicU64::new(0),
            capabilities: OnceLock::new(),
            down: AtomicBool::new(false),
            child: Mutex::new(None),
            started: Instant::now(),
            last_bytes_at: AtomicU64::new(0),
            timing: Timing::DEFAULT,
        });
        let mut child = match wsl::command(distro, None)
            .arg("sh")
            .arg("-c")
            .arg(HELPER_SCRIPT)
            .arg("sh")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                client.mark_down(&format!("failed to spawn: {e}"));
                return client;
            },
        };
        *lock(&client.stdin) = child.stdin.take().map(|w| Box::new(w) as Box<dyn Write + Send>);
        let stdout =
            Box::new(child.stdout.take().expect("stdout piped above")) as Box<dyn Read + Send>;
        *lock(&client.child) = Some(child);
        let reader = client.clone();
        let spawned =
            std::thread::Builder::new().name(format!("wsl-helper-{distro}")).spawn(move || {
                reader.read_loop(stdout);
                // Reap so a dead helper never lingers as a zombie in the
                // process table. Taking it also releases the handle a
                // teardown would otherwise still be able to kill.
                let finished = lock(&reader.child).take();
                if let Some(mut child) = finished {
                    let _ = child.wait();
                }
            });
        if let Err(e) = spawned {
            client.mark_down(&format!("failed to start reader thread: {e}"));
        }
        client
    }

    fn read_loop(&self, stdout: Box<dyn Read + Send>) {
        let mut reader = std::io::BufReader::new(stdout);
        let mut hello = String::new();
        match reader.read_line(&mut hello) {
            Ok(n) if n > 0 => {},
            _ => return self.mark_down("exited before hello"),
        }
        let Some(caps) = parse_hello(&hello) else {
            return self.mark_down("unusable hello (unknown protocol version?)");
        };
        let _ = self.capabilities.set(caps);
        let mut frames = FrameReader::default();
        let mut chunk = [0u8; 8192];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => return self.mark_down("closed its pipe"),
                Err(e) => return self.mark_down(&format!("read failed: {e}")),
                Ok(n) => {
                    self.stamp_bytes();
                    match frames.push(&chunk[..n]) {
                        Ok(done) => {
                            for frame in done {
                                if let Some(tx) = lock(&self.pending).remove(&frame.id) {
                                    let _ = tx.send(frame);
                                }
                            }
                        },
                        Err(e) => return self.mark_down(&e.to_string()),
                    }
                },
            }
        }
    }

    fn mark_down(&self, why: &str) {
        if !self.down.swap(true, Ordering::AcqRel) {
            log::warn!("wsl helper for {}: {why}; falling back to one-shot spawns", self.distro);
        }
        // Closing stdin cannot be the teardown. A writer parked inside
        // `write_all` holds the stdin lock until its write fails, and a relay
        // whose Linux side is already gone forwards no EOF at all. Killing
        // first bounds both. The close below lands microseconds later, so no
        // ordering here gives the helper's EXIT trap a real chance to run.
        if let Some(child) = lock(&self.child).as_mut() {
            let _ = child.kill();
        }
        *lock(&self.stdin) = None;
        // Waiters whose request was already written see the hangup as a
        // dropped sender, which is NoReply, never a retry.
        lock(&self.pending).clear();
    }

    fn is_down(&self) -> bool {
        self.down.load(Ordering::Acquire)
    }

    fn is_ready(&self) -> bool {
        !self.is_down() && self.capabilities.get().is_some()
    }

    /// Whether the helper has had its whole limit to say hello and has not.
    fn hello_overdue(&self) -> bool {
        self.capabilities.get().is_none() && self.started.elapsed() >= self.timing.hello_limit
    }

    fn stamp_bytes(&self) {
        self.last_bytes_at.store(self.started.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    /// How long the helper has produced nothing at all. `Relaxed` is
    /// enough because no other memory is published under the stamp, and a
    /// waiter that observes a stale value only defers judgment by one slice.
    fn silent_for(&self) -> Duration {
        let now = self.started.elapsed().as_millis() as u64;
        Duration::from_millis(now.saturating_sub(self.last_bytes_at.load(Ordering::Relaxed)))
    }

    /// Ask the dispatcher to prove it is still reading. The reply is a
    /// frame nothing routes; its only effect is refreshing `last_bytes_at`.
    fn ping(&self) {
        // A held stdin lock is a reason to skip, never to wait. Blocking
        // here would park the waiter inside the failure it came to detect,
        // and the thread holding the lock is itself proof of a live write.
        let Ok(mut guard) = self.stdin.try_lock() else { return };
        if let Some(stdin) = guard.as_mut() {
            let _ = stdin.write_all(b"0\tPING\n").and_then(|()| stdin.flush());
        }
    }

    /// A client over arbitrary pipes, so a test can be the helper. Starts
    /// the reader thread the same way `spawn` does; there is no child to
    /// reap, so teardown finds `None` and skips the kill.
    #[cfg(any(test, feature = "test-support"))]
    fn over(
        distro: &str,
        reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
        timing: Timing,
    ) -> Arc<Self> {
        let client = Arc::new(Self {
            distro: distro.to_string(),
            stdin: Mutex::new(Some(writer)),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            #[cfg(any(test, feature = "test-support"))]
            sent: AtomicU64::new(0),
            #[cfg(any(test, feature = "test-support"))]
            watches_sent: AtomicU64::new(0),
            capabilities: OnceLock::new(),
            down: AtomicBool::new(false),
            child: Mutex::new(None),
            started: Instant::now(),
            last_bytes_at: AtomicU64::new(0),
            timing,
        });
        let owner = client.clone();
        std::thread::spawn(move || owner.read_loop(reader));
        client
    }

    pub fn capabilities(&self) -> Option<&Capabilities> {
        self.capabilities.get()
    }

    fn request(&self, id: u64, line: String, timeout: Duration) -> Result<Frame, TransportError> {
        if !self.is_ready() {
            return Err(TransportError::NotWritten(Arc::new(std::io::Error::other(
                "helper not ready",
            ))));
        }
        let (tx, rx) = mpsc::channel();
        lock(&self.pending).insert(id, tx);
        let write = {
            let mut guard = lock(&self.stdin);
            match guard.as_mut() {
                None => {
                    Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "helper stdin closed"))
                },
                Some(stdin) => stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush()),
            }
        };
        if let Err(e) = write {
            lock(&self.pending).remove(&id);
            // A partial line has no terminating newline, so the dispatcher
            // can never have run it, and NotWritten is safe.
            let error = TransportError::NotWritten(Arc::new(e));
            self.mark_down(&format!("write failed: {error}"));
            return Err(error);
        }
        #[cfg(any(test, feature = "test-support"))]
        {
            self.sent.fetch_add(1, Ordering::Relaxed);
            if line.contains("\tWATCH\t") {
                self.watches_sent.fetch_add(1, Ordering::Relaxed);
            }
        }
        // Liveness is asked as "has anything arrived recently", not "was
        // this reply on time". A loaded host delivers late, a wedged helper
        // never delivers, and only the second is worth a teardown.
        let sent_at = Instant::now();
        let deadline = sent_at + timeout;
        // Silence only counts while somebody was awake to observe it. A
        // slice that overran means the host was starved, and the quiet
        // underneath it says nothing about the far end, so the window
        // restarts rather than carrying that stretch forward.
        let mut watching_since = sent_at;
        loop {
            let slice_start = Instant::now();
            let remaining = deadline.saturating_duration_since(slice_start);
            if remaining.is_zero() {
                lock(&self.pending).remove(&id);
                return Err(TransportError::NoReply(format!(
                    "no reply from the {} helper",
                    self.distro
                )));
            }
            let asked = remaining.min(self.timing.slice);
            match rx.recv_timeout(asked) {
                Ok(frame) => return Ok(frame),
                // The sender is dropped by `mark_down`'s `pending.clear()`,
                // so a disconnect means someone already tore this down.
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(TransportError::NoReply(format!(
                        "the {} helper went down while waiting",
                        self.distro
                    )));
                },
                Err(mpsc::RecvTimeoutError::Timeout) => {},
            }
            let slept = slice_start.elapsed();
            let silence = self.silent_for().min(watching_since.elapsed());
            if starved(asked, slept) {
                watching_since = Instant::now();
            }
            if wedged(&self.timing, asked, slept, silence) {
                // The count is taken into a local first, because passing
                // `lock(...).len()` as an argument keeps the guard alive
                // across the call, and `mark_down` takes the same mutex.
                let outstanding = {
                    let mut pending = lock(&self.pending);
                    pending.remove(&id);
                    pending.len()
                };
                self.mark_down(&format!(
                    "silent for {:.0}s with {outstanding} outstanding",
                    silence.as_secs_f64()
                ));
                return Err(TransportError::NoReply(format!(
                    "no reply from the {} helper",
                    self.distro
                )));
            }
            // After the judgment, so the next slice reads the answer to this
            // slice's question rather than to one sent moments ago. A watch
            // has nothing to prove until its deadline.
            if timeout != WATCH_TIMEOUT {
                self.ping();
            }
        }
    }

    pub fn run(&self, script: &str, args: &[&str]) -> Result<(i32, Vec<u8>), TransportError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let frame = self.request(id, encode_run(id, script, args), RUN_TIMEOUT)?;
        Ok((frame.exit, frame.payload))
    }

    pub fn probe(&self, key: &str) -> Result<Option<WslForeground>, TransportError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let frame = self.request(id, encode_probe(id, key), PROBE_TIMEOUT)?;
        Ok(parse_probe(&frame.payload))
    }

    /// Watches `path` inside the distro until the replica files change, the
    /// directory is gone, or the wait ends. A watch answers on its own
    /// request id, so a `RUN` or `PROBE` sent while it is open is not held.
    pub fn watch(&self, path: &str) -> Result<Watch, TransportError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let frame = self.request(id, encode_watch(id, path), WATCH_TIMEOUT)?;
        Ok(Watch {
            kind: match String::from_utf8_lossy(&frame.payload).trim() {
                "changed" => WatchKind::Changed,
                "missing" => WatchKind::Missing,
                _ => WatchKind::Quiet,
            },
            generation: 0,
        })
    }
}

/// What one watch of a replica directory found, and which change it was.
/// `generation` goes up once per detected change of that replica. A caller
/// that already holds it asks again with that number and waits for the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watch {
    pub kind: WatchKind,
    pub generation: u64,
}

/// A shared watch that failed, with the generation of that failure. A caller
/// stores it and names it on the next arm, so the same failure is heard once.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{}", .error)]
pub struct WatchError {
    #[source]
    pub error: TransportError,
    pub generation: u64,
}

/// Which event one watch of a replica directory found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchKind {
    /// The replica files moved while the watch was open.
    Changed,
    /// The directory was not there, so the caller locates again.
    Missing,
    /// The wait ended with the files as they were.
    Quiet,
}

enum Slot {
    Live(Arc<HelperClient>),
    Cooldown(Instant),
}

fn registry() -> &'static Mutex<HashMap<String, Slot>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, Slot>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The ready client for `distro`, spawning one when none exists. `None`
/// while disabled, still starting, or cooling down after a death, and
/// callers then fall back to one-shot spawns, which pay the same cold-boot
/// cost the helper would. Spawning happens under the registry lock but is
/// only a process launch, and the slow part, the hello, lands on the reader
/// thread. Never call on the UI thread, the same rule as `wsl::run_batch`.
pub fn client(distro: &str) -> Option<Arc<HelperClient>> {
    if !enabled() || !cfg!(windows) {
        return None;
    }
    let mut reg = lock(registry());
    match reg.get(distro) {
        Some(Slot::Live(c)) if c.is_ready() => return Some(c.clone()),
        Some(Slot::Live(c)) if !c.is_down() && !c.hello_overdue() => return None,
        Some(Slot::Live(c)) => {
            c.mark_down("never said hello");
            reg.insert(distro.to_string(), Slot::Cooldown(Instant::now()));
            return None;
        },
        Some(Slot::Cooldown(since)) if since.elapsed() < RESPAWN_COOLDOWN => return None,
        _ => {},
    }
    reg.insert(distro.to_string(), Slot::Live(HelperClient::spawn(distro)));
    drop(reg);
    if let Some(hook) = SPAWN_HOOK.get() {
        hook(distro);
    }
    None
}

type SpawnHook = Box<dyn Fn(&str) + Send + Sync>;

static SPAWN_HOOK: OnceLock<SpawnHook> = OnceLock::new();

/// Run `hook` with the distro's name each time a helper starts, so a caller
/// that keeps its own long-lived `wsl.exe` per distro launches it beside the
/// helper and the two pay the distro's start together. Set once per process.
/// The hook runs on the caller's thread and must not block or call [`client`].
pub fn on_spawn(hook: impl Fn(&str) + Send + Sync + 'static) {
    if SPAWN_HOOK.set(Box::new(hook)).is_err() {
        log::warn!("wsl helper: a spawn hook was already set");
    }
}

/// Requests `distro`'s helper has been sent. A quiet tab sends none.
#[cfg(any(test, feature = "test-support"))]
pub fn requests_sent(distro: &str) -> u64 {
    match lock(registry()).get(distro) {
        Some(Slot::Live(client)) => client.sent.load(Ordering::Relaxed),
        _ => 0,
    }
}

/// `WATCH` requests `distro`'s helper has been sent. One per replica, however
/// many tabs show it.
#[cfg(any(test, feature = "test-support"))]
pub fn watches_sent(distro: &str) -> u64 {
    if let Some(client) = watch_override().lock().unwrap_or_else(PoisonError::into_inner).clone() {
        return client.watches_sent.load(Ordering::Relaxed);
    }
    match lock(registry()).get(distro) {
        Some(Slot::Live(client)) => client.watches_sent.load(Ordering::Relaxed),
        _ => 0,
    }
}

/// One watch of a replica directory, shared by every tab that shows it. The
/// helper answers once. `generation` is the last change detected, and a
/// caller names the generation it already has. A newer one answers at once;
/// the same one holds the request until the next change.
struct SharedWatch {
    waiters: Vec<Waiter>,
    /// The last change of this replica. `0` before the first one. A failure
    /// moves it too, so a tab that missed the failure still hears it.
    generation: u64,
    /// The last change or failure. Dropped when a caller names its generation.
    held: Option<Result<WatchKind, TransportError>>,
    /// A `WATCH` is open on the helper, or its answer is still being handed
    /// out. Waiter generations do not say this: a quiet answer leaves them
    /// behind the generation a fresh tab names.
    in_flight: bool,
}

fn watches() -> &'static Mutex<HashMap<(String, String), SharedWatch>> {
    static WATCHES: OnceLock<Mutex<HashMap<(String, String), SharedWatch>>> = OnceLock::new();
    WATCHES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Drops the helper for `distro`, so the next request starts a new one.
#[cfg(any(test, feature = "test-support"))]
pub fn reset_helper(distro: &str) {
    if let Some(Slot::Live(client)) = lock(registry()).remove(distro) {
        client.mark_down("test reset");
    }
}

/// Drops every shared watch, so a test starts from none. A watch already
/// sent keeps running; its answer has nowhere to land.
#[cfg(any(test, feature = "test-support"))]
pub fn reset_watches() {
    lock(watches()).clear();
}

/// Whether a watch of `(distro, path)` is open, and the generation it holds.
/// `None` when that replica has no shared watch.
#[cfg(test)]
fn watch_state(distro: &str, path: &str) -> Option<(bool, u64)> {
    lock(watches())
        .get(&(distro.to_string(), path.to_string()))
        .map(|shared| (shared.in_flight, shared.generation))
}

/// A client standing in for the distro's helper, so a test can share a watch
/// without a distro. Production always resolves the client from the registry.
fn watch_client(distro: &str) -> Option<Arc<HelperClient>> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(client) = watch_override().lock().unwrap_or_else(PoisonError::into_inner).clone() {
        return Some(client);
    }
    client(distro)
}

#[cfg(any(test, feature = "test-support"))]
fn watch_override() -> &'static Mutex<Option<Arc<HelperClient>>> {
    static OVERRIDE: OnceLock<Mutex<Option<Arc<HelperClient>>>> = OnceLock::new();
    OVERRIDE.get_or_init(|| Mutex::new(None))
}

/// A client standing in for every distro's helper. `None` restores the
/// registry. A test that sets one clears it before it returns.
#[cfg(any(test, feature = "test-support"))]
pub fn set_watch_client(client: Option<Arc<HelperClient>>) {
    *watch_override().lock().unwrap_or_else(PoisonError::into_inner) = client;
}

/// The watch client and the watch table are process-global. Tests that set
/// either hold this lock for the whole test, so a parallel test cannot clear
/// the client between two `watch` calls.
#[cfg(any(test, feature = "test-support"))]
pub fn watch_tests() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A hello `parse_hello` accepts: every tool field and the runtime dir empty.
#[cfg(any(test, feature = "test-support"))]
fn empty_hello() -> String {
    format!("hello\t{PROTOCOL_VERSION}{}\t\n", "\t".repeat(HELLO_TOOLS.len()))
}

/// A helper that has said hello and then waits. `watches_sent` is how a
/// test sees the request a tab sends after a failure.
#[cfg(any(test, feature = "test-support"))]
pub fn silent_helper() -> Arc<HelperClient> {
    struct Hold(mpsc::Receiver<Vec<u8>>, Vec<u8>);

    impl Read for Hold {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.1.is_empty() {
                // The hello is the only line. After it, the read parks so
                // the helper stays up while a watch is open.
                self.1 = self.0.recv().unwrap_or_default();
            }
            if self.1.is_empty() {
                std::thread::sleep(Duration::from_secs(3600));
                return Ok(0);
            }
            let n = self.1.len().min(buf.len());
            buf[..n].copy_from_slice(&self.1[..n]);
            self.1.drain(..n);
            Ok(n)
        }
    }

    struct Keep;

    impl Write for Keep {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            Ok(data.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let (hello_tx, hello_rx) = mpsc::channel();
    hello_tx.send(empty_hello().into_bytes()).expect("the client has not started");
    std::mem::forget(hello_tx);
    let client = HelperClient::over(
        "silent",
        Box::new(Hold(hello_rx, Vec::new())),
        Box::new(Keep),
        Timing::DEFAULT,
    );
    let ready_by = Instant::now() + Duration::from_secs(5);
    while !client.is_ready() {
        assert!(Instant::now() < ready_by, "the silent helper never said hello");
        std::thread::sleep(Duration::from_millis(5));
    }
    client
}

/// A helper that has said hello and then refuses every write, so a watch
/// request ends at once as not written.
#[cfg(any(test, feature = "test-support"))]
pub fn refusing_client() -> Arc<HelperClient> {
    struct Closed(mpsc::Receiver<Vec<u8>>);

    impl Read for Closed {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.recv() {
                Ok(chunk) => {
                    let n = chunk.len().min(buf.len());
                    buf[..n].copy_from_slice(&chunk[..n]);
                    Ok(n)
                },
                Err(_) => Ok(0),
            }
        }
    }

    struct Refuse;

    impl Write for Refuse {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "refused"))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let (tx, rx) = mpsc::channel();
    tx.send(empty_hello().into_bytes()).expect("the client has not started");
    // The reader treats a closed pipe as the helper dying. The sender stays
    // so the refusal is the write, not that death.
    std::mem::forget(tx);
    let client =
        HelperClient::over("refusing", Box::new(Closed(rx)), Box::new(Refuse), Timing::DEFAULT);
    let ready_by = Instant::now() + Duration::from_secs(5);
    while !client.is_ready() {
        assert!(Instant::now() < ready_by, "the refusing helper never said hello");
        std::thread::sleep(Duration::from_millis(5));
    }
    client
}

/// A tab waiting on one replica, and the generation it last saw. `0` is a
/// first request.
struct Waiter {
    seen: u64,
    tx: mpsc::Sender<Result<Watch, WatchError>>,
}

type Answer = Result<Watch, WatchError>;

/// The shared watch of `path` inside `distro`, or `None` before a request.
/// `seen` is the generation the caller last heard, `0` for a first request.
/// A newer generation answers at once; the same one waits for the next change.
pub fn watch(
    distro: &str,
    path: &str,
    seen: u64,
) -> Option<(u64, mpsc::Receiver<Result<Watch, WatchError>>)> {
    let client = watch_client(distro)?;
    let key = (distro.to_string(), path.to_string());
    let (tx, rx) = mpsc::channel();
    let start = {
        let mut watches = lock(watches());
        let shared = watches.entry(key.clone()).or_insert_with(|| SharedWatch {
            waiters: Vec::new(),
            generation: 0,
            held: None,
            in_flight: false,
        });
        let caught = shared.generation > seen && shared.held.is_some();
        if caught {
            if let Some(held) = shared.held.clone() {
                let generation = shared.generation;
                let _ = tx.send(watch_answer(held, generation));
            }
        }
        if shared.generation > seen && !shared.in_flight {
            // The last caller of an older number takes the held answer.
            // A watch still open keeps it, so the next late caller hears it too.
            shared.held = None;
            return Some((shared.generation, rx));
        }
        if caught {
            // The caller already has the answer. It does not wait for the
            // quiet reply of the watch that was open when it arrived.
            return Some((shared.generation, rx));
        }
        // A watch already open stays the one watch. Waiter generations do
        // not say whether one is open: a quiet answer leaves them behind.
        let start = !shared.in_flight;
        shared.waiters.push(Waiter { seen, tx });
        if start {
            shared.in_flight = true;
        }
        start
    };
    if start {
        let watched = path.to_string();
        let owner = key.clone();
        let spawned =
            std::thread::Builder::new().name("wsl-helper-watch".to_string()).spawn(move || {
                let found = client.watch(&watched);
                // `in_flight` drops in this same section, after the hand-out,
                // so a caller that arrives here cannot open a second watch.
                let pending = {
                    let mut watches = lock(watches());
                    let Some(shared) = watches.get_mut(&owner) else { return };
                    let mut pending = deliver(shared, found);
                    while let Some(held) = shared.held.clone() {
                        let answer = watch_answer(held, shared.generation);
                        let (due, waiting): (Vec<Waiter>, Vec<Waiter>) =
                            std::mem::take(&mut shared.waiters).into_iter().partition(|waiter| {
                                match &answer {
                                    Ok(watch) => watch.generation > waiter.seen,
                                    Err(error) => error.generation > waiter.seen,
                                }
                            });
                        shared.waiters = waiting;
                        if due.is_empty() {
                            break;
                        }
                        pending.extend(due.into_iter().map(|waiter| (waiter.tx, answer.clone())));
                    }
                    shared.in_flight = false;
                    pending
                };
                for (tx, answer) in pending {
                    let _ = tx.send(answer);
                }
                // The answer is on a channel the UI only reads from a frame,
                // and a watch can sit open for an hour with no input to wake one.
                crate::jobs::pool().wake_ui();
            });
        if let Err(e) = spawned {
            log::warn!("wsl watch thread failed to start: {e}");
            if let Some(shared) = lock(watches()).get_mut(&key) {
                shared.in_flight = false;
            }
            return None;
        }
    }
    Some((seen, rx))
}

/// Hands `found` to every waiter that has not heard it, and keeps the
/// generation so a later caller of an older number hears it at once.
fn deliver(
    shared: &mut SharedWatch,
    found: Result<Watch, TransportError>,
) -> Vec<(mpsc::Sender<Answer>, Answer)> {
    let kind = match found {
        Ok(watch) => {
            // A quiet wait found nothing, so the generation stays and the
            // next caller starts a new watch instead of hearing a non-event.
            if watch.kind == WatchKind::Quiet {
                let generation = shared.generation;
                let answer = Ok(Watch { kind: WatchKind::Quiet, generation });
                let (heard, waiting): (Vec<Waiter>, Vec<Waiter>) =
                    std::mem::take(&mut shared.waiters)
                        .into_iter()
                        .partition(|waiter| waiter.seen >= generation);
                shared.waiters = waiting;
                let mut pending: Vec<_> =
                    heard.into_iter().map(|waiter| (waiter.tx, answer.clone())).collect();
                // A waiter behind this generation still needs the held change.
                if let Some(held) = shared.held.take() {
                    let caught = watch_answer(held, generation);
                    let (due, waiting): (Vec<Waiter>, Vec<Waiter>) =
                        std::mem::take(&mut shared.waiters)
                            .into_iter()
                            .partition(|waiter| waiter.seen < generation);
                    shared.waiters = waiting;
                    pending.extend(due.into_iter().map(|waiter| (waiter.tx, caught.clone())));
                }
                return pending;
            }
            Ok(watch.kind)
        },
        Err(error) => Err(error),
    };
    shared.generation = shared.generation.wrapping_add(1);
    let generation = shared.generation;
    shared.held = Some(kind.clone());
    let answer = watch_answer(kind, generation);
    shared.waiters.drain(..).map(|waiter| (waiter.tx, answer.clone())).collect()
}

fn watch_answer(kind: Result<WatchKind, TransportError>, generation: u64) -> Answer {
    kind.map(|kind| Watch { kind, generation }).map_err(|error| WatchError { error, generation })
}

/// Resident-first transport for `wsl::run_batch`. `None` = helper
/// unavailable before anything was sent (fall back to a one-shot spawn);
/// `Some(Err)` = sent but unanswered, which must not be retried;
/// `Some(Ok)` = script stdout, one-shot-compatible.
pub fn try_run(
    distro: &str,
    script: &str,
    args: &[&str],
) -> Option<Result<Vec<u8>, crate::wsl::BatchError>> {
    let client = client(distro)?;
    match client.run(script, args) {
        Ok((exit, stdout)) => {
            // Mirror one-shot semantics: guarded scripts always emit their
            // sections, so hard failure with silence means the script
            // itself refused.
            if exit != 0 && stdout.is_empty() {
                Some(Err(crate::wsl::BatchError::HelperExit(exit)))
            } else {
                Some(Ok(stdout))
            }
        },
        Err(TransportError::NotWritten(e)) => {
            log::debug!("wsl helper ({distro}): {e}; falling back to one-shot spawns");
            None
        },
        Err(e @ TransportError::NoReply(_)) => Some(Err(e.into())),
    }
}

/// Where the helper's hello found `program`, one of [`HELLO_TOOLS`].
pub fn capability(distro: &str, program: &str) -> Option<String> {
    client(distro)?.capabilities()?.path(program).map(str::to_string)
}

/// The directory `var` names in the helper's environment, or `$HOME/<folder>`
/// when it is unset or empty, as a Linux path. This is how a harness such as
/// Claude Code finds its state directory. A one-shot `wsl.exe` answers while
/// the helper is not up. `None` when neither did, so the caller asks again
/// later.
pub fn dir_from_env(
    distro: &str,
    var: &str,
    folder: &str,
    blocking: &crate::jobs::Blocking,
) -> Option<String> {
    const SCRIPT: &str = r#"d=$(printenv "$1"); printf %s "${d:-$HOME/$2}""#;
    let out = crate::wsl::run_batch(distro, SCRIPT, &[var, folder], blocking)
        .inspect_err(|e| log::debug!("wsl {distro}: could not look up {folder}: {e}"))
        .ok()?;
    let dir = String::from_utf8_lossy(&out).into_owned();
    dir.starts_with('/').then_some(dir)
}

/// Identity of a shimmed WSL session for the foreground probe.
#[derive(Debug, Clone)]
pub struct WslProbe {
    pub distro: String,
    pub key: String,
}

/// The program that holds a shimmed WSL session's tty, as the helper's
/// `PROBE` reads it from the distro's `/proc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WslForeground {
    /// The pid inside the distro.
    pub pid: u32,
    /// The command line, or the `comm` alone when the helper could not read
    /// it.
    pub argv: Vec<String>,
    /// The program's working directory, spelled as a Linux path. `None` when
    /// the helper could not read it.
    pub cwd: Option<String>,
}

/// A `PROBE` answer, `<pid>\t<comm>\t<cwd>\0<cmdline>`, or `None` for the
/// empty answer of an idle shell. A path holds no NUL, so the first one ends
/// the directory, and `cmdline` is `/proc/<pid>/cmdline` as it stands.
fn parse_probe(payload: &[u8]) -> Option<WslForeground> {
    let text = String::from_utf8_lossy(payload);
    let (head, cmdline) = text.split_once('\0').unwrap_or((&text, ""));
    let mut fields = head.splitn(3, '\t');
    let pid = fields.next()?.parse().ok()?;
    let comm = fields.next()?.trim();
    let cwd = fields.next().filter(|cwd| !cwd.is_empty()).map(str::to_string);
    let mut argv: Vec<String> =
        cmdline.strip_suffix('\0').unwrap_or(cmdline).split('\0').map(str::to_string).collect();
    if argv.iter().all(String::is_empty) {
        argv = vec![comm.to_string()];
    }
    (!comm.is_empty()).then_some(WslForeground { pid, argv, cwd })
}

const PROBE_POLL_INTERVAL: Duration = Duration::from_secs(1);

type ProbeCache = Mutex<HashMap<(String, String), Option<WslForeground>>>;

/// Last-known foreground program per registered `(distro, probe key)`.
/// Written only by the poller thread (and tests); read from the UI thread.
fn probe_cache() -> &'static ProbeCache {
    static CACHE: OnceLock<ProbeCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// A probe key unique across alacritree instances. The pidfile dir inside
/// each distro is shared, so the Windows pid namespaces the per-instance
/// counter.
pub fn new_probe_key() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

pub fn register_probe(distro: &str, key: &str) {
    lock(probe_cache()).insert((distro.to_string(), key.to_string()), None);
    ensure_poller();
}

pub fn unregister_probe(distro: &str, key: &str) {
    lock(probe_cache()).remove(&(distro.to_string(), key.to_string()));
}

/// Cached foreground program of a shimmed WSL session. It never blocks and
/// never touches the pipe, so it is safe on the UI thread. `None` means
/// unknown: helper down, key unregistered, or an idle shell at the last
/// poll. Callers must treat unknown as "no TUI".
pub fn foreground(distro: &str, key: &str) -> Option<WslForeground> {
    lock(probe_cache()).get(&(distro.to_string(), key.to_string()))?.clone()
}

/// Stand in for the poller's answer about a session.
#[cfg(any(test, feature = "test-support"))]
pub fn set_cached_foreground(distro: &str, key: &str, program: Option<WslForeground>) {
    lock(probe_cache()).insert((distro.to_string(), key.to_string()), program);
}

/// One process-wide poller refreshes every registered key at the agent
/// cadence. Requests leave this thread, so a slow helper delays freshness,
/// never the UI. Polling a distro also (re)spawns its helper through
/// `client()`, so an open WSL session keeps nudging a cooled-down helper
/// back up. The key list is snapshotted before any pipe I/O so the cache
/// lock is never held across a request.
fn ensure_poller() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let spawned =
            std::thread::Builder::new().name("wsl-helper-probe".to_string()).spawn(|| {
                loop {
                    std::thread::sleep(PROBE_POLL_INTERVAL);
                    let keys: Vec<(String, String)> = lock(probe_cache()).keys().cloned().collect();
                    for entry in keys {
                        // Only a definitive reply overwrites the cache. A missing
                        // client (helper down or in respawn cooldown) or a transport
                        // error means "unknown", not "no TUI". Clobbering to None
                        // there would disable passthrough for a still-running TUI
                        // until the next successful probe. Still call client() every
                        // tick so a cooled-down helper keeps getting nudged back up.
                        let Some(client) = client(&entry.0) else { continue };
                        let program = match client.probe(&entry.1) {
                            Ok(program) => program,
                            Err(_) => continue,
                        };
                        if let Some(slot) = lock(probe_cache()).get_mut(&entry) {
                            *slot = program;
                        }
                    }
                }
            });
        if let Err(e) = spawned {
            log::warn!("wsl probe poller failed to start: {e}");
        }
    });
}

/// One cell in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSize {
    pub width: u16,
    pub height: u16,
}

const CELL_SIZE_RETRY: Duration = Duration::from_millis(250);

type CellSizes = (Mutex<HashMap<(String, String), (CellSize, u64)>>, std::sync::Condvar);

/// The newest cell size per `(distro, probe key)` not yet handed to a
/// helper, with the sequence number that orders it among the watchers the
/// helper starts.
fn cell_sizes() -> &'static CellSizes {
    static SIZES: OnceLock<CellSizes> = OnceLock::new();
    SIZES.get_or_init(Default::default)
}

/// Keep the tty of the shimmed session under `key` reporting its pixel size
/// for cells of `size`, through [`PIXEL_SIZE_SCRIPT`]. It never blocks: a
/// writer thread sends the newest size per session, and holds it while the
/// helper is down for as long as the session's probe is registered.
pub fn set_cell_size(distro: &str, key: &str, size: CellSize) {
    if !enabled() || !cfg!(windows) {
        return;
    }
    static SEQUENCE: AtomicU64 = AtomicU64::new(1);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let (sizes, queued) = cell_sizes();
    lock(sizes).insert((distro.to_string(), key.to_string()), (size, sequence));
    queued.notify_one();
    ensure_cell_size_writer();
}

fn ensure_cell_size_writer() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let spawned =
            std::thread::Builder::new().name("wsl-helper-cell-size".to_string()).spawn(|| {
                let (sizes, queued) = cell_sizes();
                loop {
                    let batch: Vec<_> = {
                        let mut pending = lock(sizes);
                        while pending.is_empty() {
                            pending = queued.wait(pending).unwrap_or_else(PoisonError::into_inner);
                        }
                        pending.drain().collect()
                    };
                    let mut waiting = false;
                    for ((distro, key), (size, sequence)) in batch {
                        if let Some(client) = client(&distro) {
                            let args = [sequence, size.width.into(), size.height.into()]
                                .map(|n: u64| n.to_string());
                            let [sequence, width, height] = &args;
                            if let Err(e) =
                                client.run(PIXEL_SIZE_SCRIPT, &[&key, sequence, width, height])
                            {
                                log::debug!("wsl cell size for {key} not sent: {e}");
                            }
                        } else if lock(probe_cache()).contains_key(&(distro.clone(), key.clone())) {
                            lock(sizes).entry((distro, key)).or_insert((size, sequence));
                            waiting = true;
                        }
                    }
                    if waiting {
                        std::thread::sleep(CELL_SIZE_RETRY);
                    }
                }
            });
        if let Err(e) = spawned {
            log::warn!("wsl cell size writer failed to start: {e}");
        }
    });
}

#[cfg(test)]
// Fixtures drive real processes and wait on them; no frame is pending.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_dir_is_the_cd_flag_of_a_wsl_argv() {
        let argv = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();

        assert_eq!(launch_dir(&argv(&["-d", "d", "--cd", "~", "--exec", "sh"])), Some("~".into()));
        assert_eq!(launch_dir(&argv(&["-d", "d"])), None);
        assert_eq!(launch_dir(&argv(&["--exec", "sh", "--cd", "/x"])), None);
    }

    /// One end of a pipe pair standing in for the helper's stdio.
    struct FakePipe {
        rx: mpsc::Receiver<Vec<u8>>,
        buf: std::collections::VecDeque<u8>,
    }

    impl Read for FakePipe {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            while self.buf.is_empty() {
                // A disconnected sender is the far end closing its pipe,
                // which `read_loop` reads as EOF exactly as it would from a
                // real one.
                let Ok(chunk) = self.rx.recv() else { return Ok(0) };
                self.buf.extend(chunk);
            }
            let n = out.len().min(self.buf.len());
            for slot in out.iter_mut().take(n) {
                *slot = self.buf.pop_front().expect("checked above");
            }
            Ok(n)
        }
    }

    struct FakeSink(mpsc::Sender<Vec<u8>>);

    impl Write for FakeSink {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            let _ = self.0.send(data.to_vec());
            Ok(data.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A client wired to a fake helper, plus the two ends the test drives it
    /// from: `to_client` writes what the helper says, `from_client` reads
    /// what the client sent.
    struct FakeHelper {
        to_client: mpsc::Sender<Vec<u8>>,
        from_client: mpsc::Receiver<Vec<u8>>,
    }

    impl FakeHelper {
        /// A helper that says hello and then never speaks again.
        fn silent() -> (Arc<HelperClient>, FakeHelper) {
            Self::with_timing(Timing::DEFAULT)
        }

        /// The next line the client wrote, waiting for it.
        fn read_line(&mut self) -> String {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut line = Vec::new();
            while Instant::now() < deadline {
                if let Ok(chunk) = self.from_client.try_recv() {
                    line.extend(chunk);
                    if line.contains(&b'\n') {
                        return String::from_utf8_lossy(&line).into_owned();
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            String::from_utf8_lossy(&line).into_owned()
        }

        /// One frame back, the way the helper's writer frames an answer.
        fn answer(&self, id: &str, payload: &[u8]) {
            let mut frame = format!("{id}\t0\t{}\n", payload.len()).into_bytes();
            frame.extend_from_slice(payload);
            self.to_client.send(frame).expect("the client is still reading");
        }

        fn with_timing(timing: Timing) -> (Arc<HelperClient>, FakeHelper) {
            let (to_client, client_reads) = mpsc::channel();
            let (client_writes, from_client) = mpsc::channel();
            to_client.send(empty_hello().into_bytes()).expect("client not started yet");
            let client = HelperClient::over(
                "fake",
                Box::new(FakePipe { rx: client_reads, buf: Default::default() }),
                Box::new(FakeSink(client_writes)),
                timing,
            );
            let ready_by = Instant::now() + Duration::from_secs(5);
            while !client.is_ready() {
                assert!(Instant::now() < ready_by, "fake hello was never parsed");
                std::thread::sleep(Duration::from_millis(5));
            }
            (client, FakeHelper { to_client, from_client })
        }
    }

    /// A login profile that blocks keeps the helper from ever saying hello.
    /// `client` gives up on it, so the cooldown can start another.
    #[cfg(windows)]
    #[test]
    fn a_helper_that_never_says_hello_is_given_up_on() {
        let (_to_client, rx) = mpsc::channel();
        let (client_writes, _from_client) = mpsc::channel();
        let pipe = FakePipe { rx, buf: Default::default() };
        let timing = Timing { hello_limit: Duration::ZERO, ..Timing::DEFAULT };
        let hung = HelperClient::over(
            "never-hello",
            Box::new(pipe),
            Box::new(FakeSink(client_writes)),
            timing,
        );
        lock(registry()).insert("never-hello".into(), Slot::Live(hung.clone()));

        assert!(client("never-hello").is_none());

        assert!(hung.is_down());
        assert!(matches!(lock(registry()).get("never-hello"), Some(Slot::Cooldown(_))));
    }

    /// A cold distro boot takes a while, and the helper it is starting stays.
    #[cfg(windows)]
    #[test]
    fn a_helper_still_inside_its_hello_limit_is_kept() {
        let (_to_client, rx) = mpsc::channel();
        let (client_writes, _from_client) = mpsc::channel();
        let pipe = FakePipe { rx, buf: Default::default() };
        let starting = HelperClient::over(
            "slow-hello",
            Box::new(pipe),
            Box::new(FakeSink(client_writes)),
            Timing::DEFAULT,
        );
        lock(registry()).insert("slow-hello".into(), Slot::Live(starting.clone()));

        assert!(client("slow-hello").is_none());

        assert!(!starting.is_down());
    }

    #[test]
    fn run_request_encodes_base64_fields() {
        let line = encode_run(7, r#"printf %s "$1""#, &["hello"]);
        assert_eq!(line, "7\tRUN\tcHJpbnRmICVzICIkMSI=\taGVsbG8=\n");
    }

    #[test]
    fn empty_arg_encodes_as_dash() {
        // Tab is IFS whitespace in sh, so an empty field would be collapsed
        // away by the dispatcher's field splitting.
        let line = encode_run(1, "s", &["", "x"]);
        assert_eq!(line, "1\tRUN\tcw==\t-\teA==\n");
    }

    #[test]
    fn probe_request_is_plain() {
        assert_eq!(encode_probe(3, "1234-7"), "3\tPROBE\t1234-7\n");
    }

    #[test]
    fn watch_request_encodes_the_path() {
        assert_eq!(encode_watch(4, "/home/me/.task"), "4\tWATCH\tL2hvbWUvbWUvLnRhc2s=\n");
        assert_eq!(encode_watch(4, ""), "4\tWATCH\t-\n");
    }

    /// A watch returns a receiver at once. Its answer arrives on that
    /// receiver from the watch thread, and the caller never waits inside
    /// the call, so no pool worker is held for the hour the helper may take.
    #[test]
    fn a_watch_returns_before_the_helper_answers() {
        let _watch = watch_tests();
        let (client, mut helper) = FakeHelper::silent();
        *watch_override().lock().unwrap_or_else(PoisonError::into_inner) = Some(client);
        reset_watches();
        let started = Instant::now();
        let opened = watch("pool", "/r", 0).expect("the helper is up").1;
        assert!(
            started.elapsed() < Duration::from_millis(200),
            "watch blocked until the helper answered"
        );
        let sent = helper.read_line();
        let id = sent.split('\t').next().expect("a request id").trim().to_string();
        assert!(sent.contains("\tWATCH\t"), "no watch was sent: {sent:?}");
        assert!(opened.try_recv().is_err(), "the watch answered before the helper did");
        helper.answer(&id, b"changed");
        let deadline = Instant::now() + Duration::from_secs(2);
        let answer = loop {
            if let Ok(answer) = opened.try_recv() {
                break answer;
            }
            assert!(Instant::now() < deadline, "the watch thread never delivered the answer");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(
            matches!(answer, Ok(Watch { kind: WatchKind::Changed, .. })),
            "the watch answered {answer:?}"
        );
        *watch_override().lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// A write the helper refuses is a typed I/O error, and both callers of
    /// the one watch hold that same error.
    #[test]
    fn a_refused_write_keeps_its_io_source_across_the_fan_out() {
        use std::error::Error;
        let client = refusing_client();
        let _watch = watch_tests();
        set_watch_client(Some(client));
        reset_watches();
        let one = watch("refused", "/r", 0).expect("the helper is up").1;
        let deadline = Instant::now() + Duration::from_secs(2);
        let first = loop {
            if let Ok(answer) = one.try_recv() {
                break answer;
            }
            assert!(Instant::now() < deadline, "the refused write never answered");
            std::thread::sleep(Duration::from_millis(5));
        };
        let two = watch("refused", "/r", 0).expect("the helper is up").1;
        let second = two.try_recv().expect("a late caller missed the refused write");
        let Err(WatchError { error: TransportError::NotWritten(first), .. }) = first else {
            panic!("a caller did not get the typed write error");
        };
        let Err(WatchError { error: TransportError::NotWritten(second), .. }) = second else {
            panic!("a late caller did not get the typed write error");
        };
        assert!(first.to_string().contains("refused"), "first: {first}; second: {second}");
        assert!(
            Arc::ptr_eq(&first, &second) || second.source().is_some(),
            "the late caller holds neither the same error nor its source: {second}"
        );
        set_watch_client(None);
    }

    /// Two callers of one directory share the watch already open. The helper
    /// sees one `WATCH`, and both callers hear the one answer.
    #[test]
    fn two_callers_of_one_replica_share_one_watch() {
        let _watch = watch_tests();
        let (client, mut helper) = FakeHelper::silent();
        *watch_override().lock().unwrap_or_else(PoisonError::into_inner) = Some(client);
        reset_watches();
        let one = watch("share", "/r", 0).expect("the helper is up").1;
        let sent = helper.read_line();
        assert!(sent.contains("\tWATCH\t"), "the first caller sent no watch: {sent:?}");
        let two = watch("share", "/r", 0).expect("the helper is up").1;
        std::thread::sleep(Duration::from_millis(50));
        assert!(helper.from_client.try_recv().is_err(), "the second caller sent its own watch");
        let id = sent.split('\t').next().expect("a request id").trim();
        helper.answer(id, b"changed");
        let deadline = Instant::now() + Duration::from_secs(2);
        let heard = loop {
            match (one.try_recv(), two.try_recv()) {
                (Ok(first), Ok(second)) => break (first, second),
                _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                _ => panic!("the shared answer never reached both callers"),
            }
        };
        assert!(
            matches!(
                heard,
                (
                    Ok(Watch { kind: WatchKind::Changed, .. }),
                    Ok(Watch { kind: WatchKind::Changed, .. })
                )
            ),
            "the shared answer was {heard:?}"
        );
        *watch_override().lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The next line the client wrote, or nothing when it wrote none.
    fn try_read_line(from_client: &mpsc::Receiver<Vec<u8>>) -> Option<String> {
        let mut line = Vec::new();
        let deadline = Instant::now() + Duration::from_millis(150);
        while Instant::now() < deadline {
            if let Ok(chunk) = from_client.try_recv() {
                line.extend(chunk);
                if line.contains(&b'\n') {
                    return Some(String::from_utf8_lossy(&line).into_owned());
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    /// The answer on `rx`, waiting until the watch thread delivers it.
    fn await_watch(rx: &mpsc::Receiver<Result<Watch, WatchError>>) -> Result<Watch, WatchError> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Ok(answer) = rx.try_recv() {
                return answer;
            }
            assert!(Instant::now() < deadline, "the watch never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Two tabs on one replica each reload once per change. A second change
    /// is a second reload for each, and neither hears the first again.
    #[test]
    fn two_tabs_each_reload_once_per_change() {
        let (client, mut helper) = FakeHelper::silent();
        let _watch = watch_tests();
        set_watch_client(Some(client));
        reset_watches();
        let first = watch("gen", "/r", 0).expect("the helper is up");
        let second = watch("gen", "/r", 0).expect("the helper is up");
        let sent = helper.read_line();
        assert!(sent.contains("\tWATCH\t"), "the first caller sent no watch: {sent:?}");
        let id = sent.split('\t').next().expect("a request id").trim().to_string();
        helper.answer(&id, b"changed");
        let (Ok(one), Ok(two)) = (await_watch(&first.1), await_watch(&second.1)) else {
            panic!("a tab missed the change");
        };
        assert_eq!(one.generation, two.generation, "the tabs heard different changes");
        assert!(one.generation > 0, "a change kept generation 0");
        let seen = one.generation;
        let first = watch("gen", "/r", seen).expect("the helper is up");
        let second = watch("gen", "/r", seen).expect("the helper is up");
        let resent = try_read_line(&helper.from_client);
        assert!(resent.is_some(), "a tab that already heard the change sent no new watch");
        assert!(
            try_read_line(&helper.from_client).is_none(),
            "the second tab opened its own watch"
        );
        assert!(first.1.try_recv().is_err(), "the first tab heard the change it already had");
        assert!(second.1.try_recv().is_err(), "the second tab heard the change it already had");
        let id = resent
            .expect("checked above")
            .split('\t')
            .next()
            .expect("a request id")
            .trim()
            .to_string();
        helper.answer(&id, b"changed");
        let (Ok(again), Ok(other)) = (await_watch(&first.1), await_watch(&second.1)) else {
            panic!("a tab missed the second change");
        };
        assert!(again.generation > seen, "the second change kept the first generation");
        assert_eq!(again.generation, other.generation);
        set_watch_client(None);
    }

    /// A tab that subscribes after a change gets that change at once, and
    /// sends no watch of its own.
    #[test]
    fn a_tab_that_subscribes_after_a_change_gets_it_at_once() {
        let (client, mut helper) = FakeHelper::silent();
        let _watch = watch_tests();
        set_watch_client(Some(client));
        reset_watches();
        let open = watch("late", "/r", 0).expect("the helper is up");
        let sent = helper.read_line();
        let id = sent.split('\t').next().expect("a request id").trim().to_string();
        helper.answer(&id, b"changed");
        let Ok(heard) = await_watch(&open.1) else { panic!("the open tab missed the change") };
        let late = watch("late", "/r", 0).expect("the helper is up");
        let Ok(caught) = late.1.try_recv().expect("a late tab waited for the change it missed")
        else {
            panic!("a late tab got an error");
        };
        assert_eq!(caught.generation, heard.generation, "the late tab heard a different change");
        assert!(
            try_read_line(&helper.from_client).is_none(),
            "a late tab sent a watch for a change already held"
        );
        set_watch_client(None);
    }

    /// Two late tabs subscribe during one open watch. Each hears the held
    /// change, and a quiet reply leaves neither waiting with no watch.
    #[test]
    fn a_second_late_tab_hears_the_held_change() {
        let (client, mut helper) = FakeHelper::silent();
        let _watch = watch_tests();
        set_watch_client(Some(client));
        reset_watches();
        let open = watch("twice", "/r", 0).expect("the helper is up");
        let sent = helper.read_line();
        let id = sent.split('\t').next().expect("a request id").trim().to_string();
        helper.answer(&id, b"changed");
        let Ok(heard) = await_watch(&open.1) else { panic!("the open tab missed the change") };
        let rearmed = watch("twice", "/r", heard.generation).expect("the helper is up");
        let resent = try_read_line(&helper.from_client).expect("a re-arm sent no watch");
        let first = watch("twice", "/r", 0).expect("the helper is up");
        let Ok(caught) = first.1.try_recv().expect("the first late tab waited") else {
            panic!("the first late tab got an error");
        };
        assert_eq!(caught.generation, heard.generation);
        let second = watch("twice", "/r", 0).expect("the helper is up");
        let Ok(also) = second.1.try_recv().expect("the second late tab waited") else {
            panic!("the second late tab got an error");
        };
        assert_eq!(
            also.generation, heard.generation,
            "the second late tab heard a different change"
        );
        drop(open);
        drop(rearmed);
        drop(first);
        let quiet_id = resent.split('\t').next().expect("a request id").trim().to_string();
        helper.answer(&quiet_id, b"same");
        let deadline = Instant::now() + Duration::from_secs(2);
        while watch_state("twice", "/r").is_some_and(|state| state.0) {
            assert!(Instant::now() < deadline, "the quiet watch never finished");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            second.1.try_recv().is_err(),
            "the second late tab heard the quiet reply as a new change"
        );
        let again = watch("twice", "/r", heard.generation).expect("the helper is up");
        assert!(
            try_read_line(&helper.from_client).is_some(),
            "a re-arm after the quiet reply sent no watch"
        );
        assert!(again.1.try_recv().is_err(), "the re-arm heard a change before the write");
        set_watch_client(None);
    }

    /// A tab that re-arms with the generation it just heard waits for the
    /// next change. The held answer is not handed out again.
    #[test]
    fn a_tab_that_rearms_after_its_answer_waits_for_the_next_change() {
        let (client, mut helper) = FakeHelper::silent();
        let _watch = watch_tests();
        set_watch_client(Some(client));
        reset_watches();
        let open = watch("rearm", "/r", 0).expect("the helper is up");
        let sent = helper.read_line();
        let id = sent.split('\t').next().expect("a request id").trim().to_string();
        helper.answer(&id, b"changed");
        let Ok(heard) = await_watch(&open.1) else { panic!("the open tab missed the change") };
        let again = watch("rearm", "/r", heard.generation).expect("the helper is up");
        assert!(try_read_line(&helper.from_client).is_some(), "a re-armed tab sent no watch");
        assert!(again.1.try_recv().is_err(), "a re-armed tab heard the change it already had");
        set_watch_client(None);
    }

    /// A re-arm after a quiet answer keeps the watch a fresh tab opened.
    #[test]
    fn a_rearm_after_a_quiet_answer_keeps_the_watch_a_fresh_tab_opened() {
        let (client, mut helper) = FakeHelper::silent();
        let _watch = watch_tests();
        set_watch_client(Some(client));
        reset_watches();
        let open = watch("race", "/r", 0).expect("the helper is up");
        let sent = helper.read_line();
        let id = sent.split('\t').next().expect("a request id").trim().to_string();
        helper.answer(&id, b"changed");
        let Ok(heard) = await_watch(&open.1) else { panic!("the open tab missed the change") };
        assert!(heard.generation > 0, "a change kept generation 0");
        let quiet = watch("race", "/r", heard.generation).expect("the helper is up");
        let quiet_sent = try_read_line(&helper.from_client).expect("a re-arm sent no watch");
        let quiet_id = quiet_sent.split('\t').next().expect("a request id").trim().to_string();
        // The fresh tab arms while the quiet watch is still the open one.
        assert_eq!(watch_state("race", "/r"), Some((true, heard.generation)));
        let fresh = watch("race", "/r", 0).expect("the helper is up");
        assert!(
            try_read_line(&helper.from_client).is_none(),
            "a fresh tab opened a watch while one was already open"
        );
        helper.answer(&quiet_id, b"same");
        let Ok(quiet_heard) = await_watch(&quiet.1) else {
            panic!("the quiet watch never answered")
        };
        assert_eq!(quiet_heard.kind, WatchKind::Quiet);
        assert_eq!(quiet_heard.generation, heard.generation, "a quiet answer counted as a change");
        let Ok(caught) = fresh.1.try_recv().expect("a fresh tab missed the change it already has")
        else {
            panic!("a fresh tab got an error");
        };
        assert_eq!(caught.generation, heard.generation, "a fresh tab heard a different change");
        assert!(
            try_read_line(&helper.from_client).is_none(),
            "a fresh tab that already has the change opened a watch"
        );
        // Both tabs now name generation 1 and re-arm. One watch stays open.
        let fresh_again = watch("race", "/r", caught.generation).expect("the helper is up");
        let rearmed = watch("race", "/r", heard.generation).expect("the helper is up");
        let resent = try_read_line(&helper.from_client).expect("the re-arm sent no watch");
        assert!(
            try_read_line(&helper.from_client).is_none(),
            "the tab that heard the quiet answer opened a second watch"
        );
        assert!(fresh_again.1.try_recv().is_err(), "the fresh tab heard a change before the write");
        assert!(rearmed.1.try_recv().is_err(), "the re-armed tab heard a change before the write");
        let write_id = resent.split('\t').next().expect("a request id").trim().to_string();
        helper.answer(&write_id, b"changed");
        let (Ok(fresh_heard), Ok(rearm_heard)) =
            (await_watch(&fresh_again.1), await_watch(&rearmed.1))
        else {
            panic!("a tab missed the write");
        };
        assert_eq!(
            fresh_heard.generation, rearm_heard.generation,
            "the tabs heard different writes"
        );
        assert!(fresh_heard.generation > heard.generation, "the write kept the earlier generation");
        assert!(fresh_again.1.try_recv().is_err(), "the fresh tab heard the write twice");
        assert!(rearmed.1.try_recv().is_err(), "the re-armed tab heard the write twice");
        assert!(try_read_line(&helper.from_client).is_none(), "the write answered a second watch");
        set_watch_client(None);
    }

    /// A quiet wait is not a change. The generation stays, and the next
    /// request starts a new watch instead of hearing the quiet one again.
    #[test]
    fn a_quiet_watch_keeps_the_generation_and_starts_again() {
        let (client, mut helper) = FakeHelper::silent();
        let _watch = watch_tests();
        set_watch_client(Some(client));
        reset_watches();
        let open = watch("quiet", "", 0).expect("the helper is up");
        let sent = helper.read_line();
        assert!(sent.contains("\tWATCH\t"), "a blank path sent no watch: {sent:?}");
        let id = sent.split('\t').next().expect("a request id").trim().to_string();
        helper.answer(&id, b"same bounded");
        let Ok(heard) = await_watch(&open.1) else { panic!("the quiet watch never answered") };
        assert_eq!(heard.kind, WatchKind::Quiet);
        assert_eq!(heard.generation, 0, "a quiet wait counted as a change");
        let again = watch("quiet", "  ", 0).expect("the helper is up");
        assert!(again.1.try_recv().is_err(), "a quiet answer was handed out again");
        assert!(try_read_line(&helper.from_client).is_some(), "a quiet replica sent no new watch");
        set_watch_client(None);
    }

    /// A missing directory is a change. A tab that already heard it waits;
    /// one that has not heard it gets it at once.
    #[test]
    fn a_missing_replica_is_a_change_heard_once() {
        let (client, mut helper) = FakeHelper::silent();
        let _watch = watch_tests();
        set_watch_client(Some(client));
        reset_watches();
        let open = watch("gone", "/missing", 0).expect("the helper is up");
        let sent = helper.read_line();
        let id = sent.split('\t').next().expect("a request id").trim().to_string();
        helper.answer(&id, b"missing");
        let Ok(heard) = await_watch(&open.1) else { panic!("the missing watch never answered") };
        assert_eq!(heard.kind, WatchKind::Missing);
        let late = watch("gone", "/missing", 0).expect("the helper is up");
        let Ok(caught) = late.1.try_recv().expect("a late tab missed the missing replica") else {
            panic!("a late tab got an error");
        };
        assert_eq!(caught.generation, heard.generation);
        let again = watch("gone", "/missing", heard.generation).expect("the helper is up");
        assert!(again.1.try_recv().is_err(), "a tab heard the missing replica twice");
        assert!(try_read_line(&helper.from_client).is_some(), "a re-arm sent no watch");
        set_watch_client(None);
    }

    /// A refused write is heard once. The caller that takes it names that
    /// failure, so a later arm waits for a new watch instead of taking the
    /// same error. A caller that never heard it still gets it at once.
    #[test]
    fn a_failed_watch_is_heard_once_and_a_rearm_sends_a_watch() {
        let client = refusing_client();
        let _watch = watch_tests();
        set_watch_client(Some(client.clone()));
        reset_watches();
        let open = watch("err", "/r", 0).expect("the helper is up");
        let Err(WatchError { generation: heard, error }) = await_watch(&open.1) else {
            panic!("the refused write did not answer");
        };
        assert!(matches!(error, TransportError::NotWritten(_)), "heard {error}");
        assert!(heard > 0, "a failure kept generation 0");
        let late = watch("err", "/r", 0).expect("the helper is up");
        assert!(
            matches!(
                late.1.try_recv(),
                Ok(Err(WatchError { generation, .. })) if generation == heard
            ),
            "a tab that missed the failure did not hear it"
        );
        let sent = client.watches_sent.load(Ordering::Relaxed);
        let (back, helper) = FakeHelper::silent();
        set_watch_client(Some(back));
        let rearmed = watch("err", "/r", heard).expect("the helper is back");
        assert!(rearmed.1.try_recv().is_err(), "a re-arm took the failure it already heard");
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut sent_watch = client.watches_sent.load(Ordering::Relaxed) > sent;
        while !sent_watch && try_read_line(&helper.from_client).is_none() {
            assert!(Instant::now() < deadline, "a re-arm after the helper is back sent no watch");
            std::thread::sleep(Duration::from_millis(5));
            sent_watch = client.watches_sent.load(Ordering::Relaxed) > sent;
        }
        assert!(rearmed.1.try_recv().is_err(), "the new watch answered before the helper did");
        set_watch_client(None);
        reset_watches();
    }

    #[test]
    fn parses_hello_with_missing_tools() {
        // git and runtime dir present, every other tool absent.
        let line =
            "hello\t5\tL3Vzci9iaW4vZ2l0\t\t\t\t\t\t\t\t\tL3J1bi91c2VyLzEwMDAvYWxhY3JpdHJlZQ==\n";
        let caps = parse_hello(line).unwrap();
        assert_eq!(caps.path("git"), Some("/usr/bin/git"));
        assert_eq!(caps.path("delta"), None);
        assert_eq!(caps.path("tuicr"), None);
        assert_eq!(caps.path("not-a-tool"), None);
        assert_eq!(caps.runtime_dir, "/run/user/1000/alacritree");
    }

    #[test]
    fn rejects_unknown_hello_version() {
        assert!(parse_hello("hello\t4\t\t\t\t\t\t\t\n").is_none());
        assert!(parse_hello("goodbye\t5\t\t\t\t\t\t\t\n").is_none());
        assert!(parse_hello("hello\t5\t\t\t\t\n").is_none());
    }

    #[test]
    fn hello_with_empty_trailing_field_still_parses() {
        let caps = parse_hello(&empty_hello()).expect("empty fields are valid");
        assert_eq!(caps.path("git"), None);
        assert_eq!(caps.runtime_dir, "");
    }

    /// The script's probe list and the parser's field list are two spellings
    /// of one order; a tool added to one and not the other shifts every path
    /// after it onto the wrong name.
    #[test]
    fn the_hello_probes_every_tool_it_reports_in_order() {
        let probes: Vec<String> =
            HELLO_TOOLS.iter().map(|p| format!("command -v {p} || echo")).collect();
        assert!(HELPER_SCRIPT.contains(&format!("-lc '{}'", probes.join("; "))));
        assert!(HELPER_SCRIPT.contains(&format!("[ \"$i\" -le {} ]", HELLO_TOOLS.len())));
    }

    #[test]
    fn reassembles_frames_across_split_reads() {
        let mut stream = Vec::new();
        stream.extend_from_slice(b"4\t0\t5\nhello");
        stream.extend_from_slice(b"9\t1\t0\n");
        let mut reader = FrameReader::default();
        let mut frames = Vec::new();
        // Byte-at-a-time is the worst case a pipe can deliver.
        for byte in stream {
            frames.extend(reader.push(&[byte]).unwrap());
        }
        assert_eq!(frames, vec![Frame { id: 4, exit: 0, payload: b"hello".to_vec() }, Frame {
            id: 9,
            exit: 1,
            payload: Vec::new()
        },]);
    }

    #[test]
    fn the_helper_script_reclaims_a_dead_predecessors_directory() {
        // The temp dir has to be named by dispatcher pid, or a start cannot tell
        // a dead predecessor's directory from a live sibling's.
        assert!(HELPER_SCRIPT.contains("t=$rt/helper-$$"));
        assert!(!HELPER_SCRIPT.contains("mktemp -d"));

        // Liveness comes from /proc, checked before anything is removed, and the
        // stale FIFO is opened before the directory goes, so a job subshell
        // parked in open(O_WRONLY) is released rather than orphaned.
        let sweep =
            HELPER_SCRIPT.split_once("for d in \"$rt\"/helper-*").expect("the startup sweep").1;
        let body = sweep.split_once("done\n").expect("the sweep body").0;
        let live = body.find("[ -d \"/proc/$p\" ] && continue").expect("the liveness check");
        let fifo = body.find("exec 3<>").expect("the fifo release");
        let remove = body.find("rm -rf \"$d\"").expect("the directory removal");
        assert!(live < remove, "liveness must be checked before the directory is removed");
        assert!(fifo < remove, "the FIFO must be opened before the directory is removed");
    }

    #[test]
    fn the_hup_trap_runs_the_exit_trap_on_a_dead_relay() {
        // Measured under load (30 relay kills per configuration): closing
        // stdin before killing left 19/30 temp dirs behind, killing first
        // brought that to 16/30, and this trap is what took it to 0/30. The
        // startup sweep is only the backstop for what this line prevents.
        assert!(HELPER_SCRIPT.contains("trap 'exit' HUP"));
    }

    #[test]
    fn the_dispatcher_answers_a_ping_on_the_reserved_id() {
        // Without this arm a wedged dispatcher and a merely quiet one look
        // identical from the client's side, and the wait loop would tear
        // down every long-running job the moment it outlasted the silence
        // limit.
        assert!(HELPER_SCRIPT.contains("PING) printf '0 0\\n'"));
    }

    #[test]
    fn payload_bytes_are_binary_safe() {
        // NUL-delimited git porcelain, tabs, and newlines all pass through,
        // because the header's byte count is the only framing.
        let payload = b"a\0b\tc\nd";
        let mut stream = format!("1\t0\t{}\n", payload.len()).into_bytes();
        stream.extend_from_slice(payload);
        let frames = FrameReader::default().push(&stream).unwrap();
        assert_eq!(frames, vec![Frame { id: 1, exit: 0, payload: payload.to_vec() }]);
    }

    #[test]
    fn malformed_header_is_a_protocol_error() {
        assert!(FrameReader::default().push(b"not a header\n").is_err());
        assert!(FrameReader::default().push(b"1\t0\n").is_err());
    }

    #[test]
    fn oversized_length_field_is_a_protocol_error_not_a_panic() {
        let header = format!("1\t0\t{}\n", usize::MAX);
        assert!(FrameReader::default().push(header.as_bytes()).is_err());
    }

    use std::path::Path;

    #[test]
    fn shim_invocation_builds_expected_argv() {
        let (program, args) = shim_invocation("kali-linux", Path::new(r"C:\proj"), "1234-1");
        assert_eq!(program, "wsl.exe");
        assert_eq!(args, vec![
            "-d",
            "kali-linux",
            "--cd",
            r"C:\proj",
            "--exec",
            "sh",
            "-c",
            SHIM_SCRIPT,
            "sh",
            "1234-1",
        ]);
    }

    #[test]
    fn wraps_bare_wsl_profile_for_default_distro() {
        let (args, distro) = wrap_profile_argv("wsl.exe", &[], "1234-2").unwrap();
        assert_eq!(distro, None);
        assert_eq!(args, vec!["--exec", "sh", "-c", SHIM_SCRIPT, "sh", "1234-2"]);
    }

    #[test]
    fn wraps_distro_and_cd_flags() {
        let profile_args: Vec<String> =
            ["-d", "kali-linux", "--cd", "/home"].iter().map(|s| s.to_string()).collect();
        let (args, distro) =
            wrap_profile_argv(r"C:\Windows\System32\wsl.exe", &profile_args, "9-9").unwrap();
        assert_eq!(distro.as_deref(), Some("kali-linux"));
        assert_eq!(args, vec![
            "-d",
            "kali-linux",
            "--cd",
            "/home",
            "--exec",
            "sh",
            "-c",
            SHIM_SCRIPT,
            "sh",
            "9-9"
        ]);
    }

    #[test]
    fn refuses_unparseable_profiles() {
        let to_vec = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // A positional command, an unknown flag, or a dangling value-flag may
        // not be a plain login shell, so it is left alone and probes as
        // unknown.
        assert!(wrap_profile_argv("wsl.exe", &to_vec(&["bash"]), "k").is_none());
        assert!(wrap_profile_argv("wsl.exe", &to_vec(&["-d", "kali", "htop"]), "k").is_none());
        assert!(wrap_profile_argv("wsl.exe", &to_vec(&["--exec", "sh"]), "k").is_none());
        assert!(wrap_profile_argv("wsl.exe", &to_vec(&["-d"]), "k").is_none());
        assert!(wrap_profile_argv("pwsh.exe", &[], "k").is_none());
        assert!(wrap_profile_argv("wslhost.exe", &[], "k").is_none());
    }

    #[test]
    fn wraps_an_exec_command_around_the_probe_shim() {
        let argv: Vec<String> = ["-d", "kali-linux", "--exec", "sh", "-lc", "herdr session attach"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let wrapped = wrap_exec_argv("wsl.exe", &argv, "7-1").unwrap();
        assert_eq!(wrapped, vec![
            "-d",
            "kali-linux",
            "--exec",
            "sh",
            "-c",
            EXEC_SHIM_SCRIPT,
            "sh",
            "7-1",
            "sh",
            "-lc",
            "herdr session attach"
        ]);
    }

    #[test]
    fn refuses_an_argv_that_names_no_command() {
        let to_vec = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // A login-shell launch belongs to `wrap_profile_argv`; `--exec` with
        // nothing after it, an unknown flag, or another program is not ours.
        assert!(wrap_exec_argv("wsl.exe", &to_vec(&["-d", "kali"]), "k").is_none());
        assert!(wrap_exec_argv("wsl.exe", &to_vec(&["-d", "kali", "--exec"]), "k").is_none());
        assert!(wrap_exec_argv("wsl.exe", &to_vec(&["-e", "herdr"]), "k").is_none());
        assert!(wrap_exec_argv("wsl.exe", &to_vec(&["-d"]), "k").is_none());
        assert!(wrap_exec_argv("herdr.exe", &to_vec(&["session", "attach"]), "k").is_none());
    }

    #[test]
    fn a_probe_answer_carries_the_pid_directory_and_command_line() {
        assert_eq!(
            parse_probe(b"4242\tnode\t/home/dev/my\tproject\0node\0/opt/codex/bin/codex.js\0"),
            Some(WslForeground {
                pid: 4242,
                argv: vec!["node".into(), "/opt/codex/bin/codex.js".into()],
                cwd: Some("/home/dev/my\tproject".into()),
            })
        );
        assert_eq!(
            parse_probe(b"7\tsleep\t\0"),
            Some(WslForeground { pid: 7, argv: vec!["sleep".into()], cwd: None }),
            "a directory and a command line the helper could not read"
        );
        assert_eq!(parse_probe(b""), None, "an idle shell");
        assert_eq!(parse_probe(b"x\tsleep\t/\0sleep\0"), None);
    }

    #[test]
    fn probe_cache_lifecycle() {
        // An inert distro name: even if the poller ticks mid-test, `client()`
        // cools down on the failed spawn instead of touching a real distro.
        const D: &str = "no-such-distro";
        // An unknown key has an unknown program, which the caller treats as
        // "no TUI".
        assert_eq!(foreground(D, "test-77-1"), None);
        register_probe(D, "test-77-1");
        // Registered but not yet polled: still unknown, not a panic or a block.
        assert_eq!(foreground(D, "test-77-1"), None);
        let nvim = WslForeground { pid: 9, argv: vec!["nvim".into()], cwd: None };
        set_cached_foreground(D, "test-77-1", Some(nvim.clone()));
        assert_eq!(foreground(D, "test-77-1"), Some(nvim));
        unregister_probe(D, "test-77-1");
        assert_eq!(foreground(D, "test-77-1"), None);
    }

    #[test]
    fn probe_keys_are_pid_namespaced_and_unique() {
        let a = new_probe_key();
        let b = new_probe_key();
        assert_ne!(a, b);
        let prefix = format!("{}-", std::process::id());
        assert!(a.starts_with(&prefix), "{a} should start with {prefix}");
    }

    #[test]
    fn a_starved_slice_never_condemns_the_helper() {
        // The waiter asked for five seconds and the host handed it back twenty,
        // so the silence it measured under that is not evidence of anything.
        assert!(!wedged(
            &Timing::DEFAULT,
            Duration::from_secs(5),
            Duration::from_secs(20),
            Duration::from_secs(300),
        ));
    }

    #[test]
    fn silence_past_the_limit_in_a_punctual_slice_condemns_the_helper() {
        assert!(wedged(
            &Timing::DEFAULT,
            Duration::from_secs(5),
            Duration::from_secs(5),
            Duration::from_secs(31),
        ));
    }

    #[test]
    fn silence_inside_the_limit_is_not_evidence() {
        assert!(!wedged(
            &Timing::DEFAULT,
            Duration::from_secs(5),
            Duration::from_secs(5),
            Duration::from_secs(29),
        ));
    }

    #[test]
    fn a_test_timing_scales_the_whole_decision_down() {
        // The loop under test has to run in milliseconds, so the limit the
        // predicate reads has to come from the struct rather than a constant.
        let fast = Timing {
            slice: Duration::from_millis(50),
            silence_limit: Duration::from_millis(300),
            ..Timing::DEFAULT
        };
        assert!(wedged(
            &fast,
            Duration::from_millis(50),
            Duration::from_millis(50),
            Duration::from_millis(301)
        ));
        assert!(!wedged(
            &fast,
            Duration::from_millis(50),
            Duration::from_millis(50),
            Duration::from_millis(299)
        ));
    }

    #[test]
    fn a_punctual_slice_is_not_starved() {
        assert!(!starved(Duration::from_secs(5), Duration::from_secs(5)));
    }

    #[test]
    fn a_slice_at_exactly_twice_its_ask_is_not_starved() {
        assert!(!starved(Duration::from_secs(5), Duration::from_secs(10)));
    }

    #[test]
    fn a_slice_past_twice_its_ask_is_starved() {
        assert!(starved(
            Duration::from_secs(5),
            Duration::from_secs(10) + Duration::from_millis(1)
        ));
    }

    #[test]
    fn starved_saturates_rather_than_overflows_on_a_huge_ask() {
        assert!(!starved(Duration::MAX, Duration::from_secs(5)));
    }

    #[test]
    fn a_client_that_has_never_read_reports_its_whole_life_as_silence() {
        // The helper end is bound rather than dropped. Dropping it closes the
        // pipe, which the reader would correctly read as EOF and tear down.
        let (client, _helper) = FakeHelper::silent();
        std::thread::sleep(Duration::from_millis(20));
        // Never stamped past the hello, so the silence covers the sleep. The
        // clock only moves forward, so this bound cannot invert under load.
        assert!(client.silent_for() >= Duration::from_millis(20));

        client.stamp_bytes();
        // A stamp at any point after construction leaves less silence behind it
        // than the client has been alive, whatever the scheduler does next.
        assert!(client.silent_for() < client.started.elapsed());
    }

    #[test]
    fn a_ping_reaches_the_far_end_as_a_reserved_id_zero_line() {
        let (client, helper) = FakeHelper::silent();
        client.ping();
        let sent =
            helper.from_client.recv_timeout(Duration::from_secs(5)).expect("a ping was sent");
        assert_eq!(sent, b"0\tPING\n");
    }

    #[test]
    fn a_ping_with_nowhere_to_write_is_silently_skipped() {
        let (client, _helper) = FakeHelper::silent();
        // A torn-down client has no stdin. A ping that cannot be sent is one
        // more slice of silence, which the wait loop already handles; it must
        // not panic and must not report anything new.
        client.mark_down("test");
        client.ping();
        assert!(client.is_down());
    }

    #[test]
    fn a_helper_that_stops_answering_is_torn_down_rather_than_waited_out() {
        // Scaled down by two orders of magnitude. The decision is the same one
        // production makes, taken in a third of a second.
        let timing = Timing {
            slice: Duration::from_millis(50),
            silence_limit: Duration::from_millis(300),
            ..Timing::DEFAULT
        };
        let (client, helper) = FakeHelper::with_timing(timing);

        let started = Instant::now();
        let result = client.run("printf hi", &[]);

        assert!(
            matches!(result, Err(TransportError::NoReply(_))),
            "a silent helper answers nothing"
        );
        assert!(client.is_down(), "a silent helper must be torn down, not merely reported");
        assert!(lock(&client.pending).is_empty(), "the waiter left its channel behind");
        assert!(
            started.elapsed() < RUN_TIMEOUT,
            "gave up on the run budget rather than on silence, after {:?}",
            started.elapsed()
        );

        // The waiter asked the dispatcher to prove it was reading.
        let mut pings = 0;
        while let Ok(sent) = helper.from_client.try_recv() {
            if sent == b"0\tPING\n" {
                pings += 1;
            }
        }
        assert!(pings > 0, "no ping was ever sent");
    }

    #[test]
    fn a_slow_job_over_a_healthy_pipe_is_never_torn_down() {
        // A silence limit far longer than the test's own runtime, so a false
        // teardown here would need the reader thread starved for five seconds
        // inside a test that finishes in a fraction of one.
        let timing = Timing {
            slice: Duration::from_millis(50),
            silence_limit: Duration::from_secs(5),
            ..Timing::DEFAULT
        };
        let (client, helper) = FakeHelper::with_timing(timing);

        let answering = std::thread::spawn(move || {
            let mut slices = 0;
            while let Ok(sent) = helper.from_client.recv_timeout(Duration::from_secs(10)) {
                if sent != b"0\tPING\n" {
                    continue;
                }
                slices += 1;
                let _ = helper.to_client.send(b"0\t0\t0\n".to_vec());
                if slices < 4 {
                    continue;
                }
                // The job finishes after four answered pings. That is slow,
                // but the pipe was never quiet.
                let _ = helper.to_client.send(b"1\t0\t2\nhi".to_vec());
                return helper;
            }
            helper
        });

        let (exit, payload) = client.run("printf hi", &[]).expect("a slow job still answers");
        assert_eq!(exit, 0);
        assert_eq!(payload, b"hi");
        assert!(!client.is_down(), "a healthy pipe was torn down");
        assert!(lock(&client.pending).is_empty());
        let _ = answering.join();
    }

    #[test]
    fn silence_older_than_the_wait_is_not_the_waiter_s_to_judge() {
        // Wide margin on purpose, since this runs alongside other `wsl_helper`
        // tests under nextest's parallel execution, and a scheduling delay
        // here must never read the same as a genuine clamp regression.
        let timing = Timing {
            slice: Duration::from_millis(50),
            silence_limit: Duration::from_secs(1),
            ..Timing::DEFAULT
        };
        let (client, helper) = FakeHelper::with_timing(timing);
        // The client has been quiet longer than the limit before the request is
        // even sent; only silence observed after it counts.
        std::thread::sleep(Duration::from_millis(1200));
        let answering = std::thread::spawn(move || {
            while let Ok(sent) = helper.from_client.recv_timeout(Duration::from_secs(10)) {
                if sent == b"0\tPING\n" {
                    let _ = helper.to_client.send(b"1\t0\t2\nhi".to_vec());
                    return helper;
                }
            }
            helper
        });
        assert_eq!(client.run("printf hi", &[]).expect("answered"), (0, b"hi".to_vec()));
        assert!(!client.is_down());
        let _ = answering.join();
    }

    /// A wedged helper is torn down rather than making every later caller pay
    /// the full run budget. Requires WSL, and it deliberately kills the shared
    /// helper for the default distro, so run it on its own:
    /// `cargo nextest run -p alacritree wsl_helper::tests::a_wedged_helper --run-ignored all`
    #[test]
    #[ignore]
    fn a_wedged_helper_is_torn_down_once_it_stops_answering() {
        let distro =
            crate::wsl::distros().into_iter().find(|d| d.is_default).expect("a default distro");
        let ready_by = Instant::now() + Duration::from_secs(120);
        let client = loop {
            if let Some(c) = client(&distro.name) {
                break c;
            }
            assert!(Instant::now() < ready_by, "helper never became ready");
            std::thread::sleep(Duration::from_millis(200));
        };

        // A job's stdout is `$t/<id>.out`, so its own fd 1 names the directory
        // holding the completion fifo. `$$` rather than `self`, because inside
        // a command substitution `/proc/self` is the substitution's own pipe.
        // Removing the fifo leaves the writer blocked on a deleted inode while
        // later completions land in a regular file nobody reads, which is the
        // wedge this test needs. The removal is delayed so this request still
        // gets its own answer back.
        let (exit, _) = client
            .run(
                r#"d=$(readlink /proc/$$/fd/1); d=${d%/*}
[ -p "$d/done" ] || exit 1
( sleep 1; rm -f "$d/done" ) >/dev/null 2>&1 &"#,
                &[],
            )
            .expect("the wedge request is answered before the fifo goes");
        assert_eq!(exit, 0, "the job did not find the completion fifo");

        let down_by = Instant::now() + Duration::from_secs(90);
        while !client.is_down() {
            assert!(Instant::now() < down_by, "a wedged helper was never marked down");
            let _ = client.run("printf x", &[]);
        }
    }

    /// Requires WSL; run manually:
    /// `cargo test -p alacritree_common a_harness_directory -- --ignored`
    #[test]
    #[ignore]
    fn a_harness_directory_is_found_without_the_resident_helper() {
        let distro =
            crate::wsl::distros().into_iter().find(|d| d.is_default).expect("a default distro");
        set_enabled(false);
        let dir = crate::jobs::on_this_thread(|blocking| {
            dir_from_env(&distro.name, "ALACRITREE_TEST_UNSET", ".claude", blocking)
        });
        set_enabled(true);
        let dir = dir.expect("a one-shot answers while the helper is off");
        assert!(dir.starts_with('/') && dir.ends_with("/.claude"), "{dir}");
    }

    /// Live round trip against the default distro. Requires WSL; run
    /// manually: `cargo test -p alacritree wsl_helper:: -- --ignored`
    #[test]
    #[ignore]
    fn helper_round_trips() {
        use std::time::{Duration, Instant};

        let distro =
            crate::wsl::distros().into_iter().find(|d| d.is_default).expect("a default distro");
        // Cold VM boot can take a while; the client comes up asynchronously.
        let deadline = Instant::now() + Duration::from_secs(120);
        let client = loop {
            if let Some(c) = client(&distro.name) {
                break c;
            }
            assert!(Instant::now() < deadline, "helper never became ready");
            std::thread::sleep(Duration::from_millis(200));
        };

        let caps = client.capabilities().expect("capabilities after ready");
        assert!(caps.path("git").is_some(), "test distros are expected to have git");
        assert!(caps.runtime_dir.ends_with("/alacritree"));

        let (exit, out) = client.run(r#"printf '%s' "$1""#, &["hello"]).expect("run");
        assert_eq!((exit, out.as_slice()), (0, &b"hello"[..]));

        // Empty args survive the `-` field encoding.
        let (_, out) = client.run(r#"printf '[%s][%s]' "$1" "$2""#, &["", "x"]).expect("run");
        assert_eq!(out, b"[][x]");

        // Payloads are binary-safe end to end.
        let (_, out) = client.run(r#"printf 'a\0b'"#, &[]).expect("run");
        assert_eq!(out, b"a\0b");

        // Concurrent jobs multiplex on one pipe without cross-talk.
        let slow = std::thread::spawn({
            let client = client.clone();
            move || client.run("sleep 1; printf slow", &[]).expect("slow run")
        });
        let (_, fast) = client.run("printf fast", &[]).expect("fast run");
        assert_eq!(fast, b"fast");
        assert_eq!(slow.join().unwrap().1, b"slow");

        // An unregistered probe key resolves to "no foreground program".
        assert_eq!(client.probe("999999-999999").expect("probe"), None);

        use std::process::Stdio;

        use crate::command_ext;

        // The shim publishes its pid, then execs the login shell; piped stdin
        // (held open) keeps that shell alive for the duration of the test.
        // Without command_ext::hidden the spawn pops a visible terminal window
        // when the test runs from a hidden console.
        let key = new_probe_key();
        let (program, args) = shim_invocation(&distro.name, Path::new(r"C:\"), &key);
        let mut child = command_ext::hidden(program)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn shimmed session");
        std::thread::sleep(Duration::from_secs(3));

        // The pidfile names a live, numeric pid...
        let (exit, out) = client
            .run(r#"cat "${XDG_RUNTIME_DIR:-/tmp}/alacritree/session-$1.pid" 2>/dev/null"#, &[&key])
            .expect("read pidfile");
        assert_eq!(exit, 0, "pidfile should exist for a shimmed session");
        let pid = String::from_utf8_lossy(&out);
        assert!(!pid.is_empty() && pid.chars().all(|c| c.is_ascii_digit()), "pid: {pid:?}");

        // ...and probing the idle shell resolves to "no foreground program".
        // WSL2 allocates a controlling pty for every `--exec` session
        // regardless of the Windows-side stdio redirection, so the shell owns
        // the tty itself. The probe must read that as idle, not as a running
        // job, or every idle WSL session trips the close confirmation.
        let program = client.probe(&key).expect("probe shimmed session");
        assert_eq!(program, None, "idle shell should probe as no foreground job");

        let _ = child.kill();
        let _ = child.wait();
    }

    /// Killing the child is what frees a writer parked inside `write_all` on a
    /// pipe nobody is draining. Requires WSL and kills the shared helper for
    /// the default distro, so run it on its own:
    /// `cargo nextest run -p alacritree wsl_helper::tests::killing_a_helper --run-ignored all`
    #[test]
    #[ignore]
    fn killing_a_helper_frees_a_writer_blocked_on_its_pipe() {
        let distro =
            crate::wsl::distros().into_iter().find(|d| d.is_default).expect("a default distro");
        let ready_by = Instant::now() + Duration::from_secs(120);
        let client = loop {
            if let Some(c) = client(&distro.name) {
                break c;
            }
            assert!(Instant::now() < ready_by, "helper never became ready");
            std::thread::sleep(Duration::from_millis(200));
        };

        // A job's parent is the backgrounded subshell and *its* parent is the
        // dispatcher, which is the process that has to stop reading stdin for a
        // write to block. Field 4 of /proc/<pid>/stat is the ppid. The pid is
        // handed back so a panic anywhere below can still resume it.
        let (exit, pid_out) = client
            .run(r#"p=$(awk '{print $4}' /proc/$PPID/stat); kill -STOP "$p"; printf '%s' "$p""#, &[
            ])
            .expect("the stop request is answered before the dispatcher freezes");
        assert_eq!(exit, 0, "the dispatcher was never stopped");
        let dispatcher_pid = String::from_utf8_lossy(&pid_out).trim().to_string();
        assert!(
            !dispatcher_pid.is_empty() && dispatcher_pid.chars().all(|c| c.is_ascii_digit()),
            "dispatcher pid: {dispatcher_pid:?}"
        );

        // The client is deliberately unusable by the time teardown or a panic
        // runs, so resuming goes through a fresh one-shot command straight to
        // the distro instead. Drop covers every exit, panics included, so the
        // dispatcher is never left frozen for the next test to trip over.
        struct ResumeStoppedDispatcher {
            distro: String,
            pid: String,
        }
        impl Drop for ResumeStoppedDispatcher {
            fn drop(&mut self) {
                let _ = crate::wsl::command(&self.distro, None)
                    .arg("sh")
                    .arg("-c")
                    .arg("kill -CONT \"$1\" 2>/dev/null")
                    .arg("sh")
                    .arg(&self.pid)
                    .output();
            }
        }
        let _resume_dispatcher =
            ResumeStoppedDispatcher { distro: distro.name.clone(), pid: dispatcher_pid };

        // Measured empirically, a few hundred KiB fits inside the combined
        // buffering of the Windows pipe, wsl.exe's relay, the hvsocket, and
        // the Linux pipe without ever pushing back, so `write_all` returns
        // long before the stopped dispatcher would matter. 1 MiB is the
        // smallest size found to exceed all of that and genuinely park the
        // writer; anything smaller passes without exercising the kill at all.
        let writer = client.clone();
        let blocked = std::thread::spawn(move || {
            let big = "x".repeat(1024 * 1024);
            // A `NoReply` here means the write never blocked at all. It
            // reached the helper and `mark_down` cleared the pending map out
            // from under it, which proves nothing about killing the child.
            let err =
                writer.run("printf ''", &[&big]).expect_err("the killed helper cannot answer");
            assert!(
                matches!(err, TransportError::NotWritten(_)),
                "the write never blocked: {err:?}"
            );
        });

        std::thread::sleep(Duration::from_secs(1));
        let tore_down = std::thread::spawn(move || client.mark_down("blocked-write test"));

        assert!(!blocked.is_finished(), "the write completed instead of blocking");
        let deadline = Instant::now() + Duration::from_secs(15);
        while !(blocked.is_finished() && tore_down.is_finished()) {
            assert!(Instant::now() < deadline, "kill did not free the blocked writer");
            std::thread::sleep(Duration::from_millis(100));
        }
        blocked.join().expect("writer thread");
        tore_down.join().expect("teardown thread");
    }

    /// Runs `PIXEL_SIZE_SCRIPT` the way the helper does, for a shell on a
    /// real pty under probe key `k`. `ws TTY [ROWS COLS WIDTH HEIGHT]` sets
    /// the tty's size and prints it; `ws "$tty" 31 91 0 0` rewrites it the
    /// way WSL does on a resize or a switch of screen buffer. Requests 4 and
    /// 3 start together, as two cell sizes sent back to back do. Each reading
    /// waits up to 5 s for the size it expects, so a slow runner does not
    /// read the tty before the watcher writes it.
    #[cfg(any(windows, target_os = "linux"))]
    const PIXEL_SIZE_HARNESS: &str = r##"echo harness
command -v perl >/dev/null && command -v script >/dev/null && command -v pgrep >/dev/null || { echo "skip: needs perl, script and pgrep"; exit 0; }
pixel_size_script=$(cat <<'EOF_PIXEL_SIZE_SCRIPT'
{script}
EOF_PIXEL_SIZE_SCRIPT
)
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
d=$XDG_RUNTIME_DIR/alacritree
mkdir -p "$d"
sleep 5 2>/dev/null | script -qec "printf %s \$\$ > $d/session-k.pid; exec sleep 30" /dev/null >/dev/null 2>&1 &
i=0
while [ ! -s "$d/session-k.pid" ] && [ $i -lt 100 ]; do sleep 0.05; i=$((i + 1)); done
tty=$(readlink "/proc/$(cat "$d/session-k.pid")/fd/0")
ws() { perl -e 'open(T, "+<", shift) or die; ioctl(T, 0x5414, pack("S4", @ARGV)) if @ARGV; my $w = pack("S4", 0, 0, 0, 0); ioctl(T, 0x5413, $w); print join(" ", unpack("S4", $w)), "\n"' "$@"; }
until_true() { i=0; while ! eval "$1" && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done; }
watchers() { pgrep -f -- " $d k " | wc -l; }
ws "$tty" 30 90 0 0 >/dev/null
sh -c "$pixel_size_script" sh k 1 10 20
until_true '[ "$(ws "$tty")" = "30 90 900 600" ]'
ws "$tty"
ws "$tty" 31 91 0 0 >/dev/null
until_true '[ "$(ws "$tty")" = "31 91 910 620" ]'
ws "$tty"
sh -c "$pixel_size_script" sh k 2 12 24
until_true '[ "$(ws "$tty")" = "31 91 1092 744" ]'
ws "$tty"
sh -c "$pixel_size_script" sh k 4 16 32
sh -c "$pixel_size_script" sh k 3 14 28
until_true '[ "$(ws "$tty")" = "31 91 1456 992" ] && [ "$(watchers)" -eq 1 ]'
ws "$tty"
echo "$(watchers) watcher"
kill "$(cat "$d/session-k.pid")" 2>/dev/null
until_true '[ ! -e "$d/pixels-k.pid" ]'
[ -e "$d/pixels-k.pid" ] && echo "watcher outlived its shell" || echo "watcher gone"
rm -rf "$XDG_RUNTIME_DIR"
"##;

    /// The tty reports its grid times the cell, again after a rewrite that
    /// zeroes the pixels and after a new cell size, the newest of two
    /// racing requests is the one watcher left, and it ends with the shell. Runs through WSL's
    /// default distro on Windows, and is skipped where there is no Linux with perl and `script`
    /// to run it in.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn the_pixel_size_script_keeps_the_grid_times_the_cell_on_the_tty() {
        let Some(lines) = run_in_linux(&PIXEL_SIZE_HARNESS.replace("{script}", PIXEL_SIZE_SCRIPT))
        else {
            return;
        };
        let sizes: Vec<&str> = lines.lines().collect();
        let expected = [
            "30 90 900 600",
            "31 91 910 620",
            "31 91 1092 744",
            "31 91 1456 992",
            "1 watcher",
            "watcher gone",
        ];
        assert_eq!(sizes, expected);
    }

    /// What a harness printed after its `harness` line, run by `sh` on Linux
    /// and through WSL's default distro on Windows. `None` is a skip, with
    /// the reason printed: no Linux to run it in, or the harness's own
    /// `skip: ` line.
    #[cfg(any(windows, target_os = "linux"))]
    fn run_in_linux(harness: &str) -> Option<String> {
        let mut command = std::process::Command::new(if cfg!(windows) { "wsl.exe" } else { "sh" });
        if cfg!(windows) {
            command.args(["-e", "sh"]);
        }
        command.arg("-s").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let Ok(mut child) = command.spawn() else {
            eprintln!("skipped: no sh to run the script in");
            return None;
        };
        child.stdin.take().expect("piped stdin").write_all(harness.as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);

        let Some(lines) = stdout.strip_prefix("harness\n") else {
            eprintln!("skipped: no Linux to run the script in: {stdout:?}");
            return None;
        };
        if let Some(reason) = lines.strip_prefix("skip: ") {
            eprintln!("skipped: {reason}");
            return None;
        }
        Some(lines.to_string())
    }

    /// Runs `HELPER_SCRIPT` on pipes and probes a session whose pidfile is a
    /// FIFO nobody writes, so the probe cannot finish, then sends a `RUN`.
    /// The FIFO is made after the hello, since the startup sweep reads every
    /// pidfile too. The helper runs under `setsid` because its EXIT trap
    /// signals its whole process group.
    #[cfg(any(windows, target_os = "linux"))]
    const PROBE_QUEUE_HARNESS: &str = r##"echo harness
command -v setsid >/dev/null && command -v base64 >/dev/null || { echo "skip: needs setsid and base64"; exit 0; }
helper_script=$(cat <<'EOF_HELPER_SCRIPT'
{script}
EOF_HELPER_SCRIPT
)
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
d=$XDG_RUNTIME_DIR/alacritree
mkfifo "$XDG_RUNTIME_DIR/in"
setsid sh -c "$helper_script" sh < "$XDG_RUNTIME_DIR/in" > "$XDG_RUNTIME_DIR/out" 2>/dev/null &
exec 4> "$XDG_RUNTIME_DIR/in"
answered() {
  i=0
  while [ $i -lt 50 ]; do
    grep -q "^$1	" "$XDG_RUNTIME_DIR/out" 2>/dev/null && return 0
    sleep 0.1
    i=$((i + 1))
  done
  return 1
}
answered hello || { echo "skip: the helper never said hello"; exit 0; }
mkfifo "$d/session-k.pid"
printf '1\tPROBE\tk\n' >&4
printf '2\tRUN\t%s\n' "$(printf 'echo ran' | base64)" >&4
answered 2 && echo "run answered" || echo "run waited on the probe"
: > "$d/session-k.pid" &
answered 1 && echo "probe answered" || echo "probe never answered"
kill $! 2>/dev/null
exec 4>&-
sleep 0.2
rm -rf "$XDG_RUNTIME_DIR"
"##;

    /// A `RUN` answers while a probe ahead of it is still stuck, and the
    /// probe answers once it comes unstuck.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_stuck_probe_does_not_hold_up_a_run_behind_it() {
        let Some(lines) = run_in_linux(&PROBE_QUEUE_HARNESS.replace("{script}", HELPER_SCRIPT))
        else {
            return;
        };
        assert_eq!(lines.lines().collect::<Vec<_>>(), ["run answered", "probe answered"]);
    }

    /// A shimmed session under a real pty, made by `script`, runs `sleep 30`
    /// in the foreground from a directory of its own, and the helper probes
    /// it. The job records its own pid, which the probe has to name.
    #[cfg(any(windows, target_os = "linux"))]
    const PROBE_FOREGROUND_HARNESS: &str = r##"echo harness
for tool in setsid base64 script; do
  command -v "$tool" >/dev/null || { echo "skip: needs $tool"; exit 0; }
done
helper_script=$(cat <<'EOF_HELPER_SCRIPT'
{script}
EOF_HELPER_SCRIPT
)
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
d=$XDG_RUNTIME_DIR/alacritree
work=$XDG_RUNTIME_DIR/work
mkdir -p "$work"
# The session starts before the helper, whose startup sweep removes a
# pidfile it finds half written.
cat > "$XDG_RUNTIME_DIR/session.sh" <<EOF_SESSION
mkdir -p "$d" && printf %s \$\$ > "$d/session-k.pid"
set -m
cd "$work"
sh -c 'printf %s \$\$ > "\$1"; exec sleep 30' sh "$XDG_RUNTIME_DIR/job.pid"
EOF_SESSION
setsid script -qc "sh $XDG_RUNTIME_DIR/session.sh" /dev/null < /dev/null > /dev/null 2>&1 &
i=0
while [ $i -lt 50 ] && ! [ -s "$XDG_RUNTIME_DIR/job.pid" ]; do sleep 0.1; i=$((i + 1)); done
[ -s "$XDG_RUNTIME_DIR/job.pid" ] || { echo "skip: the session never started its job"; exit 0; }
mkfifo "$XDG_RUNTIME_DIR/in"
setsid sh -c "$helper_script" sh < "$XDG_RUNTIME_DIR/in" > "$XDG_RUNTIME_DIR/out" 2>/dev/null &
exec 4> "$XDG_RUNTIME_DIR/in"
answered() {
  i=0
  while [ $i -lt 50 ]; do
    grep -q "^$1	" "$XDG_RUNTIME_DIR/out" 2>/dev/null && return 0
    sleep 0.1
    i=$((i + 1))
  done
  return 1
}
answered hello || { echo "skip: the helper never said hello"; exit 0; }
printf '1\tPROBE\tk\n' >&4
answered 1 || { echo "probe never answered"; exit 0; }
want=$(cat "$XDG_RUNTIME_DIR/job.pid")$(printf '\t')sleep$(printf '\t')$(cd -P "$work" && pwd -P)" sleep 30 "
got=$(tr '\0' ' ' < "$XDG_RUNTIME_DIR/out" | awk 'index($0, "1\t") == 1 { getline; print; exit }')
if [ "$got" = "$want" ]; then echo "probe names the job"; else echo "probe said: $got"; fi
kill "$(cat "$XDG_RUNTIME_DIR/job.pid")" 2>/dev/null
exec 4>&-
sleep 0.2
rm -rf "$XDG_RUNTIME_DIR"
"##;

    /// The probe answers the foreground job's pid, `comm`, working directory
    /// and command line, so a WSL session reports its program like a native
    /// one.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_probe_names_the_foreground_jobs_pid_directory_and_command_line() {
        let Some(lines) =
            run_in_linux(&PROBE_FOREGROUND_HARNESS.replace("{script}", HELPER_SCRIPT))
        else {
            return;
        };
        assert_eq!(lines.trim_end(), "probe names the job");
    }

    /// A watch sits open on a directory that never changes, then a `RUN` and a
    /// `PROBE` are sent behind it. The watch answers on its own id once the
    /// directory changes, and neither request waits for that answer.
    #[cfg(any(windows, target_os = "linux"))]
    const WATCH_QUEUE_HARNESS: &str = r##"echo harness
command -v setsid >/dev/null && command -v base64 >/dev/null || { echo "skip: needs setsid and base64"; exit 0; }
helper_script=$(cat <<'EOF_HELPER_SCRIPT'
{script}
EOF_HELPER_SCRIPT
)
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
d=$XDG_RUNTIME_DIR/alacritree
mkfifo "$XDG_RUNTIME_DIR/in"
setsid sh -c "$helper_script" sh < "$XDG_RUNTIME_DIR/in" > "$XDG_RUNTIME_DIR/out" 2>/dev/null &
exec 4> "$XDG_RUNTIME_DIR/in"
answered() {
  i=0
  while [ $i -lt 20 ]; do
    grep -q "^$1	" "$XDG_RUNTIME_DIR/out" 2>/dev/null && return 0
    sleep 0.1
    i=$((i + 1))
  done
  return 1
}
answered hello || { echo "skip: the helper never said hello"; exit 0; }
dir=$XDG_RUNTIME_DIR/watched
mkdir -p "$dir"
: > "$dir/taskchampion.sqlite3"
path=$(printf %s "$dir" | base64 | tr -d '\n')
printf '1\tWATCH\t%s\n' "$path" >&4
printf '2\tRUN\t%s\n' "$(printf 'echo ran' | base64)" >&4
printf '3\tPROBE\tnone\n' >&4
answered 2 && echo "run answered" || echo "run waited on the watch"
answered 3 && echo "probe answered" || echo "probe waited on the watch"
grep -q "^1	" "$XDG_RUNTIME_DIR/out" && echo "watch answered early" || echo "watch still open"
printf changed > "$dir/taskchampion.sqlite3"
answered 1 && echo "watch answered" || echo "watch never answered"
exec 4>&-
sleep 0.2
rm -rf "$XDG_RUNTIME_DIR"
"##;

    /// An empty path and a missing directory are answers, not waits, and a
    /// watch whose helper dies answers as a failure rather than hanging.
    #[cfg(any(windows, target_os = "linux"))]
    const WATCH_EDGE_HARNESS: &str = r##"echo harness
command -v setsid >/dev/null && command -v base64 >/dev/null || { echo "skip: needs setsid and base64"; exit 0; }
helper_script=$(cat <<'EOF_HELPER_SCRIPT'
{script}
EOF_HELPER_SCRIPT
)
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
mkfifo "$XDG_RUNTIME_DIR/in"
setsid sh -c "$helper_script" sh < "$XDG_RUNTIME_DIR/in" > "$XDG_RUNTIME_DIR/out" 2>/dev/null &
helper=$!
exec 4> "$XDG_RUNTIME_DIR/in"
i=0
while [ $i -lt 50 ]; do
  grep -q '^hello	' "$XDG_RUNTIME_DIR/out" 2>/dev/null && break
  sleep 0.1
  i=$((i + 1))
done
grep -q '^hello	' "$XDG_RUNTIME_DIR/out" || { echo "skip: the helper never said hello"; exit 0; }
payload() {
  awk -v id="$1" 'index($0, id "\t") == 1 { getline; print; exit }' "$XDG_RUNTIME_DIR/out"
}
printf '1\tWATCH\t-\n' >&4
printf '2\tWATCH\t%s\n' "$(printf %s "$XDG_RUNTIME_DIR/missing" | base64 | tr -d '\n')" >&4
i=0
while [ $i -lt 30 ]; do
  grep -q '^1	' "$XDG_RUNTIME_DIR/out" && grep -q '^2	' "$XDG_RUNTIME_DIR/out" && break
  sleep 0.1
  i=$((i + 1))
done
echo "empty $(payload 1)"
echo "missing $(payload 2)"
printf '3\tWATCH\t%s\n' "$(printf %s "$XDG_RUNTIME_DIR" | base64 | tr -d '\n')" >&4
sleep 0.2
kill "$helper" 2>/dev/null
sleep 0.2
if grep -q '^3	' "$XDG_RUNTIME_DIR/out"; then echo "dead answered"; else echo "dead unanswered"; fi
exec 4>&-
rm -rf "$XDG_RUNTIME_DIR"
"##;

    /// An empty path and a directory that is not there answer at once. A
    /// helper killed while a watch is open leaves that watch unanswered.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn an_empty_or_missing_watch_answers_and_a_dead_helper_does_not() {
        let Some(lines) = run_in_linux(&WATCH_EDGE_HARNESS.replace("{script}", HELPER_SCRIPT))
        else {
            return;
        };
        assert_eq!(lines.lines().collect::<Vec<_>>(), [
            "empty missing",
            "missing missing",
            "dead unanswered",
        ]);
    }

    /// The helper waits with `inotifywait` when that program is on `PATH`, and
    /// with a `stat` loop that never leaves the distro otherwise. The loop is
    /// forced by hiding `inotifywait` behind a `PATH` that does not have it.
    #[cfg(any(windows, target_os = "linux"))]
    const WATCH_WAIT_HARNESS: &str = r##"echo harness
command -v setsid >/dev/null && command -v base64 >/dev/null || { echo "skip: needs setsid and base64"; exit 0; }
helper_script=$(cat <<'EOF_HELPER_SCRIPT'
{script}
EOF_HELPER_SCRIPT
)
real=$(command -v inotifywait || true)
bin=$(mktemp -d)
if [ -n "$real" ]; then
  cat > "$bin/inotifywait" <<'EOF'
#!/bin/sh
printf inotifywait >> "$WATCH_LOG"
exec {real} "$@"
EOF
  sed -i "s#{real}#$real#" "$bin/inotifywait"
  chmod +x "$bin/inotifywait"
fi
export WATCH_LOG
watch_one() {
  XDG_RUNTIME_DIR=$(mktemp -d)
  export XDG_RUNTIME_DIR
  WATCH_LOG=$XDG_RUNTIME_DIR/wait
  export WATCH_LOG
  : > "$WATCH_LOG"
  mkfifo "$XDG_RUNTIME_DIR/in"
  setsid sh -c "$helper_script" sh < "$XDG_RUNTIME_DIR/in" > "$XDG_RUNTIME_DIR/out" 2>/dev/null &
  exec 5> "$XDG_RUNTIME_DIR/in"
  i=0
  while [ $i -lt 50 ]; do
    grep -q '^hello	' "$XDG_RUNTIME_DIR/out" 2>/dev/null && break
    sleep 0.1
    i=$((i + 1))
  done
  grep -q '^hello	' "$XDG_RUNTIME_DIR/out" || { echo "skip: the helper never said hello"; exit 0; }
  dir=$XDG_RUNTIME_DIR/watched
  mkdir -p "$dir"
  : > "$dir/taskchampion.sqlite3"
  path=$(printf %s "$dir" | base64 | tr -d '\n')
  saved_path=$PATH
  [ -n "${WATCH_PATH:-}" ] && PATH=$WATCH_PATH
  printf '1\tWATCH\t%s\n' "$path" >&5
  PATH=$saved_path
  sleep 0.4
  printf changed > "$dir/taskchampion.sqlite3"
  i=0
  while [ $i -lt 30 ]; do
    grep -q '^1	' "$XDG_RUNTIME_DIR/out" 2>/dev/null && break
    sleep 0.1
    i=$((i + 1))
  done
  grep -q '^1	' "$XDG_RUNTIME_DIR/out" || { echo "watch never answered"; exit 0; }
  exec 5>&-
  sleep 0.2
  if grep -q inotifywait "$WATCH_LOG"; then echo inotifywait
  elif awk 'index($0, "1\t") == 1 { getline; if ($2 == "stat") print; exit }' "$XDG_RUNTIME_DIR/out" | grep -q stat; then echo stat
  else echo neither
  fi
  rm -rf "$XDG_RUNTIME_DIR"
}
if [ -n "$real" ]; then
  PATH="$bin:$PATH" watch_one
else
  watch_one
fi
tools=$(mktemp -d)
saved=$PATH
PATH=/usr/bin:/bin
for need in sh setsid base64 grep sleep stat mkdir printf getent id cut tr sed awk cat; do
  found=$(command -v "$need" || true)
  [ -n "$found" ] && ln -s "$found" "$tools/$need"
done
PATH=$saved
WATCH_PATH="$tools" watch_one
rm -rf "$tools"
rm -rf "$bin"
"##;

    /// A write that lands while `inotifywait` is still registering is not
    /// lost. The wait is bounded, and the stamp after it sees the write. The
    /// `inotifywait` on `PATH` writes the file and times out without an
    /// event, so the write always lands after the helper's first stamp.
    #[cfg(any(windows, target_os = "linux"))]
    const WATCH_RACE_HARNESS: &str = r##"echo harness
command -v setsid >/dev/null && command -v base64 >/dev/null || { echo "skip: needs setsid and base64"; exit 0; }
helper_script=$(cat <<'EOF_HELPER_SCRIPT'
{script}
EOF_HELPER_SCRIPT
)
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
dir=$XDG_RUNTIME_DIR/watched
RACE_FILE=$dir/taskchampion.sqlite3
RACE_DONE=$XDG_RUNTIME_DIR/raced
export RACE_FILE RACE_DONE
mkdir "$XDG_RUNTIME_DIR/bin"
cat > "$XDG_RUNTIME_DIR/bin/inotifywait" <<'EOF'
#!/bin/sh
[ -e "$RACE_DONE" ] || { : > "$RACE_DONE"; printf raced > "$RACE_FILE"; }
exit 2
EOF
chmod +x "$XDG_RUNTIME_DIR/bin/inotifywait"
PATH=$XDG_RUNTIME_DIR/bin:$PATH
export PATH
mkfifo "$XDG_RUNTIME_DIR/in"
setsid sh -c "$helper_script" sh < "$XDG_RUNTIME_DIR/in" > "$XDG_RUNTIME_DIR/out" 2>/dev/null &
exec 5> "$XDG_RUNTIME_DIR/in"
i=0
while [ $i -lt 50 ]; do
  grep -q '^hello	' "$XDG_RUNTIME_DIR/out" 2>/dev/null && break
  sleep 0.1
  i=$((i + 1))
done
grep -q '^hello	' "$XDG_RUNTIME_DIR/out" || { echo "skip: the helper never said hello"; exit 0; }
mkdir -p "$dir"
: > "$dir/taskchampion.sqlite3"
path=$(printf %s "$dir" | base64 | tr -d '\n')
printf '1\tWATCH\t%s\n' "$path" >&5
i=0
while [ $i -lt 40 ]; do
  grep -q '^1	' "$XDG_RUNTIME_DIR/out" 2>/dev/null && break
  sleep 0.1
  i=$((i + 1))
done
if awk 'index($0, "1\t") == 1 { getline; if ($1 == "changed") print; exit }' "$XDG_RUNTIME_DIR/out" | grep -q changed; then
  echo changed
else
  echo missed
fi
if awk 'index($0, "1\t") == 1 { getline; print $2; exit }' "$XDG_RUNTIME_DIR/out" | grep -q bounded; then
  echo bounded
elif awk 'index($0, "1\t") == 1 { getline; print $2; exit }' "$XDG_RUNTIME_DIR/out" | grep -q stat; then
  echo stat
else
  echo unbounded
fi
exec 5>&-
sleep 0.2
rm -rf "$XDG_RUNTIME_DIR"
"##;

    /// A write that lands in the gap before `inotifywait` registers is still
    /// answered as a change.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_write_during_inotify_registration_is_not_missed() {
        let Some(lines) = run_in_linux(&WATCH_RACE_HARNESS.replace("{script}", HELPER_SCRIPT))
        else {
            return;
        };
        let found: Vec<&str> = lines.lines().collect();
        assert_eq!(found, ["changed", "bounded"]);
    }

    /// `inotifywait` is what waits when the distro has it. A `PATH` without it
    /// falls back to the in-distro `stat` loop, which still answers.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn the_helper_waits_with_inotifywait_or_a_stat_loop() {
        let Some(lines) = run_in_linux(&WATCH_WAIT_HARNESS.replace("{script}", HELPER_SCRIPT))
        else {
            return;
        };
        let found: Vec<&str> = lines.lines().collect();
        let inotify = std::process::Command::new(if cfg!(windows) { "wsl.exe" } else { "sh" })
            .args(if cfg!(windows) { &["-e", "sh", "-c"][..] } else { &["-c"][..] })
            .arg("command -v inotifywait")
            .output()
            .ok()
            .filter(|out| out.status.success());
        let expected =
            if inotify.is_some() { vec!["inotifywait", "stat"] } else { vec!["stat", "stat"] };
        assert_eq!(
            found,
            expected,
            "the distro {}",
            if inotify.is_some() { "has inotifywait" } else { "has no inotifywait" }
        );
    }

    /// A watch held open does not delay a `RUN` or a `PROBE` sent behind it,
    /// and it answers on its own request id once the watched directory changes.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_watch_held_open_does_not_delay_a_run_or_a_probe() {
        let Some(lines) = run_in_linux(&WATCH_QUEUE_HARNESS.replace("{script}", HELPER_SCRIPT))
        else {
            return;
        };
        assert_eq!(lines.lines().collect::<Vec<_>>(), [
            "run answered",
            "probe answered",
            "watch still open",
            "watch answered",
        ]);
    }
}
