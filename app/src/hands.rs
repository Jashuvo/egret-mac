//! What the clean-up needs macOS for: the Trash, and the tools that clear their own things.
use crate::sys;
use crate::util::log;
use egret_core::clean::Hands;
use egret_core::guard::Now;
use egret_core::tools::{self, Do};
use objc2_foundation::{NSFileManager, NSString, NSURL};

pub struct Real {
    /// Where the disk is that is being cleared.
    pub at: String,
}

impl Hands for Real {
    fn now(&self) -> Now {
        sys::now()
    }
    fn trash(&self, p: &str) -> Result<String, String> {
        objc2::rc::autoreleasepool(|_| {
            let mut to = None;
            let u = NSURL::fileURLWithPath(&NSString::from_str(p));
            match NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&u, Some(&mut to)) {
                Ok(()) => to.and_then(|t| t.path()).map(|t| t.to_string()).ok_or_else(|| "macOS did not say where it went".into()),
                Err(e) => {
                    log(&format!("the Trash refused something: {} {}", e.domain(), e.code()));
                    Err(e.localizedDescription().to_string())
                }
            }
        })
    }
    fn run(&self, d: &Do) -> Result<String, String> {
        let w = d.words(&tools::bins(&crate::look::mac())).ok_or("that tool is no longer there")?;
        log(&format!("runs {}", d.told()));
        let r = sys::run(&w, 1800);
        log(&format!("  {}", if r.is_ok() { "done" } else { "it reported a fault" }));
        r
    }
    /// macOS's own copying tool makes the copy, and squeezes what it writes.
    fn squeeze(&self, from: &str, to: &str) -> Result<(), String> {
        // Without --noclone, ditto makes a clone on APFS, which is as large as the old file.
        sys::run(&sys::words(&["/usr/bin/ditto", "--noclone", "--hfsCompression", from, to]), 600).map(|_| ())
    }
    fn swap(&self, a: &str, b: &str) -> Result<(), String> {
        let c = |p: &str| std::ffi::CString::new(p).map_err(|e| e.to_string());
        let (a, b) = (c(a)?, c(b)?);
        type Rename = unsafe extern "C" fn(*const std::ffi::c_char, *const std::ffi::c_char, u32) -> i32;
        let f: Rename = sys::find(c"renamex_np").ok_or("this macOS can't swap two files")?;
        // 2: the two change places, so that at every moment there is a whole file under the name.
        if unsafe { f(a.as_ptr(), b.as_ptr(), 2) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
    }
    fn free(&self) -> u64 {
        sys::space(&self.at).map_or(0, |s| s.1)
    }
    fn time(&self) -> i64 {
        crate::look::seconds()
    }
}
