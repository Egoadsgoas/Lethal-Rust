//! Shared hostfxr path for the two explicitly compiled first-party assemblies.
//! Managed pins come from authored build output. Runtime must be installed in Windows' system Program Files; no arbitrary plugin/runtime overrides.
use std::{
    ffi::{c_char, c_void, OsStr},
    fs::{self, File, OpenOptions},
    io::Read,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};

const DOTNET_VERSION: &str = "10.0.16";

pub(super) struct Build {
    pub(super) dir: &'static str,
    pub(super) entry_type: &'static str,
    pub(super) files: [&'static str; 4],
    pub(super) expected: [&'static [u8]; 3],
}

// Compile the managed outputs into the native binary as exact byte pins.
// Only a literal build configuration and assembly name are accepted.
macro_rules! build {
    ($config:literal, $name:literal) => {
        pinned_runtime::Build {
            dir: concat!("managed/bin/", $config, "/net10.0"),
            entry_type: concat!($name, ".Entry, ", $name),
            files: [
                concat!($name, ".dll"),
                concat!($name, ".runtimeconfig.json"),
                concat!($name, ".deps.json"),
                concat!($name, ".pdb"),
            ],
            expected: [
                include_bytes!(concat!(
                    env!("LRE_TRUSTED_MANAGED_OUTPUT"), "/",
                    $config,
                    "/net10.0/",
                    $name,
                    ".dll"
                )),
                include_bytes!(concat!(
                    env!("LRE_TRUSTED_MANAGED_OUTPUT"), "/",
                    $config,
                    "/net10.0/",
                    $name,
                    ".runtimeconfig.json"
                )),
                include_bytes!(concat!(
                    env!("LRE_TRUSTED_MANAGED_OUTPUT"), "/",
                    $config,
                    "/net10.0/",
                    $name,
                    ".deps.json"
                )),
            ],
        }
    };
}
pub(super) use build;

type Handle = *mut c_void;
type Wide = *const u16;
#[repr(C)]
struct Parameters {
    size: usize,
    host_path: Wide,
    dotnet_root: Wide,
}
type Init = unsafe extern "C" fn(Wide, *const Parameters, *mut Handle) -> i32;
type GetDelegate = unsafe extern "C" fn(Handle, i32, *mut Handle) -> i32;
type Close = unsafe extern "C" fn(Handle) -> i32;
type Load = unsafe extern "system" fn(Wide, Wide, Wide, Wide, Handle, *mut Handle) -> i32;
const LOAD_ASSEMBLY_AND_GET_FUNCTION_POINTER: i32 = 5;
const UNMANAGED_CALLERS_ONLY: Wide = usize::MAX as Wide;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: Wide, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, symbol: *const c_char) -> Handle;
}
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
#[repr(C)]
struct Guid { d1:u32,d2:u16,d3:u16,d4:[u8;8] }
#[link(name="shell32")]
extern "system" { fn SHGetKnownFolderPath(id:*const Guid,flags:u32,token:Handle,path:*mut *mut u16)->i32; }
#[link(name="ole32")]
extern "system" { fn CoTaskMemFree(value:*mut c_void); }
fn official_dotnet_root()->Result<PathBuf,String>{
    // FOLDERID_ProgramFilesX64, resolved by Windows rather than an inherited environment override.
    const PROGRAM_FILES:Guid=Guid{d1:0x6d809377,d2:0x6af0,d3:0x444b,d4:[0x89,0x57,0xa3,0x77,0x3f,0x02,0x20,0x0e]};
    use std::os::windows::ffi::OsStringExt;
    let mut path:*mut u16=null_mut();
    let status=unsafe{SHGetKnownFolderPath(&PROGRAM_FILES,0,null_mut(),&mut path)};
    if status<0||path.is_null(){return Err("Windows Program Files directory unavailable".into())}
    let mut len=0;
    while len<32768&&unsafe{*path.add(len)}!=0{len+=1}
    let result=if len==32768 {Err("invalid Windows Program Files path".into())}else{
        let units=unsafe{std::slice::from_raw_parts(path,len)};
        Ok(PathBuf::from(std::ffi::OsString::from_wide(units)).join("dotnet"))
    };
    unsafe{CoTaskMemFree(path.cast())};
    result
}
fn boundary(root:&Path,rel:&Path,want_dir:bool)->Result<PathBuf,String>{
    use std::os::windows::fs::MetadataExt;
    let mut p=root.to_owned();
    for c in rel.components(){
        if !matches!(c,std::path::Component::Normal(_)){return Err("unsafe trusted-host path".into())}
        p.push(c.as_os_str());
        let meta=fs::symlink_metadata(&p).map_err(|e|format!("missing trusted-host file — install the specified .NET/runtime and authored artifacts: {e}"))?;
        if meta.file_attributes()&0x400!=0||meta.is_symlink(){return Err("trusted-host reparse point refused".into())}
    }
    let m=fs::symlink_metadata(&p).map_err(|e|e.to_string())?;
    if (want_dir&&!m.is_dir())||(!want_dir&&!m.is_file())||!p.canonicalize().map_err(|e|e.to_string())?.starts_with(root){return Err("trusted-host path boundary".into())}
    Ok(p)
}
fn pin(path: &Path, reference: &[u8], root: &Path) -> Result<File, String> {
    if path
        .canonicalize()
        .map_err(|e| format!("fixture path: {e}"))?
        .parent()
        != Some(root)
    {
        return Err("fixture points outside the dedicated authored output directory".into());
    }
    // Retain a same-file read handle while hosting. Do not share writes or deletes.
    let name=path.file_name().ok_or("invalid trusted output filename")?;
    boundary(root,Path::new(name),false)?;
    let mut f = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(path)
        .map_err(|e| format!("open pinned fixture: {e}"))?;
    let size = f
        .metadata()
        .map_err(|e| format!("inspect pinned fixture: {e}"))?
        .len();
    if size != reference.len() as u64 {
        return Err("fixture bytes differ from this executable's build-time pin".into());
    }
    let mut bytes = Vec::with_capacity(reference.len());
    (&mut f)
        .take(reference.len() as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("verify pinned fixture: {e}"))?;
    if bytes != reference {
        return Err("fixture bytes differ from this executable's build-time pin".into());
    }
    Ok(f)
}
fn check(rc: i32, ptr: Handle, stage: &str) -> Result<(), String> {
    if rc < 0 || ptr.is_null() {
        Err(format!("{stage}: hostfxr status 0x{rc:08x}"))
    } else {
        Ok(())
    }
}

