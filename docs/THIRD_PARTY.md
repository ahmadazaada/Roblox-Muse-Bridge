# Third-party licensing

The owner approved MIT for project-authored code. Third-party components retain their respective licenses.

- The Windows x64 Cargo graph has 274 registry packages, including build/test dependencies. The checked-in [notice inventory](../THIRD_PARTY_NOTICES.txt) records exact versions, upstream crate source links, license expressions and available license/notice texts. Dual-license expressions retain their alternatives.
- MPL-2.0 packages include cssparser, cssparser-macros, dtoa-short, option-ext and selectors. The inventory supplies exact source locations and MPL terms. See [Mozilla MPL guidance](https://www.mozilla.org/en-US/MPL/2.0/FAQ/). These upstream crates have not been modified by this project.
- For crate packages lacking root notice files, the inventory uses the pinned upstream VCS license for alloc-stdlib (dropbox/rust-alloc-no-stdlib, 0a81fd6928ea3b33c8cd484aa4575d50ffb98012) and webview2-rs (edc2caf886175ccaebe86078c9cfe1ae2a187328 and dffa41a8a46d3f5565eefbff2de57d38d399f158). Selectors uses the MPL-2.0 text and its exact crate source link.
- Cloudflared is downloaded from Cloudflare's official version-pinned release and checksum verified before execution. It is not bundled in the installer; [Apache-2.0 license](https://github.com/cloudflare/cloudflared/blob/master/LICENSE).
- Microsoft WebView2 is an externally installed runtime, using Microsoft's bootstrapper through Tauri. See [WebView2 distribution documentation](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution).
- Roblox Studio and StudioMCP are separately installed proprietary components. No Roblox executable or game asset is distributed by this project.
- Tauri CLI and Electron dependencies are build/reference tools; no Node packages, legacy Electron, or Supergateway binaries are shipped in the native release. Electron reference dependencies retain their own terms.

Include LICENSE and THIRD_PARTY_NOTICES.txt alongside the standalone executable and in each installer. Preserve these notices when distributing. Recheck this inventory after changing dependency versions.
