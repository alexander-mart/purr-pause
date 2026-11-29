# purr-pause
A lightweight, native Linux break reminder inspired by Sane Break — featuring a purring cat, zero bloated frameworks, and full support for legacy CPUs.

## Build

**x86_64 (baseline psABI, no SSSE3/SSE4/AVX requirement):** default in this tree — [`.cargo/config.toml`](.cargo/config.toml) sets `RUSTFLAGS=-C target-cpu=x86-64`. Debug and release:

```sh
cargo build
cargo build --release
```

**32-bit, no SSE and no SSE2:** rustc 1.100 rejects `i686-unknown-linux-gnu` together with `-C target-cpu=i686`, because that target's ABI requires SSE2. The baseline that does not assume SSE or SSE2 is `i586-unknown-linux-gnu`. `.cargo/config.toml` pins x86_64 flags, so the 32-bit build replaces `RUSTFLAGS`:

```sh
rustup target add i586-unknown-linux-gnu
RUSTFLAGS='-C target-cpu=i586' cargo build --release --target i586-unknown-linux-gnu
```

The release asset for that build is `purr-pause-i586`. There is no `i686` binary: shipping one would require SSE2, which SPEC v0.0.1 forbids.

**ISA check (x86_64 release binary):** after `cargo build --release`, run:

```sh
chmod +x scripts/check-isa.sh   # once
./scripts/check-isa.sh
```

Optional path: `./scripts/check-isa.sh /path/to/purr-pause`.
