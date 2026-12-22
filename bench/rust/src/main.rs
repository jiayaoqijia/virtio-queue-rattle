// Copyright 2026 The virtio-queue-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only

// The benchmark, with the Rust crate: a device serves 128 requests of a queue of 256 descriptors, again and again. ../src/main.rs does the
// same with this port.

use std::hint::black_box;
use std::time::Instant;
use virtio_queue::{Queue, QueueT};
use vm_memory::{Bytes, GuestAddress, GuestMemoryMmap};

const RUNS: usize = 25;
const ROUNDS: usize = 200;

fn put(mem: &mut [u8], at: usize, bytes: &[u8]) {
    mem[at..at + bytes.len()].copy_from_slice(bytes);
}

fn descriptor(mem: &mut [u8], at: usize, addr: u64, len: u32, flags: u16, next: u16) {
    put(mem, at, &addr.to_le_bytes());
    put(mem, at + 8, &len.to_le_bytes());
    put(mem, at + 12, &flags.to_le_bytes());
    put(mem, at + 14, &next.to_le_bytes());
}

// 128 requests, each a header to read and a buffer to write, or one indirect descriptor for a table of four.
fn memory(indirect: bool) -> Vec<u8> {
    let mut mem = vec![0u8; 1 << 20];
    for r in 0..128usize {
        let (a, b) = (2 * r, 2 * r + 1);
        if indirect {
            let t = 0x40000 + 64 * r;
            descriptor(&mut mem, 0x1000 + 16 * a, t as u64, 64, 4, 0);
            for k in 0..4usize {
                let flags: u16 = if k == 3 { 2 } else { 1 | if k > 0 { 2 } else { 0 } };
                descriptor(&mut mem, t + 16 * k, 0x80000 + 4096 * k as u64, 1024, flags, (k + 1) as u16);
            }
        } else {
            descriptor(&mut mem, 0x1000 + 16 * a, 0x80000, 16, 1, b as u16);
            descriptor(&mut mem, 0x1000 + 16 * b, 0x90000, 4096, 2, 0);
        }
        put(&mut mem, 0x3004 + 2 * r, &(a as u16).to_le_bytes());
    }
    put(&mut mem, 0x3002, &128u16.to_le_bytes());
    mem
}

fn one(name: &str, indirect: bool) {
    let bytes0 = memory(indirect);
    let mem: GuestMemoryMmap = GuestMemoryMmap::from_ranges(&[(GuestAddress(0), bytes0.len())]).unwrap();
    mem.write_slice(&bytes0, GuestAddress(0)).unwrap();
    let mut q = Queue::new(256).unwrap();
    q.try_set_desc_table_address(GuestAddress(0x1000)).unwrap();
    q.try_set_avail_ring_address(GuestAddress(0x3000)).unwrap();
    q.try_set_used_ring_address(GuestAddress(0x4000)).unwrap();
    q.set_ready(true);
    let mut best = u64::MAX;
    let mut bytes = 0u64;
    for _ in 0..RUNS {
        let start = Instant::now();
        for _ in 0..ROUNDS {
            q.set_next_avail(0);
            q.set_next_used(0);
            while let Some(mut chain) = q.pop_descriptor_chain(&mem) {
                let mut written = 0u32;
                for d in &mut chain {
                    if d.is_write_only() {
                        written += d.len();
                    }
                }
                bytes += written as u64;
                q.add_used(&mem, chain.head_index(), written).unwrap();
            }
        }
        let ns = start.elapsed().as_nanos() as u64;
        if ns < best {
            best = ns;
        }
    }
    black_box(bytes);
    let calls = (ROUNDS * 128) as u64;
    let hundredths = best * 100 / calls;
    println!("{:<28} {:>6}.{:02} ns per request", name, hundredths / 100, hundredths % 100);
}

fn main() {
    one("pop, walk 2, add_used", false);
    one("pop, walk 4 indirect, add_used", true);
}
