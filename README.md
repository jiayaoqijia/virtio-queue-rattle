<p align="center">
  <img src="docs/logo.svg" width="112" alt="" />
</p>

<h1 align="center">virtio-queue-rattle</h1>

<p align="center">
  <strong>The device side of a split virtqueue, with every step proved against virtio 1.2</strong>
  <br />
  The Rust crate <a href="https://github.com/rust-vmm/vm-virtio/tree/main/virtio-queue"><code>virtio-queue</code></a>, rewritten in <a href="https://github.com/anthropics/rattle">Rattle</a>
</p>

<p align="center">
  <a href="#formal-verification"><img src="https://img.shields.io/badge/proofs-machine--checked-brightgreen" alt="proofs: machine-checked" /></a>
  <img src="https://img.shields.io/badge/unsafe-none-brightgreen" alt="unsafe: none" />
  <img src="https://img.shields.io/badge/axioms-none-brightgreen" alt="axioms: none" />
  <a href="#tests"><img src="https://img.shields.io/badge/tested%20against%20virtio--queue%200.18.0-11.9M%20operations-blue" alt="tested against virtio-queue 0.18.0: 11.9M operations" /></a>
  <a href="#security"><img src="https://img.shields.io/badge/status-research%2C%20unaudited-orange" alt="status: research, unaudited" /></a>
</p>

<p align="center">
  <a href="https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56"><img src="https://img.shields.io/badge/Rattle-3237c1496-blue?logo=anthropic&amp;logoColor=white" alt="Rattle: 3237c1496" /></a>
  <a href="https://github.com/rust-vmm/vm-virtio"><img src="https://img.shields.io/badge/port%20of-virtio--queue-dea584?logo=rust&amp;logoColor=white" alt="port of: virtio-queue" /></a>
  <img src="https://img.shields.io/badge/platform-x86--64%20Linux-555555?logo=linux&amp;logoColor=white" alt="platform: x86-64 Linux" />
  <a href="#use-it-with-an-ai-model"><img src="https://img.shields.io/badge/AI%20skill-included-d97757?logo=claude&amp;logoColor=white" alt="AI skill: included" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-a42e2b?logo=gnu&amp;logoColor=white" alt="license: GPL-3.0" /></a>
</p>

<p align="center">
  <a href="#quickstart">Quickstart</a> &middot;
  <a href="#formal-verification">Formal verification</a> &middot;
  <a href="#what-it-took">What it took</a> &middot;
  <a href="#design">Design</a> &middot;
  <a href="#api">API</a> &middot;
  <a href="#tests">Tests</a> &middot;
  <a href="#benchmarks">Benchmarks</a> &middot;
  <a href="#use-it-with-an-ai-model">AI skill</a> &middot;
  <a href="#faq">FAQ</a>
</p>

---

> [!WARNING]
> **This is a research project, and it isn't ready for production.** Rattle is itself a research preview, and
> nobody has audited this code for security. The interface may change without notice.

