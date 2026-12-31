//! The plain calls into macOS, and facts about this Mac.
use egret_core::guard::Now;
use egret_core::json::J;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::*;
use std::ffi::{c_void, CStr, CString};
use std::io::Read;
use std::process::{Command, Stdio};
use std::ptr::null_mut;
use std::time::{Duration, Instant};

extern "C" {
    fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
}

/// From now on nothing Egret opens is fetched from iCloud. Without this, looking into a folder that is only in
/// the cloud would download it.
pub fn never_download() -> bool {
    unsafe { setiopolicy_np(3, 0, 1) == 0 }
}

/// Looks a function of macOS up by name while running, for those Egret can do without.
pub fn find<T: Copy>(name: &CStr) -> Option<T> {
    assert!(std::mem::size_of::<T>() == std::mem::size_of::<*mut c_void>());
    let f = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    (!f.is_null()).then(|| unsafe { std::mem::transmute_copy(&f) })
}

/// Loads a part of macOS that only some moments need.
pub fn load(path: &str) {
    if let Ok(c) = CString::new(path) {
        unsafe { libc::dlopen(c.as_ptr(), 1) };
    }
}

pub fn os_version() -> (i64, i64, i64) {
    let v = NSProcessInfo::processInfo().operatingSystemVersion();
    (v.majorVersion as i64, v.minorVersion as i64, v.patchVersion as i64)
}

/// Memory in use as Activity Monitor counts it, in MB.
pub fn my_mb() -> f64 {
    #[repr(C)]
    struct Usage {
        uuid: [u8; 16],
        head: [u64; 7],
        footprint: u64,
        rest: [u64; 40],
    }
    let mut u = Usage { uuid: [0; 16], head: [0; 7], footprint: 0, rest: [0; 40] };
    match find::<unsafe extern "C" fn(i32, i32, *mut Usage) -> i32>(c"proc_pid_rusage") {
        Some(f) if unsafe { f(std::process::id() as i32, 0, &mut u) } == 0 => u.footprint as f64 / 1_048_576.0,
        _ => 0.0,
    }
}

/// Gives memory back to macOS that was freed but is still held on to.
pub fn relieve() {
    if let Some(f) = find::<extern "C" fn(*mut c_void, usize) -> usize>(c"malloc_zone_pressure_relief") {
        f(null_mut(), 0);
    }
}

/// Size of the disk this lies on, and what is really empty.
pub fn space(p: &str) -> Option<(u64, u64)> {
    let c = CString::new(p).ok()?;
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statfs(c.as_ptr(), &mut s) } == 0).then(|| (s.f_blocks * s.f_bsize as u64, s.f_bavail * s.f_bsize as u64))
}

/// The name of the disk a place lies on, "disk3s5".
pub fn device(p: &str) -> String {
    let Ok(c) = CString::new(p) else { return String::new() };
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
        return String::new();
    }
    unsafe { CStr::from_ptr(s.f_mntfromname.as_ptr()) }.to_string_lossy().trim_start_matches("/dev/").into()
}

/// What Finder calls available: with what macOS clears by itself when room is needed.
pub fn easy_space(p: &str) -> Option<u64> {
    let u = NSURL::fileURLWithPath(&NSString::from_str(p));
    let key = unsafe { NSURLVolumeAvailableCapacityForImportantUsageKey };
    let v = u.resourceValuesForKeys_error(&NSArray::from_slice(&[key])).ok()?;
    let n = v.objectForKey(key)?;
    Some(n.downcast_ref::<NSNumber>()?.as_i64().max(0) as u64)
}

/// Whether macOS lets Egret see all folders.
pub fn sees_all() -> bool {
    let home = crate::util::home();
    ["/Library/Application Support/com.apple.TCC/TCC.db".into(), home.join("Library/Application Support/com.apple.TCC/TCC.db")].iter().any(|p: &std::path::PathBuf| std::fs::File::open(p).is_ok_and(|mut f| f.read(&mut [0u8; 16]).is_ok()))
}

// ---- running a tool -----------------------------------------------------------------------------------------------

/// Runs one program with these words, no shell in between, and gives back what it printed.
pub fn run(words: &[String], most: u64) -> Result<String, String> {
    let (prog, rest) = words.split_first().ok_or("nothing to run")?;
    let mut c = Command::new(prog);
    c.args(rest).env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin:/usr/local/bin:/opt/homebrew/bin").env("HOMEBREW_NO_AUTO_UPDATE", "1").env("HOMEBREW_NO_ANALYTICS", "1").env("HOMEBREW_NO_ENV_HINTS", "1").env("LC_ALL", "en_US.UTF-8").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut k = c.spawn().map_err(|e| e.to_string())?;
    // Both are read while it runs: a full pipe would make it wait for ever.
    let drain = |r: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut b = vec![];
            if let Some(r) = r {
                let _ = r.take(64 << 20).read_to_end(&mut b);
            }
            String::from_utf8_lossy(&b).into_owned()
        })
    };
    let (o, e) = (drain(k.stdout.take().map(|x| Box::new(x) as _)), drain(k.stderr.take().map(|x| Box::new(x) as _)));
    let from = Instant::now();
    let end = loop {
        match k.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if from.elapsed() > Duration::from_secs(most) => {
                let _ = k.kill();
                let _ = k.wait();
                return Err("it took too long".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let (o, e) = (o.join().unwrap_or_default(), e.join().unwrap_or_default());
    if end.success() {
        Ok(o)
    } else {
        Err(e.lines().chain(o.lines()).find(|l| !l.trim().is_empty()).unwrap_or("it reported a fault").chars().take(200).collect())
    }
}

pub fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|x| x.to_string()).collect()
}

// ---- lists as macOS keeps them ---------------------------------------------------------------------------------------

