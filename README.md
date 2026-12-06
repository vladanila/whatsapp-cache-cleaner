# WhatsApp Cache Cleaner

A fast, lightweight **Windows Desktop App** built with Rust (plus companion batch scripts) to safely clear WhatsApp's downloaded media and WebView2 cache without logging you out of your account.

---

## ⬇️ Downloads

Download the latest standalone Windows executable (**no installation required**):

👉 **[Download Latest Release (`whatsapp-cache-cleaner.exe`)](https://github.com/vladanila/whatsapp-cache-cleaner/releases/latest)**

### Quick Setup
1. Download **`whatsapp-cache-cleaner.exe`** from the [Releases page](https://github.com/vladanila/whatsapp-cache-cleaner/releases/latest).
2. Double-click **`whatsapp-cache-cleaner.exe`** to open the app.  
   *(If Windows Defender SmartScreen shows a prompt for an unsigned app, click **More info** → **Run anyway**.)*
3. Choose what you want to clear (**Downloaded Media** and/or **App & Web Cache**) and click **Clear Cache**.

---

## 🖥️ Desktop App Features

- **Minimal Monochrome UI**: Clean black, gray, and white interface using bundled **DM Sans** fonts.
- **Simple Two-Toggle Control**: Clear **Downloaded Media** (photos, videos, and files cached from chats) and/or **App & Web Cache** (temporary previews, scripts, and logs), with an optional **Details** view to inspect individual folder sizes and file counts.
- **Automatic Safe Process Handling**: Detects running `WhatsApp` and WhatsApp-owned WebView2 child processes via native Win32 APIs and closes them cleanly before clearing locked files.
- **Zero External Dependencies**: Single standalone `.exe` linking only built-in Windows system DLLs.
- **Headless Automation**: Supports `/silent`, `/all`, `/media`, and `/app` CLI flags for Windows Task Scheduler.

### Building from Source
Requires the Rust toolchain (`x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`):
```powershell
git clone https://github.com/vladanila/whatsapp-cache-cleaner.git
cd whatsapp-cache-cleaner
cargo build --release
```
The compiled binary is written to `target\release\whatsapp-cache-cleaner.exe`.

---

## 🔒 Safe Session Guarantee

**Will this log me out of WhatsApp?**  
**No.** Only temporary cache directories are removed. Critical account and message files are **never** touched:

| Component | Path | Status |
| :--- | :--- | :--- |
| **Login Session & Auth** | `LocalState\session.db*` | 🛡️ **Protected** |
| **Local Storage & Sync** | `LocalState\genericStorage.db*` | 🛡️ **Protected** |
| **Contact Records** | `LocalState\contacts*.db*` | 🛡️ **Protected** |
| **Application Settings** | `Settings\settings.dat`, `nativeSettings.db*` | 🛡️ **Protected** |
| **Browser Storage & Cookies** | `EBWebView\Default\Local Storage`, `IndexedDB`, `Network` | 🛡️ **Protected** |

---

## 📁 What Gets Cleaned?

### 1. Downloaded Media (`LocalState\sessions\*\transfers`)
Photos, videos, audio clips, and documents viewed or downloaded in chats are staged locally in `transfers`. Clearing them reclaims gigabytes of space while keeping chat messages intact *(media can be re-downloaded in WhatsApp if needed later)*.

### 2. App & Web Cache (`LocalCache\EBWebView\*` & Temp Folders)
- **`Cache\Cache_Data`**: Cached images, media segments, and HTTP responses.
- **`Code Cache\js & wasm`**: Compiled JavaScript and WebAssembly bytecode cache.
- **`GPUCache`, `GrShaderCache`, `GPUPersistentCache`, `ShaderCache`**: GPU rendering and shader caches.
- **`Service Worker\CacheStorage` & `ScriptCache`**: Offline web cache resources.
- **`Crashpad` & `rotatedLogs`**: Archived crash dumps and application logs.
- **`AC\Temp`, `AC\INetCache`, `TempState`**: UWP AppContainer temporary files.

---

## ⚡ Automation (Windows Task Scheduler)

You can schedule automatic silent cleanups using either `whatsapp-cache-cleaner.exe` or `clear_whatsapp_cache.bat` with `/silent`:

```cmd
whatsapp-cache-cleaner.exe /silent
```

Supported flags:
- `/silent` or `/all` — Closes WhatsApp if open and clears both Media + App caches headlessly.
- `/media` — Clears Downloaded Media cache only.
- `/app` — Clears App & Web cache only.

---

## 🚀 Batch Script Fallback

Prefer scripts over the GUI executable? Two standalone Windows batch scripts are also included:
- **`clear_whatsapp_cache.bat`**: Interactive menu, storage analyzer (`/analyze`), and CLI automation switches (`/all`, `/media`, `/app`, `/silent`).
- **`clear_whatsapp_cache_simple.bat`**: Minimal pure CMD fallback with no PowerShell requirement.

---

## 📦 Repository Structure

- **`src/` & `Cargo.toml`**: Native Rust desktop app (`whatsapp-cache-cleaner.exe`).
- **`assets/fonts/`**: Embedded static **DM Sans** font family files.
- **`clear_whatsapp_cache.bat`**: Interactive batch/PowerShell cleaner script.
- **`clear_whatsapp_cache_simple.bat`**: Pure CMD batch cleaner script.
- **`README.md` & `LICENSE`**: Documentation and MIT License.
