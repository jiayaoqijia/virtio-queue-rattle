// Copyright 2026 The virtio-queue-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only

//! Drives `virtio-queue` 0.18.0 over guest memory of one region from address 0, and writes each operation with the
//! answer that the crate gave, for tests/vector_test to replay.
//!
//! One record per line, decimal numbers separated by spaces. An operation line starts with its code, and is followed by
//! a line with the answer, except for writes (1):
//!
//! ```text
//! 0 memlen max_size        new queue        -> error code (0 if made)
//! 1 addr n b1 .. bn        guest writes n bytes at addr (no answer line)
//! 2 n | 3 a | 4 a | 5 a    try_set_size, desc table, avail ring, used ring  -> error code
//! 6 b | 7 b | 8 n | 9 n    set_ready, set_event_idx, set_next_avail, set_next_used  -> 0
//! 10                        pop_descriptor_chain  -> 0, or 1 head
//! 11                        next descriptor of the last chain  -> 0, or 1 addr len flags next
//! 12 head len               add_used  -> error code
//! 13 | 14                   needs_notification, enable_notification  -> error code [0/1]
//! 15                        disable_notification  -> error code
//! 16                        go_to_previous_position  -> 0
//! 17                        is_valid  -> 0/1
//! 18 | 19                   avail_idx, used_idx  -> 0, or 1 n
//! 20                        end of case  -> fnv64 of memory, next_avail, next_used, size, desc, avail, used
//! ```
//!
//! Error codes: 0 none, 1 guest memory or address overflow, 2 descriptor index, 3 max size, 4 size, 5 table alignment,
//! 6 available ring alignment, 7 used ring alignment, 9 any other.

use std::io::Write;
use virtio_queue::{Error, Queue, QueueOwnedT, QueueT};
use vm_memory::{Bytes, GuestAddress, GuestMemoryMmap};

struct Random(u64);

impl Random {
    // SplitMix64, by Sebastiano Vigna, in the public domain.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

fn code(e: &Error) -> u64 {
    match e {
        Error::GuestMemory(_) | Error::AddressOverflow => 1,
        Error::InvalidDescriptorIndex => 2,
        Error::InvalidMaxSize => 3,
        Error::InvalidSize => 4,
        Error::InvalidDescTableAlign => 5,
        Error::InvalidAvailRingAlign => 6,
        Error::InvalidUsedRingAlign => 7,
        _ => 9,
    }
}

fn unit(r: Result<(), Error>) -> String {
    match r {
        Ok(()) => "0".into(),
        Err(e) => code(&e).to_string(),
    }
}

fn flag(r: Result<bool, Error>) -> String {
    match r {
        Ok(b) => format!("0 {}", b as u8),
        Err(e) => code(&e).to_string(),
    }
}

struct Out {
    file: std::io::BufWriter<std::fs::File>,
    ops: u64,
    straddles: u64,
}

impl Out {
    fn op(&mut self, line: String, answer: String) {
        writeln!(self.file, "{line}\n{answer}").unwrap();
        self.ops += 1;
    }
}

// `add_used`, except where the element would run past the end of guest memory. There the crate writes the part that
// fits and then fails, and this port fails with nothing written, so the answer is the port's and isn't compared.
fn add_used(out: &mut Out, q: &mut Queue, mem: &GuestMemoryMmap, len: u64, head: u16, l: u32) {
    let at = q.used_ring() + 4 + 8 * (q.next_used() % q.size().max(1)) as u64;
    if head < q.size() && at < len && at + 8 > len {
        out.straddles += 1;
        out.op(format!("12 {head} {l}"), "1".into());
        return;
    }
    out.op(format!("12 {head} {l}"), unit(q.add_used(mem, head, l)));
}

fn write(out: &mut Out, mem: &GuestMemoryMmap, len: u64, addr: u64, bytes: &[u8]) {
    if addr + bytes.len() as u64 > len {
        return;
    }
    mem.write_slice(bytes, GuestAddress(addr)).unwrap();
    let list: Vec<String> = bytes.iter().map(|b| b.to_string()).collect();
    writeln!(out.file, "1 {} {} {}", addr, bytes.len(), list.join(" ")).unwrap();
}

fn descriptor(addr: u64, len: u32, flags: u16, next: u16) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&addr.to_le_bytes());
    v.extend_from_slice(&len.to_le_bytes());
    v.extend_from_slice(&flags.to_le_bytes());
    v.extend_from_slice(&next.to_le_bytes());
    v
}

