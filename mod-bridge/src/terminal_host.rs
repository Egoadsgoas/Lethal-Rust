//! ABI 4. Synchronous trusted metadata and text only. No simulation capabilities.
//! Build managed/ in the Terminal configuration before enabling terminal-host.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Item,
    Moon,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub price: i32,
    pub description: String,
    pub command: String,
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[path = "pinned_runtime.rs"]
mod pinned_runtime;

#[cfg(all(windows, target_arch = "x86_64"))]
pub use windows_host::TerminalHost;

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub struct TerminalHost(());
#[cfg(not(all(windows, target_arch = "x86_64")))]
impl TerminalHost {
    pub fn open() -> Result<Self, String> {
        Err("terminal host requires Windows x64".into())
    }
    pub fn entries(&self) -> &[Entry] {
        &[]
    }
    pub fn dispatch(&mut self, _: &str) -> Result<Option<String>, String> {
        Err("terminal host requires Windows x64".into())
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows_host {
    use super::{pinned_runtime, Entry, Kind};
    use crate::{
        STATUS_ABI, STATUS_OK, STATUS_OPERATION, STATUS_PANIC, STATUS_POINTER, STATUS_STAGE,
    };
    use std::{ffi::c_void, panic::catch_unwind, str};

    const ABI: u32 = 4;
    const MAX_ENTRIES: usize = 128;
    const MAX_INPUT: usize = 1024;
    const MAX_OUTPUT: usize = 4096;

    type Add = unsafe extern "C" fn(*mut c_void, *const Record) -> i32;
    type Register = unsafe extern "C" fn(*mut c_void, *const Registry) -> i32;
    type Dispatch = unsafe extern "C" fn(*mut Request) -> i32;

    #[repr(C)]
    struct Registry {
        size: u32,
        abi: u32,
        flags: u32,
        reserved: u32,
        add_item: Add,
        add_route: Add,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Record {
        size: u32,
        abi: u32,
        price: i32,
        id_len: u32,
        name_len: u32,
        description_len: u32,
        command_len: u32,
        reserved: u32,
        id: *const u8,
        name: *const u8,
        description: *const u8,
        command: *const u8,
    }

    #[repr(C)]
    struct Request {
        size: u32,
        abi: u32,
        flags: u32,
        input_len: u32,
        output_capacity: u32,
        output_len: u32,
        input: *const u8,
        output: *mut u8,
    }
    const _: [(); 32] = [(); size_of::<Registry>()];
    const _: [(); 64] = [(); size_of::<Record>()];
    const _: [(); 40] = [(); size_of::<Request>()];

    // Safety: the pinned C# caller supplies readable, fixed spans for this call.
    unsafe fn copy_text(ptr: *const u8, len: u32, max: u32) -> Result<String, i32> {
        if ptr.is_null() {
            return Err(STATUS_POINTER);
        }
        if len == 0 || len > max {
            return Err(STATUS_OPERATION);
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
        let s = str::from_utf8(bytes).map_err(|_| STATUS_OPERATION)?;
        if s.trim() != s || s.chars().any(char::is_control) {
            return Err(STATUS_OPERATION);
        }
        Ok(s.to_owned())
    }

    fn token(s: &str) -> bool {
        s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
    }

    // Safety: ctx uniquely borrows a local vector for registration. Record pointers
    // are valid only for the callback. We copy all accepted data into native memory.
    unsafe fn insert(ctx: *mut c_void, record: *const Record, kind: Kind) -> Result<(), i32> {
        let ctx = ctx.cast::<Vec<Entry>>();
        if ctx.is_null() || !ctx.is_aligned() || record.is_null() || !record.is_aligned() {
            return Err(STATUS_POINTER);
        }
        let entries = unsafe { &mut *ctx };
        let r = unsafe { &*record };
        if r.size != 64 || r.abi != ABI || r.reserved != 0 {
            return Err(STATUS_ABI);
        }
        if entries.len() >= MAX_ENTRIES {
            return Err(STATUS_STAGE);
        }
        if !(0..=1_000_000).contains(&r.price) {
            return Err(STATUS_OPERATION);
        }
        let entry = Entry {
            kind,
            price: r.price,
            id: unsafe { copy_text(r.id, r.id_len, 48)? },
            name: unsafe { copy_text(r.name, r.name_len, 96)? },
            description: unsafe { copy_text(r.description, r.description_len, 512)? },
            command: unsafe { copy_text(r.command, r.command_len, 48)? },
        };
        if !token(&entry.id)
            || !token(&entry.command)
            || entries.iter().any(|e| {
                e.id == entry.id
                    || e.command == entry.command
                    || e.name.eq_ignore_ascii_case(&entry.name)
            })
        {
            return Err(STATUS_OPERATION);
        }
        entries.push(entry);
        Ok(())
    }

    unsafe fn add(ctx: *mut c_void, record: *const Record, kind: Kind) -> i32 {
        match catch_unwind(|| unsafe { insert(ctx, record, kind) }) {
            Ok(Ok(())) => STATUS_OK,
            Ok(Err(status)) => status,
            Err(_) => STATUS_PANIC,
        }
    }
    unsafe extern "C" fn add_item(ctx: *mut c_void, record: *const Record) -> i32 {
        unsafe { add(ctx, record, Kind::Item) }
    }
    unsafe extern "C" fn add_route(ctx: *mut c_void, record: *const Record) -> i32 {
        unsafe { add(ctx, record, Kind::Moon) }
    }

    pub struct TerminalHost {
        _runtime: pinned_runtime::Runtime,
        entries: Vec<Entry>,
        dispatch: Dispatch,
        flags: u32,
    }

    impl TerminalHost {
        /// Uses only the first-party assembly pinned into this executable at build time.
        pub fn open() -> Result<Self, String> {
            if std::env::var("LRE_TERMINAL_HOST").as_deref() != Ok("1") {
                return Err("terminal host disabled".into());
            }
            let flags = u32::from(std::env::var("LRE_TERMINAL_FIXTURE").as_deref() == Ok("1"));
            let runtime = pinned_runtime::Runtime::open(pinned_runtime::build!(
                "Terminal",
                "Lre.Original.Terminal"
            ))?;
            // The names and Cdecl signatures must match managed/Terminal.cs.
            let register = unsafe {
                std::mem::transmute::<*mut c_void, Register>(runtime.method("RegisterTerminal")?)
            };
            let dispatch = unsafe {
                std::mem::transmute::<*mut c_void, Dispatch>(runtime.method("DispatchTerminal")?)
            };
            let mut entries = Vec::new();
            let api = Registry {
                size: 32,
                abi: ABI,
                flags,
                reserved: 0,
                add_item,
                add_route,
            };
            let status = unsafe { register((&mut entries as *mut Vec<Entry>).cast(), &api) };
            if status != STATUS_OK {
                return Err(format!("terminal registration failed ({status})"));
            }
            Ok(Self {
                _runtime: runtime,
                entries,
                dispatch,
                flags,
            })
        }

        pub fn entries(&self) -> &[Entry] {
            &self.entries
        }

        /// An unhandled line returns None. The owner keeps all mutation authority.
        pub fn dispatch(&mut self, text: &str) -> Result<Option<String>, String> {
            if text.len() > MAX_INPUT || text.chars().any(char::is_control) {
                return Err("invalid terminal input".into());
            }
            if text.trim().is_empty() {
                return Ok(None);
            }
            let mut output = [0_u8; MAX_OUTPUT];
            let mut request = Request {
                size: 40,
                abi: ABI,
                flags: self.flags,
                input: text.as_ptr(),
                input_len: text.len() as u32,
                output: output.as_mut_ptr(),
                output_capacity: MAX_OUTPUT as u32,
                output_len: 0,
            };
            let status = unsafe { (self.dispatch)(&mut request) };
            match (status, request.output_len as usize) {
                (0, 0) => Ok(None),
                (1, len @ 1..=MAX_OUTPUT) => {
                    let s = str::from_utf8(&output[..len]).map_err(|_| "invalid terminal UTF-8")?;
                    if s.chars().any(char::is_control) {
                        return Err("invalid terminal reply".into());
                    }
                    Ok(Some(s.to_owned()))
                }
                _ => Err(format!(
                    "terminal dispatch failed ({status}, {} bytes)",
                    request.output_len
                )),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::ptr::{null, null_mut};

        #[test]
        fn reject_invalid_records_without_changing_native_registry() {
            let mut entries = Vec::<Entry>::new();
            let ctx = (&mut entries as *mut Vec<Entry>).cast();
            let valid = Record {
                size: 64,
                abi: ABI,
                price: 4,
                reserved: 0,
                id: b"qa_item".as_ptr(),
                id_len: 7,
                name: b"QA Item".as_ptr(),
                name_len: 7,
                description: b"test".as_ptr(),
                description_len: 4,
                command: b"test".as_ptr(),
                command_len: 4,
            };
            unsafe {
                assert_eq!(add_item(null_mut(), &valid), STATUS_POINTER);
                assert_eq!(add_route(ctx, null()), STATUS_POINTER);
                assert_eq!(
                    add_item(
                        ctx,
                        &Record {
                            name: null(),
                            ..valid
                        }
                    ),
                    STATUS_POINTER
                );
                assert_eq!(add_route(ctx, &Record { abi: 3, ..valid }), STATUS_ABI);
                assert_eq!(add_item(ctx, &Record { size: 32, ..valid }), STATUS_ABI);
                assert_eq!(
                    add_item(
                        ctx,
                        &Record {
                            reserved: 1,
                            ..valid
                        }
                    ),
                    STATUS_ABI
                );
                for bad in [
                    Record { price: -1, ..valid },
                    Record {
                        price: 1_000_001,
                        ..valid
                    },
                    Record {
                        name_len: 0,
                        ..valid
                    },
                    Record {
                        command_len: 49,
                        ..valid
                    },
                    Record {
                        name: b"bad\xff".as_ptr(),
                        name_len: 4,
                        ..valid
                    },
                    Record {
                        description: b"bad\0".as_ptr(),
                        ..valid
                    },
                    Record {
                        command: b"a bc".as_ptr(),
                        ..valid
                    },
                    Record {
                        id: b"bad:id!".as_ptr(),
                        ..valid
                    },
                ] {
                    assert_eq!(add_item(ctx, &bad), STATUS_OPERATION);
                }
                assert!(entries.is_empty());
                assert_eq!(add_item(ctx, &valid), STATUS_OK);
                assert_eq!(add_route(ctx, &valid), STATUS_OPERATION);
                assert_eq!(entries.len(), 1);
                entries.resize(MAX_ENTRIES, entries[0].clone());
                assert_eq!(add_route(ctx, &valid), STATUS_STAGE);
                assert_eq!(entries.len(), MAX_ENTRIES);
            }
        }
    }
}
