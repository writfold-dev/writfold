//! The system-call filter a command runs under (#649): a denylist, built in
//! process as a classic BPF program and handed to bubblewrap with
//! `--seccomp`, which loads it after its own setup, so it constrains the
//! command and its descendants only. The default is to allow: a build runs
//! arbitrary toolchains, and an allowlist small enough to review would break
//! them. What is denied is what a build never needs and what widens the
//! kernel's attack surface: tracing, kernel code and state, clocks, mounts
//! and namespaces, keyrings, `io_uring`, sockets to a virtual machine's
//! host. A denied call fails with `EPERM`;
//! `clone3` answers `ENOSYS` so libc falls back to `clone`, whose flags the
//! filter can read; a call from another architecture ends the process.
//!
//! This is containment, not proof: the tables are tested (every call number
//! through an interpreter of the program), not extracted.

/// A classic BPF instruction, as `struct sock_filter`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Insn {
    pub code: u16,
    pub jt: u8,
    pub jf: u8,
    pub k: u32,
}

const LD_W_ABS: u16 = 0x20;
const JEQ_K: u16 = 0x15;
const JSET_K: u16 = 0x45;
const JGE_K: u16 = 0x35;
const RET_K: u16 = 0x06;

const ALLOW: u32 = 0x7fff_0000;
const KILL: u32 = 0x8000_0000;
const EPERM: u32 = 0x0005_0000 | 1;
const ENOSYS: u32 = 0x0005_0000 | 38;

/// `struct seccomp_data`: the call number, the architecture, and the low
/// word of the first argument.
const NR: u32 = 0;
const ARCH: u32 = 4;
const ARG0: u32 = 16;

const CLONE_NEWUSER: u32 = 0x1000_0000;
/// Sockets to the host of a virtual machine, which no namespace parts.
const AF_VSOCK: u32 = 40;
const X32_BIT: u32 = 0x4000_0000;

/// What the machine this is built for is called in the program, and the
/// numbers of the calls it denies.
pub struct Table {
    pub audit_arch: u32,
    pub clone: u32,
    pub clone3: u32,
    pub socket: u32,
    /// Whether the x32 call-number bit is a second ABI to refuse.
    pub x32: bool,
    pub denied: &'static [u32],
}

/// The calls denied outright, as in the issue: tracing and cross-process
/// memory, kernel code and state, clocks and host identity, mounts and
/// namespaces, keyrings, `io_uring`.
#[cfg(target_arch = "x86_64")]
pub const TABLE: Option<Table> = Some(Table {
    audit_arch: 0xc000_003e,
    clone: 56,
    clone3: 435,
    socket: 41,
    x32: true,
    denied: &[
        101, 310, 311, 312, // ptrace, process_vm_readv, process_vm_writev, kcmp
        321, 298, 323, 246, 320, 175, 313,
        176, // bpf, perf_event_open, userfaultfd, kexec, modules
        103, 212, 169, 163, 179, 172,
        173, // syslog, lookup_dcookie, reboot, acct, quotactl, iopl, ioperm
        164, 227, 305, 159, 170,
        171, // settimeofday, clock_settime, clock_adjtime, adjtimex, hostname
        165, 166, 155, 167, 168, // mount, umount2, pivot_root, swapon, swapoff
        430, 431, 432, 433, 429, 428, 442, // the new mount API
        272, 308, 304, // unshare, setns, open_by_handle_at
        250, 248, 249, // keyctl, add_key, request_key
        425, 426, 427, // io_uring
    ],
});

#[cfg(target_arch = "aarch64")]
pub const TABLE: Option<Table> = Some(Table {
    audit_arch: 0xc000_00b7,
    clone: 220,
    clone3: 435,
    socket: 198,
    x32: false,
    denied: &[
        117, 270, 271, 272, // ptrace, process_vm_readv, process_vm_writev, kcmp
        280, 241, 282, 104, 294, 105, 273,
        106, // bpf, perf_event_open, userfaultfd, kexec, modules
        116, 18, 142, 89, 60, // syslog, lookup_dcookie, reboot, acct, quotactl
        170, 112, 266, 171, 161,
        162, // settimeofday, clock_settime, clock_adjtime, adjtimex, hostname
        40, 39, 41, 224, 225, // mount, umount2, pivot_root, swapon, swapoff
        430, 431, 432, 433, 429, 428, 442, // the new mount API
        97, 268, 265, // unshare, setns, open_by_handle_at
        219, 217, 218, // keyctl, add_key, request_key
        425, 426, 427, // io_uring
    ],
});

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
pub const TABLE: Option<Table> = None;

