//! A listener snapshot is evidence, not a socket reservation. Public launch
//! remains blocked until a continuously guarded transport is implemented.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Ipv4([u8; 4]),
    Ipv6,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listener {
    pub port: u16,
    pub binding: Binding,
    pub pid: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ownership {
    Absent,
    ExactRoot,
    Conflict,
}

/// Only one IPv4 listener bound to exactly 127.0.0.1 and owned by the live root
/// process is acceptable. Wildcards, IPv6 and duplicate rows fail closed.
pub fn classify(rows: impl IntoIterator<Item = Listener>, port: u16, root_pid: u32) -> Ownership {
    let mut matching = rows.into_iter().filter(|r| r.port == port);
    match (matching.next(), matching.next()) {
        (None, _) => Ownership::Absent,
        (Some(row), None)
            if root_pid != 0
                && row.pid == root_pid
                && row.binding == Binding::Ipv4([127, 0, 0, 1]) =>
        {
            Ownership::ExactRoot
        }
        _ => Ownership::Conflict,
    }
}

/// Server-side established TCP tuple, not merely a listener. Direction matters:
/// local=server, remote=client's actual ephemeral address/port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Established {
    pub local_ip: [u8; 4],
    pub local_port: u16,
    pub remote_ip: [u8; 4],
    pub remote_port: u16,
    pub pid: u32,
}

pub fn classify_established(
    rows: impl IntoIterator<Item = Established>,
    server_port: u16,
    client_port: u16,
    root_pid: u32,
) -> Ownership {
    let mut matching = rows.into_iter().filter(|r| {
        r.local_port == server_port
            && r.remote_port == client_port
            && r.local_ip == [127, 0, 0, 1]
            && r.remote_ip == [127, 0, 0, 1]
    });
    match (matching.next(), matching.next()) {
        (None, _) => Ownership::Absent,
        (Some(row), None) if root_pid != 0 && row.pid == root_pid => Ownership::ExactRoot,
        _ => Ownership::Conflict,
    }
}