fn flags(r: &mut Random) -> u16 {
    match r.below(10) {
        0 => r.next() as u16,
        1 => 4,
        2 => 5,
        3 | 4 => 0,
        5 => 2,
        6 => 3,
        _ => 1,
    }
}

fn one_case(out: &mut Out, r: &mut Random, wild: bool) {
    let len: u64 = if r.chance(20) { 4096 } else { 65536 };
    let max = match r.below(12) {
        0 => r.next() as u16,
        1 => 0,
        2 => 32768,
        _ => 1 << r.below(9),
    };
    out.op(format!("0 {len} {max}"), match Queue::new(max) {
        Ok(_) => "0".into(),
        Err(e) => code(&e).to_string(),
    });
    let mut q = match Queue::new(max) {
        Ok(q) => q,
        Err(_) => return,
    };
    let mem: GuestMemoryMmap = GuestMemoryMmap::from_ranges(&[(GuestAddress(0), len as usize)]).unwrap();

    // The driver's setup, which the device checks
    let size = if r.chance(15) { r.next() as u16 } else { 1u16 << r.below(max.trailing_zeros() as u64 + 1) };
    out.op(format!("2 {size}"), unit(q.try_set_size(size)));
    let n = q.size() as u64;
    let pick = |r: &mut Random, lo: u64, span: u64, align: u64| -> u64 {
        if wild { r.below(len + 64) } else { (lo + r.below(span)) / align * align }
    };
    let desc = pick(r, 0, (len / 2).saturating_sub(16 * n).max(16), 16) + if r.chance(5) { 8 } else { 0 };
    let avail = pick(r, len / 2, len / 8, 2) + if r.chance(5) { 1 } else { 0 };
    let used = pick(r, len / 2 + len / 8, len / 8, 4) + if r.chance(5) { 2 } else { 0 };
    out.op(format!("3 {desc}"), unit(q.try_set_desc_table_address(GuestAddress(desc))));
    out.op(format!("4 {avail}"), unit(q.try_set_avail_ring_address(GuestAddress(avail))));
    out.op(format!("5 {used}"), unit(q.try_set_used_ring_address(GuestAddress(used))));
    let ready = !r.chance(5);
    q.set_ready(ready);
    out.op(format!("6 {}", ready as u8), "0".into());
    let event = r.chance(50);
    q.set_event_idx(event);
    out.op(format!("7 {}", event as u8), "0".into());
    let start = if r.chance(30) { r.next() as u16 } else { 0 };
    q.set_next_avail(start);
    out.op(format!("8 {start}"), "0".into());
    q.set_next_used(start);
    out.op(format!("9 {start}"), "0".into());
    let (desc, avail, used) = (q.desc_table(), q.avail_ring(), q.used_ring());

    // The descriptor table, with some indirect tables in the last quarter of memory
    let mut spare = len * 3 / 4;
    for i in 0..n {
        let mut f = flags(r);
        let next = if r.chance(90) { r.below(n) as u16 } else { r.next() as u16 };
        let (mut addr, mut dlen) = (r.below(len), r.below(4096) as u32);
        if r.chance(3) {
            dlen = (r.next() as u32) | 0x8000_0000;
        }
        if f & 4 != 0 && r.chance(80) {
            let k = r.below(9);
            addr = spare;
            dlen = if r.chance(10) { 16 * k as u32 + 3 } else { 16 * k as u32 };
            for j in 0..k {
                let g = if r.chance(10) { 4 } else { flags(r) & 3 };
                let gnext = if r.chance(90) { r.below(k.max(1)) as u16 } else { r.next() as u16 };
                let d = descriptor(r.below(len), r.below(4096) as u32, g, gnext);
                write(out, &mem, len, spare + 16 * j, &d);
            }
            spare = (spare + 16 * k + 16).min(len - 16);
            if r.chance(5) {
                f |= 1;
            }
        }
        write(out, &mem, len, desc + 16 * i, &descriptor(addr, dlen, f, next));
    }

    // The available ring: up to `size` heads ahead, sometimes more
    let ahead = if r.chance(10) { r.below(70000) } else { r.below(n + 1) };
    let idx = start.wrapping_add(ahead as u16);
    write(out, &mem, len, avail + 2, &idx.to_le_bytes());
    for k in 0..n {
        let head = if r.chance(95) { r.below(n) as u16 } else { r.next() as u16 };
        write(out, &mem, len, avail + 4 + 2 * k, &head.to_le_bytes());
    }
    let used_event = start.wrapping_add(r.below(n + 2) as u16);
    write(out, &mem, len, avail + 4 + 2 * n, &used_event.to_le_bytes());

    // The device's work
    out.op("17".into(), (q.is_valid(&mem) as u8).to_string());
    let mut chain = None;
    for _ in 0..r.below(3 * n + 6) {
        match r.below(20) {
            0..=8 => {
                chain = q.pop_descriptor_chain(&mem);
                out.op("10".into(), match &chain { None => "0".into(), Some(c) => format!("1 {}", c.head_index()) });
                if let Some(c) = chain.as_mut() {
                    let head = c.head_index();
                    let mut total: u64 = 0;
                    for _ in 0..600 {
                        let d = c.next();
                        out.op("11".into(), match d {
                            None => "0".into(),
                            Some(d) => format!("1 {} {} {} {}", d.addr().0, d.len(), d.flags(), d.next()),
                        });
                        match d {
                            None => break,
                            Some(d) => total += d.len() as u64,
                        }
                    }
                    let l = (total % 5000) as u32;
                    add_used(out, &mut q, &mem, len, head, l);
                }
            }
            9 => {
                let head = if r.chance(50) { n as u16 } else { r.next() as u16 };
                add_used(out, &mut q, &mem, len, head, 7);
            }
            10 | 11 => out.op("13".into(), flag(q.needs_notification(&mem))),
            12 => out.op("14".into(), flag(q.enable_notification(&mem))),
            13 => out.op("15".into(), unit(q.disable_notification(&mem))),
            14 => {
                q.go_to_previous_position();
                out.op("16".into(), "0".into());
            }
            15 => out.op("18".into(), match q.avail_idx(&mem, std::sync::atomic::Ordering::Acquire) {
                Ok(i) => format!("1 {}", i.0),
                Err(_) => "0".into(),
            }),
            16 => out.op("19".into(), match q.used_idx(&mem, std::sync::atomic::Ordering::Acquire) {
                Ok(i) => format!("1 {}", i.0),
                Err(_) => "0".into(),
            }),
            17 => {
                let more = (q.next_avail() as u64 + r.below(n + 1)) as u16;
                write(out, &mem, len, avail + 2, &more.to_le_bytes());
            }
            _ => {
                if let Some(c) = chain.as_mut() {
                    out.op("11".into(), match c.next() {
                        None => "0".into(),
                        Some(d) => format!("1 {} {} {} {}", d.addr().0, d.len(), d.flags(), d.next()),
                    });
                }
            }
        }
    }

    let mut all = vec![0u8; len as usize];
    mem.read_slice(&mut all, GuestAddress(0)).unwrap();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in all {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    out.op("20".into(), format!("{h} {} {} {} {} {} {}", q.next_avail(), q.next_used(), q.size(), desc, avail, used));
}

fn main() {
    let path = std::env::args().nth(1).expect("the file to write");
    let mut out = Out { file: std::io::BufWriter::new(std::fs::File::create(path).unwrap()), ops: 0, straddles: 0 };
    let mut r = Random(0x5eed_0001);
    let cases = 3000;
    for k in 0..cases {
        one_case(&mut out, &mut r, k % 10 == 9);
    }
    out.file.flush().unwrap();
    eprintln!("{cases} queues, {} operations, {} used elements past the end of memory", out.ops, out.straddles);
}
