# What the proofs show

Rattle checks a proof about each program that it builds. This page says what the proofs here claim, what they rest on
and what they leave open. Rattle's own [threat
model](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md)
has the details.

## What is proved

**Every public function gives the result, the new state and the guest memory that the definition says**, for every
state and every content of guest memory. Guest memory is a list of bytes from address 0. The definitions are in
[`virtio_queue/specs/Lib.antt`](virtio_queue/specs/Lib.antt), and the contracts in
[`virtio_queue/src/lib.rt`](virtio_queue/src/lib.rt). Each contract is an equation, so it leaves no case open.

**A walk over a chain ends.** Each descriptor that `DescriptorChain::next` gives lowers the chain's budget, whatever
the guest wrote, so a chain gives at most 65536 + 65535 of them. The lemma is `next-costs` in
[`virtio_queue/specs/Lemmas.antt`](virtio_queue/specs/Lemmas.antt). It is about the definition, and the contract of
`next` carries it to the code.

**The lengths of a chain sum to less than 2 ^ 32.** A descriptor that would bring the sum to 2 ^ 32 or more ends the
chain, as in the crate.

**They never panic, and always end.** Every function is `#[total]`.

**Every program that Bazel builds here has no undefined behaviour, whatever guest memory holds.** Those are the ones
in `example`, `tests/vector_test` and `bench`. None reads or writes out of bounds, or uses freed or uninitialised
memory.

- The proof covers a program with every crate below it, and with Rattle's standard library.
- It reaches down to the x86-64 executable.
- No crate here has `unsafe` code, calls foreign code, sets `proved = False`, lists modules as `unproved` or adds an
  axiom.

A program of yours that uses the library needs its own build, and gets its own proof.

## What is not proved

| Question | What there is instead |
|:--|:--|
| Do the definitions say what virtio 1.2 says? | They were written from section 2.7 and from the crate, and 11.9 million operations agree with `virtio-queue` 0.18.0. Where the two differ, the definitions follow the crate |
| Is it safe with a guest that writes memory meanwhile? | Nothing. Each call is proved for one value of the slice. Rattle has no shared guest memory here, and there are no atomics or fences |
| Is the order of the writes in `add_used` right for a guest that reads them as they come? | The definition writes the element and then the index, as the crate does. With a plain slice, no other thread can see the order |
| Is it fast? | [Benchmarks](README.md#benchmarks), and nothing is proved |
| Can a program run out of memory or stack? | Nothing. Either one ends the program, and the theorem allows that |

## What the proofs rest on

- **The definitions** in [`virtio_queue/specs`](virtio_queue/specs).
- **The contracts.** A proof shows that the code does what they say, not that they say what you want.
- **AnTT**, which checks the proofs. It is new.
- **Rattle's front end**, which turns the source into the form that the proofs are about. It isn't proved correct, and
  is known to compile some programs wrongly. Such a program still gets its proof, but of something other than what the
  source says. The tests run a program that was proved, so they would show a wrong result.
- **The definitions**: what that form means, the logic, and the contracts of the standard library.
- **The machine model**: an x86-64-v3 processor and Linux, as Rattle describes them.
- **The build**: Rattle's own executable, Bazel and its caches.

## Known problems

- Rattle is a research preview. Its authors list known holes, such as stale proof caches, and expect more.
- The proofs were checked with commit `3237c1496` of Rattle only, and on one kind of machine.
- The last check used Bazel's disk cache from earlier builds.

## Check it yourself

The [quickstart](README.md#quickstart) has the steps. Trust Bazel's exit status: `bazel build //...` ends with 0 only
if every proof was accepted. If any axiom was used, Rattle prints it and lists it in `NAME.verdict.axioms`. There
should be none.