#[cfg(windows)]
pub(crate) mod windows {
    use super::*;
    use std::{
        mem::{offset_of, size_of},
        ptr,
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR},
        NetworkManagement::IpHelper::{
            GetExtendedTcpTable, MIB_TCP_STATE_ESTAB, MIB_TCP6ROW_OWNER_PID,
            MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_CLASS,
            TCP_TABLE_OWNER_PID_CONNECTIONS, TCP_TABLE_OWNER_PID_LISTENER,
        },
        Networking::WinSock::{AF_INET, AF_INET6},
    };
    const MAX_BYTES: usize = 8 * 1024 * 1024;
    const MAX_ATTEMPTS: usize = 4;

    /// Each table is a bounded snapshot. Use aligned storage and verify its
    /// declared row count against the actual returned byte extent.
    fn table<T: Copy>(family: u32, offset: usize, class: TCP_TABLE_CLASS) -> Result<Vec<T>, ()> {
        let mut len = 0u32;
        // SAFETY: documented sizing request, non-null size pointer.
        let result = unsafe { GetExtendedTcpTable(ptr::null_mut(), &mut len, 0, family, class, 0) };
        if result != ERROR_INSUFFICIENT_BUFFER && result != NO_ERROR {
            return Err(());
        }
        for _ in 0..MAX_ATTEMPTS {
            let bytes = len as usize;
            if !(4..=MAX_BYTES).contains(&bytes) {
                return Err(());
            }
            let mut buffer = vec![0u64; bytes.div_ceil(size_of::<u64>())];
            let mut actual = len;
            // SAFETY: capacity is at least len, and API only writes within supplied extent.
            let status = unsafe {
                GetExtendedTcpTable(buffer.as_mut_ptr().cast(), &mut actual, 0, family, class, 0)
            };
            if status == ERROR_INSUFFICIENT_BUFFER {
                len = actual;
                continue;
            }
            if status != NO_ERROR || actual as usize > bytes || (actual as usize) < offset {
                return Err(());
            }
            // SAFETY: >=4 bytes initialized, pointer aligned.
            let count = unsafe { ptr::read(buffer.as_ptr().cast::<u32>()) } as usize;
            let rows_bytes = count.checked_mul(size_of::<T>()).ok_or(())?;
            if rows_bytes.checked_add(offset).ok_or(())? > actual as usize {
                return Err(());
            }
            let mut rows = Vec::with_capacity(count);
            // SAFETY: verified extent; read_unaligned handles table padding.
            for i in 0..count {
                rows.push(unsafe {
                    ptr::read_unaligned(
                        buffer
                            .as_ptr()
                            .cast::<u8>()
                            .add(offset + i * size_of::<T>())
                            .cast::<T>(),
                    )
                });
            }
            return Ok(rows);
        }
        Err(())
    }

    pub(crate) fn snapshot() -> Result<Vec<Listener>, ()> {
        let ipv4 = table::<MIB_TCPROW_OWNER_PID>(
            AF_INET as u32,
            offset_of!(MIB_TCPTABLE_OWNER_PID, table),
            TCP_TABLE_OWNER_PID_LISTENER,
        )?;
        let ipv6 = table::<MIB_TCP6ROW_OWNER_PID>(
            AF_INET6 as u32,
            offset_of!(MIB_TCP6TABLE_OWNER_PID, table),
            TCP_TABLE_OWNER_PID_LISTENER,
        )?;
        let mut rows = Vec::with_capacity(ipv4.len() + ipv6.len());
        rows.extend(ipv4.into_iter().map(|r| Listener {
            port: u16::from_be(r.dwLocalPort as u16),
            binding: Binding::Ipv4(r.dwLocalAddr.to_ne_bytes()),
            pid: r.dwOwningPid,
        }));
        rows.extend(ipv6.into_iter().map(|r| Listener {
            port: u16::from_be(r.dwLocalPort as u16),
            binding: Binding::Ipv6,
            pid: r.dwOwningPid,
        }));
        Ok(rows)
    }

    pub(crate) fn established() -> Result<Vec<Established>, ()> {
        let rows = table::<MIB_TCPROW_OWNER_PID>(
            AF_INET as u32,
            offset_of!(MIB_TCPTABLE_OWNER_PID, table),
            TCP_TABLE_OWNER_PID_CONNECTIONS,
        )?;
        Ok(rows
            .into_iter()
            .filter(|r| r.dwState == MIB_TCP_STATE_ESTAB as u32)
            .map(|r| Established {
                local_ip: r.dwLocalAddr.to_ne_bytes(),
                local_port: u16::from_be(r.dwLocalPort as u16),
                remote_ip: r.dwRemoteAddr.to_ne_bytes(),
                remote_port: u16::from_be(r.dwRemotePort as u16),
                pid: r.dwOwningPid,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_established_tuple_not_listener_is_proof() {
        let row = Established {
            local_ip: [127, 0, 0, 1],
            local_port: 8000,
            remote_ip: [127, 0, 0, 1],
            remote_port: 51000,
            pid: 42,
        };
        assert_eq!(
            classify_established([row], 8000, 51000, 42),
            Ownership::ExactRoot
        );
        assert_eq!(
            classify_established([row], 8000, 51001, 42),
            Ownership::Absent
        );
        assert_eq!(
            classify_established([row], 51000, 8000, 42),
            Ownership::Absent
        );
        assert_eq!(
            classify_established([row], 8000, 51000, 1),
            Ownership::Conflict
        );
        assert_eq!(
            classify_established([row, row], 8000, 51000, 42),
            Ownership::Conflict
        );
        assert_eq!(
            classify_established(
                [Established {
                    remote_ip: [10, 0, 0, 1],
                    ..row
                }],
                8000,
                51000,
                42
            ),
            Ownership::Absent
        );
    }

    #[test]
    fn exact_ipv4_root_only() {
        let r = Listener {
            port: 8000,
            binding: Binding::Ipv4([127, 0, 0, 1]),
            pid: 42,
        };
        assert_eq!(classify([r], 8000, 42), Ownership::ExactRoot);
        assert_eq!(classify([r], 8001, 42), Ownership::Absent);
        assert_eq!(classify([r], 8000, 1), Ownership::Conflict);
        assert_eq!(classify([r, r], 8000, 42), Ownership::Conflict);
        for binding in [
            Binding::Ipv6,
            Binding::Ipv4([0, 0, 0, 0]),
            Binding::Ipv4([127, 0, 0, 2]),
        ] {
            assert_eq!(
                classify([Listener { binding, ..r }], 8000, 42),
                Ownership::Conflict
            );
        }
    }
}
