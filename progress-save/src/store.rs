//! Bound to this port's owned directory. Atomic replacement never deletes the last save.
use crate::{Progress, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
const LIMIT: u64 = 4 * 1024 * 1024;
static SERIAL: AtomicU64 = AtomicU64::new(0);
#[derive(Debug)]
pub struct Store {
    dir: PathBuf,
    slot: String,
}
fn io<T>(r: std::io::Result<T>) -> Result<T> {
    r.map_err(|e| e.to_string())
}
fn inspect(p: &Path) -> Result<Option<std::fs::Metadata>> {
    match std::fs::symlink_metadata(p) {
        Ok(m) => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if m.file_attributes() & 0x400 != 0 {
                    return Err(format!("reparse point rejected: {}", p.display()));
                }
            }
            if m.file_type().is_symlink() {
                return Err(format!("symlink rejected: {}", p.display()));
            }
            Ok(Some(m))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}
fn regular(p: &Path) -> Result<bool> {
    let Some(m) = inspect(p)? else {
        return Ok(false);
    };
    if !m.is_file() {
        return Err(format!("not a native slot file: {}", p.display()));
    }
    Ok(true)
}
fn options() -> OpenOptions {
    let mut o = OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Don't follow a last-component link during open; also check returned handle.
        o.custom_flags(0x00200000);
    }
    o
}
#[cfg(not(windows))]
fn unaliased_regular(f: &File) -> Result<()> {
    let m = io(f.metadata())?;
    if !m.is_file() {
        return Err("native slot is not a regular file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.nlink() != 1 {
            return Err("native slot hard link rejected".into());
        }
    }
    Ok(())
}
#[cfg(windows)]
fn unaliased_regular(f: &File) -> Result<()> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    // BY_HANDLE_FILE_INFORMATION has 13 DWORDs; FILETIMEs each contain two.
    #[repr(C)]
    struct Information {
        attributes: u32,
        timestamps: [u32; 6],
        volume_number: u32,
        file_size: [u32; 2],
        links: u32,
        file_id: [u32; 2],
    }
    #[link(name = "Kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(handle: *mut c_void, info: *mut Information) -> i32;
    }
    let mut info = std::mem::MaybeUninit::uninit();
    let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle(), info.as_mut_ptr()) };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let info = unsafe { info.assume_init() };
    if info.attributes & (0x400 | 0x10) != 0 || info.links != 1 {
        return Err("native slot reparse point, directory or hard link rejected".into());
    }
    Ok(())
}
impl Store {
    /// Only alphanumeric, hyphen and underscore are admitted. No external path is accepted.
    pub fn slot(name: &str) -> Result<Self> {
        if name
            .get(..6)
            .is_some_and(|p| p.eq_ignore_ascii_case("orbit-"))
        {
            return Err("reserved native orbit slot namespace".into());
        }
        Self::raw_slot(name)
    }
    pub(crate) fn orbit_slot(name: &str) -> Result<Self> {
        Self::raw_slot(&format!("orbit-{name}"))
    }
    pub(crate) fn campaign_slot(port_root:&Path, name:&str)->Result<Self> {
        if !matches!(name,"campaign-1"|"campaign-2"|"campaign-3"){return Err("invalid campaign slot".into());}
        let root=io(port_root.canonicalize())?;
        if !inspect(&root.join("assets"))?.is_some_and(|m|m.is_dir()) ||
           !inspect(&root.join("renderer"))?.is_some_and(|m|m.is_dir()){
            return Err("campaign needs a verified native port/runtime root".into());
        }
        // Separate namespace; no writes to original or historical QA saves.
        // Root may be a portable runtime freshly copied without user-settings.
        Ok(Self{dir:root.join("native-campaign-slots"),slot:format!("orbit-{name}")})
    }
    fn raw_slot(name: &str) -> Result<Self> {
        if name.is_empty()
            || name.len() > 40
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("invalid logical slot name".into());
        }
        // Legacy QA-only slot API. No build-machine path is retained.
        let base=std::env::var_os("LRE_QA_FIXTURE_ROOT").map(PathBuf::from)
            .ok_or("explicit private QA fixture root required for legacy slots")?;
        let source=base.join("progress-save");
        if !source.is_dir(){
            return Err("private legacy QA slot directory is missing".into());
        }
        Ok(Self {
            dir: source.join("native-slots"),
            slot: name.into(),
        })
    }
    fn path(&self) -> PathBuf {
        self.dir.join(format!("lre-progress-v1-{}.json", self.slot))
    }
    fn guard_directory(&self) -> Result<bool> {
        let Some(m) = inspect(&self.dir)? else {
            return Ok(false);
        };
        if !m.is_dir() {
            return Err("native slot root is not an owned directory".into());
        }
        let own = io(self.dir.parent().unwrap().canonicalize())?;
        if io(self.dir.canonicalize())? != own.join(self.dir.file_name().ok_or("missing native slot root name")?) {
            return Err("native slot directory escaped the port".into());
        }
        Ok(true)
    }
    pub(crate) fn load_raw(&self) -> Result<Option<Vec<u8>>> {
        if !self.guard_directory()? {
            return Ok(None);
        }
        let p = self.path();
        if !regular(&p)? {
            return Ok(None);
        }
        let mut buf = Vec::new();
        let f = io(options().read(true).open(&p))?;
        unaliased_regular(&f)?;
        io(f.take(LIMIT + 1).read_to_end(&mut buf))?;
        if buf.len() as u64 > LIMIT {
            return Err("save too large".into());
        }
        Ok(Some(buf))
    }
    pub fn load(&self) -> Result<Progress> {
        match self.load_raw()? {
            Some(bytes) => decode_progress(&bytes),
            None => Ok(Progress::default()),
        }
    }
    /// Exclusive writer lock prevents simultaneous hosts in this port racing the same slot.
    /// f runs after load with the lock held. If f/serialize/flush/rename fail, do not erase
    /// any previous good slot. Original saves do not have a code path here.
    pub fn update(&self, f: impl FnOnce(&Progress) -> Result<Progress>) -> Result<Progress> {
        self.update_raw(|old| {
            let prior = old.map(decode_progress).transpose()?.unwrap_or_default();
            let next = f(&prior)?;
            if next.schema != 1 {
                return Err("unsupported native progress schema".into());
            }
            let bytes = if next == prior {
                None
            } else {
                Some(serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?)
            };
            Ok((bytes, next))
        })
    }
    pub(crate) fn update_raw<T>(
        &self,
        f: impl FnOnce(Option<&[u8]>) -> Result<(Option<Vec<u8>>, T)>,
    ) -> Result<T> {
        self.guard_directory()?;
        io(std::fs::create_dir_all(&self.dir))?;
        self.guard_directory()?;
        let lock_path = self.dir.join(format!("lre-progress-v1-{}.lock", self.slot));
        regular(&lock_path)?;
        let l = io(options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_path))?;
        unaliased_regular(&l)?;
        io(l.lock())?;
        let prior = self.load_raw()?;
        let (bytes, result) = f(prior.as_deref())?;
        let Some(bytes) = bytes else {
            return Ok(result);
        };
        if bytes.len() as u64 > LIMIT {
            return Err("save too large".into());
        }
        self.replace_bytes(&bytes)?;
        Ok(result)
    }
    fn replace_bytes(&self, bytes: &[u8]) -> Result<()> {
        self.guard_directory()?;
        let tmp = self.dir.join(format!(
            ".lre-progress-v1-{}.{}.{}.tmp",
            self.slot,
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        let dst = self.path();
        regular(&dst)?;
        let mut file = io(options().create_new(true).read(true).write(true).open(&tmp))?;
        let prior_write = (|| {
            use std::io::Seek;
            io(file.write_all(bytes))?;
            io(file.sync_all())?;
            unaliased_regular(&file)?;
            io(file.rewind())?;
            let mut reread = Vec::with_capacity(bytes.len());
            io((&mut file).take(LIMIT + 1).read_to_end(&mut reread))?;
            if reread != bytes {
                return Err("temporary save failed byte comparison".into());
            }
            Ok(())
        })();
        drop(file);
        let result = prior_write.and_then(|_| io(replace(&tmp, &dst)));
        if let Err(e) = result {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        #[cfg(unix)]
        {
            io(io(File::open(&self.dir))?.sync_all())?;
        }
        Ok(())
    }
}
fn decode_progress(bytes: &[u8]) -> Result<Progress> {
    let p: Progress =
        serde_json::from_slice(bytes).map_err(|e| format!("unreadable native progress: {e}"))?;
    if p.schema != 1 {
        return Err("unsupported native progress schema".into());
    }
    Ok(p)
}
#[cfg(not(windows))]
fn replace(a: &Path, b: &Path) -> std::io::Result<()> {
    std::fs::rename(a, b)
}
#[cfg(windows)]
fn replace(a: &Path, b: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "Kernel32")]
    extern "system" {
        fn MoveFileExW(a: *const u16, b: *const u16, flags: u32) -> i32;
    }
    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }
    let a = wide(a);
    let b = wide(b);
    // Same directory => one filesystem operation. Do not request copy/delete fallback.
    let ok = unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 1 | 8) };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