> [!IMPORTANT]
> **Proved:** every function of the queue and of descriptor chains has a contract that gives its result, its new state
> and every byte that it writes to guest memory exactly, as a definition of section 2.7 of virtio 1.2. Nothing is only
> tested.
> **Different:** guest memory is one byte slice from address 0, and not the crate's `GuestMemory` trait, so there are
> no regions, no atomics and no memory orderings. A program that shares memory with a running guest has to give the
> queue a consistent view of it.
> **Missing:** packed virtqueues, `QueueSync`, the `Reader` and `Writer` of `descriptor_utils`, and the filtering
> iterators. The [whole list](#what-is-missing) is below.

A virtio device, such as a disk or a network card of a virtual machine, takes its requests from a split virtqueue. The
guest's driver writes descriptors of buffers into a table, links them into chains, and puts the head of each chain in
the available ring. The device takes each head, walks its chain, and puts it back in the used ring with the number of
bytes that it wrote. All of that is memory that the guest controls, and a guest may write anything there: a chain that
loops, an index past the table, an indirect table inside another, lengths that overflow. The crate `virtio-queue` of
rust-vmm, used by Cloud Hypervisor and by many vhost-user devices, is the device's side of this. This library is that
same side, with the guest's bytes as its input, and its contracts say what it does with any of them.

```rust
use virtio_queue::{DescriptorChain, Queue};

/// The bytes that the device may write, over a whole chain. However the guest set up the chain, the walk ends, and
/// the sum is below 2 ^ 32, since the chain refuses to go on past that.
#[total]
pub fn writable_bytes(chain: &mut DescriptorChain, mem: &[u8]) -> u64
    ensures { result < 4294967296 }
{
    let _start = chain.yielded_bytes();
    let mut total: u64 = 0;
    'walk: loop {
        match chain.next(mem) {
            None => break 'walk,
            Some(d) => {
                if d.is_write_only() {
                    total = total + d.len() as u64;
                }
            }
        }
    }
    total
}
```

That function is from [`example/src/main.rt`](example/src/main.rt), which every build proves and the quickstart runs.
`#[total]` means that the proof covers its end: its loop is measured by `budget` from
[`virtio_queue/specs/Lemmas.antt`](virtio_queue/specs/Lemmas.antt), which each descriptor lowers.

| Claim | Status |
|:--|:--|
| Each descriptor of a chain is the one that section 2.7.5 names, from the queue's table or from one indirect table | **Proved** (`DescriptorChain::next`) |
| A walk over any chain ends after at most 65536 + 65535 descriptors, whatever the guest wrote | **Proved** (`next-costs`) |
| A chain's lengths sum to less than 2 ^ 32, or the chain ends | **Proved** |
| `pop_descriptor_chain` takes the head that the available ring holds, and refuses more than `size` heads at once | **Proved** |
| `add_used` writes exactly the used element and the index, and nothing else | **Proved** |
| Notifications: the flag or `avail_event` that is written, and `needs_notification` as `vring_need_event` | **Proved** |
| Each setter refuses what the crate refuses: sizes, alignments and the maximum size | **Proved** |
| No program built here has undefined behaviour, whatever guest memory holds | **Proved** |
| Every answer and every byte of memory agree with `virtio-queue` 0.18.0 | **Tested**: 3,000 queues, 11.9 million operations |
| Speed | **Measured**: 2.4 to 2.6 times faster than Rust on the flat memory of the benchmark, see [Benchmarks](#benchmarks) |

## Features

- **Configure** a queue as the driver does: size, the three addresses with their alignments, ready, event indices,
  the next available and used indices, `reset`.
- **Take** the next chain from the available ring, at most `size` ahead of the device, and put one back with
  `go_to_previous_position`.
- **Walk** a chain: descriptors with `NEXT`, `WRITE` and `INDIRECT`, one level of indirect table, and a bound on the
  number of descriptors and on the sum of their lengths.
- **Return** a head to the used ring with its length, and **notify**: `VRING_USED_F_NO_NOTIFY`, or with
  `VIRTIO_F_EVENT_IDX` the `avail_event` and `used_event` indices.
- `is_valid`, `avail_idx` and `used_idx`, to check a queue and to read its rings.
- No `unsafe`, no axioms, no dependencies but Rattle's standard library.

## Quickstart

You need x86-64 Linux with AVX2, gcc, Python 3, Git, Rust with Cargo, and
[Bazelisk](https://bazel.build/install/bazelisk), installed as `bazel`. Rattle has no package manager and no binary
release, so build its compiler from source first. That takes four to six hours, needs [rustup](https://rustup.rs) and
32 GiB of memory, and has to be done once. Rattle's
[README](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/README.md#building-from-source)
says more.

```
# Rattle, at the commit that this repository is proved with
git clone https://github.com/anthropics/rattle.git
git -C rattle checkout 3237c1496
(cd rattle/antt && rustup target add x86_64-unknown-linux-musl)
(cd rattle/rattle && ./bootstrap.sh)
```

Then get this repository beside it, check every proof, run the example, and compare with the Rust crate. Cargo fetches
the crates of the comparison, at the versions of its lock file:

```bash
git clone https://github.com/jiayaoqijia/virtio-queue-rattle.git
cd virtio-queue-rattle
bazel build //...
bazel-bin/example/example

# Drive the Rust crate over random queues and guest memory, and replay each operation here
mkdir -p build
cargo run --locked --release --manifest-path tests/oracle/Cargo.toml -- build/cases.txt
bazel-bin/tests/vector_test/vector_test build/cases.txt

# The benchmark, here and with the Rust crate
bazel-bin/bench/bench
cargo run --locked --release --manifest-path bench/rust/Cargo.toml
```

The first build also checks the proofs of Rattle's standard library, which took about a quarter of an hour on 32 cores.
This repository's own proofs take a few minutes more. The file of cases is about 350 MB.

### In your own project

Add this to your `MODULE.bazel`, with the real paths:

```starlark
bazel_dep(name = "rattle")
local_path_override(module_name = "rattle", path = "../rattle/rattle")

bazel_dep(name = "virtio_queue_rattle")
local_path_override(module_name = "virtio_queue_rattle", path = "../virtio-queue-rattle")
```

Then put `"@virtio_queue_rattle//virtio_queue"` in a target's `deps`, beside `"@rattle//library/std"`.

## Formal verification

`bazel build` checks the proof of every contract, and makes no executable if one fails. The contracts speak of
[`virtio_queue/specs/Lib.antt`](virtio_queue/specs/Lib.antt), where guest memory is a list of bytes and each step of
the device is a definition. This is the walk of a chain:

```
-- An indirect descriptor names a table of `len / 16` descriptors, at most 65535, from which the chain goes on.
can_switch c d = not c.in_indirect && eqb (d.len % 16) 0 && leb (d.len / 16) 65535

next m c =
  cond (stops c) (c, None)
    (elim (current m c) [
      None ↦ (c, None)
    | Some d ↦ cond (indirect d) (cond (can_switch c d) (inner m (switched c d)) (c, None)) (take c d) ])
```

`stops` is true once the chain has no budget left or its index is past its table, `current` reads the 16 bytes of the
descriptor if they are all in memory, and `take` lowers the budget and refuses a length that would bring the sum to
2 ^ 32. The contract of the code is one line:

```rust
pub fn next(&mut self, mem: &[u8]) -> Option<Descriptor>
    ensures { (self.new, result) ≡ specs.next mem.now self.old }
```

```mermaid
flowchart LR
    src["<b>virtio_queue/src</b><br/>code with contracts"] --> rattle["<b>rattle</b><br/>the compiler"]
    specs["<b>virtio_queue/specs</b><br/>virtio 1.2, section 2.7"] --> rattle
    rattle --> goals["proof goals"]
    goals --> antt{"<b>AnTT</b><br/>the proof checker"}
    proofs["<b>virtio_queue/proofs</b><br/>the tactic"] --> antt
    antt -- "each goal is proved" --> exe["x86-64 executable"]
    antt -- "a goal is open" --> stop["no executable"]
    classDef good fill:#d3f9d8,stroke:#2b8a3e,color:#1b1b1b
    classDef bad fill:#ffe3e3,stroke:#c92a2a,color:#1b1b1b
    class exe good
    class stop bad
```

### What is proved

| Function | Contract |
|:--|:--|
| `Queue::new(max_size)` | `Ok` of a fresh queue exactly when `max_size` is a power of two from 1 to 32768, else `InvalidMaxSize` |
| `try_set_size`, `try_set_desc_table_address`, `try_set_avail_ring_address`, `try_set_used_ring_address` | The new state, or the error and the same state: a power of two up to the maximum, and alignments 16, 2 and 4 |
| `set_ready`, `set_event_idx`, `set_next_avail`, `set_next_used`, `go_to_previous_position`, `reset` | The new state, field by field |
| `is_valid(mem)` | Ready, and the table and both rings, with their event words, lie in memory |
| `avail_idx(mem)`, `used_idx(mem)` | The 16-bit word at offset 2 of the ring, little-endian, if it is in memory |
| `pop_descriptor_chain(mem)` | `specs.pop`: the head at `next_avail % size`, if the index is ahead of `next_avail` by 1 to `size` |
| `DescriptorChain::next(mem)` | `specs.next` above, for the chain's state and the descriptor |
| `add_used(mem, head, len)` | `specs.add_used`: guest memory after the element and the index, the new state, and the error |
| `enable_notification`, `disable_notification` | The bytes written, the result, and that the queue's state is the same |
| `needs_notification(mem)` | `vring_need_event` over the heads added since the last call, which it then forgets |
| `Descriptor` | Its four fields, and its three flags as bits 0, 1 and 2 |

The lemma `next-costs` in [`virtio_queue/specs/Lemmas.antt`](virtio_queue/specs/Lemmas.antt) says that each
descriptor that `next` gives lowers `budget` of the chain, which is how the example proves that its walk ends.

Every program that Bazel builds here, which are the example, the test and the benchmark, is proved to have no undefined
behaviour: no read or write out of bounds, whatever guest memory holds, and no use of freed or uninitialised memory.
[SOUNDNESS.md](SOUNDNESS.md) says exactly what that covers.

### What the proofs rest on

- **The definitions** in `virtio_queue/specs`, and virtio 1.2 as they read it. Where the crate and the text differ, the
  definitions follow the crate, and [How it differs](#how-it-differs) says where.
- **The contracts.** A proof shows that the code does what they say, not that they say what you want.
- **AnTT**, which checks the proofs, **Rattle's front end**, the **machine model** of x86-64 and Linux, and **the
  build**: Rattle's executable, Bazel and its caches. [SOUNDNESS.md](SOUNDNESS.md) has the details.

## What it took

Lines, without comments and blank ones:

| Part | Code | Contracts and specification | Proofs |
|:--|--:|--:|--:|
| `virtio_queue` | 376 | 249 | 15 |

The proofs are 15 lines because the default tactic closes every goal once the definitions say exactly what the code
does. Most of the work was in the definitions: that the bytes of a word are read in the same order as they are
written, that a check of bounds is free of overflow, and that each branch of the code is a branch of the spec. The
lemma about the budget of a chain is two lines more.

## Design

```mermaid
flowchart TD
    subgraph setup["The driver's setup"]
        s1["new(max_size)"] --> s2["try_set_size, try_set_*_address"]
        s2 --> s3["set_ready, set_event_idx"]
    end
    subgraph serve["The device, for each request"]
        r1["pop_descriptor_chain: avail ring at next_avail"] --> r2["DescriptorChain::next, until None"]
        r2 --> r3["add_used: used element, then used index"]
        r3 --> r4["needs_notification"]
    end
    setup --> serve
```

A chain holds its table, its size, the next index, its budget of descriptors, the sum of the lengths so far and
whether it is in an indirect table. It reads each descriptor when `next` is called, and never holds guest memory.
The queue reads its rings only through the slice that each call is given.

## API

| Item | What it does |
|:--|:--|
| `Queue::new(max_size)` | A queue that isn't ready, of size `max_size` |
| `max_size()`, `size()`, `ready()`, `desc_table()`, `avail_ring()`, `used_ring()`, `next_avail()`, `next_used()`, `event_idx_enabled()` | Its state |
| `try_set_size`, `try_set_desc_table_address`, `try_set_avail_ring_address`, `try_set_used_ring_address` | The driver's setup, with its checks |
| `set_ready`, `set_event_idx`, `set_next_avail`, `set_next_used`, `go_to_previous_position`, `reset` | The rest of the state |
| `is_valid(&mem)`, `avail_idx(&mem)`, `used_idx(&mem)` | Checks and reads |
| `pop_descriptor_chain(&mem)` | The next chain, or `None` |
| `add_used(&mut mem, head, len)` | Returns a head |
| `enable_notification(&mut mem)`, `disable_notification(&mut mem)`, `needs_notification(&mem)` | Notifications |
| `DescriptorChain::new(table, size, head)`, `head_index()`, `yielded_bytes()`, `next(&mem)` | One chain |
| `Descriptor::new`, `addr()`, `len()`, `flags()`, `next()`, `has_next()`, `is_write_only()`, `refers_to_indirect_table()` | One descriptor |
| `Error` | `GuestMemory`, `InvalidDescriptorIndex`, `InvalidMaxSize`, `InvalidSize`, `InvalidDescTableAlign`, `InvalidAvailRingAlign`, `InvalidUsedRingAlign` |

### What is missing

- Packed virtqueues, and the `VIRTIO_F_IN_ORDER` and `VIRTIO_F_RING_RESET` features.
- `QueueSync`, which shares a queue between threads, and the traits `QueueT`, `QueueOwnedT` and `QueueGuard`.
- The `Reader` and `Writer` of `descriptor_utils`, which copy bytes in and out of a chain's buffers, and the
  `readable` and `writable` iterators of a chain.
- The `GuestMemory` trait: memory of several regions, memory at an offset, and `vm-memory`'s bitmaps of dirty pages.
- Atomic loads and stores with memory orderings, and the fences between the used element and the used index.
- `QueueState`, to save and restore a queue, and the `Debug` text of the crate.

### How it differs

The methods have the crate's names, but guest memory is a `&[u8]` or `&mut [u8]` that starts at guest address 0, given
to each call, in place of a `GuestMemory`. Addresses are `u64`, and the crate's `AddressOverflow` is folded into
`GuestMemory`. A chain is walked by calling `next(&mem)`, as it holds no memory, and is not an `Iterator`. `avail_idx`
and `used_idx` give `None` where the crate gives an error, and take no ordering.

**Compatibility limit.** Where a used element lies only partly in memory, the crate writes the bytes that fit and then
fails, and this port fails before it writes anything. The comparison skips that case, which the oracle counts: 261,182
of its calls of `add_used`. Everywhere else the two write the same bytes.

## Use it with an AI model

[`skills/virtio-queue-rattle`](skills/virtio-queue-rattle/SKILL.md) is a skill for Claude Code and other tools that
read [Agent Skills](https://agentskills.io). It tells the model how to add the library to a project, what each function
promises, and what a proof can build on. In Claude Code:

```
/plugin marketplace add jiayaoqijia/virtio-queue-rattle
/plugin install virtio-queue-rattle@virtio-queue-rattle
```

Or copy the folder into your tool's folder of skills:

```bash
cp -r skills/virtio-queue-rattle ~/.claude/skills/
```

Then ask for what you need, for example:

> Write the request loop of a virtio block device over this queue, and prove that a guest can't make it loop.

Rattle's own [two skills](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56/skills)
help with the language and its proofs, so install them too.

## Layout

```
virtio_queue/       the library: src, specs, proofs
example/            the program above
tests/oracle/       drives virtio-queue 0.18.0 and writes each operation with its answer
tests/vector_test/  replays them here
bench/              the benchmark, and bench/rust for the crate
evidence/           the planted bugs
```

## Tests

The [oracle](tests/oracle/src/main.rs) makes 3,000 queues with `virtio-queue` 0.18.0 over guest memory of 4 KiB or
64 KiB, with random maximum sizes, sizes and addresses, some of them refused, and one in ten anywhere in memory. It
fills the descriptor table with random flags, lengths and links, some to indirect tables of up to eight descriptors,
and the available ring with heads, some outside the table, and indices up to 70,000 ahead. Then it calls the
operations in a random order and writes each with the crate's answer, and at the end the state and a hash of all of
guest memory. The [vector test](tests/vector_test/src/main.rs) replays every operation here and compares. On Linux,
from a fresh clone:

```
3000 queues, 11948751 operations, 261182 used elements past the end of memory
3000 queues, 11948751 operations, 7732037 descriptors read
11948751 passed, 0 failed
```

### Planted bugs

A contract that is too weak can still be proved. So bugs were planted in the library, one at a time, and the build had
to refuse each with a goal of a contract left open. Of 27 bugs, 26 count, in 22 functions, among them `next`, `take`,
`inner`, `pop_descriptor_chain`, `add_used`, the three of notifications, the setters and `is_valid`. The other one, a
limit of 65536 for 65535 descriptors in an indirect table, was refused only at a cast, so it isn't counted.
[`evidence/controls.tsv`](evidence/controls.tsv) lists each change and the goal that stayed open. A harmless twin, which names the sum of the lengths before storing it, was
accepted. After each, the originals were restored and built again with exit status 0.

## Benchmarks

Time per request, and the lower the better: a device takes 128 requests from a queue of 256 descriptors, walks each
chain, and returns it, again and again. `Rust` is `virtio-queue` 0.18.0 over `GuestMemoryMmap`, compiled by rustc 1.97
with LTO. Rattle always assumes a processor with AVX2, and the last column lets rustc assume it too.

| Request | This crate | Rust | Rust with AVX2 |
|:--|--:|--:|--:|
| Two descriptors: a header to read, a buffer to write | **90 ns** | 212 ns | 222 ns |
| One indirect descriptor, for a table of four | **151 ns** | 391 ns | 407 ns |

These are the best of 25 runs, three times, on a shared cloud machine (Intel Xeon at 2.20 GHz) that was busy with other
work. The Rust crate checks each access against the regions of its memory and makes it atomic, and this port reads a
flat slice, so the comparison is of the two designs, not of the two compilers. `bazel-bin/bench/bench` and `cargo run
--release` in `bench/rust` run the two programs.

## FAQ

### Can a device use this with a real guest?

Not as it is. A guest writes its rings while the device reads them, and this port reads plain bytes with no ordering.
The proofs are about one consistent view of memory. A monitor would have to copy the rings, or give Rattle atomic
access to shared memory, which it doesn't have here.

### Is it ready for production?

No. See the warning at the top, and [SECURITY.md](SECURITY.md).

### Can I use it from Rust or C?

Not directly. Rattle builds Rattle programs. A Rust program can keep using `virtio-queue`.

### Why is there no CI badge?

Checking the proofs needs a large Linux machine, so there is no CI. The quickstart is what a reviewer runs.

## Security

Please report security problems privately, as [SECURITY.md](SECURITY.md) says, and not in a public issue.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License and credits

GPL-3.0-only, see [LICENSE](LICENSE). The crate `virtio-queue` is by the rust-vmm developers, Amazon, Alibaba Cloud,
Intel and the Chromium OS Authors, under Apache 2.0 and BSD-3-Clause. [THIRD_PARTY.md](THIRD_PARTY.md) lists what this
port follows from it, and the virtio specification. Rattle is by Anthropic.
