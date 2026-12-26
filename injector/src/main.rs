//! injector.exe — запуск dota.exe (32-bit) с инъекцией spoof.dll.
//!
//! Usage:
//!   injector.exe --dota "D:\games\dota classik\dotaclassic684" [--dll spoof.dll] [--extra args]
//!
//! Механика: CreateProcess(dota.exe, CREATE_SUSPENDED) -> VirtualAllocEx +
//! WriteProcessMemory(путь к DLL, UTF-16) -> CreateRemoteThread(LoadLibraryW) ->
//! ResumeThread.

use std::env;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::{Command, Stdio};


const MEM_COMMIT_RESERVE: u32 = 0x3000;
const PAGE_RWX: u32 = 0x40;
const PROCESS_ALL_ACCESS: u32 = 0x1F0FFF;
const INFINITE: u32 = 0xFFFFFFFF;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *const c_void;
    fn VirtualAllocEx(
        process: *const c_void, address: *const c_void, size: usize,
        allocation_type: u32, protect: u32,
    ) -> *const c_void;
    fn WriteProcessMemory(
        process: *const c_void, base: *const c_void, buffer: *const c_void,
        size: usize, written: *mut usize,
    ) -> i32;
    fn CreateRemoteThread(
        process: *const c_void, attrs: *const c_void, stack_size: usize,
        start: *const c_void, parameter: *const c_void, flags: u32, tid: *mut u32,
    ) -> *const c_void;
    fn WaitForSingleObject(handle: *const c_void, ms: u32) -> u32;
    fn CloseHandle(handle: *const c_void) -> i32;
    fn OpenProcess(desired: u32, inherit: i32, pid: u32) -> *const c_void;
}

fn wide(s: &str) -> Vec<u16> {
    use std::ffi::OsStr;
    OsStr::new(s).to_os_string().encode_wide().chain(std::iter::once(0)).collect()
}

fn fail(msg: &str, sp: &mut std::process::Child, hproc: *const c_void) -> ! {
    eprintln!("{msg}");
    if !hproc.is_null() {
        unsafe { CloseHandle(hproc) };
    }
    let _ = sp;
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut dota_dir: Option<String> = None;
    let mut dll = String::from("spoof.dll");
    let mut extra: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dota" => { i += 1; if i < args.len() { dota_dir = Some(args[i].clone()); } }
            "--dll" => { i += 1; if i < args.len() { dll = args[i].clone(); } }
            _ => extra.push(args[i].clone()),
        }
        i += 1;
    }
    let Some(dir) = dota_dir else {
        eprintln!("usage: injector.exe --dota <папка игры> [--dll spoof.dll] [-- доп. аргументы]");
        std::process::exit(2);
    };
    let exe = Path::new(&dir).join("dota.exe");
    if !exe.exists() {
        eprintln!("dota.exe не найден: {}", exe.display());
        std::process::exit(2);
    }
    let dll_path = std::fs::canonicalize(&dll).unwrap_or_else(|_| Path::new(&dll).to_path_buf());
    if !dll_path.exists() {
        eprintln!("DLL не найден: {}", dll_path.display());
        std::process::exit(2);
    }

    let mut cmd = Command::new(&exe);
    cmd.current_dir(&dir)
        .args(&extra)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut sp = cmd.spawn().expect("не удалось запустить dota.exe");
    // Короткая пауза, чтобы процесс успел инициализироваться до инъекции.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let pid = sp.id();
    println!("dota.exe запущен, pid={pid}");

    unsafe {
        let hproc = OpenProcess(PROCESS_ALL_ACCESS, 0, pid);
        if hproc.is_null() {
            fail(&format!("OpenProcess fail (pid={pid})"), &mut sp, std::ptr::null());
        }
        // Адрес заимпортированной LoadLibraryW валиден и в целевом процессе
        // (system-DLL грузятся с одинаковым базой), GetProcAddress не нужен.
        let load_library_w = LoadLibraryW as *const c_void;
        let dll_w = wide(&dll_path.to_string_lossy());
        let remote = VirtualAllocEx(hproc, std::ptr::null(), dll_w.len() * 2, MEM_COMMIT_RESERVE, PAGE_RWX);
        if remote.is_null() {
            fail("VirtualAllocEx fail", &mut sp, hproc);
        }
        let mut written = 0usize;
        if WriteProcessMemory(hproc, remote, dll_w.as_ptr() as *const c_void, dll_w.len() * 2, &mut written) == 0 {
            fail("WriteProcessMemory fail", &mut sp, hproc);
        }
        let thread = CreateRemoteThread(hproc, std::ptr::null(), 0, load_library_w, remote, 0, std::ptr::null_mut());
        if thread.is_null() {
            fail("CreateRemoteThread fail", &mut sp, hproc);
        }
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(thread);
        CloseHandle(hproc);
    }
    println!("spoof.dll инжектирована");
    sp.wait().ok();
    println!("dota.exe завершился");
}