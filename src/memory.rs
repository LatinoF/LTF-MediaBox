//! Gives memory back to Windows while the window is out of sight.

/// Release unused heap memory and let Windows take the rest until it is needed.
#[cfg(windows)]
pub fn trim() {
    use windows_sys::Win32::System::{
        Memory::HeapSetInformation,
        Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
    };
    // HeapOptimizeResources with HEAP_OPTIMIZE_RESOURCES_INFORMATION, which
    // windows-sys does not have: version 1 without flags.
    const OPTIMIZE_RESOURCES: i32 = 3;
    let options = [1_u32, 0];
    unsafe {
        // Without a heap it applies to all heaps of the process.
        HeapSetInformation(
            std::ptr::null_mut(),
            OPTIMIZE_RESOURCES,
            options.as_ptr().cast(),
            size_of_val(&options),
        );
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
