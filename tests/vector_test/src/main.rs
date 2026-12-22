// Copyright 2026 The virtio-queue-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only

// Replays the file named on the command line, which tests/oracle wrote with the Rust crate, through this library, and
// compares each answer. The first lines of tests/oracle/src/main.rs say how to read it.

use virtio_queue::{DescriptorChain, Error, Queue};

fn code(e: Error) -> u64 {
    match e {
        Error::GuestMemory => 1,
        Error::InvalidDescriptorIndex => 2,
        Error::InvalidMaxSize => 3,
        Error::InvalidSize => 4,
        Error::InvalidDescTableAlign => 5,
        Error::InvalidAvailRingAlign => 6,
        Error::InvalidUsedRingAlign => 7,
    }
}

fn unit(r: Result<(), Error>) -> Vec<u64> {
    match r {
        Ok(()) => vec![0],
        Err(e) => vec![code(e)],
    }
}

fn flag(r: Result<bool, Error>) -> Vec<u64> {
    match r {
        Ok(b) => vec![0, b as u64],
        Err(e) => vec![code(e)],
    }
}

fn numbers(line: &[u8]) -> Vec<u64> {
    let mut out = Vec::new();
    let mut value: u64 = 0;
    let mut any = false;
    for &c in line {
        if c == b' ' {
            if any {
                out.push(value);
            }
            value = 0;
            any = false;
        } else {
            value = value * 10 + (c - b'0') as u64;
            any = true;
        }
    }
    if any {
        out.push(value);
    }
    out
}

fn main() {
    let path = std::env::args().nth(1).expect("the file that tests/oracle wrote");
    let data = std::fs::read(path).expect("readable cases");
    let lines: Vec<&[u8]> = data.split(|&c| c == b'\n').filter(|l| !l.is_empty()).collect();
    let mut mem: Vec<u8> = Vec::new();
    let mut queue: Option<Queue> = None;
    let mut chain: Option<DescriptorChain> = None;
    let (mut queues, mut ops, mut failed, mut descriptors) = (0u64, 0u64, 0u64, 0u64);
    let mut i = 0;
    while i < lines.len() {
        let op = numbers(lines[i]);
        i += 1;
        if op[0] == 1 {
            let (a, n) = (op[1] as usize, op[2] as usize);
            for k in 0..n {
                mem[a + k] = op[3 + k] as u8;
            }
            continue;
        }
        let want = numbers(lines[i]);
        i += 1;
        ops += 1;
        let got: Vec<u64> = if op[0] == 0 {
            queues += 1;
            mem = vec![0; op[1] as usize];
            chain = None;
            match Queue::new(op[2] as u16) {
                Ok(q) => {
                    queue = Some(q);
                    vec![0]
                }
                Err(e) => {
                    queue = None;
                    vec![code(e)]
                }
            }
        } else {
            let q = queue.as_mut().expect("a queue");
            match op[0] {
                2 => unit(q.try_set_size(op[1] as u16)),
                3 => unit(q.try_set_desc_table_address(op[1])),
                4 => unit(q.try_set_avail_ring_address(op[1])),
                5 => unit(q.try_set_used_ring_address(op[1])),
                6 => {
                    q.set_ready(op[1] == 1);
                    vec![0]
                }
                7 => {
                    q.set_event_idx(op[1] == 1);
                    vec![0]
                }
                8 => {
                    q.set_next_avail(op[1] as u16);
                    vec![0]
                }
                9 => {
                    q.set_next_used(op[1] as u16);
                    vec![0]
                }
                10 => {
                    chain = q.pop_descriptor_chain(&mem);
                    match &chain {
                        None => vec![0],
                        Some(c) => vec![1, c.head_index() as u64],
                    }
                }
                11 => match chain.as_mut().expect("a chain").next(&mem) {
                    None => vec![0],
                    Some(d) => {
                        descriptors += 1;
                        vec![1, d.addr(), d.len() as u64, d.flags() as u64, d.next() as u64]
                    }
                },
                12 => unit(q.add_used(&mut mem, op[1] as u16, op[2] as u32)),
                13 => flag(q.needs_notification(&mem)),
                14 => flag(q.enable_notification(&mut mem)),
                15 => unit(q.disable_notification(&mut mem)),
                16 => {
                    q.go_to_previous_position();
                    vec![0]
                }
                17 => vec![q.is_valid(&mem) as u64],
                18 => match q.avail_idx(&mem) {
                    None => vec![0],
                    Some(n) => vec![1, n as u64],
                },
                19 => match q.used_idx(&mem) {
                    None => vec![0],
                    Some(n) => vec![1, n as u64],
                },
                _ => {
                    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
                    for &b in mem.iter() {
                        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
                    }
                    vec![h, q.next_avail() as u64, q.next_used() as u64, q.size() as u64, q.desc_table(),
                         q.avail_ring(), q.used_ring()]
                }
            }
        };
        if got != want {
            failed += 1;
            if failed <= 10 {
                println!("line {}: operation {:?}, wanted {:?}, got {:?}", i - 1, op, want, got);
            }
        }
    }
    println!("{} queues, {} operations, {} descriptors read", queues, ops, descriptors);
    println!("{} passed, {} failed", ops - failed, failed);
    if failed > 0 {
        std::process::exit(1);
    }
}