pub(super) struct Runtime {
    load: Load,
    assembly: Vec<u16>,
    entry_type: Vec<u16>,
    _fixture_handles: [File; 3],
}

impl Runtime {
    pub(super) fn open(build: Build) -> Result<Self, String> {
        // Managed code is trusted and in-process. Refuse inherited loader/profiler controls.
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy().to_ascii_uppercase();
            if name.starts_with("DOTNET_")
                || name.starts_with("CORECLR_")
                || name.starts_with("COMPLUS_")
                || name.starts_with("COR_")
            {
                return Err(
                    "clean-environment required: clear DOTNET_*, CORECLR_*, COMPLUS_* and COR_*"
                        .into(),
                );
            }
        }
        let exe=std::env::current_exe().map_err(|e|format!("native executable path: {e}"))?.canonicalize().map_err(|e|e.to_string())?;
        let dir=exe.parent().ok_or("missing native executable directory")?;
        // Never consult the game-data cache, original installation, build machine or plugin folders.
        let base=boundary(dir,&Path::new("trusted-host").join(build.dir),true)?;
        let official=official_dotnet_root()?;
        let pf=official.parent().ok_or("missing Program Files directory")?.canonicalize().map_err(|e|e.to_string())?;
        let root=boundary(&pf,Path::new("dotnet"),true)?;
        let fxr=boundary(&root,&Path::new("host/fxr").join(DOTNET_VERSION).join("hostfxr.dll"),false)?;
        boundary(&root,&Path::new("shared/Microsoft.NETCore.App").join(DOTNET_VERSION),true)?;
        let canonical_base = base
            .canonicalize()
            .map_err(|e| format!("fixture output not found: {e}"))?;
        for entry in
            fs::read_dir(&base).map_err(|e| format!("open fixture output directory: {e}"))?
        {
            let entry = entry.map_err(|e| format!("list fixture output directory: {e}"))?;
            let name = entry.file_name();
            if !entry.file_type().map_err(|e|e.to_string())?.is_file(){return Err("nonregular trusted-host output refused".into())}
            if !build.files.iter().any(|file| name == *file) {
                return Err(format!(
                    "unexpected {} in fixture output directory; no plugin search permitted",
                    name.to_string_lossy()
                ));
            }
        }
        let [dll, config_file, deps, _] = build.files;
        let [expected_dll, expected_conf, expected_deps] = build.expected;
        let config = base.join(config_file);
        let assembly = base.join(dll);
        let handles = [
            pin(&assembly, expected_dll, &canonical_base)?,
            pin(&config, expected_conf, &canonical_base)?,
            pin(&base.join(deps), expected_deps, &canonical_base)?,
        ];
        let config_header: serde_json::Value = serde_json::from_slice(expected_conf)
            .map_err(|e| format!("invalid pinned runtimeconfig: {e}"))?;
        if config_header["runtimeOptions"]["framework"]["name"] != "Microsoft.NETCore.App"
            || config_header["runtimeOptions"]["framework"]["version"] != DOTNET_VERSION
            || config_header["runtimeOptions"]["rollForward"] != "Disable"
        {
            return Err("fixture must explicitly pin the trusted .NET runtime version".into());
        }
        let root_units = wide(root.as_os_str());
        let params = Parameters {
            size: std::mem::size_of::<Parameters>(),
            host_path: null(),
            dotnet_root: root_units.as_ptr(),
        };
        // All strings remain alive across the synchronous calls. DLL names and
        // managed method identity are fixed at build time, never from user input.
        unsafe {
            let mod_handle =
                LoadLibraryExW(wide(fxr.as_os_str()).as_ptr(), null_mut(), 0x100 | 0x800);
            if mod_handle.is_null() {
                return Err(format!(
                    "could not load local hostfxr: {}",
                    std::io::Error::last_os_error()
                ));
            }
            macro_rules! symbol {
                ($name:literal,$ty:ty) => {{
                    let p = GetProcAddress(mod_handle, concat!($name, "\0").as_ptr().cast());
                    if p.is_null() {
                        return Err(format!("missing hostfxr export {}", $name));
                    }
                    std::mem::transmute::<Handle, $ty>(p)
                }};
            }
            let init = symbol!("hostfxr_initialize_for_runtime_config", Init);
            let get = symbol!("hostfxr_get_runtime_delegate", GetDelegate);
            let close = symbol!("hostfxr_close", Close);
            let mut context = null_mut();
            let rc = init(wide(config.as_os_str()).as_ptr(), &params, &mut context);
            check(rc, context, "initialize pin")?;
            let mut loader = null_mut();
            let rc = get(context, LOAD_ASSEMBLY_AND_GET_FUNCTION_POINTER, &mut loader);
            let close_rc = close(context);
            check(rc, loader, "obtain delegate")?;
            if close_rc < 0 {
                return Err("could not close host configuration handle".into());
            }
            let load = std::mem::transmute::<Handle, Load>(loader);

            Ok(Self {
                load,
                assembly: wide(assembly),
                entry_type: wide(build.entry_type),
                _fixture_handles: handles,
            })
        }
    }

    pub(super) fn method(&self, name: &'static str) -> Result<Handle, String> {
        let mut entry = null_mut();
        let rc = unsafe {
            (self.load)(
                self.assembly.as_ptr(),
                self.entry_type.as_ptr(),
                wide(name).as_ptr(),
                UNMANAGED_CALLERS_ONLY,
                null_mut(),
                &mut entry,
            )
        };
        check(rc, entry, name)?;
        Ok(entry)
    }
}
