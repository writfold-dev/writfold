//! The program, interpreted over every call number, and the sandbox it is
//! loaded into (#649).
use super::*;

type TestResult = Result<(), String>;

/// What the filter answers for a call: the number, the architecture and the
/// first argument.
fn answer(program: &[Insn], (arch, nr, arg0): (u32, u32, u32)) -> Result<u32, String> {
    let (mut a, mut pc) = (0u32, 0usize);
    for _ in 0..program.len() {
        let i = program.get(pc).ok_or("ran off the program")?;
        pc += 1;
        match i.code {
            LD_W_ABS => {
                a = match i.k {
                    NR => nr,
                    ARCH => arch,
                    ARG0 => arg0,
                    other => return Err(format!("read at {other}")),
                }
            }
            RET_K => return Ok(i.k),
            JEQ_K | JGE_K | JSET_K => {
                let hit = match i.code {
                    JEQ_K => a == i.k,
                    JGE_K => a >= i.k,
                    _ => a & i.k != 0,
                };
                pc += usize::from(if hit { i.jt } else { i.jf });
            }
            other => return Err(format!("unknown instruction {other:#x}")),
        }
    }
    Err("did not end".into())
}

#[test]
fn every_call_number_is_allowed_unless_denied_and_a_denied_one_is_eperm() -> TestResult {
    let Some(table) = TABLE.as_ref() else {
        return Ok(());
    };
    let p = program(table);
    for nr in 0..1024u32 {
        let got = answer(&p, (table.audit_arch, nr, 0))?;
        let want = if table.denied.contains(&nr) {
            EPERM
        } else if nr == table.clone3 {
            ENOSYS
        } else {
            ALLOW
        };
        assert_eq!(got, want, "call {nr}");
    }
    Ok(())
}

#[test]
fn clone_with_a_new_user_namespace_is_refused_and_a_plain_clone_is_not() -> TestResult {
    let Some(table) = TABLE.as_ref() else {
        return Ok(());
    };
    let p = program(table);
    let with = |flags: u32| answer(&p, (table.audit_arch, table.clone, flags));
    assert_eq!(with(CLONE_NEWUSER)?, EPERM);
    assert_eq!(with(CLONE_NEWUSER | 0x11)?, EPERM);
    assert_eq!(with(0x0100_0011)?, ALLOW);
    Ok(())
}

#[test]
fn a_socket_to_the_virtual_machines_host_is_refused_and_no_other() -> TestResult {
    let Some(table) = TABLE.as_ref() else {
        return Ok(());
    };
    let p = program(table);
    for family in 0..64 {
        let want = if family == AF_VSOCK { EPERM } else { ALLOW };
        let got = answer(&p, (table.audit_arch, table.socket, family))?;
        assert_eq!(got, want, "family {family}");
    }
    Ok(())
}

#[test]
fn another_architecture_ends_the_process_and_x32_is_refused() -> TestResult {
    let Some(table) = TABLE.as_ref() else {
        return Ok(());
    };
    let p = program(table);
    assert_eq!(answer(&p, (0x4000_0003, 1, 0))?, KILL);
    if table.x32 {
        assert_eq!(answer(&p, (table.audit_arch, X32_BIT | 1, 0))?, EPERM);
    }
    Ok(())
}

#[test]
fn the_denied_numbers_are_distinct_and_the_program_fits_a_jump() -> TestResult {
    let Some(table) = TABLE.as_ref() else {
        return Ok(());
    };
    let mut seen = table.denied.to_vec();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), table.denied.len());
    let p = program(table);
    assert!(p.len() < 255, "{} instructions exceed a jump", p.len());
    assert_eq!(bytes(&p).len(), p.len() * 8);
    Ok(())
}

#[test]
fn the_shell_writes_the_filter_back_byte_for_byte() -> TestResult {
    let (Some(format), Some(program)) = (printf_format(), program_bytes()) else {
        return Ok(()); // no table for this architecture
    };
    let out = std::process::Command::new("sh")
        .args(["-c", &format!("printf '{format}'")])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(out.status.success());
    assert_eq!(out.stdout, program, "the escapes did not round-trip");
    assert_eq!(program.len() % 8, 0, "whole BPF instructions");
    Ok(())
}
