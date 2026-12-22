---
name: virtio-queue-rattle
description: "Use virtio-queue-rattle, a proved split virtqueue for Rattle. Use when Rattle code (.rt files) is the device side of a virtio queue: taking descriptor chains from the available ring, walking them, returning them to the used ring and deciding on notifications; when porting Rust code that uses the `virtio-queue` crate of rust-vmm; or when a proof has to say what a guest can make a device do."
license: GPL-3.0-only
---

# virtio-queue-rattle

The device's side of a split virtqueue of virtio 1.2. Every function's contract is an equation with a definition, over
guest memory as a byte slice, so your own proofs can build on it.

## Set up

Rattle builds on x86-64 Linux only. On another system, work in a Linux machine that has a built checkout of
[Rattle](https://github.com/anthropics/rattle). This library is proved with Rattle's commit `3237c1496`.

1. Look for a checkout of `virtio-queue-rattle`. If there is none, clone
   `https://github.com/jiayaoqijia/virtio-queue-rattle.git` beside the project.
2. Add this to the project's `MODULE.bazel`, with the real paths. Every module has to use the same `rattle`.

   ```starlark
   bazel_dep(name = "rattle")
   local_path_override(module_name = "rattle", path = "../rattle/rattle")

   bazel_dep(name = "virtio_queue_rattle")
   local_path_override(module_name = "virtio_queue_rattle", path = "../virtio-queue-rattle")
   ```

3. Add `"@virtio_queue_rattle//virtio_queue"` to the `deps` of the target in `BUILD.bazel`, beside
   `"@rattle//library/std"`.

[`example`](../../example) is a whole program with a contract and its proof. Copy from it, since every build of the
library checks it.

## Call it

```rattle
use virtio_queue::{DescriptorChain, Queue};

let mut mem = vec![0u8; 0x1000];                  // guest memory, from guest address 0
let mut q = Queue::new(8).unwrap();               // max size: a power of two up to 32768
q.try_set_desc_table_address(0x100).unwrap();     // aligned to 16
q.try_set_avail_ring_address(0x200).unwrap();     // aligned to 2
q.try_set_used_ring_address(0x300).unwrap();      // aligned to 4
q.set_ready(true);

while let Some(mut chain) = q.pop_descriptor_chain(&mem) {
    let mut written: u32 = 0;
    while let Some(d) = chain.next(&mem) {        // the chain holds no memory: pass it each time
        if d.is_write_only() { /* write up to d.len() bytes at d.addr() */ }
    }
    q.add_used(&mut mem, chain.head_index(), written).unwrap();
}
if q.needs_notification(&mem).unwrap() { /* interrupt the guest */ }
```

- **Memory is a slice from guest address 0.** There is no `GuestMemory` trait and no regions. An address or a range
  outside the slice is `Error::GuestMemory`, or ends a chain.
- **A chain is not an iterator.** Call `chain.next(&mem)` until `None`. It ends at the last descriptor, at a second
  level of indirect table, past its table, outside memory, after as many descriptors as its table has, or before the
  lengths sum to 2 ^ 32.
- **`pop_descriptor_chain` gives `None`** if the queue isn't ready, its available ring is at 0, the ring's index can't
  be read, or it is more than `size` ahead of `next_avail`.
- **`add_used` checks the head**: it must be below `size`. It writes the element, then the used index.
- **Notifications**: without `set_event_idx(true)`, `needs_notification` is always true, and `enable` and `disable`
  write the flag of the used ring. With it, they write `avail_event`, and `needs_notification` reads `used_event`.
- Missing: packed queues, `QueueSync`, `Reader` and `Writer`, atomics. The README has the list.

## Prove with it

`Rattle.virtio_queue.specs` has the definitions. A proof sees memory as `List ℕ`, a `Queue` as the record `Queue`
(`max_size`, `size`, `ready`, `desc_table`, `avail_ring`, `used_ring`, `next_avail`, `next_used`, `event_idx`,
`num_added`), a `DescriptorChain` as `Chain` (`table`, `size`, `head`, `index`, `ttl`, `yielded`, `in_indirect`) and a
`Descriptor` as `Descriptor` (`addr`, `len`, `flags`, `next`).

| After | The fact is |
|:--|:--|
| `q.pop_descriptor_chain(&mem)` | `(q.new, result) ≡ pop mem q.old` |
| `chain.next(&mem)` | `(chain.new, result) ≡ next mem chain.old` |
| `q.add_used(&mut mem, h, len)` | `(mem.new, q.new, result) ≡ add_used mem.old q.old h len` |
| `q.needs_notification(&mem)` | `(q.new, result) ≡ needs mem q.old` |
| `chain.yielded_bytes()` | `result ≡ chain.yielded`, below 2 ^ 32 as a `u32` |

`Rattle.virtio_queue.specs.Lemmas` has `budget c`, which is `65536 + c.ttl` outside an indirect table and `c.ttl` in
one, and `next-costs m c e`, which says that `budget` falls when `next` gives `Some e`. Use `budget now.chain` as the
measure of a loop over a chain, and put `next-costs` in the rule set, as
[`example/proofs/Invariants.antt`](../../example/proofs/Invariants.antt) and
[`example/proofs/Lib.antt`](../../example/proofs/Lib.antt) do.

## Check your work

- `bazel run //PACKAGE:NAME.dev` lists open goals in seconds to minutes, but gives no verdict. Only `bazel build` with
  exit status 0 does.
- The first build also checks Rattle's standard library, which takes about half an hour on 8 cores.
- If a goal stays open, strengthen an invariant or add a lemma. Don't weaken a contract, and don't use `unproved`,
  `proved = False` or an axiom, because then the proof says nothing.
- Rattle's own `rattle` and `antt` skills explain contracts, invariants and tactics.

## License

The library is under GPL-3.0. Tell the user if their project isn't under a compatible license, because a program that
contains the library can then not be distributed.
