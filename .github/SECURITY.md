# Security Policy

## Security Architecture of `wit`

Because `wit` executes local Git operations, comparator plugins, and user-defined automation workflows, security is a first-class design requirement:

- **No Shell Injection**: All Git operations and `RunProgram` automation actions pass arguments via explicit `argv` arrays (`tokio::process::Command::args`), never through `/bin/sh -c` or `cmd /c`.
- **Sandboxed File Comparator Plugins**:
  - Web UI plugins execute inside strict `sandbox="allow-scripts"` iframes with restrictive `Content-Security-Policy` headers.
  - WASM plugins execute in `wasmi` with strict CPU instruction fuel budgets and output size caps.
- **Localhost-Only Default Binding**: `wit` binds to `127.0.0.1` by default so your repositories and automation daemon are never exposed to the network unless explicitly configured.
- **Secrets Handling**: AI API keys and SMTP passwords can be referenced via environment variable names (`api_key_env`, `password_env`) rather than stored in plain text.

## Reporting a Vulnerability

If you discover a security vulnerability in `wit`, **please do not open a public issue**.

Instead, please report it privately via GitHub's **Security Advisories** tab (`Security` -> `Report a vulnerability`) on [TinToSer/wit](https://github.com/TinToSer/wit/security). We aim to acknowledge reports within 48 hours and release a fix promptly.
