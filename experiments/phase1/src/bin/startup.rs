#![cfg_attr(not(test), windows_subsystem = "windows")]

//! P1-A. A single pipe record marks entry to main and the start of signaling.

use std::{process::ExitCode, ptr::null_mut};
use windows_sys::Win32::{
    Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType, ReadFile, WriteFile},
    System::{
        Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
        Performance::QueryPerformanceCounter,
        Threading::GetCurrentProcessId,
    },
};

fn main() -> ExitCode {
    let mut entry = 0;
    // SAFETY: QPC writes one aligned i64 to a live, exclusively borrowed slot.
    if unsafe { QueryPerformanceCounter(&mut entry) } == 0 {
        return ExitCode::from(1);
    }

    // SAFETY: No pointer inputs. The process owns the standard handles and keeps
    // them unchanged until exit. GetFileType reports errors for invalid handles.
    let (output, pid) = unsafe { (GetStdHandle(STD_OUTPUT_HANDLE), GetCurrentProcessId()) };
    // SAFETY: Only inspect the inherited handle. Never emit binary data to a console.
    if unsafe { GetFileType(output) } != FILE_TYPE_PIPE {
        return ExitCode::from(2);
    }

    // Three contiguous little-endian 64-bit words on Windows x86-64.
    let mut record = [entry, i64::from(pid), 0];
    let size = std::mem::size_of_val(&record) as u32;
    let mut written = 0;
    // SAFETY: The final word is writable and the entire initialized array stays
    // live through the synchronous WriteFile. The harness supplies a blocking
    // pipe and written is separate from the record. Neither call retains pointers.
    let sent = unsafe {
        QueryPerformanceCounter(&mut record[2]) != 0
            && WriteFile(
                output,
                record.as_ptr().cast(),
                size,
                &mut written,
                null_mut(),
            ) != 0
    };
    if !sent || written != size {
        return ExitCode::from(3);
    }

    // Only the diagnostic trial supplies a stdin pipe. It releases us after
    // external sampling. Normal launches use NUL and exit immediately.
    let mut release = 0;
    let mut count = 0;
    // SAFETY: As above. ReadFile writes at most one byte to release. The
    // diagnostic parent supplies a synchronous pipe and owns its write end.
    unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE);
        if GetFileType(input) == FILE_TYPE_PIPE
            && (ReadFile(input, &mut release, 1, &mut count, null_mut()) == 0
                || count != 1
                || release != b'Q')
        {
            return ExitCode::from(4);
        }
    }
    ExitCode::SUCCESS
}
