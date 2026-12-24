# Wi-Fi Presence Server

Lightweight single-threaded Rust API server for OpenWrt routers. It discovers
`hostapd` interfaces through `ubus`, polls associated clients, and exposes a
boolean presence result at `GET /presence`.

## Local checks

```sh
cargo check
cargo test
```

## Router build

The target router is OpenWrt on AArch64 with musl libc. Install Rust's target
and Zig-backed cross compilation support:

```sh
rustup target add aarch64-unknown-linux-musl
brew install zig
cargo install cargo-zigbuild --locked
```

Build the release binary:

```sh
cargo zigbuild --release --target aarch64-unknown-linux-musl
```

The resulting binary is:

```text
target/aarch64-unknown-linux-musl/release/wifi-presence-server
```

The verified build is a statically linked AArch64 ELF binary and can use the
router's `/bin/ubus` executable at runtime.