/// A property list, in whatever wrapping, as plain data.
pub fn plist(b: &[u8]) -> Option<J> {
    let d = NSData::with_bytes(b);
    let o = unsafe { NSPropertyListSerialization::propertyListWithData_options_format_error(&d, NSPropertyListMutabilityOptions(0), null_mut()) }.ok()?;
    Some(to_j(&o, 0))
}
pub fn plist_file(p: &std::path::Path) -> Option<J> {
    let m = std::fs::metadata(p).ok()?;
    if m.len() > 8 << 20 {
        return None;
    }
    plist(&std::fs::read(p).ok()?)
}

fn to_j(o: &AnyObject, deep: u32) -> J {
    if deep > 30 {
        return J::Null;
    }
    if let Some(s) = o.downcast_ref::<NSString>() {
        return J::Str(s.to_string());
    }
    if let Some(n) = o.downcast_ref::<NSNumber>() {
        return J::Num(n.as_f64());
    }
    if let Some(d) = o.downcast_ref::<NSDate>() {
        return J::Num(d.timeIntervalSince1970());
    }
    if let Some(a) = o.downcast_ref::<NSArray>() {
        return J::List(a.iter().map(|x| to_j(&x, deep + 1)).collect());
    }
    if let Some(d) = o.downcast_ref::<NSDictionary>() {
        let keys: Vec<Retained<AnyObject>> = d.allKeys().iter().collect();
        return J::Map(keys.iter().filter_map(|k| Some((k.downcast_ref::<NSString>()?.to_string(), to_j(&*d.objectForKey(k)?, deep + 1)))).collect());
    }
    J::Null
}

// ---- what is going on ----------------------------------------------------------------------------------------------------

/// Bundle ids and names of the apps that are open.
pub fn running() -> Vec<(String, String)> {
    NSWorkspace::sharedWorkspace().runningApplications().iter().filter_map(|a| Some((a.bundleIdentifier()?.to_string(), a.localizedName().map(|n| n.to_string()).unwrap_or_default()))).collect()
}

/// Files the person's programs have open, their own program files included.
pub fn now() -> Now {
    let mut open = vec![];
    // An open file as proc_pidfdinfo tells it: 176 bytes of facts, then its place.
    const SIZE: usize = 1200;
    let mut pids = vec![0i32; 8192];
    let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * 4) as i32) };
    let me = std::process::id() as i32;
    for pid in pids.into_iter().take(n.max(0) as usize).filter(|p| *p > 0 && *p != me) {
        let mut path = [0u8; 4096];
        let l = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
        if l <= 0 {
            continue;
        }
        let prog = String::from_utf8_lossy(&path[..l as usize]).into_owned();
        let name = prog.rsplit('/').next().unwrap_or("").to_string();
        open.push((prog, name.clone()));
        let mut fds = vec![[0u32; 2]; 4096];
        let b = unsafe { libc::proc_pidinfo(pid, 1, 0, fds.as_mut_ptr().cast(), (fds.len() * 8) as i32) };
        for f in fds.iter().take(b.max(0) as usize / 8).filter(|f| f[1] == 1) {
            let mut info = [0u8; SIZE];
            let r = unsafe { libc::proc_pidfdinfo(pid, f[0] as i32, 2, info.as_mut_ptr().cast(), SIZE as i32) };
            if r == SIZE as i32 {
                let p = &info[176..];
                let end = p.iter().position(|c| *c == 0).unwrap_or(p.len());
                let p = String::from_utf8_lossy(&p[..end]);
                if p.starts_with('/') {
                    open.push((p.strip_prefix("/System/Volumes/Data").unwrap_or(&p).into(), name.clone()));
                }
            }
        }
    }
    Now { open, running: running().into_iter().map(|r| r.0).collect() }
}

/// Who signed an app: the ten letters of the maker, or nothing.
pub fn team(app: &str) -> String {
    use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType, CFURL};
    use std::sync::OnceLock;
    type Create = unsafe extern "C" fn(*const c_void, u32, *mut *mut c_void) -> i32;
    type Tell = unsafe extern "C" fn(*const c_void, u32, *mut *mut c_void) -> i32;
    static CALLS: OnceLock<Option<(Create, Tell)>> = OnceLock::new();
    let Some((create, tell)) = CALLS.get_or_init(|| {
        load("/System/Library/Frameworks/Security.framework/Security");
        Some((find(c"SecStaticCodeCreateWithPath")?, find(c"SecCodeCopySigningInformation")?))
    }) else {
        return String::new();
    };
    unsafe {
        let u = NSURL::fileURLWithPath(&NSString::from_str(app));
        let u: &CFURL = &*(Retained::as_ptr(&u).cast());
        let mut code: *mut c_void = null_mut();
        if create((u as *const CFURL).cast(), 0, &mut code) != 0 || code.is_null() {
            return String::new();
        }
        let code: CFRetained<CFType> = CFRetained::from_raw(std::ptr::NonNull::new_unchecked(code.cast()));
        let mut info: *mut c_void = null_mut();
        // 2: with who signed it.
        if tell(CFRetained::as_ptr(&code).as_ptr().cast(), 2, &mut info) != 0 || info.is_null() {
            return String::new();
        }
        let info: CFRetained<CFDictionary> = CFRetained::from_raw(std::ptr::NonNull::new_unchecked(info.cast()));
        let d: &NSDictionary<NSString, AnyObject> = &*(CFRetained::as_ptr(&info).as_ptr().cast());
        let _ = std::marker::PhantomData::<CFString>;
        d.objectForKey(&NSString::from_str("teamid")).and_then(|t| t.downcast_ref::<NSString>().map(|s| s.to_string())).unwrap_or_default()
    }
}
