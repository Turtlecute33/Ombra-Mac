//! The state folder (DESIGN §5.2 step 3, §5.9). It runs on the main thread, and before the sandbox as root. So it takes nothing in
//! the folder as good: a damaged file never opens the lock.

use crate::{
    log,
    protocol::{Settings, to_json},
    sys::{Error, sysctl},
};
use std::{
    ffi::{CStr, c_int, c_void},
    fs::{DirBuilder, File, OpenOptions, Permissions},
    io::{self, ErrorKind, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::Path,
};

pub const STATE_DIR: &str = "/Library/Application Support/Ombra";
/// The step of the one error of `Files::open` that means: the wish is off.
pub const NO_FOLDER: &str = "mkdir of the state folder";

const WANTED: &CStr = c"wanted";
const SETTINGS: &CStr = c"settings.json";
const STARTS: &CStr = c"starts";
const OPEN_START: &CStr = c"open-start";
const LOCK: &CStr = c"ombrad.lock";
const LOGIN_USER: &CStr = c"login-user";
const LOG: &CStr = c"ombrad.log";
const DETAILED: &CStr = c"detailed.log";
/// The new file of each write. One name is enough: only the main thread writes, one file at a time.
const NEW: &CStr = c"ombrad.new";
/// The line in `wanted` that a restart of the Mac does not end. Else it is the UUID of the boot.
const ALWAYS: &str = "always";
/// In `starts`, in place of a boot ID that cannot be read. The count then goes on after a restart of the Mac.
const NO_BOOT_ID: &str = "unknown";
/// More than the daemon writes into a file that it reads, except the logs: `settings.json` can have 64 relay IDs. A larger file is
/// damaged.
const MAX_READ: u64 = 16 << 10;
/// The folder and the config of the core. The core opens both by their path.
const CORE: &CStr = c"core";
const CORE_CONFIG: &CStr = c"config.json";
/// The name of a config that the start refuses. The core deletes it with its own backups (`config::delete_backups`).
const CORE_REFUSED: &CStr = c"config-backup-refused.json";
/// Much more than the core writes. It reads the full file into memory.
const MAX_CORE_CONFIG: u64 = 16 << 20;

/// The step of the error for a file that is no normal file of ours.
const WRONG_KIND: &str = "wrong kind of file in the state folder";

const BACKUP_ATTRIBUTE: &CStr = c"com.apple.metadata:com_apple_backup_excludeItem";
/// The bytes that `tmutil addexclusion` of macOS 27.3.1 writes: a binary property list with one string.
const BACKUP_VALUE: &[u8; 61] = b"bplist00\x5f\x10\x11com.apple.backupd\x08\
    \0\0\0\0\0\0\x01\x01\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x1c";

/// The wish of the user, as `wanted` keeps it (DESIGN §4.4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Off,
    /// On until the next restart of the Mac.
    ThisBoot,
    /// On, also after a restart.
    Always,
}

impl Wish {
    /// What `wanted` must hold while the wish is on.
    pub fn on(kill_switch: bool) -> Self {
        if kill_switch { Self::Always } else { Self::ThisBoot }
    }
}

/// How a write goes to the disk before the call returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flush {
    /// `F_FULLFSYNC`: the drive also empties its cache, so a power failure after the call loses nothing. It takes some milliseconds.
    Full,
    /// `F_BARRIERFSYNC`: the drive only keeps the order, so the content is there before the name. A power failure can lose the last
    /// writes. A crash of the daemon loses nothing in both kinds.
    Order,
}

impl Flush {
    /// For a change of `wanted` from `old` to `new`, each one a line or no file. The main thread waits for this write before the lock of a
    /// connect and before the unlock of a disconnect.
    ///
    /// A line for one boot says the same as no file after a power failure, because that ends the boot. So only a change to or from a line
    /// that is on after a restart must be safe: `always`, a damaged line, and a line that nobody can read.
    fn of_wish(old: &Result<Option<String>, Error>, new: Option<&str>) -> Self {
        let ends_with_the_boot = |line: Option<&str>| line.is_none_or(is_session);
        let old_ends = old.as_ref().is_ok_and(|old| ends_with_the_boot(old.as_deref()));
        if old_ends && ends_with_the_boot(new) { Self::Order } else { Self::Full }
    }

    fn run(self, file: &File) -> io::Result<()> {
        #[cfg(test)]
        tests::FLUSHES.with_borrow_mut(|flushes| flushes.push(self));
        // SAFETY: the descriptor is open, and the call has no pointer. A disk that does not know the command gets the full flush.
        if self == Self::Order && unsafe { libc::fcntl(file.as_raw_fd(), libc::F_BARRIERFSYNC) } != -1 {
            return Ok(());
        }
        // On macOS this is `F_FULLFSYNC`.
        file.sync_all()
    }
}

/// The open state folder. All files are opened relative to its descriptor, never by a path.
#[derive(Debug)]
pub struct Files {
    folder: File,
    owner: libc::uid_t,
    /// The boot session. It cannot change while the process lives. After an `Err`, a stored wish is on (SE-15).
    boot: Result<String, Error>,
    /// A record lock ends when the process closes any descriptor of the file. So this is the only one.
    lock: Option<File>,
}

impl Files {
    /// Opens the folder, makes an absent one with mode 0700, sets a wrong mode to 0700, deletes an access list, and sets the backup
    /// attribute if it is absent. Makes the folder of the core too. Call it before the sandbox, which permits none of this (DESIGN §9.3).
    /// `owner` is 0 in the daemon and the own user in a test.
    ///
    /// `Err`: the caller goes to recovery mode (DESIGN §5.2 step 3). There, "Try again" starts the daemon again.
    /// - The step `NO_FOLDER`: the folder is absent and `mkdir` failed, for example on a full disk. **The wish is off.**
    /// - Each other step: the folder is a link, belongs to somebody else, is no folder, or nobody knows. **The wish is on.** No
    ///   file in it was touched. Only `--cleanup` and `postinstall` move such a folder away.
    pub fn open(path: &Path, owner: libc::uid_t) -> Result<Self, Error> {
        let open = || OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(path);
        let mut folder = open();
        if folder.as_ref().is_err_and(|error| error.kind() == ErrorKind::NotFound) {
            match DirBuilder::new().mode(0o700).create(path) {
                Err(error) if error.kind() != ErrorKind::AlreadyExists => {
                    return Err(Error::io(NO_FOLDER, &error));
                }
                _ => folder = open(),
            }
        }
        let folder = folder.map_err(|error| Error::io("open of the state folder", &error))?;
        let data = folder.metadata().map_err(|error| Error::io("fstat of the state folder", &error))?;
        if data.uid() != owner {
            return Err(Error::new("owner of the state folder", 0));
        }
        clear_access_list(&folder)?;
        if data.mode() & 0o7777 != 0o700 {
            folder.set_permissions(Permissions::from_mode(0o700)).map_err(|error| Error::io("fchmod of the state folder", &error))?;
        }
        exclude_from_backup(&folder);
        // SAFETY: the folder is open, and the name ends with a NUL. An error is normal, because the folder is there after the first
        // start. `check_core` finds a wrong one.
        let _ = unsafe { libc::mkdirat(folder.as_raw_fd(), CORE.as_ptr(), 0o700) };
        Ok(Self { folder, owner, boot: boot_session(), lock: None })
    }

    /// The wish at a start (DESIGN §5.9). False only if `wanted` is absent, or if it has the UUID of another boot: then the Mac was
    /// restarted without the kill switch, and the file is deleted. Each other result is true, because nobody knows. After a true,
    /// the caller stores the right line with `set_wish(Wish::on(settings.kill_switch))`. It does this after the lock, which must
    /// not wait for the disk, and an error does not matter.
    pub fn wish(&self) -> bool {
        let line = match self.wanted() {
            Ok(None) => return false,
            Ok(Some(line)) => line,
            Err(error) => {
                warn(error);
                return true;
            }
        };
        if !is_session(&line) {
            if line != ALWAYS {
                warn(Error::new("content of wanted", 0));
            }
            return true;
        }
        let this_boot = self.boot.as_ref().map_or(true, |boot| line.eq_ignore_ascii_case(boot));
        if !this_boot {
            // An error or a power failure changes nothing: at the next start it is still another boot.
            let _ = self.remove(WANTED, Flush::Order).inspect_err(|error| warn(*error));
        }
        this_boot
    }

    /// Stores the wish. To delete an absent file is a success. If nobody knows this boot, `ThisBoot` is stored as `Always`: the
    /// closed side (SE-15). Only the kill switch needs the full flush (`Flush::of_wish`).
    pub fn set_wish(&self, wish: Wish) -> Result<(), Error> {
        let line = match (wish, &self.boot) {
            (Wish::Off, _) => None,
            (Wish::ThisBoot, Ok(boot)) => Some(boot.as_str()),
            (Wish::ThisBoot, Err(error)) => {
                warn(*error);
                Some(ALWAYS)
            }
            (Wish::Always, _) => Some(ALWAYS),
        };
        let flush = Flush::of_wish(&self.wanted(), line);
        line.map_or_else(|| self.remove(WANTED, flush), |line| self.write(WANTED, format!("{line}\n").as_bytes(), flush))
    }