fn insn(code: u16, jt: u8, jf: u8, k: u32) -> Insn {
    Insn { code, jt, jf, k }
}

/// A jump distance from the instruction after `at` to `to`.
fn dist(at: usize, to: usize) -> u8 {
    u8::try_from(to - at - 1).unwrap_or(u8::MAX)
}

/// The program for a table: check the architecture, then the call number
/// against each denied one, then `socket` to a virtual machine's host and
/// `clone` with a new user namespace.
pub fn program(table: &Table) -> Vec<Insn> {
    let mut p = vec![
        insn(LD_W_ABS, 0, 0, ARCH),
        insn(JEQ_K, 1, 0, table.audit_arch),
        insn(RET_K, 0, 0, KILL),
        insn(LD_W_ABS, 0, 0, NR),
    ];
    let mut to_eperm = Vec::new();
    if table.x32 {
        to_eperm.push(p.len());
        p.push(insn(JGE_K, 0, 0, X32_BIT));
    }
    for &nr in table.denied {
        to_eperm.push(p.len());
        p.push(insn(JEQ_K, 0, 0, nr));
    }
    let enosys_at = p.len();
    p.push(insn(JEQ_K, 0, 0, table.clone3));
    p.push(insn(JEQ_K, 0, 2, table.socket));
    p.push(insn(LD_W_ABS, 0, 0, ARG0));
    let family_at = p.len();
    p.push(insn(JEQ_K, 0, 0, AF_VSOCK));
    let clone_at = p.len();
    p.push(insn(JEQ_K, 0, 1, table.clone));
    p.push(insn(LD_W_ABS, 0, 0, ARG0));
    let flags_at = p.len();
    p.push(insn(JSET_K, 0, 0, CLONE_NEWUSER));
    let allow = p.len();
    p.push(insn(RET_K, 0, 0, ALLOW));
    let eperm = p.len();
    p.push(insn(RET_K, 0, 0, EPERM));
    let enosys = p.len();
    p.push(insn(RET_K, 0, 0, ENOSYS));
    for at in to_eperm {
        p[at].jt = dist(at, eperm);
    }
    p[enosys_at].jt = dist(enosys_at, enosys);
    p[family_at].jt = dist(family_at, eperm);
    p[family_at].jf = dist(family_at, allow);
    p[clone_at].jf = dist(clone_at, allow);
    p[flags_at].jt = dist(flags_at, eperm);
    p[flags_at].jf = dist(flags_at, allow);
    p
}

/// The program as bubblewrap reads it: `struct sock_filter`s, native order.
pub fn bytes(program: &[Insn]) -> Vec<u8> {
    let mut out = Vec::with_capacity(program.len() * 8);
    for i in program {
        out.extend_from_slice(&i.code.to_ne_bytes());
        out.push(i.jt);
        out.push(i.jf);
        out.extend_from_slice(&i.k.to_ne_bytes());
    }
    out
}

/// How many calls this machine's filter denies outright, or `None` when it
/// has no table.
pub fn denied() -> Option<usize> {
    TABLE.as_ref().map(|table| table.denied.len())
}

/// The filter's program, built once per process.
fn program_bytes() -> Option<&'static [u8]> {
    static BYTES: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    BYTES
        .get_or_init(|| TABLE.as_ref().map(|table| bytes(&program(table))))
        .as_deref()
}

/// The filter as a `printf` format of octal escapes, which writes its exact
/// bytes: the sandbox's shell pipes it to bubblewrap's descriptor, so the
/// filter is in no file and nothing is left in any directory.
pub fn printf_format() -> Option<String> {
    let program = program_bytes()?;
    Some(program.iter().map(|byte| format!("\\{byte:03o}")).collect())
}

#[cfg(test)]
mod tests;
