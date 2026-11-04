# Host checks

`cargo test` cannot run in this crate: it only builds for an ESP-IDF target,
because the console driver is an IDF call. The two modules that depend on
nothing are checked here instead, on the host, with `rustc` directly:

```sh
cd terminal/tests/host
for t in *.rs; do
  rustc --edition 2021 -o /tmp/${t%.rs} "$t" && /tmp/${t%.rs}
done
```

| File | Covers |
|---|---|
| `base64.rs` | the encoding a backup travels in, `src/base64.rs`: the RFC 4648 vectors, every length modulo 3, all 256 byte values, chunked input, and the five damaged streams it must refuse |
| `crc.rs` | the checksum a restore's `ack` carries, `src/crc.rs`: the CRC-16/CCITT-FALSE check value, the empty input, and every single-bit error in a full chunk |

**These test the real modules, not copies.** `#[path]` points a module at the
actual source file, so a change to `src/base64.rs` is a change to what is
tested here.
