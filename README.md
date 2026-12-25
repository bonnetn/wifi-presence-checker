# Wi-Fi Presence Server

A small HTTP server for OpenWrt routers.

It discovers Wi-Fi clients through `ubus`, checks configured MAC addresses, and
returns whether any tracked client is present.

```text
GET /          -> true | false
GET /presence  -> true | false
```

It is a single-threaded async Rust application designed to run as an OpenWrt
`procd` service.