    /// Takes the record lock on `ombrad.lock` until the process ends (`fcntl(F_SETLK)`). `Some`: the process with this ID
    /// has it, and so it owns the rules. A child of an old daemon cannot stay alive with it: the profile keeps each child in the
    /// process group that launchd ends. `Err`: the lock could not be made for another reason, and the start continues.
    pub fn lock(&mut self) -> Result<Option<libc::pid_t>, Error> {
        if self.lock.is_some() {
            return Ok(None);
        }
        let file = self.make_file(LOCK, libc::O_RDWR)?;
        // Two times: the other process can end between the two calls.
        for _ in 0..2 {
            // SAFETY: the descriptor is open, and F_SETLK reads one `flock` from the pointer.
            if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &raw const WHOLE_FILE) } == 0 {
                self.lock = Some(file);
                return Ok(None);
            }
            let error = Error::last("record lock");
            if error.code != libc::EAGAIN && error.code != libc::EACCES {
                return Err(error);
            }
            if let Some(owner) = lock_owner(&file)? {
                return Ok(Some(owner));
            }
        }
        Err(Error::new("record lock", libc::EAGAIN))
    }

    /// The process that has the record lock. Only for `--cleanup`, which must never have the lock itself: the next daemon sends
    /// `SIGKILL` to a holder with its own program path (DESIGN §5.2). In the daemon, this call would free the lock.
    pub fn lock_owner(&self) -> Result<Option<libc::pid_t>, Error> {
        match self.open_file(LOCK, libc::O_RDONLY) {
            Err(error) if error.code == libc::ENOENT => Ok(None),
            file => lock_owner(&file?),
        }
    }

    /// The stored settings, and the names of the bad fields (`Settings::read`), which have their lines in the log already. An absent
    /// file gives the defaults and no name. A file that cannot be read is as one that is no JSON: strict mode on, `lan` off (N18).
    /// If the kill switch is one of the bad fields, `wanted` tells it: a damaged settings file must not change the wish. Only the line of
    /// one boot says that the switch is off. In each other case nobody knows, also without a wish, and the switch is on
    /// (code-pre-sandbox PS-9).
    pub fn load_settings(&self) -> (Settings, Vec<&'static str>) {
        let text = match self.read(SETTINGS, MAX_READ) {
            Ok(None) => return (Settings::default(), Vec::new()),
            Ok(Some(text)) => text,
            Err(error) => {
                warn(error);
                Vec::new()
            }
        };
        let (mut settings, bad) = Settings::read(&text);
        for field in &bad {
            tracing::warn!(step = "settings.json", field, "bad value");
        }
        if bad.iter().any(|field| ["all", "killSwitch"].contains(field)) {
            settings.kill_switch = !self.wanted().is_ok_and(|line| line.is_some_and(|line| is_session(&line)));
        }
        (settings, bad)
    }

    /// Stores the settings. While the wish is on, a change of the kill switch also changes `wanted`, in the order of DESIGN §5.9: a
    /// stop or an error between the two writes always leaves `always`, the closed side. The next start repairs it.
    pub fn save_settings(&self, settings: &Settings) -> Result<(), Error> {
        let wanted = self.wanted();
        let changes = wanted != Ok(None) && settings.kill_switch != (wanted == Ok(Some(ALWAYS.to_owned())));
        if changes && settings.kill_switch {
            self.set_wish(Wish::Always)?;
        }
        self.write(SETTINGS, to_json(settings).as_bytes(), Flush::Full)?;
        if changes && !settings.kill_switch { self.set_wish(Wish::ThisBoot) } else { Ok(()) }
    }

    /// The user of the Mac who logged in to the account (N14). `None`: nobody, also for a damaged file. Then nobody gets the
    /// account number.
    pub fn login_user(&self) -> Option<libc::uid_t> {
        let line = self.read(LOGIN_USER, MAX_READ).unwrap_or_else(|error| {
            warn(error);
            None
        })?;
        let user = str::from_utf8(&line).ok().and_then(|line| line.trim_end().parse().ok());
        // Refuses the other forms that `parse` accepts, as "+501".
        let user = user.filter(|user: &libc::uid_t| format!("{user}\n").as_bytes() == line);
        if user.is_none() {
            warn(Error::new("content of login-user", 0));
        }
        user
    }

    /// Stores the user at a login. `None`: a log out, or a delete of the account.
    pub fn set_login_user(&self, user: Option<libc::uid_t>) -> Result<(), Error> {
        user.map_or_else(
            || self.remove(LOGIN_USER, Flush::Full),
            |user| self.write(LOGIN_USER, format!("{user}\n").as_bytes(), Flush::Full),
        )
    }

    /// Adds 1 to `starts` and gives the count of this boot. 3 or more is recovery mode (DESIGN §5.2.1).
    pub fn count_start(&self) -> Result<u32, Error> {
        // With an `Err` here, or for a file that cannot be read, a crash loop would never lead to recovery mode.
        let boot = self.boot.as_deref().unwrap_or_else(|error| {
            warn(*error);
            NO_BOOT_ID
        });
        // A wrong file, a damaged line and a line of another boot count as 0. The write replaces them.
        let line = self.read(STARTS, MAX_READ).ok().flatten().unwrap_or_default();
        let old = String::from_utf8_lossy(&line)
            .trim_end()
            .rsplit_once(' ')
            .filter(|(session, _)| *session == boot)
            .and_then(|(_, count)| count.parse::<u32>().ok())
            .unwrap_or(0);
        let count = old.saturating_add(1);
        self.write(STARTS, format!("{boot} {count}\n").as_bytes(), Flush::Full)?;
        Ok(count)
    }

    /// Deletes `starts`. To delete an absent file is a success.
    pub fn clear_starts(&self) -> Result<(), Error> {
        self.delete(STARTS)
    }

    /// Before `Control` ends the daemon for rules that `pfctl` cannot remove in the sandbox (DESIGN §5.7.6, LO-3): `starts_open` is
    /// then true until the next restart of the Mac. `Err`: do not end, because the next start would lock again. So it is also an
    /// `Err` if this boot has the mark already, and the daemon ends for this reason one time in each boot at most.
    pub fn mark_open_start(&self) -> Result<(), Error> {
        if self.starts_open() {
            return Err(Error::new("a second mark of an open start", 0));
        }
        let boot = self.boot.as_deref().map_err(|error| *error)?;
        self.write(OPEN_START, format!("{boot}\n").as_bytes(), Flush::Full)
    }

    /// The mark of this boot is there. A file that is damaged, wrong or from another boot is no mark: the lock then comes first, as
    /// always.
    pub fn starts_open(&self) -> bool {
        let line = self.read(OPEN_START, MAX_READ).ok().flatten();
        self.boot.as_ref().is_ok_and(|boot| line.is_some_and(|line| line == format!("{boot}\n").as_bytes()))
    }

    /// `ombrad.log` for `Log::open`.
    pub fn open_log(&self) -> Result<File, Error> {
        self.make_file(LOG, libc::O_WRONLY | libc::O_APPEND)
    }

    /// `detailed.log` for `Log::set_detailed`. Only with the setting `detailedLog`: it has addresses and places (N15).
    pub fn open_detailed(&self) -> Result<File, Error> {
        self.make_file(DETAILED, libc::O_WRONLY | libc::O_APPEND)
    }

    /// Deletes `detailed.log`: at the end of the setting, at a log out, at a delete of the account, and at a start without the
    /// setting, because the process can stop before the delete. First call `Log::set_detailed(None)`: else its open file lives on.
    pub fn delete_detailed(&self) -> Result<(), Error> {
        self.remove(DETAILED, Flush::Full)
    }

    /// The text of `ombrad.log` for the command `log`. `detailed` adds the text of `detailed.log`, if there is one. A file that
    /// cannot be read gives its error as text: the user sees it in the diagnostics.
    pub fn read_log(&self, detailed: bool) -> String {
        let text = |name, limit| match self.read(name, limit) {
            Ok(text) => text.map(|text| String::from_utf8_lossy(&text).into_owned()),
            Err(error) => Some(format!("{error}\n")),
        };
        let mut all = text(LOG, log::LIMIT).unwrap_or_default();
        if let Some(text) = detailed.then(|| text(DETAILED, log::DETAILED_LIMIT)).flatten() {
            all += "\ndetailed.log\n";
            all += &text;
        }
        all
    }

    /// Looks at `core/config.json` before the core opens it by its path: the core would wait for ever at a pipe, or fill the memory with
    /// a very large file. A config of a wrong kind, owner or size gets the name `CORE_REFUSED`, and the core starts without an account, as
    /// after a file that is no JSON (code-pre-sandbox PS-3). An absent file is good. Call it before the sandbox, which permits the rename
    /// only for a normal file. `Err`: do not start the core. This is also so for an absent folder: only a new start can make it
    /// (code-pre-sandbox PS-8).
    pub fn check_core(&self) -> Result<(), Error> {
        let core = self.open_in(&self.folder, CORE, libc::O_RDONLY | libc::O_DIRECTORY)?;
        let Error { step, code } = match self.open_in(&core, CORE_CONFIG, libc::O_RDONLY).map(|config| config.metadata()) {
            Err(error) if error.code == libc::ENOENT => return Ok(()),
            Err(error) if is_wrong_kind(error) => error,
            Err(error) => return Err(error),
            Ok(Ok(data)) if data.len() <= MAX_CORE_CONFIG => return Ok(()),
            Ok(Ok(_)) => Error::new("size of the config", 0),
            Ok(Err(error)) => return Err(Error::io("fstat of core/config.json", &error)),
        };
        // SAFETY: the folder is open, and both names end with a NUL. The rename follows no link.
        if unsafe { libc::renameat(core.as_raw_fd(), CORE_CONFIG.as_ptr(), core.as_raw_fd(), CORE_REFUSED.as_ptr()) } != 0 {
            return Err(Error::last("rename of core/config.json"));
        }
        tracing::warn!(step, code, "core/config.json is set aside");
        Ok(())
    }

    /// The line in `wanted`. `None`: the file is absent. A text that is no UTF-8 stays a damaged one.
    fn wanted(&self) -> Result<Option<String>, Error> {
        Ok(self.read(WANTED, MAX_READ)?.map(|line| String::from_utf8_lossy(&line).trim_end_matches('\n').to_owned()))
    }

    fn open_file(&self, name: &CStr, flags: c_int) -> Result<File, Error> {
        self.open_in(&self.folder, name, flags)
    }

    /// Opens a file whose old content is not necessary, and makes an absent one. A wrong file with this name would stay for ever, so it
    /// loses the name, and the open is tried one more time (code-pre-sandbox PS-3). A folder keeps it, and is an error.
    fn make_file(&self, name: &CStr, flags: c_int) -> Result<File, Error> {
        let open = || self.open_file(name, flags | libc::O_CREAT);
        match open() {
            Err(error) if is_wrong_kind(error) => {
                warn(error);
                self.delete(name)?;
                open()
            }
            opened => opened,
        }
    }

    /// The safe open of DESIGN §5.9 (PI-6): a link, or a file that is not only ours, is an error. Its content is not touched.
    /// With `O_DIRECTORY` it opens only a folder: the kernel refuses each other kind.
    fn open_in(&self, folder: &File, name: &CStr, flags: c_int) -> Result<File, Error> {
        // O_NONBLOCK: the open of a pipe would wait and stop the start. A normal file ignores the flag.
        let flags = flags | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK;
        let mode: c_int = 0o600;
        // SAFETY: the folder is open, `name` ends with a NUL, and O_CREAT gets its mode as an `int`, as C passes it.
        let fd = unsafe { libc::openat(folder.as_raw_fd(), name.as_ptr(), flags, mode) };
        if fd < 0 {
            return Err(Error::last("open in the state folder"));
        }
        // SAFETY: `openat` made this descriptor, and nobody else has it.
        let file = unsafe { File::from_raw_fd(fd) };
        let data = file.metadata().map_err(|error| Error::io("fstat in the state folder", &error))?;
        let right_kind = flags & libc::O_DIRECTORY != 0 || data.is_file() && data.nlink() == 1;
        if right_kind && data.uid() == self.owner { Ok(file) } else { Err(Error::new(WRONG_KIND, 0)) }
    }

    /// At most `limit` bytes. `None`: the file is absent.
    fn read(&self, name: &CStr, limit: u64) -> Result<Option<Vec<u8>>, Error> {
        let file = match self.open_file(name, libc::O_RDONLY) {
            Err(error) if error.code == libc::ENOENT => return Ok(None),
            file => file?,
        };
        let mut content = Vec::new();
        file.take(limit).read_to_end(&mut content).map_err(|error| Error::io("read in the state folder", &error))?;
        Ok(Some(content))
    }

    /// The atomic write of DESIGN §5.9. After an `Err` the old file is there, or the new one is there but not yet safe on the disk.
    fn write(&self, name: &CStr, content: &[u8], flush: Flush) -> Result<(), Error> {
        // A crash can leave a new file, and O_EXCL would refuse it at each later write. No test shows that O_EXCL is here (DESIGN
        // §5.9): only a race does.
        self.delete(NEW)?;
        let mut file = self.open_file(NEW, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL)?;
        let written =
            file.write_all(content).and_then(|()| flush.run(&file)).map_err(|error| Error::io("write in the state folder", &error));
        let renamed = written.and_then(|()| {
            let folder = self.folder.as_raw_fd();
            // SAFETY: the folder is open, and both names end with a NUL.
            let result = unsafe { libc::renameat(folder, NEW.as_ptr(), folder, name.as_ptr()) };
            if result == 0 { Ok(()) } else { Err(Error::last("rename in the state folder")) }
        });
        if renamed.is_err() {
            let _ = self.delete(NEW);
        }
        renamed.and_then(|()| self.sync(flush))
    }

    fn delete(&self, name: &CStr) -> Result<(), Error> {
        // SAFETY: the folder is open, and `name` ends with a NUL. A link is deleted, not its target.
        if unsafe { libc::unlinkat(self.folder.as_raw_fd(), name.as_ptr(), 0) } == 0 {
            return Ok(());
        }
        let error = Error::last("delete in the state folder");
        if error.code == libc::ENOENT { Ok(()) } else { Err(error) }
    }

    /// The same, and it goes to the disk.
    fn remove(&self, name: &CStr, flush: Flush) -> Result<(), Error> {
        self.delete(name).and_then(|()| self.sync(flush))
    }

    /// The flush of a rename or a delete.
    fn sync(&self, flush: Flush) -> Result<(), Error> {
        #[cfg(test)]
        if tests::SYNC_FAILS.get() {
            return Err(Error::new("fsync of the state folder", libc::EIO));
        }
        flush.run(&self.folder).map_err(|error| Error::io("fsync of the state folder", &error))
    }
}

