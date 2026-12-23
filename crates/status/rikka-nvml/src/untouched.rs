use std::ffi::{CStr, c_int, c_void};
use std::ops::Range;

pub(crate) fn return_zero_pages(library: &CStr) {
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    let Some(page) = usize::try_from(page).ok().filter(|page| *page > 0) else {
        return;
    };
    for unfilled in unfilled_memory(library) {
        let pages = unfilled.start.next_multiple_of(page)..unfilled.end / page * page;
        for zeros in zero_runs(pages, page) {
            let start = zeros.start as *mut c_void;
            if unsafe { libc::madvise(start, zeros.len(), libc::MADV_DONTNEED) } != 0 {
                return;
            }
        }
    }
}

struct Search<'a> {
    library: &'a [u8],
    found: Vec<Range<usize>>,
}

fn unfilled_memory(library: &CStr) -> Vec<Range<usize>> {
    unsafe extern "C" fn visit(
        info: *mut libc::dl_phdr_info,
        _size: usize,
        search: *mut c_void,
    ) -> c_int {
        let (info, search) = unsafe { (&*info, &mut *search.cast::<Search<'_>>()) };
        if info.dlpi_name.is_null() || info.dlpi_phdr.is_null() {
            return 0;
        }
        let path = unsafe { CStr::from_ptr(info.dlpi_name) }.to_bytes();
        let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or(path);
        if !name.starts_with(search.library) {
            return 0;
        }
        let segments =
            unsafe { std::slice::from_raw_parts(info.dlpi_phdr, usize::from(info.dlpi_phnum)) };
        search.found.extend(
            segments
                .iter()
                .filter(|segment| segment.p_type == libc::PT_LOAD)
                .filter(|segment| segment.p_flags & libc::PF_W != 0)
                .map(|segment| {
                    let start = (info.dlpi_addr + segment.p_vaddr) as usize;
                    start + segment.p_filesz as usize..start + segment.p_memsz as usize
                })
                .filter(|unfilled| !unfilled.is_empty()),
        );
        1
    }
    let mut search = Search {
        library: library.to_bytes(),
        found: Vec::new(),
    };
    unsafe { libc::dl_iterate_phdr(Some(visit), (&raw mut search).cast()) };
    search.found
}

fn zero_runs(pages: Range<usize>, page: usize) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for start in pages.step_by(page) {
        let words =
            unsafe { std::slice::from_raw_parts(start as *const u64, page / size_of::<u64>()) };
        if words.iter().any(|word| *word != 0) {
            continue;
        }
        match runs.last_mut() {
            Some(run) if run.end == start => run.end += page,
            _ => runs.push(start..start + page),
        }
    }
    runs
}
