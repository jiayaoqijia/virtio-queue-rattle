# Third-party sources

What is new here is under the [GNU General Public License, version 3](LICENSE). This page lists what comes from
elsewhere, and whose terms still hold for it.

## The Rust crate `virtio-queue`

Copyright 2022 Amazon.com, Inc. or its affiliates, 2020-2021 Alibaba Cloud, 2019 Intel Corporation, and portions
2017 The Chromium OS Authors. Under the [Apache 2.0](licenses/virtio-queue/LICENSE-APACHE) license and the
[BSD-3-Clause](licenses/virtio-queue/LICENSE-BSD-3-Clause) license, both of which hold.

| Files | Follow |
|:--|:--|
| `virtio_queue/src/lib.rt` | The names of version 0.18.0's methods of `Queue`, `DescriptorChain` and `Descriptor`, the variants of `Error`, and which checks each method makes. The code is new, and guest memory is a byte slice |
| `virtio_queue/specs/Lib.antt` | The same checks, as definitions: the bound on a chain's descriptors and lengths, one level of indirect table, and `vring_need_event` |

`tests/oracle` and `bench/rust` depend on the crate and on `vm-memory` 0.18.0, and `cargo` downloads them. No copy of
them is in this repository.

## The virtio specification

The layout of descriptors and rings, the flags and the notifications follow section 2.7 of
[Virtual I/O Device (VIRTIO) Version 1.2](https://docs.oasis-open.org/virtio/virtio/v1.2/virtio-v1.2.html), of OASIS.
No text of it is copied here, beyond the names of fields and flags.