/// An entry of an access list goes before the mode 0700: another user could read the account number and delete the wish
/// (code-pre-sandbox PS-5). The lists of the files in the folder do not matter, because then nobody else comes to them. It works only
/// before the sandbox. Without a list there is no change, so that an open in the sandbox works (`give_up` in `main.rs`).
fn clear_access_list(folder: &File) -> Result<(), Error> {
    const STEP: &str = "access list of the state folder";
    /// The only kind of list on macOS.
    const ACL_TYPE_EXTENDED: c_int = 0x100;
    // The declarations of `sys/acl.h`. The functions are in libSystem.
    unsafe extern "C" {
        fn acl_init(count: c_int) -> *mut c_void;
        fn acl_get_fd_np(fd: c_int, kind: c_int) -> *mut c_void;
        fn acl_set_fd_np(fd: c_int, list: *mut c_void, kind: c_int) -> c_int;
    }
    // SAFETY: the folder is open.
    if unsafe { acl_get_fd_np(folder.as_raw_fd(), ACL_TYPE_EXTENDED) }.is_null() {
        let error = Error::last(STEP);
        return if error.code == libc::ENOENT { Ok(()) } else { Err(error) };
    }
    // SAFETY: the folder is open, and the list is new and empty. A null pointer is an error of the call. The two small lists stay in
    // memory: this is a rare case, and one time in a process.
    if unsafe { acl_set_fd_np(folder.as_raw_fd(), acl_init(1), ACL_TYPE_EXTENDED) } == 0 { Ok(()) } else { Err(Error::last(STEP)) }
}

/// The file is there, and it is no normal file of ours: a link, a socket, a pipe without a reader, or what `open_in` refuses.
fn is_wrong_kind(error: Error) -> bool {
    error.step == WRONG_KIND || [libc::ELOOP, libc::EOPNOTSUPP, libc::ENXIO].contains(&error.code)
}

/// Keeps the account number out of Time Machine, also after a restore made a new folder (OR-17). It never stops the start: the
/// next start tries again. It works only before the sandbox: the profile denies each change of an attribute in the folder.
fn exclude_from_backup(folder: &File) {
    let (name, value) = (BACKUP_ATTRIBUTE.as_ptr(), BACKUP_VALUE.as_ptr().cast());
    // SAFETY: the folder is open, the name ends with a NUL, and the value has the given length. XATTR_CREATE never replaces a value.
    let _ = unsafe { libc::fsetxattr(folder.as_raw_fd(), name, value, BACKUP_VALUE.len(), 0, libc::XATTR_CREATE) };
}

/// A fault that does not stop the caller (DESIGN §5.11).
fn warn(Error { step, code }: Error) {
    tracing::warn!(step, code, "failed");
}

/// For the record lock. `l_whence` 0 is SEEK_SET. With the length 0 the lock is for the whole file.
static WHOLE_FILE: libc::flock = libc::flock { l_start: 0, l_len: 0, l_pid: 0, l_type: libc::F_WRLCK, l_whence: 0 };

/// The other process that has the record lock on this file.
fn lock_owner(file: &File) -> Result<Option<libc::pid_t>, Error> {
    let mut range = WHOLE_FILE;
    // SAFETY: the descriptor is open, and F_GETLK reads and writes one `flock` at the pointer.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETLK, &raw mut range) } != 0 {
        return Err(Error::last("owner of the record lock"));
    }
    match range.l_pid {
        _ if range.l_type == libc::F_UNLCK => Ok(None),
        // For a lock of another kind (`flock`) the ID is -1. `--cleanup` must never send a signal to -1: this is each process.
        owner if owner > 0 => Ok(Some(owner)),
        _ => Err(Error::new("owner of the record lock", 0)),
    }
}

/// A UUID that is new at each boot. No root is necessary.
fn boot_session() -> Result<String, Error> {
    const STEP: &str = "sysctl kern.bootsessionuuid";
    let value = sysctl(c"kern.bootsessionuuid").map_err(|error| Error::io(STEP, &error))?;
    let text = CStr::from_bytes_until_nul(&value).ok().and_then(|text| text.to_str().ok());
    text.filter(|text| is_session(text)).map(str::to_owned).ok_or(Error::new(STEP, 0))
}

/// The form of a UUID. Only a line of this form can be from another boot: each other one is damaged, and the wish is then on.
fn is_session(text: &str) -> bool {
    text.len() == 36
        && text
            .bytes()
            .enumerate()
            .all(|(place, byte)| if [8, 13, 18, 23].contains(&place) { byte == b'-' } else { byte.is_ascii_hexdigit() })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{
        protocol::{Hosting, Place, Transport},
        sys::fake::log_of,
    };
    use std::{
        cell::{Cell, RefCell},
        env,
        ffi::CString,
        fs,
        io::{BufRead, BufReader},
        os::unix::{ffi::OsStrExt, fs::symlink},
        path::PathBuf,
        process::{self, Child, Command, Stdio},
        sync::atomic::{AtomicU32, Ordering},
        time::UNIX_EPOCH,
    };

    thread_local! {
        /// Each `fsync` of the folder fails in this thread: the new file is there, and the caller gets an error.
        pub static SYNC_FAILS: Cell<bool> = const { Cell::new(false) };
        /// Each flush of this thread, of a file and of the folder.
        pub(super) static FLUSHES: RefCell<Vec<Flush>> = const { RefCell::new(Vec::new()) };
    }

    /// A temporary folder that goes away at the end. The state folder is `state` in it. Links go to files next to it. The name has
    /// the time and not the process ID: an aborted run leaves its folder, and a later run can get the same ID.
    pub struct Temp(PathBuf);

    impl Temp {
        pub fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = env::temp_dir().join(format!(
                "ombrad-files-{}-{}",
                UNIX_EPOCH.elapsed().unwrap().as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        pub fn outside(&self) -> PathBuf {
            self.0.join("outside")
        }

        pub fn state(&self) -> PathBuf {
            self.0.join("state")
        }

        pub fn file(&self, name: &str) -> PathBuf {
            self.state().join(name)
        }

        pub fn open(&self) -> Result<Files, Error> {
            Files::open(&self.state(), user())
        }

        /// All names in the state folder, without the folder that each open makes.
        pub fn names(&self) -> Vec<String> {
            let names = fs::read_dir(self.state()).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.filter(|name| name != "core").collect();
            names.sort();
            names
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            for folder in [&self.0, &self.state()] {
                if fs::symlink_metadata(folder).is_ok_and(|data| data.is_dir()) {
                    let _ = fs::set_permissions(folder, Permissions::from_mode(0o700));
                }
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn user() -> libc::uid_t {
        // SAFETY: `getuid` has no arguments and cannot fail.
        unsafe { libc::getuid() }
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().mode() & 0o7777
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
    }

    /// The lines of `ls -lde`: one, and one more for each entry of the access list.
    fn access_lines(path: &Path) -> usize {
        let output = Command::new("/bin/ls").arg("-lde").arg(path).output().unwrap();
        assert!(output.status.success());
        output.stdout.iter().filter(|byte| **byte == b'\n').count()
    }

    /// As `chmod -R +a` on the parent folder does it.
    fn add_entry(path: &Path) -> usize {
        let entry = "group:everyone allow list,search,read,write,delete,file_inherit,directory_inherit";
        assert!(Command::new("/bin/chmod").args(["+a", entry]).arg(path).status().unwrap().success());
        access_lines(path)
    }

    fn make_folder(path: &Path, mode: u32) {
        fs::create_dir(path).unwrap();
        set_mode(path, mode);
    }

    pub fn c_path(path: &Path) -> CString {
        CString::new(path.as_os_str().as_bytes()).unwrap()
    }

    fn make_pipe(path: &Path) {
        // SAFETY: the path ends with a NUL.
        assert_eq!(unsafe { libc::mkfifo(c_path(path).as_ptr(), 0o600) }, 0);
    }

    fn attribute(path: &Path) -> Option<Vec<u8>> {
        let mut value = vec![0_u8; 256];
        // SAFETY: both texts end with a NUL, and the kernel writes at most `value.len()` bytes.
        let size = unsafe {
            libc::getxattr(
                c_path(path).as_ptr(),
                BACKUP_ATTRIBUTE.as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
                0,
                libc::XATTR_NOFOLLOW,
            )
        };
        value.truncate(usize::try_from(size).ok()?);
        Some(value)
    }

    fn other_settings() -> Settings {
        Settings { entry: Place::One("relay-1".into()), transport: Transport::TcpTls, lan: false, ..Settings::default() }
    }

    /// The settings of a file that cannot be read (N18), without a file that says that the kill switch is off (code-pre-sandbox PS-9).
    fn closed_settings() -> Settings {
        Settings { strict: true, lan: false, kill_switch: true, ..Settings::default() }
    }

    const NAMES: [&str; 6] = ["wanted", "settings.json", "login-user", "ombrad.lock", "ombrad.log", "detailed.log"];

    /// The answer of each of these files to a read. An error is right for a wrong file with this name.
    fn opened_files(files: &Files) -> [(&'static str, Result<(), Error>); 6] {
        let results = [
            files.wanted().map(drop),
            files.read(SETTINGS, MAX_READ).map(drop),
            files.read(LOGIN_USER, MAX_READ).map(drop),
            files.lock_owner().map(drop),
            files.read(LOG, MAX_READ).map(drop),
            files.read(DETAILED, MAX_READ).map(drop),
        ];
        std::array::from_fn(|n| (NAMES[n], results[n]))
    }

    /// The same for the three files that the daemon opens to write in them.
    fn made_files(files: &mut Files) -> [(&'static str, Result<(), Error>); 3] {
        let results = [files.lock().map(drop), files.open_log().map(drop), files.open_detailed().map(drop)];
        std::array::from_fn(|n| (NAMES[n + 3], results[n]))
    }

    /// The same folder at the first start after a restart of the Mac.
    fn after_restart(temp: &Temp) -> Files {
        Files { boot: Ok("00000000-0000-4000-8000-000000000001".into()), ..temp.open().unwrap() }
    }

    /// The lines of the log.
    fn lines<T>(body: impl FnOnce() -> T) -> Vec<String> {
        log_of(body).1.into_iter().map(|line| line.text).collect()
    }

    // The table of DESIGN §5.2 step 3, row 1.
    #[test]
    fn an_absent_folder_is_made_for_the_owner_only_and_the_wish_is_off() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        assert!(!files.wish());
        assert_eq!(mode(&temp.state()), 0o700);
        assert!(fs::symlink_metadata(temp.state()).unwrap().is_dir());
        assert!(temp.names().is_empty());
    }

    // Row 1 with a write error: nobody asked for the VPN, so a full disk must not lock the Mac.
    #[test]
    fn an_absent_folder_that_cannot_be_made_is_the_one_error_with_the_wish_off_and_the_next_start_makes_it() {
        let temp = Temp::new();
        set_mode(&temp.0, 0o500);
        assert_eq!(temp.open().unwrap_err(), Error::new(NO_FOLDER, libc::EACCES));
        set_mode(&temp.0, 0o700);
        assert_eq!(temp.open().unwrap().set_wish(Wish::ThisBoot), Ok(()));
    }

    /// The profile permits no new folder (DESIGN §9.3), so the core cannot make it.
    #[test]
    fn each_open_makes_the_folder_of_the_core_and_keeps_an_old_one() {
        let temp = Temp::new();
        temp.open().unwrap();
        let core = temp.file("core");
        assert_eq!(mode(&core), 0o700);
        fs::write(core.join("config.json"), "text").unwrap();
        temp.open().unwrap();
        assert_eq!(fs::read_to_string(core.join("config.json")).unwrap(), "text");

        // An error does not stop the start: `check_core` finds it.
        fs::remove_dir_all(&core).unwrap();
        fs::write(&core, "").unwrap();
        temp.open().unwrap().set_wish(Wish::ThisBoot).unwrap();
    }

    /// Before code-pre-sandbox PS-3, each wrong config was an error, at this start and at each later one. Now it gets another name, and the
    /// start goes on.
    #[test]
    fn the_core_gets_only_a_normal_config_of_a_normal_size() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        let (core, config, refused) = (temp.file("core"), temp.file("core/config.json"), temp.file("core/config-backup-refused.json"));
        let size = |size| File::create(&config).unwrap().set_len(size).unwrap();
        assert_eq!(files.check_core(), Ok(()), "no config");
        size(16 << 20);
        assert_eq!(lines(|| files.check_core().unwrap()), [""; 0], "a large config");
        assert!(config.exists() && !refused.exists());

        fs::write(temp.outside(), "text").unwrap();
        type Make = fn(&Path, &Path);
        let makes: [(&str, Make); 5] = [
            ("too large", |_, config| {
                fs::write(config, "large").unwrap();
                File::options().write(true).open(config).unwrap().set_len((16 << 20) + 1).unwrap();
            }),
            ("a pipe", |_, config| make_pipe(config)),
            ("two links", |outside, config| fs::hard_link(outside, config).unwrap()),
            ("a link", |outside, config| symlink(outside, config).unwrap()),
            ("a folder", |_, config| {
                fs::remove_file(config.with_file_name("config-backup-refused.json")).unwrap();
                fs::create_dir(config).unwrap();
            }),
        ];
        for (kind, make) in makes {
            fs::remove_file(&config).ok();
            make(&temp.outside(), &config);
            let number = fs::symlink_metadata(&config).unwrap().ino();
            let lines = lines(|| assert_eq!(files.check_core(), Ok(()), "{kind}"));
            assert!(matches!(&lines[..], [line] if line.starts_with("core/config.json is set aside step=")), "{kind}: {lines:?}");
            // The same file with the other name. The second start finds no config.
            assert_eq!(fs::symlink_metadata(&refused).unwrap().ino(), number, "{kind}");
            assert!(fs::symlink_metadata(&config).is_err(), "{kind}");
            assert_eq!(files.check_core(), Ok(()), "{kind}");
            if kind == "too large" {
                assert!(fs::read(&refused).unwrap().starts_with(b"large"));
            }
        }
        assert_eq!(fs::read_to_string(temp.outside()).unwrap(), "text");

        // The folder of the core. A new start makes an absent one, and the core cannot do it in the sandbox (code-pre-sandbox PS-8).
        assert!(Files { owner: user() + 1, ..temp.open().unwrap() }.check_core().is_err(), "another owner");
        fs::remove_dir_all(&core).unwrap();
        assert_eq!(files.check_core().unwrap_err().code, libc::ENOENT, "no folder");
        assert_eq!(temp.open().unwrap().check_core(), Ok(()));
        fs::remove_dir(&core).unwrap();
        symlink(&temp.0, &core).unwrap();
        assert!(files.check_core().is_err(), "a link to a folder");
    }

    // Row 2.
    #[test]
    fn in_a_good_folder_the_wish_is_on_if_the_file_exists_and_off_if_it_is_absent() {
        let temp = Temp::new();
        make_folder(&temp.state(), 0o700);
        assert!(!temp.open().unwrap().wish());
        fs::write(temp.file("wanted"), "").unwrap();
        assert!(temp.open().unwrap().wish());
    }

    // Row 2, "on for each other result".
    #[test]
    fn the_wish_is_on_for_each_result_that_is_not_a_clean_absent() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        let wanted = temp.file("wanted");

        symlink(temp.0.join("nothing"), &wanted).unwrap();
        assert!(files.wish(), "a link to nothing");
        fs::remove_file(&wanted).unwrap();

        make_pipe(&wanted);
        assert!(files.wish(), "a pipe");
        fs::remove_file(&wanted).unwrap();

        fs::create_dir(&wanted).unwrap();
        assert!(files.wish(), "a folder");
        fs::remove_dir(&wanted).unwrap();

        fs::write(&wanted, "").unwrap();
        fs::hard_link(&wanted, temp.outside()).unwrap();
        assert!(files.wish(), "two links");
        fs::remove_file(&wanted).unwrap();
        assert!(!files.wish());

        // No search right: the kernel does not tell if the file exists.
        set_mode(&temp.state(), 0o600);
        assert!(files.wish(), "an error");
    }

    // Row 3 (PI-7).
    #[test]
    fn a_wrong_mode_is_repaired_and_the_wish_stays() {
        for wrong in [0o755, 0o777, 0o1700, 0o2700, 0o500] {
            let temp = Temp::new();
            fs::create_dir(temp.state()).unwrap();
            fs::write(temp.file("wanted"), "").unwrap();
            set_mode(&temp.state(), wrong);
            // An access list goes before the mode, and each new file inherits this entry (code-pre-sandbox PS-5).
            assert_eq!(add_entry(&temp.state()), 2);
            let files = temp.open().unwrap();
            assert!(files.wish());
            assert_eq!((mode(&temp.state()), access_lines(&temp.state())), (0o700, 1), "{wrong:o}");
            files.save_settings(&Settings::default()).unwrap();
            assert_eq!(access_lines(&temp.file("settings.json")), 1);

            files.set_wish(Wish::Off).unwrap();
            set_mode(&temp.state(), wrong);
            assert!(!temp.open().unwrap().wish());
            assert_eq!(mode(&temp.state()), 0o700, "{wrong:o}");
        }
        // A list that stays is a fault: another user can have changed each file.
        let temp = Temp::new();
        temp.open().unwrap();
        add_entry(&temp.state());
        // SAFETY: the path ends with a NUL.
        let flag = |flag| assert_eq!(unsafe { libc::chflags(c_path(&temp.state()).as_ptr(), flag) }, 0);
        flag(libc::UF_IMMUTABLE);
        let result = temp.open();
        flag(0);
        assert_eq!(result.unwrap_err(), Error::new("access list of the state folder", libc::EPERM));
    }

    // Row 4.
    #[test]
    fn a_link_in_place_of_the_folder_is_an_error_and_its_target_is_not_touched() {
        let temp = Temp::new();
        make_folder(&temp.outside(), 0o755);
        symlink(temp.outside(), temp.state()).unwrap();
        assert!(temp.open().is_err());
        assert_eq!(mode(&temp.outside()), 0o755);
        assert_eq!(attribute(&temp.outside()), None);
        assert_eq!(fs::read_dir(temp.outside()).unwrap().count(), 0);

        fs::remove_file(temp.state()).unwrap();
        symlink(temp.0.join("nothing"), temp.state()).unwrap();
        assert!(temp.open().is_err());
        assert!(!temp.0.join("nothing").exists());
    }

    // Row 4.
    #[test]
    fn a_folder_of_another_owner_is_an_error_and_is_not_touched() {
        let temp = Temp::new();
        make_folder(&temp.state(), 0o755);
        fs::write(temp.file("wanted"), "").unwrap();
        assert_eq!(Files::open(&temp.state(), user() + 1).unwrap_err(), Error::new("owner of the state folder", 0));
        assert_eq!(mode(&temp.state()), 0o755);
        assert_eq!(attribute(&temp.state()), None);
    }

    // Row 4.
    #[test]
    fn something_that_is_no_folder_or_another_error_is_an_error() {
        let temp = Temp::new();
        fs::write(temp.state(), "text").unwrap();
        assert_eq!(temp.open().unwrap_err().code, libc::ENOTDIR);
        assert_eq!(fs::read_to_string(temp.state()).unwrap(), "text");
        // Below a file: the kernel does not say "absent".
        assert_eq!(Files::open(&temp.state().join("deeper"), user()).unwrap_err().code, libc::ENOTDIR);
        fs::remove_file(temp.state()).unwrap();

        make_pipe(&temp.state());
        assert_eq!(temp.open().unwrap_err().code, libc::ENOTDIR);
        fs::remove_file(temp.state()).unwrap();

        make_folder(&temp.state(), 0);
        assert_eq!(temp.open().unwrap_err().code, libc::EACCES);
        assert_eq!(mode(&temp.state()), 0);
    }

    #[test]
    fn the_wish_is_stored_and_deleted_and_both_work_two_times() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        let this_boot = format!("{}\n", boot_session().unwrap());
        for (wish, line) in [
            (Wish::ThisBoot, Some(this_boot.as_str())),
            (Wish::ThisBoot, Some(&this_boot)),
            (Wish::Off, None),
            (Wish::Off, None),
            (Wish::Always, Some("always\n")),
            (Wish::on(true), Some("always\n")),
            (Wish::on(false), Some(&this_boot)),
        ] {
            files.set_wish(wish).unwrap();
            let on = line.is_some();
            assert_eq!(fs::read_to_string(temp.file("wanted")).ok().as_deref(), line);
            assert_eq!((files.wish(), temp.open().unwrap().wish()), (on, on));
            assert_eq!(temp.names(), if on { vec!["wanted"] } else { vec![] });
        }
        assert_eq!(mode(&temp.file("wanted")), 0o600);
    }

    /// The table of DESIGN §5.9: the line, then the wish and the file at a start in this boot, in another boot, and in a boot whose ID
    /// cannot be read (SE-15).
    #[test]
    fn at_a_start_only_an_absent_file_or_the_id_of_another_boot_turns_the_wish_off() {
        let this_boot = boot_session().unwrap();
        let other = "11111111-2222-4333-8444-55555555ABCD";
        for (line, wishes) in [
            (None, [false, false, false]),
            (Some(format!("{this_boot}\n")), [true, false, true]),
            // As a shell can write it.
            (Some(this_boot.clone()), [true, false, true]),
            (Some(this_boot.to_lowercase()), [true, false, true]),
            (Some(format!("{other}\n")), [false, false, true]),
            (Some("always\n".into()), [true; 3]),
            // Empty and damaged. Before this version, the file was always empty.
            (Some(String::new()), [true; 3]),
            (Some("\n".into()), [true; 3]),
            (Some("never\n".into()), [true; 3]),
            (Some(other[..35].into()), [true; 3]),
            (Some(format!("{other}0")), [true; 3]),
            (Some(format!(" {other}")), [true; 3]),
            (Some(format!("{other}\n{other}\n")), [true; 3]),
            (Some(other.replace('-', "0")), [true; 3]),
            (Some(other.replace('A', "x")), [true; 3]),
            (Some(format!("{other}{:16384}", "")), [true; 3]),
        ] {
            let temp = Temp::new();
            let boots = [boot_session(), after_restart(&temp).boot, Err(Error::new("sysctl", libc::ENOENT))];
            for (boot, wish) in boots.into_iter().zip(wishes) {
                if let Some(line) = &line {
                    fs::write(temp.file("wanted"), line).unwrap();
                }
                let files = Files { boot, ..temp.open().unwrap() };
                assert_eq!(files.wish(), wish, "{line:?} {:?}", files.boot);
                // The file stays exactly with the wish, so a second look has the same answer.
                assert_eq!((fs::read_to_string(temp.file("wanted")).ok(), files.wish()), (line.clone().filter(|_| wish), wish));
            }
        }
    }

    #[test]
    fn a_boot_without_an_id_stores_the_closed_side_and_has_a_line_in_the_log() {
        let temp = Temp::new();
        let files = Files { boot: Err(Error::new("sysctl", libc::ENOENT)), ..temp.open().unwrap() };
        assert_eq!(lines(|| files.set_wish(Wish::ThisBoot).unwrap()), ["failed step=sysctl code=2"]);
        assert_eq!(fs::read_to_string(temp.file("wanted")).unwrap(), "always\n");
        // A crash loop must lead to recovery mode in this boot too.
        assert_eq!([files.count_start(), files.count_start(), files.count_start()], [Ok(1), Ok(2), Ok(3)]);
        files.set_wish(Wish::Off).unwrap();
        assert!(!files.wish());
    }

    /// The kinds of flush that `body` uses, in their order.
    fn flushes<T>(body: impl FnOnce() -> T) -> Vec<Flush> {
        FLUSHES.take();
        body();
        FLUSHES.take()
    }

    /// A power failure ends the boot, and with it each wish that is only for this boot. So only the way to `always` and the way from it
    /// must wait for the drive. A damaged line is on after a restart too.
    #[test]
    fn only_a_wish_that_is_on_after_a_restart_or_replaces_one_waits_for_the_drive() {
        let session = boot_session().unwrap();
        let other = "11111111-2222-4333-8444-55555555ABCD";
        for (old, waits) in [
            (Ok(None), false),
            (Ok(Some(session.as_str())), false),
            (Ok(Some(other)), false),
            (Ok(Some("always")), true),
            (Ok(Some("")), true),
            (Ok(Some("never")), true),
            (Ok(Some(&session[..35])), true),
            (Err(Error::new("open in the state folder", libc::EACCES)), true),
        ] {
            let old = old.map(|line| line.map(str::to_owned));
            for (new, always) in [(None, false), (Some(session.as_str()), false), (Some("always"), true)] {
                let flush = if waits || always { Flush::Full } else { Flush::Order };
                assert_eq!(Flush::of_wish(&old, new), flush, "{old:?} {new:?}");
            }
        }
    }

    /// The same on the disk: one flush for the content, and one for the name. The content does not depend on the kind.
    #[test]
    fn a_connect_and_a_disconnect_do_not_wait_for_the_drive_and_the_kill_switch_does() {
        use Flush::{Full, Order};
        let temp = Temp::new();
        let files = temp.open().unwrap();
        let this_boot = format!("{}\n", boot_session().unwrap());
        for (wish, line, expected) in [
            (Wish::ThisBoot, Some(this_boot.as_str()), &[Order, Order][..]),
            (Wish::ThisBoot, Some(&this_boot), &[Order, Order]),
            (Wish::Off, None, &[Order]),
            (Wish::Off, None, &[Order]),
            (Wish::Always, Some("always\n"), &[Full, Full]),
            (Wish::Always, Some("always\n"), &[Full, Full]),
            (Wish::Off, None, &[Full]),
            (Wish::ThisBoot, Some(&this_boot), &[Order, Order]),
            (Wish::Always, Some("always\n"), &[Full, Full]),
            (Wish::ThisBoot, Some(&this_boot), &[Full, Full]),
        ] {
            assert_eq!(flushes(|| files.set_wish(wish).unwrap()), expected, "{wish:?}");
            assert_eq!(fs::read_to_string(temp.file("wanted")).ok().as_deref(), line);
            assert_eq!((files.wish(), temp.names().len()), (line.is_some(), line.iter().len()));
        }

        // Both ways of the switch, with the settings. Then each other file.
        for kill_switch in [true, false] {
            let settings = Settings { kill_switch, ..Settings::default() };
            assert_eq!(flushes(|| files.save_settings(&settings).unwrap()), [Full; 4]);
            assert_eq!(files.wanted().unwrap().unwrap() == "always", kill_switch);
        }
        assert_eq!(flushes(|| files.save_settings(&Settings::default()).unwrap()), [Full; 2]);
        assert_eq!(flushes(|| files.set_login_user(Some(501)).unwrap()), [Full; 2]);
        assert_eq!(flushes(|| files.set_login_user(None).unwrap()), [Full]);
        assert_eq!(flushes(|| files.count_start().unwrap()), [Full; 2]);
        assert_eq!(flushes(|| files.mark_open_start().unwrap()), [Full; 2]);
        assert_eq!(flushes(|| files.delete_detailed().unwrap()), [Full]);

        // A boot without an ID stores `always`, and a wish of another boot goes away at the start.
        let unknown = Files { boot: Err(Error::new("sysctl", libc::ENOENT)), ..temp.open().unwrap() };
        assert_eq!(flushes(|| unknown.set_wish(Wish::ThisBoot).unwrap()), [Full; 2]);
        files.set_wish(Wish::ThisBoot).unwrap();
        assert_eq!(flushes(|| after_restart(&temp).wish()), [Order]);
    }

    /// `run` goes back to the full flush without a word, so the time of a connect would show it and no result.
    #[test]
    fn the_disk_of_this_mac_takes_the_flush_that_only_keeps_the_order() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        files.set_wish(Wish::ThisBoot).unwrap();
        for file in [&files.folder, &files.open_file(WANTED, libc::O_RDONLY).unwrap()] {
            // SAFETY: the call has no pointer, and the descriptor is open.
            assert_eq!(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_BARRIERFSYNC) }, 0);
        }
        // What takes neither of the two is an error, and never a success.
        let (socket, _other) = std::os::unix::net::UnixStream::pair().unwrap();
        let socket = File::from(std::os::fd::OwnedFd::from(socket));
        assert!([Flush::Order, Flush::Full].iter().all(|flush| flush.run(&socket).is_err()));
    }

    /// Only what nobody understands has a line. The two normal lines and an absent file have none.
    #[test]
    fn a_damaged_line_or_a_wrong_file_has_a_line_in_the_log() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        let look = |line: &str| {
            fs::write(temp.file("wanted"), line).unwrap();
            fs::write(temp.file("login-user"), line).unwrap();
            lines(|| (files.wish(), files.login_user()))
        };
        assert_eq!(look("text"), ["failed step=content of wanted code=0", "failed step=content of login-user code=0"]);
        assert_eq!(look("always\n").len(), 1);
        fs::remove_file(temp.file("wanted")).unwrap();
        fs::remove_file(temp.file("login-user")).unwrap();
        assert!(lines(|| (files.wish(), files.login_user())).is_empty());
        for name in ["wanted", "login-user", "settings.json"] {
            make_pipe(&temp.file(name));
        }
        let wrong = "failed step=wrong kind of file in the state folder code=0";
        assert_eq!(lines(|| (files.wish(), files.login_user())), [wrong, wrong]);
        assert_eq!(lines(|| files.load_settings()), [wrong, "bad value step=settings.json field=all"]);
        fs::remove_file(temp.file("settings.json")).unwrap();
        fs::write(temp.file("settings.json"), r#"{"lan":1,"keyAge":7}"#).unwrap();
        assert_eq!(
            lines(|| files.load_settings()),
            ["bad value step=settings.json field=lan", "bad value step=settings.json field=keyAge"]
        );
    }

    /// macOS refuses the second write for this flag, so the first one alone is on the disk: as after a stop between them.
    fn with_one_write(files: &Files, second: &Path, settings: &Settings) {
        // SAFETY: the path ends with a NUL.
        let flag = |flag| assert_eq!(unsafe { libc::chflags(c_path(second).as_ptr(), flag) }, 0);
        flag(libc::UF_IMMUTABLE);
        let result = files.save_settings(settings);
        flag(0);
        assert_eq!(result.unwrap_err().code, libc::EPERM);
    }

    /// The order of the two writes (DESIGN §5.9, SE-15).
    #[test]
    fn a_stop_between_the_two_writes_of_the_kill_switch_leaves_the_mac_locked_at_the_next_boot() {
        let with = Settings { kill_switch: true, ..other_settings() };
        for (from, to, second) in [(other_settings(), with.clone(), "settings.json"), (with, other_settings(), "wanted")] {
            let temp = Temp::new();
            let files = temp.open().unwrap();
            files.set_wish(Wish::on(from.kill_switch)).unwrap();
            files.save_settings(&from).unwrap();
            with_one_write(&files, &temp.file(second), &to);

            // Turning it on failed, or turning it off worked: the switch is off in both cases, and the wish is on one more time.
            let files = after_restart(&temp);
            assert!(files.wish());
            assert_eq!(files.load_settings(), (other_settings(), vec![]));
            files.set_wish(Wish::on(files.load_settings().0.kill_switch)).unwrap();
            assert!(!temp.open().unwrap().wish(), "one restart later");
        }
    }

    #[test]
    fn the_kill_switch_changes_the_file_of_the_wish_only_while_the_wish_is_on() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        let with = Settings { kill_switch: true, ..Settings::default() };
        files.save_settings(&with).unwrap();
        assert!(!files.wish());
        let this_boot = boot_session().unwrap();
        for (wish, settings, line) in [
            (Wish::ThisBoot, &Settings::default(), this_boot.as_str()),
            (Wish::ThisBoot, &with, "always"),
            (Wish::Always, &with, "always"),
            (Wish::Always, &Settings::default(), &this_boot),
        ] {
            files.set_wish(wish).unwrap();
            files.save_settings(settings).unwrap();
            assert_eq!(files.wanted(), Ok(Some(line.to_owned())));
        }
        files.set_wish(Wish::Off).unwrap();
        files.save_settings(&with).unwrap();
        assert_eq!((files.wanted(), files.load_settings().0), (Ok(None), with));
    }

    /// `wanted` is no field of the settings, so that their damage does not change the wish (DESIGN §5.9). Before code-pre-sandbox PS-9,
    /// the switch was off without a wish. Now only a `wanted` for one boot says that it is off.
    #[test]
    fn a_damaged_settings_file_does_not_end_the_kill_switch() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        for (text, field) in [("text", "all"), (r#"{"killSwitch":1,"strict":true,"lan":false}"#, "killSwitch")] {
            for (wish, kill_switch) in [(Wish::Always, true), (Wish::ThisBoot, false), (Wish::Off, true)] {
                fs::write(temp.file("settings.json"), text).unwrap();
                files.set_wish(wish).unwrap();
                assert_eq!(files.load_settings(), (Settings { kill_switch, ..closed_settings() }, vec![field]), "{wish:?}");
                assert_eq!(files.wish(), wish != Wish::Off, "the wish stays");
            }
            // Nobody knows the wish too.
            fs::write(temp.file("wanted"), "text").unwrap();
            assert!(files.load_settings().0.kill_switch && files.wish());
        }
        // A good field wins: then the last stop was between the two writes.
        files.set_wish(Wish::Always).unwrap();
        fs::write(temp.file("settings.json"), r#"{"killSwitch":false,"lan":1}"#).unwrap();
        assert!(!files.load_settings().0.kill_switch);
    }

    #[test]
    fn the_user_of_the_account_is_stored_and_a_damaged_file_is_nobody() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        assert_eq!(files.login_user(), None);
        for user in [501, 0, 502, libc::uid_t::MAX] {
            files.set_login_user(Some(user)).unwrap();
            assert_eq!(temp.open().unwrap().login_user(), Some(user));
        }
        assert_eq!(mode(&temp.file("login-user")), 0o600);
        for text in ["", "\n", "501", "+501\n", "0501\n", "501 \n", " 501\n", "501\n502\n", "-1\n", "4294967296\n", "root\n", "\u{661}\n"] {
            fs::write(temp.file("login-user"), text).unwrap();
            assert_eq!(files.login_user(), None, "{text:?}");
        }
        files.set_login_user(None).unwrap();
        files.set_login_user(None).unwrap();
        assert!(temp.names().is_empty());
    }

    /// The calls of `Control` at a log out (DESIGN §5.9, EX-125).
    #[test]
    fn a_log_out_keeps_only_strict_mode_the_local_network_and_the_hosting_rules_and_deletes_the_user_and_the_detailed_log() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        let hosting = Hosting { different: true, ..Hosting::default() };
        let settings = Settings { strict: true, kill_switch: true, detailed_log: true, hosting: hosting.clone(), ..other_settings() };
        files.set_wish(Wish::Always).unwrap();
        files.save_settings(&settings).unwrap();
        files.set_login_user(Some(501)).unwrap();
        files.open_detailed().unwrap().write_all(b"text").unwrap();
        files.open_log().unwrap();

        files.set_wish(Wish::Off).unwrap();
        files.save_settings(&settings.after_logout()).unwrap();
        files.set_login_user(None).unwrap();
        files.delete_detailed().unwrap();
        assert_eq!(temp.names(), ["ombrad.log", "settings.json"]);
        let kept = Settings { strict: true, lan: false, hosting, ..Settings::default() };
        assert_eq!(temp.open().unwrap().load_settings(), (kept, vec![]));
    }

    #[test]
    fn a_new_folder_and_an_old_folder_get_the_backup_attribute_and_a_present_value_stays() {
        let temp = Temp::new();
        temp.open().unwrap();
        assert_eq!(attribute(&temp.state()).unwrap(), BACKUP_VALUE);

        fs::remove_dir_all(temp.state()).unwrap();
        make_folder(&temp.state(), 0o700);
        assert_eq!(attribute(&temp.state()), None);
        let files = temp.open().unwrap();
        assert_eq!(attribute(&temp.state()).unwrap(), BACKUP_VALUE);

        let (name, value) = (BACKUP_ATTRIBUTE.as_ptr(), b"other");
        // SAFETY: the folder is open, the name ends with a NUL, and the value has the given length.
        let set = unsafe { libc::fsetxattr(files.folder.as_raw_fd(), name, value.as_ptr().cast(), value.len(), 0, 0) };
        assert_eq!(set, 0);
        temp.open().unwrap();
        assert_eq!(attribute(&temp.state()).unwrap(), value);
    }

    #[test]
    fn the_backup_value_is_the_one_that_tmutil_writes() {
        let temp = Temp::new();
        fs::write(temp.outside(), "").unwrap();
        let status = Command::new("/usr/bin/tmutil").arg("addexclusion").arg(temp.outside()).status().unwrap();
        assert!(status.success());
        assert_eq!(attribute(&temp.outside()).unwrap(), BACKUP_VALUE);
    }

    #[test]
    fn a_link_in_place_of_each_file_is_an_error_and_its_target_is_not_touched() {
        for exists in [true, false] {
            let temp = Temp::new();
            let files = temp.open().unwrap();
            if exists {
                fs::write(temp.outside(), "text").unwrap();
                set_mode(&temp.outside(), 0o644);
            }
            for name in NAMES {
                symlink(temp.outside(), temp.file(name)).unwrap();
            }
            for (name, result) in opened_files(&files) {
                assert_eq!(result, Err(Error::new("open in the state folder", libc::ELOOP)), "{name}");
            }
            if exists {
                assert_eq!((fs::read_to_string(temp.outside()).unwrap().as_str(), mode(&temp.outside())), ("text", 0o644));
            } else {
                assert!(fs::symlink_metadata(temp.outside()).is_err());
            }
        }
    }

    #[test]
    fn a_write_replaces_a_link_and_does_not_touch_its_target() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        fs::write(temp.outside(), "text").unwrap();
        // `ombrad.new` is the name that each write opens.
        for name in ["wanted", "settings.json", "login-user", "ombrad.new"] {
            symlink(temp.outside(), temp.file(name)).unwrap();
        }
        files.set_wish(Wish::ThisBoot).unwrap();
        files.save_settings(&other_settings()).unwrap();
        files.set_login_user(Some(501)).unwrap();
        assert_eq!((files.load_settings(), files.login_user()), ((other_settings(), vec![]), Some(501)));
        assert_eq!(temp.names(), ["login-user", "settings.json", "wanted"]);
        assert!(temp.names().iter().all(|name| fs::symlink_metadata(temp.file(name)).unwrap().is_file()));
        assert_eq!(fs::read_to_string(temp.outside()).unwrap(), "text");

        fs::remove_file(temp.file("wanted")).unwrap();
        fs::remove_file(temp.file("login-user")).unwrap();
        for name in ["wanted", "login-user", "starts", "detailed.log"] {
            symlink(temp.outside(), temp.file(name)).unwrap();
        }
        files.set_wish(Wish::Off).unwrap();
        files.set_login_user(None).unwrap();
        files.clear_starts().unwrap();
        files.delete_detailed().unwrap();
        assert_eq!(temp.names(), ["settings.json"]);
        assert_eq!(fs::read_to_string(temp.outside()).unwrap(), "text");
    }

    #[test]
    fn a_file_with_two_links_another_owner_or_another_kind_is_refused() {
        let refused = Err(Error::new("wrong kind of file in the state folder", 0));
        let temp = Temp::new();
        let files = temp.open().unwrap();
        fs::write(temp.outside(), "text").unwrap();
        for name in NAMES {
            fs::hard_link(temp.outside(), temp.file(name)).unwrap();
        }
        assert!(opened_files(&files).iter().all(|(_, result)| *result == refused));
        assert_eq!(fs::read_to_string(temp.outside()).unwrap(), "text");

        let temp = Temp::new();
        let files = Files { owner: user() + 1, ..temp.open().unwrap() };
        for name in NAMES {
            fs::write(temp.file(name), "text").unwrap();
        }
        assert!(opened_files(&files).iter().all(|(_, result)| *result == refused));
        assert!(NAMES.iter().all(|name| fs::read_to_string(temp.file(name)).unwrap() == "text"));
    }

    #[test]
    fn a_pipe_or_a_folder_in_place_of_a_file_is_an_error_and_does_not_stop_the_daemon() {
        for make in [make_pipe, |path: &Path| fs::create_dir(path).unwrap()] {
            let temp = Temp::new();
            let mut files = temp.open().unwrap();
            for name in NAMES {
                make(&temp.file(name));
            }
            for (name, result) in opened_files(&files) {
                assert!(result.is_err(), "{name}");
            }
            // A pipe is replaced (code-pre-sandbox PS-3), a folder is not.
            for (name, result) in made_files(&mut files) {
                assert_eq!(result.is_ok(), fs::symlink_metadata(temp.file(name)).unwrap().is_file(), "{name}");
            }
        }
    }

    /// Else there would be no record lock and no log at each later start (code-pre-sandbox PS-3). The daemon needs nothing of a wrong file.
    #[test]
    fn a_wrong_lock_file_and_a_wrong_log_lose_their_name_and_new_ones_are_made() {
        type Make = fn(&Path, &Path);
        let makes: [(&str, Make); 4] = [
            ("a link", |outside, file| symlink(outside, file).unwrap()),
            ("a link to nothing", |outside, file| symlink(outside.with_file_name("nothing"), file).unwrap()),
            ("two links", |outside, file| fs::hard_link(outside, file).unwrap()),
            ("a pipe", |_, file| make_pipe(file)),
        ];
        for (kind, make) in makes {
            let temp = Temp::new();
            let mut files = temp.open().unwrap();
            fs::write(temp.outside(), "text").unwrap();
            for name in &NAMES[3..] {
                make(&temp.outside(), &temp.file(name));
            }
            let lines = lines(|| assert_eq!(made_files(&mut files).map(|(_, result)| result), [Ok(()); 3], "{kind}"));
            assert!(lines.len() == 3 && lines.iter().all(|line| line.starts_with("failed step=")), "{lines:?}");
            files.open_log().unwrap().write_all(b"line\n").unwrap();
            assert_eq!(files.read_log(false), "line\n", "{kind}");
            // The lock is on the new file.
            let (mut child, answer) = lock_in_a_child(&temp);
            assert_eq!(answer, format!("Ok(Some({}))", process::id()));
            child.kill().and_then(|()| child.wait()).unwrap();
            assert!(NAMES[3..].iter().all(|name| fs::symlink_metadata(temp.file(name)).unwrap().is_file()));
            assert_eq!(fs::read_to_string(temp.outside()).unwrap(), "text");
            assert!(!temp.0.join("nothing").exists());
        }
        // One more time only: the new file is as wrong as the old one.
        let temp = Temp::new();
        let mut files = Files { owner: user() + 1, ..temp.open().unwrap() };
        assert!(made_files(&mut files).iter().all(|(_, result)| result.is_err()));
        // Another error says nothing about the file.
        let temp = Temp::new();
        fs::write(temp.open().map(|_| temp.file("ombrad.log")).unwrap(), "text").unwrap();
        set_mode(&temp.file("ombrad.log"), 0o000);
        assert_eq!(temp.open().unwrap().open_log().unwrap_err().code, libc::EACCES);
        set_mode(&temp.file("ombrad.log"), 0o600);
        assert_eq!(temp.open().unwrap().read_log(false), "text");
    }

    /// Else a crash loop would never lead to recovery mode (DESIGN §5.2.1).
    #[test]
    fn a_wrong_file_with_the_name_starts_counts_as_0_and_is_replaced() {
        for kind in ["link", "hard link", "pipe"] {
            let temp = Temp::new();
            let files = temp.open().unwrap();
            fs::write(temp.outside(), "text").unwrap();
            match kind {
                "link" => symlink(temp.outside(), temp.file("starts")).unwrap(),
                "hard link" => fs::hard_link(temp.outside(), temp.file("starts")).unwrap(),
                _ => make_pipe(&temp.file("starts")),
            }
            assert_eq!([files.count_start(), files.count_start(), files.count_start()], [Ok(1), Ok(2), Ok(3)], "{kind}");
            assert_eq!(fs::read_to_string(temp.outside()).unwrap(), "text");
        }
    }

    #[test]
    fn no_child_process_gets_a_descriptor() {
        let temp = Temp::new();
        let mut files = temp.open().unwrap();
        assert_eq!(files.lock(), Ok(None));
        for file in [&files.folder, files.lock.as_ref().unwrap(), &files.open_log().unwrap()] {
            // SAFETY: the call has no pointer, and the descriptor is open.
            assert_eq!(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFD) }, libc::FD_CLOEXEC);
        }
    }

    #[test]
    fn the_settings_come_back_and_absent_settings_are_the_defaults() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        assert_eq!(files.load_settings(), (Settings::default(), vec![]));
        // The largest file: 64 relay IDs of 36 bytes, eight long addresses, and the hosting rules of a message of 4096 bytes.
        let mut large = Settings { pinned_relays: vec!["00000000-0000-4000-8000-000000000001".into(); 64], ..other_settings() };
        large.dns.servers = (1..=8).map(|n| format!("2001:db8:1111:2222:3333:4444:5555:{n}666").parse().unwrap()).collect();
        large.hosting.excluded_exit = (0..400).map(|n| format!("name {n}")).collect();
        for settings in [other_settings(), large, Settings::default(), other_settings()] {
            files.save_settings(&settings).unwrap();
            assert_eq!(temp.open().unwrap().load_settings(), (settings, vec![]));
        }
        assert_eq!(mode(&temp.file("settings.json")), 0o600);
    }

    /// `Settings::read` has the tests of each kind of damage.
    #[test]
    fn a_settings_file_that_cannot_be_read_opens_nothing() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        // The limit cuts the last file.
        for text in ["", r#"{"lan":true,"strict":fal"#, &format!(r#"{{"lan":true{:16384}}}"#, "")] {
            fs::write(temp.file("settings.json"), text).unwrap();
            assert_eq!(files.load_settings(), (closed_settings(), vec!["all"]), "{text}");
        }
        fs::write(temp.file("settings.json"), r#"{"lan":1,"killSwitch":true}"#).unwrap();
        assert_eq!(files.load_settings(), (Settings { kill_switch: true, ..closed_settings() }, vec!["lan"]));

        fs::remove_file(temp.file("settings.json")).unwrap();
        fs::write(temp.outside(), r#"{"lan":true}"#).unwrap();
        for make in [|outside: &Path, file: &Path| symlink(outside, file).unwrap(), |_: &Path, file: &Path| make_pipe(file)] {
            make(&temp.outside(), &temp.file("settings.json"));
            assert_eq!(files.load_settings(), (closed_settings(), vec!["all"]));
            fs::remove_file(temp.file("settings.json")).unwrap();
        }
    }

    #[test]
    fn the_starts_of_this_boot_are_counted_until_they_are_deleted() {
        let temp = Temp::new();
        for count in 1..=4 {
            assert_eq!(temp.open().unwrap().count_start(), Ok(count));
        }
        let boot = boot_session().unwrap();
        assert_eq!(boot.len(), 36);
        assert_eq!(fs::read_to_string(temp.file("starts")).unwrap(), format!("{boot} 4\n"));

        let files = temp.open().unwrap();
        files.clear_starts().unwrap();
        files.clear_starts().unwrap();
        assert!(temp.names().is_empty());
        assert_eq!(files.count_start(), Ok(1));
    }

    /// The mark of LO-3. Without it, or in doubt, the lock comes first.
    #[test]
    fn the_mark_of_an_open_start_is_for_one_boot_and_can_be_made_one_time_in_it() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        assert!(!files.starts_open());
        files.mark_open_start().unwrap();
        assert!(files.starts_open() && temp.open().unwrap().starts_open());
        assert_eq!(mode(&temp.file("open-start")), 0o600);
        assert_eq!(files.mark_open_start(), Err(Error::new("a second mark of an open start", 0)));

        let next = after_restart(&temp);
        assert!(!next.starts_open());
        next.mark_open_start().unwrap();
        assert!(next.starts_open() && !files.starts_open());
        // Nobody knows this boot, so the mark would never end.
        let unknown = Files { boot: Err(Error::new("sysctl", libc::ENOENT)), ..temp.open().unwrap() };
        assert_eq!((unknown.starts_open(), unknown.mark_open_start()), (false, Err(Error::new("sysctl", libc::ENOENT))));

        let line = format!("{}\n", boot_session().unwrap());
        for damaged in ["", "\n", "always\n", line.trim_end(), &format!("{line}{line}"), &line.to_lowercase().replace('-', " ")] {
            fs::write(temp.file("open-start"), damaged).unwrap();
            assert!(!files.starts_open(), "{damaged:?}");
        }
        fs::remove_file(temp.file("open-start")).unwrap();
        fs::write(temp.outside(), &line).unwrap();
        symlink(temp.outside(), temp.file("open-start")).unwrap();
        assert!(!files.starts_open());
        // The write replaces the link, not its target.
        files.mark_open_start().unwrap();
        assert!(files.starts_open() && !fs::symlink_metadata(temp.file("open-start")).unwrap().is_symlink());
        fs::remove_file(temp.file("open-start")).unwrap();
        set_mode(&temp.state(), 0o500);
        assert_eq!(files.mark_open_start().unwrap_err().code, libc::EACCES);
    }

    #[test]
    fn another_boot_or_a_damaged_line_starts_a_new_count() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        let boot = boot_session().unwrap();
        for text in ["00000000-0000-0000-0000-000000000000 2\n", "", "\n", "2", &boot, &format!("{boot} -2"), &format!("{boot} two\n")] {
            fs::write(temp.file("starts"), text).unwrap();
            assert_eq!(files.count_start(), Ok(1), "{text:?}");
        }
        fs::write(temp.file("starts"), format!("{boot} {}\n", u32::MAX)).unwrap();
        assert_eq!(files.count_start(), Ok(u32::MAX));
    }

    #[test]
    fn a_write_leaves_no_other_file_also_after_a_crash_in_the_middle() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        fs::write(temp.file("ombrad.new"), "half of a fil").unwrap();
        files.save_settings(&other_settings()).unwrap();
        assert_eq!(temp.names(), ["settings.json"]);

        // The rename fails: a folder has the name.
        fs::create_dir(temp.file("starts")).unwrap();
        assert_eq!(files.write(STARTS, b"text", Flush::Full), Err(Error::new("rename in the state folder", libc::EISDIR)));
        assert_eq!(temp.names(), ["settings.json", "starts"]);
    }

    #[test]
    fn a_write_error_changes_nothing() {
        let temp = Temp::new();
        let mut files = temp.open().unwrap();
        files.save_settings(&other_settings()).unwrap();
        assert_eq!(files.count_start(), Ok(1));
        set_mode(&temp.state(), 0o500);

        assert_eq!(files.set_wish(Wish::ThisBoot).unwrap_err().code, libc::EACCES);
        assert_eq!(files.set_login_user(Some(501)).unwrap_err().code, libc::EACCES);
        assert_eq!((files.wish(), files.login_user()), (false, None));
        assert_eq!(files.save_settings(&Settings::default()).unwrap_err().code, libc::EACCES);
        assert_eq!(files.load_settings(), (other_settings(), vec![]));
        assert_eq!(files.count_start().unwrap_err().code, libc::EACCES);
        assert_eq!(files.clear_starts().unwrap_err().code, libc::EACCES);
        assert_eq!(files.lock().unwrap_err().code, libc::EACCES);
        assert_eq!(files.open_log().unwrap_err().code, libc::EACCES);
        assert_eq!(files.open_detailed().unwrap_err().code, libc::EACCES);
        assert_eq!(temp.names(), ["settings.json", "starts"]);

        set_mode(&temp.state(), 0o700);
        files.set_wish(Wish::ThisBoot).unwrap();
        set_mode(&temp.state(), 0o500);
        assert_eq!(files.set_wish(Wish::Off).unwrap_err().code, libc::EACCES);
        assert!(files.wish());
    }

    const LOCK_FOLDER: &str = "OMBRAD_TEST_LOCK_FOLDER";

    /// Only a child of the next test does something here: it asks for the lock, tells the answer and waits for its end.
    #[test]
    fn a_child_process_asks_for_the_lock() {
        let Some(folder) = env::var_os(LOCK_FOLDER) else { return };
        let mut files = Files::open(Path::new(&folder), user()).unwrap();
        println!("\nanswer: {:?}", files.lock());
        let _ = std::io::stdin().read(&mut [0]);
    }

    /// Another process that asked for the lock of this folder, and its answer. It ends at a signal or a drop of its input.
    pub fn lock_in_a_child(temp: &Temp) -> (Child, String) {
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", "--nocapture", "files::tests::a_child_process_asks_for_the_lock"])
            .env(LOCK_FOLDER, temp.state())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let answer = lines.map(Result::unwrap).find_map(|line| line.strip_prefix("answer: ").map(str::to_owned)).unwrap();
        (child, answer)
    }

    #[test]
    fn a_lock_of_another_process_gives_its_id_until_that_process_ends() {
        let temp = Temp::new();
        let mut files = temp.open().unwrap();
        let ask = || lock_in_a_child(&temp);
        assert_eq!((files.lock_owner(), temp.names()), (Ok(None), vec![]), "no file");
        let (mut child, answer) = ask();
        assert_eq!(answer, "Ok(None)");
        assert_eq!(files.lock_owner(), Ok(Some(libc::pid_t::try_from(child.id()).unwrap())));
        assert_eq!(files.lock(), Ok(Some(libc::pid_t::try_from(child.id()).unwrap())));
        assert!(files.lock.is_none());
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(files.lock_owner(), Ok(None));
        assert_eq!(files.lock(), Ok(None));
        assert_eq!((temp.names(), mode(&temp.file("ombrad.lock"))), (vec!["ombrad.lock".to_owned()], 0o600));

        // A second call must not open and close the file, because this frees the lock.
        assert_eq!(files.lock(), Ok(None));
        let (mut child, answer) = ask();
        assert_eq!(answer, format!("Ok(Some({}))", process::id()));
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn a_lock_without_a_process_id_is_an_error_and_never_an_id() {
        let temp = Temp::new();
        let mut files = temp.open().unwrap();
        let other = File::create(temp.file("ombrad.lock")).unwrap();
        // `flock`, the other kind of lock.
        other.lock().unwrap();
        assert_eq!(files.lock(), Err(Error::new("owner of the record lock", 0)));
        assert_eq!(files.lock_owner(), Err(Error::new("owner of the record lock", 0)));
        // Not only a close: a child of another test can have a copy of the descriptor for a moment.
        other.unlock().unwrap();
        assert_eq!(files.lock(), Ok(None));
    }

    #[test]
    fn the_log_is_opened_for_append_and_keeps_its_text() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        files.open_log().unwrap().write_all(b"one\n").unwrap();
        files.open_log().unwrap().write_all(b"two\n").unwrap();
        assert_eq!(fs::read_to_string(temp.file("ombrad.log")).unwrap(), "one\ntwo\n");
        files.open_detailed().unwrap().write_all(b"three\n").unwrap();
        assert_eq!([mode(&temp.file("ombrad.log")), mode(&temp.file("detailed.log"))], [0o600; 2]);
    }

    #[test]
    fn the_text_of_the_log_has_the_detailed_one_only_if_somebody_asks_and_names_a_wrong_file() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        assert_eq!([files.read_log(false), files.read_log(true)], ["", ""]);
        fs::write(temp.file("ombrad.log"), b"one\n\xff\n").unwrap();
        assert_eq!(files.read_log(true), "one\n\u{fffd}\n");
        fs::write(temp.file("detailed.log"), "198.51.100.7\n").unwrap();
        assert_eq!(files.read_log(false), "one\n\u{fffd}\n");
        assert_eq!(files.read_log(true), "one\n\u{fffd}\n\ndetailed.log\n198.51.100.7\n");
        files.delete_detailed().unwrap();
        files.delete_detailed().unwrap();

        fs::write(temp.outside(), "text").unwrap();
        fs::remove_file(temp.file("ombrad.log")).unwrap();
        symlink(temp.outside(), temp.file("ombrad.log")).unwrap();
        assert_eq!(files.read_log(true), "open in the state folder (62)\n");
        // A file of somebody else is read up to the limit only.
        fs::remove_file(temp.file("ombrad.log")).unwrap();
        File::create(temp.file("ombrad.log")).unwrap().set_len(1 << 30).unwrap();
        assert_eq!(files.read_log(false).len(), 512 << 10);
    }
}
